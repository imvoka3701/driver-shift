//! Pure-Rust Runtime Filter List Auto-Updater (zero Win32 dependencies, zero new crates).
//!
//! Implements D6 safety invariants:
//! 1. Fetches verified official filter lists directly over HTTPS (`rustls` + `webpki-roots`).
//! 2. Computes SHA-256 hash; skips rewrite if upstream is byte-identical (`changed = false`).
//! 3. Pre-swap dry-run validation: compiles `CoreEngine` AND generates Layer B domain blocklist
//!    via `list_gen::convert_adblock_to_domain_blocklist` BEFORE touching live files.
//! 4. Rejects empty/poisoned payloads (`< 10,000` valid rules or `< 10,000` domains).
//! 5. Writes `.tmp` + `sync_all()`, preserves `.bak` backup for rollback, atomically swaps live
//!    `merged_real_lists.txt` + `antiads-domain-blocklist.txt`, and persists `lists_meta.json`.

use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use chrono::{DateTime, Utc};
use flate2::read::{DeflateDecoder, GzDecoder};
use http::{HeaderValue, Method, Request, StatusCode, Uri};
use http_body_util::{BodyExt, Empty};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::antiads::ca_cert::build_upstream_tls_client_config;
use crate::antiads::core_engine::CoreEngine;
use crate::antiads::dns_sinkhole::list_gen::convert_adblock_to_domain_blocklist;
use crate::error::{DriveShiftError, Result};

pub const LISTS_META_FILENAME: &str = "lists_meta.json";
pub const MERGED_LIST_FILENAME: &str = "merged_real_lists.txt";
pub const DOMAIN_LIST_FILENAME: &str = "antiads-domain-blocklist.txt";

const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_FEED_BYTES: usize = 16 * 1024 * 1024;
const MAX_REDIRECTS: usize = 4;
const MIN_VALID_RULES_SANITY: usize = 10_000;
const MIN_UNIQUE_DOMAINS_SANITY: usize = 10_000;

#[derive(Debug, Clone, Copy)]
pub struct FilterFeedSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub required: bool,
}

/// Verified official upstream filter feeds (EasyList + EasyPrivacy + uAssets + ABPVN Vietnam).
pub const DEFAULT_FILTER_FEEDS: &[FilterFeedSpec] = &[
    FilterFeedSpec {
        id: "easylist",
        name: "EasyList",
        url: "https://easylist.to/easylist/easylist.txt",
        required: true,
    },
    FilterFeedSpec {
        id: "easyprivacy",
        name: "EasyPrivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        required: true,
    },
    FilterFeedSpec {
        id: "uassets_filters",
        name: "uBlock Filters",
        url: "https://ublockorigin.github.io/uAssets/filters/filters.txt",
        required: true,
    },
    FilterFeedSpec {
        id: "abpvn",
        name: "ABPVN (Vietnam)",
        url: "https://raw.githubusercontent.com/abpvn/abpvn/master/filter/abpvn.txt",
        required: false,
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedFetchReport {
    pub id: String,
    pub name: String,
    pub url: String,
    pub ok: bool,
    pub bytes: usize,
    pub lines: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterListsMeta {
    pub schema_version: u32,
    pub updated_at: String,
    pub sha256: String,
    pub valid_rules: usize,
    pub unique_domains: usize,
    pub merged_bytes: usize,
    pub source: String,
    pub feeds: Vec<FeedFetchReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterListsUpdateResult {
    pub ok: bool,
    pub changed: bool,
    pub meta: FilterListsMeta,
    pub duration_ms: u64,
    pub detail: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut s = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn atomic_write_with_backup(target: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            DriveShiftError::Other(format!("Failed to create dir {}: {e}", parent.display()))
        })?;
    }
    let tmp = target.with_extension("txt.tmp");
    let bak = target.with_extension("txt.bak");

    {
        let mut f = fs::File::create(&tmp).map_err(|e| {
            DriveShiftError::Other(format!("Failed to create temp {}: {e}", tmp.display()))
        })?;
        use std::io::Write as _;
        f.write_all(content).map_err(|e| {
            DriveShiftError::Other(format!("Failed to write temp {}: {e}", tmp.display()))
        })?;
        f.sync_all().map_err(|e| {
            DriveShiftError::Other(format!("Failed to fsync temp {}: {e}", tmp.display()))
        })?;
    }

    if target.exists() {
        let _ = fs::copy(target, &bak);
        // On Windows, `fs::rename` fails if destination exists; remove destination only after `.tmp` & `.bak` are fsynced.
        if let Err(e) = fs::remove_file(target) {
            let _ = fs::remove_file(&tmp);
            return Err(DriveShiftError::Other(format!(
                "Failed to replace {}: {e}",
                target.display()
            )));
        }
    }

    if let Err(e) = fs::rename(&tmp, target) {
        // Automatic rollback from `.bak`!
        if bak.exists() {
            let _ = fs::copy(&bak, target);
        }
        let _ = fs::remove_file(&tmp);
        return Err(DriveShiftError::Other(format!(
            "Failed to swap {} (rolled back from backup): {e}",
            target.display()
        )));
    }

    Ok(())
}

/// Returns `true` if `meta.updated_at` is older than `max_age_hours` (or unparseable).
pub fn is_lists_meta_stale(meta: &FilterListsMeta, max_age_hours: i64) -> bool {
    chrono::DateTime::parse_from_rfc3339(&meta.updated_at)
        .map(|dt| {
            let age = Utc::now().signed_duration_since(dt.with_timezone(&Utc));
            age >= chrono::Duration::hours(max_age_hours)
        })
        .unwrap_or(true)
}

/// Reads current filter list metadata from `lists_dir`, synthesizing real SHA-256 & mtime from
/// disk files if `lists_meta.json` has not been written yet.
pub fn read_lists_meta(lists_dir: &Path) -> Option<FilterListsMeta> {
    let meta_path = lists_dir.join(LISTS_META_FILENAME);
    if let Ok(raw) = fs::read_to_string(&meta_path) {
        if let Ok(parsed) = serde_json::from_str::<FilterListsMeta>(&raw) {
            if lists_dir.join(MERGED_LIST_FILENAME).exists() {
                return Some(parsed);
            }
        }
    }

    let merged_path = lists_dir.join(MERGED_LIST_FILENAME);
    let domain_path = lists_dir.join(DOMAIN_LIST_FILENAME);
    let merged_bytes = fs::read(&merged_path).ok()?;
    let mtime = fs::metadata(&merged_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now)
        .to_rfc3339();
    let valid_rules = std::str::from_utf8(&merged_bytes)
        .map(|s| {
            s.lines()
                .filter(|l| {
                    let t = l.trim();
                    !t.is_empty() && !t.starts_with('!') && !t.starts_with('[')
                })
                .count()
        })
        .unwrap_or(0);
    let unique_domains = fs::read_to_string(&domain_path)
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);

    Some(FilterListsMeta {
        schema_version: 1,
        updated_at: mtime,
        sha256: sha256_hex(&merged_bytes),
        valid_rules,
        unique_domains,
        merged_bytes: merged_bytes.len(),
        source: "local_disk".into(),
        feeds: Vec::new(),
    })
}

fn decode_http_bytes(raw: &[u8], encoding: Option<&str>) -> Result<Vec<u8>> {
    let enc = encoding.unwrap_or("").trim().to_ascii_lowercase();
    if enc.is_empty() || enc == "identity" {
        return Ok(raw.to_vec());
    }
    if enc == "gzip" || enc == "x-gzip" {
        let mut dec = GzDecoder::new(raw).take((MAX_FEED_BYTES + 1) as u64);
        let mut out = Vec::new();
        dec.read_to_end(&mut out)
            .map_err(|e| DriveShiftError::Other(format!("gzip decode error: {e}")))?;
        if out.len() > MAX_FEED_BYTES {
            return Err(DriveShiftError::Other("feed exceeds 16 MiB cap".into()));
        }
        return Ok(out);
    }
    if enc == "deflate" {
        let mut dec = DeflateDecoder::new(raw).take((MAX_FEED_BYTES + 1) as u64);
        let mut out = Vec::new();
        dec.read_to_end(&mut out)
            .map_err(|e| DriveShiftError::Other(format!("deflate decode error: {e}")))?;
        if out.len() > MAX_FEED_BYTES {
            return Err(DriveShiftError::Other("feed exceeds 16 MiB cap".into()));
        }
        return Ok(out);
    }
    Err(DriveShiftError::Other(format!(
        "unsupported Content-Encoding `{enc}`"
    )))
}

async fn fetch_https_text(url: &str, tls_cfg: Arc<rustls::ClientConfig>) -> Result<String> {
    let mut current_url = url.to_string();

    for _ in 0..=MAX_REDIRECTS {
        let uri: Uri = current_url
            .parse()
            .map_err(|e| DriveShiftError::Other(format!("Invalid feed URL `{current_url}`: {e}")))?;
        if uri.scheme_str() != Some("https") {
            return Err(DriveShiftError::Other(format!(
                "Refused non-HTTPS filter list URL `{current_url}`"
            )));
        }
        let host = uri
            .host()
            .ok_or_else(|| DriveShiftError::Other("Missing host in feed URL".into()))?
            .to_string();
        let port = uri.port_u16().unwrap_or(443);
        let path_q = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");

        let tcp = tokio::time::timeout(FETCH_TIMEOUT, TcpStream::connect((host.as_str(), port)))
            .await
            .map_err(|_| DriveShiftError::Other(format!("Timeout connecting to {host}")))?
            .map_err(|e| DriveShiftError::Other(format!("TCP connect to {host} failed: {e}")))?;
        let _ = tcp.set_nodelay(true);

        let server_name = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|_| DriveShiftError::Other(format!("Invalid SNI host `{host}`")))?;
        let connector = TlsConnector::from(Arc::clone(&tls_cfg));
        let tls_stream = tokio::time::timeout(FETCH_TIMEOUT, connector.connect(server_name, tcp))
            .await
            .map_err(|_| DriveShiftError::Other(format!("TLS handshake timeout for {host}")))?
            .map_err(|e| DriveShiftError::Other(format!("TLS connect to {host} failed: {e}")))?;

        let (mut sender, conn) =
            hyper::client::conn::http1::handshake(TokioIo::new(tls_stream))
                .await
                .map_err(|e| DriveShiftError::Other(format!("HTTP/1 handshake failed: {e}")))?;
        tokio::spawn(async move {
            let _ = conn.await;
        });

        let req = Request::builder()
            .method(Method::GET)
            .uri(path_q)
            .header(http::header::HOST, &host)
            .header(
                http::header::USER_AGENT,
                HeaderValue::from_static("DriveShift-AntiAds/4.1.0"),
            )
            .header(
                http::header::ACCEPT_ENCODING,
                HeaderValue::from_static("gzip, deflate"),
            )
            .header(http::header::CONNECTION, HeaderValue::from_static("close"))
            .body(Empty::<Bytes>::new())
            .map_err(|e| DriveShiftError::Other(format!("Build HTTP request failed: {e}")))?;

        let resp = tokio::time::timeout(FETCH_TIMEOUT, sender.send_request(req))
            .await
            .map_err(|_| DriveShiftError::Other(format!("HTTP response timeout from {host}")))?
            .map_err(|e| DriveShiftError::Other(format!("HTTP request to {host} failed: {e}")))?;

        let status = resp.status();
        if matches!(
            status,
            StatusCode::MOVED_PERMANENTLY
                | StatusCode::FOUND
                | StatusCode::TEMPORARY_REDIRECT
                | StatusCode::PERMANENT_REDIRECT
        ) {
            if let Some(loc) = resp
                .headers()
                .get(http::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            {
                if loc.starts_with("https://") {
                    current_url = loc.to_string();
                } else if loc.starts_with('/') {
                    current_url = format!("https://{host}{loc}");
                } else {
                    return Err(DriveShiftError::Other(format!(
                        "Refused non-HTTPS redirect `{loc}`"
                    )));
                }
                continue;
            }
        }

        if status != StatusCode::OK {
            return Err(DriveShiftError::Other(format!(
                "HTTP {status} from {current_url}"
            )));
        }

        let content_enc = resp
            .headers()
            .get(http::header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let collected = tokio::time::timeout(FETCH_TIMEOUT, resp.into_body().collect())
            .await
            .map_err(|_| DriveShiftError::Other(format!("Body read timeout from {host}")))?
            .map_err(|e| DriveShiftError::Other(format!("Body read failed from {host}: {e}")))?
            .to_bytes();
        if collected.len() > MAX_FEED_BYTES {
            return Err(DriveShiftError::Other(format!(
                "Feed {host} exceeded 16 MiB compressed limit"
            )));
        }
        let decoded = decode_http_bytes(&collected, content_enc.as_deref())?;
        return String::from_utf8(decoded).map_err(|e| {
            DriveShiftError::Other(format!("Invalid UTF-8 in feed `{current_url}`: {e}"))
        });
    }

    Err(DriveShiftError::Other(format!(
        "Too many redirects fetching `{url}`"
    )))
}

/// Validates merged adblock list text (dry-run `CoreEngine` + Layer B `list_gen`) and atomically
/// swaps `merged_real_lists.txt`, `antiads-domain-blocklist.txt`, and `lists_meta.json` inside `lists_dir`.
pub fn validate_and_install_merged_lists(
    lists_dir: &Path,
    merged_text: &str,
    feeds: Vec<FeedFetchReport>,
    source_label: &str,
    min_rules_override: Option<usize>,
    min_domains_override: Option<usize>,
) -> Result<FilterListsUpdateResult> {
    let t0 = Instant::now();
    let min_rules = min_rules_override.unwrap_or(MIN_VALID_RULES_SANITY);
    let min_domains = min_domains_override.unwrap_or(MIN_UNIQUE_DOMAINS_SANITY);

    let merged_bytes = merged_text.as_bytes();
    let new_hash = sha256_hex(merged_bytes);

    let merged_path = lists_dir.join(MERGED_LIST_FILENAME);
    let domain_path = lists_dir.join(DOMAIN_LIST_FILENAME);
    let meta_path = lists_dir.join(LISTS_META_FILENAME);

    // Check if byte-identical to existing validated lists on disk
    if merged_path.exists() && domain_path.exists() {
        if let Some(existing) = read_lists_meta(lists_dir) {
            if existing.sha256 == new_hash {
                let mut refreshed = existing;
                refreshed.updated_at = Utc::now().to_rfc3339();
                if !feeds.is_empty() {
                    refreshed.feeds = feeds;
                }
                if let Ok(js) = serde_json::to_string_pretty(&refreshed) {
                    let _ = fs::write(&meta_path, js);
                }
                return Ok(FilterListsUpdateResult {
                    ok: true,
                    changed: false,
                    meta: refreshed,
                    duration_ms: t0.elapsed().as_millis() as u64,
                    detail: "Bộ lọc đã ở phiên bản mới nhất (SHA-256 trùng khớp)".into(),
                });
            }
        }
    }

    // Dry-run compile Gate 1: CoreEngine (`adblock-rust 0.13.7`)
    let engine = CoreEngine::compile_with_cache(merged_text, &[], None).map_err(|e| {
        DriveShiftError::Other(format!("Dry-run CoreEngine validation failed: {e}"))
    })?;
    let valid_rules = engine.stats().valid_rule_count;
    if valid_rules < min_rules {
        return Err(DriveShiftError::Other(format!(
            "Dry-run rejected: only {valid_rules} valid rules (< minimum {min_rules})"
        )));
    }

    // Dry-run compile Gate 2: Layer B domain blocklist generator + D7.8 protected domain guard
    let (converted, _handler) = convert_adblock_to_domain_blocklist(merged_text, &[])?;
    let unique_domains = converted.breakdown.unique_domains_final;
    if unique_domains < min_domains {
        return Err(DriveShiftError::Other(format!(
            "Dry-run rejected: only {unique_domains} unique domains (< minimum {min_domains})"
        )));
    }

    // Atomic swap with `.bak` rollback safety
    atomic_write_with_backup(&merged_path, merged_bytes)?;
    atomic_write_with_backup(&domain_path, converted.blocklist_text.as_bytes())?;

    let meta = FilterListsMeta {
        schema_version: 1,
        updated_at: Utc::now().to_rfc3339(),
        sha256: new_hash,
        valid_rules,
        unique_domains,
        merged_bytes: merged_bytes.len(),
        source: source_label.to_string(),
        feeds,
    };
    if let Ok(js) = serde_json::to_string_pretty(&meta) {
        let _ = fs::write(&meta_path, js);
    }

    Ok(FilterListsUpdateResult {
        ok: true,
        changed: true,
        meta,
        duration_ms: t0.elapsed().as_millis() as u64,
        detail: format!(
            "Đã cập nhật {valid_rules} quy tắc & {unique_domains} tên miền quảng cáo (SHA-256 đã xác thực)"
        ),
    })
}

/// Fetches all verified official feeds in parallel over HTTPS, merges, dry-run validates,
/// and atomically swaps the canonical filter lists in `lists_dir`.
pub async fn update_filter_lists_online(lists_dir: &Path) -> Result<FilterListsUpdateResult> {
    let t0 = Instant::now();
    let tls_cfg = build_upstream_tls_client_config()?;

    let mut handles = Vec::with_capacity(DEFAULT_FILTER_FEEDS.len());
    for &feed in DEFAULT_FILTER_FEEDS {
        let tls = Arc::clone(&tls_cfg);
        handles.push(tokio::spawn(async move {
            let res = fetch_https_text(feed.url, tls).await;
            (feed, res)
        }));
    }

    let mut merged = String::with_capacity(4 * 1024 * 1024);
    let mut reports = Vec::with_capacity(DEFAULT_FILTER_FEEDS.len());
    let mut required_failures = Vec::new();

    for h in handles {
        let (feed, res) = h
            .await
            .map_err(|e| DriveShiftError::Other(format!("Feed task join failed: {e}")))?;
        match res {
            Ok(txt) => {
                let lines = txt.lines().count();
                let bytes = txt.len();
                merged.push_str(&format!("\n! === DriveShift Feed: {} ({}) ===\n", feed.name, feed.url));
                merged.push_str(&txt);
                merged.push('\n');
                reports.push(FeedFetchReport {
                    id: feed.id.into(),
                    name: feed.name.into(),
                    url: feed.url.into(),
                    ok: true,
                    bytes,
                    lines,
                    error: None,
                });
            }
            Err(err) => {
                let msg = err.to_string();
                if feed.required {
                    required_failures.push(format!("{}: {msg}", feed.name));
                }
                reports.push(FeedFetchReport {
                    id: feed.id.into(),
                    name: feed.name.into(),
                    url: feed.url.into(),
                    ok: false,
                    bytes: 0,
                    lines: 0,
                    error: Some(msg),
                });
            }
        }
    }

    if !required_failures.is_empty() {
        return Err(DriveShiftError::Other(format!(
            "Không tải đủ bộ lọc chính (giữ nguyên bản cũ): {}",
            required_failures.join("; ")
        )));
    }

    let lists_dir_owned = lists_dir.to_path_buf();
    let mut res = tokio::task::spawn_blocking(move || {
        validate_and_install_merged_lists(
            &lists_dir_owned,
            &merged,
            reports,
            "online_https_verified",
            None,
            None,
        )
    })
    .await
    .map_err(|e| DriveShiftError::Other(format!("List validation task failed: {e}")))??;
    res.duration_ms = t0.elapsed().as_millis() as u64;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_validates_atomic_swaps_and_detects_up_to_date_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let sample = "||ad.doubleclick.net^\n||ads.example.com^\n||tracker.example.org^\n";

        // 1. Rejects tiny poisoned list under default production thresholds
        let rejected = validate_and_install_merged_lists(
            dir.path(),
            sample,
            vec![],
            "test",
            None,
            None,
        );
        assert!(rejected.is_err(), "poisoned 3-line list must be rejected");
        assert!(!dir.path().join(MERGED_LIST_FILENAME).exists());

        // 2. Installs cleanly when meeting threshold & persists SHA-256 meta
        let r1 = validate_and_install_merged_lists(
            dir.path(),
            sample,
            vec![],
            "test",
            Some(2),
            Some(2),
        )
        .expect("must install valid test list");
        assert!(r1.ok && r1.changed);
        assert_eq!(r1.meta.valid_rules, 3);
        assert_eq!(r1.meta.unique_domains, 3);
        assert!(dir.path().join(MERGED_LIST_FILENAME).exists());
        assert!(dir.path().join(DOMAIN_LIST_FILENAME).exists());

        // 3. Second call with identical content returns changed=false (idempotent SHA-256 check)
        let r2 = validate_and_install_merged_lists(
            dir.path(),
            sample,
            vec![],
            "test",
            Some(2),
            Some(2),
        )
        .expect("idempotent second run must succeed");
        assert!(r2.ok && !r2.changed);
        assert_eq!(r2.meta.sha256, r1.meta.sha256);

        // 4. Updated list creates `.bak` backup and atomically replaces live files
        let sample_v2 = format!("{sample}||ads2.example.net^\n");
        let r3 = validate_and_install_merged_lists(
            dir.path(),
            &sample_v2,
            vec![],
            "test_v2",
            Some(2),
            Some(2),
        )
        .expect("v2 swap must succeed");
        assert!(r3.ok && r3.changed);
        assert_eq!(r3.meta.unique_domains, 4);
        assert!(dir.path().join("merged_real_lists.txt.bak").exists());
    }
}
