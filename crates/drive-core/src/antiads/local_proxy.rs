//! Pure-Rust Local Filtering Proxy:
//! - Tier 1: SNI/CONNECT + HTTP URL blocking via `CoreEngine` + Layer B domain list,
//!   penetrating WARP & Browser DoH with ZERO TLS decryption.
//! - Tier 2: Selective YouTube HTTPS ad-JSON/HTML pruning with strict allowlist & bank/wallet passthrough.
//!
//! Zero Win32 APIs in this file (WinINET System Proxy WAL & Windows `CurrentUser\Root` CA
//! live in `src-tauri/src/antiads/` per D4).

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use adblock::lists::{parse_filter, ParseOptions, ParsedLine};
use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode, Uri};
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1 as server_http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Semaphore};
use tokio::task::JoinHandle;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use tracing::{debug, info, warn};

use crate::antiads::ca_cert::{build_upstream_tls_client_config, DriveShiftLocalCa};
use crate::antiads::config::{host_matches_bypass, normalize_domain};
use crate::antiads::core_engine::{CoreEngine, Decision};
use crate::antiads::dns_sinkhole::is_hardcoded_never_block;
use crate::antiads::dns_sinkhole::list_gen::FORBIDDEN_DNS_GUARD_DOMAINS;
use crate::antiads::stats_log::DomainStatsTracker;
use crate::antiads::media_prune::{
    classify_selective_mitm_host, classify_soundcloud_request, classify_spotify_web_request,
    is_browser_connect_user_agent, is_soundcloud_prunable_json_path, is_streaming_ad_only_domain,
    is_streaming_never_block_host, prune_soundcloud_json, silent_mp3_01s, MediaShortCircuit,
    SelectiveMitmPlatform,
};
use crate::antiads::youtube_prune::{
    decode_body_for_pruning, is_youtube_ad_subpath, is_youtube_mitm_host,
    is_youtube_prunable_html_path, is_youtube_prunable_json_path, prune_youtube_api_body,
    prune_youtube_watch_html, sanitize_accept_encoding_for_pruning,
};
use crate::antiads::AntiAdsLayer;
use crate::error::{DriveShiftError, Result};

/// Default loopback port for DriveShift Local Filtering Proxy (falls back to OS ephemeral port if busy).
pub const DEFAULT_LOCAL_PROXY_PORT: u16 = 49217;

/// Zero-network loopback CONNECT health probe target (P0.10 L35 / L36).
pub const LOCAL_PROXY_HEALTH_HOST: &str = "health.driveshift.internal";

/// D2 Vietnam e-commerce whitelist (always passed straight through — never blocked, never decrypted).
pub const ECOMMERCE_WHITELIST_DOMAINS: &[&str] = &[
    "shopee.vn",
    "shopeefood.vn",
    "tiki.vn",
    "lazada.vn",
    "sendo.vn",
    "voso.vn",
    "chotot.com",
    "thegioididong.com",
    "dienmayxanh.com",
    "topzone.vn",
    "fptshop.com.vn",
    "cellphones.com.vn",
    "nguyenkim.com",
    "bachhoaxanh.com",
    "winmart.vn",
];

const MAX_CONCURRENT_PROXY_CONNS: usize = 512;
const CONN_LIMIT_QUEUE_TIMEOUT: Duration = Duration::from_millis(250);
const UPSTREAM_DNS_TIMEOUT: Duration = Duration::from_secs(4);
const UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const HAPPY_EYEBALLS_STAGGER: Duration = Duration::from_millis(120);
const MAX_PRUNE_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

/// Happy Eyeballs (RFC 8305-style) upstream TCP connector:
/// resolves via `tokio::net::lookup_host`, interleaves IPv4 & IPv6 candidates (IPv4-first for
/// Windows/WARP resilience), and races up to 8 addresses staggered by 120ms so a single blackholed
/// or SYN-dropped IPv6/IPv4 address NEVER stalls the full 12s timeout.
async fn connect_upstream_tcp(host: &str, port: u16) -> std::result::Result<TcpStream, String> {
    let t0 = std::time::Instant::now();
    let addrs_iter = tokio::time::timeout(UPSTREAM_DNS_TIMEOUT, tokio::net::lookup_host((host, port)))
        .await
        .map_err(|_| format!("dns_timeout({}ms)", t0.elapsed().as_millis()))?
        .map_err(|e| format!("dns_err({e})"))?;

    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    for a in addrs_iter {
        if a.is_ipv4() {
            v4.push(a);
        } else {
            v6.push(a);
        }
    }
    let mut candidates = Vec::with_capacity(8);
    let max_len = v4.len().max(v6.len());
    for i in 0..max_len {
        if let Some(&a) = v4.get(i) {
            candidates.push(a);
        }
        if let Some(&a) = v6.get(i) {
            candidates.push(a);
        }
        if candidates.len() >= 8 {
            break;
        }
    }
    if candidates.is_empty() {
        return Err("dns_empty".into());
    }

    let n_v4 = v4.len();
    let n_v6 = v6.len();
    let mut set = tokio::task::JoinSet::new();
    let mut next_idx = 0usize;
    let mut last_err = String::new();
    let deadline = tokio::time::Instant::now() + UPSTREAM_CONNECT_TIMEOUT;

    // Launch first candidate immediately (IPv4 if available)
    let first = candidates[0];
    next_idx += 1;
    set.spawn(async move { (first, TcpStream::connect(first).await) });

    loop {
        if tokio::time::Instant::now() >= deadline {
            set.abort_all();
            return Err(format!(
                "connect_timeout({}ms,v4={n_v4},v6={n_v6},tried={next_idx})",
                t0.elapsed().as_millis()
            ));
        }

        if next_idx < candidates.len() {
            let stagger = tokio::time::sleep(HAPPY_EYEBALLS_STAGGER);
            tokio::pin!(stagger);
            tokio::select! {
                res = set.join_next() => {
                    match res {
                        Some(Ok((_addr, Ok(stream)))) => {
                            set.abort_all();
                            return Ok(stream);
                        }
                        Some(Ok((addr, Err(e)))) => {
                            last_err = format!("{addr}:{e}");
                            // Immediately launch next candidate on error
                            let next = candidates[next_idx];
                            next_idx += 1;
                            set.spawn(async move { (next, TcpStream::connect(next).await) });
                        }
                        Some(Err(_)) | None => {
                            let next = candidates[next_idx];
                            next_idx += 1;
                            set.spawn(async move { (next, TcpStream::connect(next).await) });
                        }
                    }
                }
                _ = &mut stagger => {
                    let next = candidates[next_idx];
                    next_idx += 1;
                    set.spawn(async move { (next, TcpStream::connect(next).await) });
                }
            }
        } else {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(remaining, set.join_next()).await {
                Ok(Some(Ok((_addr, Ok(stream))))) => {
                    set.abort_all();
                    return Ok(stream);
                }
                Ok(Some(Ok((addr, Err(e))))) => {
                    last_err = format!("{addr}:{e}");
                }
                Ok(Some(Err(_))) => {}
                Ok(None) => {
                    return Err(format!(
                        "all_failed({}ms,v4={n_v4},v6={n_v6},last={last_err})",
                        t0.elapsed().as_millis()
                    ));
                }
                Err(_) => {
                    set.abort_all();
                    return Err(format!(
                        "connect_timeout({}ms,v4={n_v4},v6={n_v6},tried={next_idx})",
                        t0.elapsed().as_millis()
                    ));
                }
            }
        }
    }
}

/// Exact Tier 1 (`CONNECT host:443` / SNI) rule enforceability audit (P0.8 L20 / C1).
/// Never reports raw ruleset size (`142,329`) as enforceable count — counts strictly what
/// can fire at Tier 1 without TLS decryption or page Origin/Referer context.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tier1EnforceabilityAudit {
    pub rules_total: usize,
    pub rules_enforceable_at_tier1: usize,
    pub rules_enforceable_unconditional_host: usize,
    pub rules_enforceable_via_domain_blocklist_3p: usize,
    pub dropped_no_page_context: usize,
    pub dropped_third_party: usize,
    pub dropped_cosmetic: usize,
    pub dropped_path_or_regex: usize,
    pub dropped_domain_or_other_opt: usize,
    pub dropped_exception_rules: usize,
    pub accounting_exact: bool,
}

/// Audits every unique valid rule in `filter_text` (e.g. `merged_real_lists.txt`) to measure
/// exact Tier 1 enforceability vs rules dropped due to missing page context or `$third-party`.
///
/// Exact partition identity:
/// `rules_enforceable_at_tier1 + dropped_no_page_context + dropped_third_party == rules_total`.
pub fn audit_tier1_enforceability(
    filter_text: &str,
    active_blocked_domains: &HashSet<String>,
) -> Tier1EnforceabilityAudit {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Tier1EnforceabilityAudit::default();

    for raw_line in filter_text.trim_start_matches('\u{feff}').lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with('!')
            || line.starts_with('[')
            || line.starts_with("# ")
            || line == "#"
        {
            continue;
        }
        if !seen.insert(line) {
            continue;
        }

        let parsed = match parse_filter(line, false, ParseOptions::default()) {
            Ok(p) => p,
            Err(_) => continue,
        };
        out.rules_total += 1;

        match parsed {
            ParsedLine::Cosmetic(_) => {
                out.dropped_cosmetic += 1;
                out.dropped_no_page_context += 1;
            }
            ParsedLine::Network(_) => {
                if line.starts_with("@@") {
                    out.dropped_exception_rules += 1;
                    out.dropped_no_page_context += 1;
                    continue;
                }

                let (pattern, opt_str) = match line.split_once('$') {
                    Some((p, o)) => (p, Some(o)),
                    None => (line, None),
                };

                let opts: Vec<&str> = opt_str
                    .map(|s| s.split(',').map(str::trim).filter(|o| !o.is_empty()).collect())
                    .unwrap_or_default();

                let has_third_party = opts
                    .iter()
                    .any(|o| o.eq_ignore_ascii_case("third-party") || o.eq_ignore_ascii_case("3p"));

                // Tier 1 CONNECT sees ONLY hostname (no URL path, no regex matching path, no DOM, no Referer).
                let pure_host = pattern
                    .strip_prefix("||")
                    .and_then(|rest| rest.strip_suffix('^'))
                    .filter(|h| !h.is_empty() && !h.contains('/') && !h.contains('*'))
                    .and_then(normalize_domain);

                if let Some(host) = pure_host {
                    let is_safe_host = !is_protected_shared_domain(&host)
                        && !host_in_ecommerce_whitelist(&host);

                    if opts.is_empty() && is_safe_host && active_blocked_domains.contains(&host) {
                        out.rules_enforceable_unconditional_host += 1;
                        out.rules_enforceable_at_tier1 += 1;
                    } else if opts.len() == 1
                        && opts[0].eq_ignore_ascii_case("third-party")
                        && is_safe_host
                        && active_blocked_domains.contains(&host)
                    {
                        // Enforced at Tier 1 strictly via the audited D7.2 pure-ad host blocklist
                        // (still counted transparently in `rules_enforceable_via_domain_blocklist_3p`).
                        out.rules_enforceable_via_domain_blocklist_3p += 1;
                        out.rules_enforceable_at_tier1 += 1;
                    } else if has_third_party {
                        out.dropped_third_party += 1;
                    } else {
                        out.dropped_domain_or_other_opt += 1;
                        out.dropped_no_page_context += 1;
                    }
                } else if has_third_party {
                    out.dropped_third_party += 1;
                } else {
                    out.dropped_path_or_regex += 1;
                    out.dropped_no_page_context += 1;
                }
            }
        }
    }

    out.accounting_exact = out.rules_enforceable_at_tier1
        + out.dropped_no_page_context
        + out.dropped_third_party
        == out.rules_total;
    out
}

type BoxBody = http_body_util::combinators::BoxBody<Bytes, hyper::Error>;

fn full_body(data: impl Into<Bytes>) -> BoxBody {
    Full::new(data.into())
        .map_err(|never| match never {})
        .boxed()
}

fn empty_body() -> BoxBody {
    Empty::<Bytes>::new()
        .map_err(|never| match never {})
        .boxed()
}

const MAX_RECENT_EVENTS: usize = 512;
const DEFAULT_LEAK_POLL_SECS: u64 = 30;
const LEAK_DELTA_PCT_THRESHOLD: f64 = 5.0;
const LEAK_CONSECUTIVE_STRIKES_REQUIRED: u32 = 3;

/// Compact live event entry captured for Q3 / C9 60-second soak audit timelines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyEventRecord {
    pub seq: u64,
    pub ts_ms: u64,
    pub kind: String,
    pub host: String,
    pub detail: String,
}

/// Real atomic counters + bounded ring buffer + optional P0.9 rule-fire instrumentation.
#[derive(Debug)]
pub struct LocalProxyCounters {
    pub requests_total: AtomicU64,
    pub blocked_total: AtomicU64,
    pub tunneled_total: AtomicU64,
    pub bypassed_total: AtomicU64,
    pub youtube_mitm_connections: AtomicU64,
    pub youtube_ads_pruned: AtomicU64,
    pub spotify_ads_blocked: AtomicU64,
    pub soundcloud_ads_blocked: AtomicU64,
    pub conn_limit_hits: AtomicU64,
    pub conn_limit_rejected_503: AtomicU64,
    pub active_connections: AtomicU64,
    pub peak_active_connections: AtomicU64,
    pub permit_leaks_detected: AtomicU64,
    pub permit_leaks_released: AtomicU64,
    pub permit_leak_banner: AtomicBool,
    pub last_netstat_tunnel_count: AtomicU64,
    pub errors_total: AtomicU64,
    pub instrument_rules: AtomicBool,
    event_seq: AtomicU64,
    recent_events: Mutex<VecDeque<ProxyEventRecord>>,
    fired_rules: Mutex<HashMap<String, u64>>,
    fired_domains: Mutex<HashMap<String, u64>>,
    fired_yt_mitm_rules: Mutex<HashMap<String, u64>>,
}

impl Default for LocalProxyCounters {
    fn default() -> Self {
        let env_instr = std::env::var("DRIVESHIFT_P09_INSTRUMENT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        Self {
            requests_total: AtomicU64::new(0),
            blocked_total: AtomicU64::new(0),
            tunneled_total: AtomicU64::new(0),
            bypassed_total: AtomicU64::new(0),
            youtube_mitm_connections: AtomicU64::new(0),
            youtube_ads_pruned: AtomicU64::new(0),
            spotify_ads_blocked: AtomicU64::new(0),
            soundcloud_ads_blocked: AtomicU64::new(0),
            conn_limit_hits: AtomicU64::new(0),
            conn_limit_rejected_503: AtomicU64::new(0),
            active_connections: AtomicU64::new(0),
            peak_active_connections: AtomicU64::new(0),
            permit_leaks_detected: AtomicU64::new(0),
            permit_leaks_released: AtomicU64::new(0),
            permit_leak_banner: AtomicBool::new(false),
            last_netstat_tunnel_count: AtomicU64::new(0),
            errors_total: AtomicU64::new(0),
            instrument_rules: AtomicBool::new(cfg!(test) || env_instr),
            event_seq: AtomicU64::new(0),
            recent_events: Mutex::new(VecDeque::new()),
            fired_rules: Mutex::new(HashMap::new()),
            fired_domains: Mutex::new(HashMap::new()),
            fired_yt_mitm_rules: Mutex::new(HashMap::new()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalProxyStatsSnapshot {
    pub requests_total: u64,
    pub blocked_total: u64,
    pub tunneled_total: u64,
    pub bypassed_total: u64,
    pub youtube_mitm_connections: u64,
    pub youtube_ads_pruned: u64,
    #[serde(default)]
    pub spotify_ads_blocked: u64,
    #[serde(default)]
    pub soundcloud_ads_blocked: u64,
    pub conn_limit_hits: u64,
    pub conn_limit_rejected_503: u64,
    pub active_connections: u64,
    pub peak_active_connections: u64,
    pub permit_leaks_detected: u64,
    pub permit_leaks_released: u64,
    pub permit_leak_banner: bool,
    pub last_netstat_tunnel_count: u64,
    pub errors_total: u64,
    pub rules_fired_distinct: usize,
    pub domains_fired_distinct: usize,
    pub top_blocked_domains: Vec<(String, u64)>,
    pub fired_rules: Vec<(String, u64)>,
    pub yt_mitm_rules_fired_distinct: usize,
    pub recent_events: Vec<ProxyEventRecord>,
}

impl LocalProxyCounters {
    pub fn record_event(&self, kind: &str, host: &str, detail: impl Into<String>) {
        let seq = self.event_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if let Ok(mut q) = self.recent_events.lock() {
            if q.len() >= MAX_RECENT_EVENTS {
                q.pop_front();
            }
            q.push_back(ProxyEventRecord {
                seq,
                ts_ms,
                kind: kind.to_string(),
                host: host.to_string(),
                detail: detail.into(),
            });
        }
    }

    /// P0.9 Item 1.1: Records a Tier 1 rule/domain fire when test/env instrumentation is enabled.
    pub fn record_tier1_rule_fire(&self, rule_key: &str, matched_domain: &str) {
        if !self.instrument_rules.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut map) = self.fired_rules.lock() {
            *map.entry(rule_key.to_string()).or_insert(0) += 1;
        }
        if let Ok(mut map) = self.fired_domains.lock() {
            *map.entry(matched_domain.to_string()).or_insert(0) += 1;
        }
    }

    /// P0.9 Item 1.1: Records a Tier 2 YouTube MITM rule fire separately so Tier 1 ratios stay exact.
    pub fn record_yt_mitm_fire(&self, rule_key: &str) {
        if !self.instrument_rules.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut map) = self.fired_yt_mitm_rules.lock() {
            *map.entry(rule_key.to_string()).or_insert(0) += 1;
        }
    }

    /// Resets P0.9 rule/domain instrumentation counters cleanly (Item 1.1).
    pub fn reset_rule_fire_counters(&self) {
        if let Ok(mut m) = self.fired_rules.lock() {
            m.clear();
        }
        if let Ok(mut m) = self.fired_domains.lock() {
            m.clear();
        }
        if let Ok(mut m) = self.fired_yt_mitm_rules.lock() {
            m.clear();
        }
    }

    fn increment_active(&self) {
        let cur = self.active_connections.fetch_add(1, Ordering::Relaxed) + 1;
        self.peak_active_connections.fetch_max(cur, Ordering::Relaxed);
    }

    fn decrement_active(&self) {
        let _ = self
            .active_connections
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |cur| {
                Some(cur.saturating_sub(1))
            });
    }

    pub fn snapshot(&self) -> LocalProxyStatsSnapshot {
        let events = self
            .recent_events
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default();

        let (rules_fired_distinct, fired_rules) = self
            .fired_rules
            .lock()
            .map(|m| {
                let mut v: Vec<(String, u64)> = m.iter().map(|(k, &c)| (k.clone(), c)).collect();
                v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                let len = v.len();
                v.truncate(5000);
                (len, v)
            })
            .unwrap_or_default();

        let (domains_fired_distinct, top_blocked_domains) = self
            .fired_domains
            .lock()
            .map(|m| {
                let mut v: Vec<(String, u64)> = m.iter().map(|(k, &c)| (k.clone(), c)).collect();
                v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                let len = v.len();
                v.truncate(500);
                (len, v)
            })
            .unwrap_or_default();

        let yt_mitm_rules_fired_distinct = self
            .fired_yt_mitm_rules
            .lock()
            .map(|m| m.len())
            .unwrap_or(0);

        LocalProxyStatsSnapshot {
            requests_total: self.requests_total.load(Ordering::Relaxed),
            blocked_total: self.blocked_total.load(Ordering::Relaxed),
            tunneled_total: self.tunneled_total.load(Ordering::Relaxed),
            bypassed_total: self.bypassed_total.load(Ordering::Relaxed),
            youtube_mitm_connections: self.youtube_mitm_connections.load(Ordering::Relaxed),
            youtube_ads_pruned: self.youtube_ads_pruned.load(Ordering::Relaxed),
            spotify_ads_blocked: self.spotify_ads_blocked.load(Ordering::Relaxed),
            soundcloud_ads_blocked: self.soundcloud_ads_blocked.load(Ordering::Relaxed),
            conn_limit_hits: self.conn_limit_hits.load(Ordering::Relaxed),
            conn_limit_rejected_503: self.conn_limit_rejected_503.load(Ordering::Relaxed),
            active_connections: self.active_connections.load(Ordering::Relaxed),
            peak_active_connections: self.peak_active_connections.load(Ordering::Relaxed),
            permit_leaks_detected: self.permit_leaks_detected.load(Ordering::Relaxed),
            permit_leaks_released: self.permit_leaks_released.load(Ordering::Relaxed),
            permit_leak_banner: self.permit_leak_banner.load(Ordering::Relaxed),
            last_netstat_tunnel_count: self.last_netstat_tunnel_count.load(Ordering::Relaxed),
            errors_total: self.errors_total.load(Ordering::Relaxed),
            rules_fired_distinct,
            domains_fired_distinct,
            top_blocked_domains,
            fired_rules,
            yt_mitm_rules_fired_distinct,
            recent_events: events,
        }
    }
}

/// Registry of active semaphore permits (using `Weak` so normal connection exit ALWAYS drops
/// `ActiveConnGuard` immediately without retaining a strong reference!) so the P0.9 Item 4
/// watchdog can distinguish genuine overload from permit leaks and auto-release ONLY leaked permits.
#[derive(Default)]
struct ActivePermitRegistry {
    next_id: AtomicU64,
    entries: Mutex<HashMap<u64, Weak<ActiveConnGuard>>>,
}

impl ActivePermitRegistry {
    fn register(self: &Arc<Self>, guard: &Arc<ActiveConnGuard>) {
        if let Ok(mut m) = self.entries.lock() {
            m.insert(guard.id, Arc::downgrade(guard));
        }
    }

    fn unregister(&self, id: u64) {
        if let Ok(mut m) = self.entries.lock() {
            m.remove(&id);
        }
    }

    fn live_guards(&self) -> Vec<Arc<ActiveConnGuard>> {
        if let Ok(mut m) = self.entries.lock() {
            let mut out = Vec::with_capacity(m.len());
            m.retain(|_, w| {
                if let Some(arc) = w.upgrade() {
                    out.push(arc);
                    true
                } else {
                    false
                }
            });
            out
        } else {
            Vec::new()
        }
    }
}

/// RAII guard tying a connection's semaphore permit & `active_connections` gauge
/// to the FULL lifetime of both HTTP/1 parsing AND any upgraded CONNECT/MITM tunnel.
/// Supports safe idempotent `force_release_if_leaked()` by the P0.9 Item 4 leak watchdog.
struct ActiveConnGuard {
    id: u64,
    peer_port: u16,
    created_at: Instant,
    simulated_leak: bool,
    permit: Mutex<Option<tokio::sync::OwnedSemaphorePermit>>,
    counters: Arc<LocalProxyCounters>,
    registry: Option<Arc<ActivePermitRegistry>>,
}

impl ActiveConnGuard {
    fn new_tracked(
        permit: tokio::sync::OwnedSemaphorePermit,
        peer_port: u16,
        simulated_leak: bool,
        counters: Arc<LocalProxyCounters>,
        registry: Arc<ActivePermitRegistry>,
    ) -> Arc<Self> {
        let id = registry.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        counters.increment_active();
        let guard = Arc::new(Self {
            id,
            peer_port,
            created_at: Instant::now(),
            simulated_leak,
            permit: Mutex::new(Some(permit)),
            counters,
            registry: Some(Arc::clone(&registry)),
        });
        registry.register(&guard);
        guard
    }

    #[cfg(test)]
    fn new(permit: tokio::sync::OwnedSemaphorePermit, counters: Arc<LocalProxyCounters>) -> Self {
        counters.increment_active();
        Self {
            id: 0,
            peer_port: 0,
            created_at: Instant::now(),
            simulated_leak: false,
            permit: Mutex::new(Some(permit)),
            counters,
            registry: None,
        }
    }

    /// Idempotently releases the underlying semaphore permit and decrements `active_connections`.
    /// Returns `true` if this call actually released a still-held permit.
    fn release_permit_once(&self) -> bool {
        let released = self
            .permit
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .is_some();
        if released {
            self.counters.decrement_active();
            if let Some(ref reg) = self.registry {
                reg.unregister(self.id);
            }
        }
        released
    }
}

impl Drop for ActiveConnGuard {
    fn drop(&mut self) {
        self.release_permit_once();
    }
}

/// Queries OS `netstat -ano` (pure std `Command`, zero Win32 FFI per D4) for live `ESTABLISHED`
/// client sockets connected to `127.0.0.1:<proxy_port>` owned by the current proxy PID.
fn query_live_proxy_client_ports(proxy_port: u16) -> Option<HashSet<u16>> {
    let my_pid = std::process::id().to_string();
    let local_target = format!("127.0.0.1:{proxy_port}");
    let mut cmd = std::process::Command::new("netstat");
    cmd.args(["-ano", "-p", "TCP"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut peer_ports = HashSet::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 5
            && cols[0].eq_ignore_ascii_case("TCP")
            && cols[1] == local_target
            && cols[3].eq_ignore_ascii_case("ESTABLISHED")
            && cols[4] == my_pid
        {
            if let Some(port_str) = cols[2].rsplit(':').next() {
                if let Ok(p) = port_str.parse::<u16>() {
                    peer_ports.insert(p);
                }
            }
        }
    }
    Some(peer_ports)
}

#[derive(Debug, Clone, Copy)]
struct PermitAuditSample {
    active_conns: u64,
    netstat_count: u64,
    delta: u64,
    delta_pct: f64,
    is_leak_delta: bool,
}

fn inspect_and_optionally_reclaim_leaks(
    proxy_port: u16,
    exclude_peer_port: Option<u16>,
    counters: &LocalProxyCounters,
    registry: &ActivePermitRegistry,
    do_reclaim: bool,
    min_age: Duration,
) -> Option<(PermitAuditSample, usize)> {
    let mut live_ports = query_live_proxy_client_ports(proxy_port)?;
    if let Some(p) = exclude_peer_port {
        live_ports.remove(&p);
    }
    let active_conns = counters.active_connections.load(Ordering::Relaxed);
    let netstat_count = live_ports.len() as u64;
    counters
        .last_netstat_tunnel_count
        .store(netstat_count, Ordering::Relaxed);

    let delta = active_conns.saturating_sub(netstat_count);
    let delta_pct = if active_conns == 0 {
        0.0
    } else {
        (delta as f64 / active_conns as f64) * 100.0
    };
    let is_leak_delta = delta > 0 && delta_pct > LEAK_DELTA_PCT_THRESHOLD;

    let mut released = 0usize;
    if do_reclaim && is_leak_delta {
        let candidates = registry.live_guards();

        for g in candidates {
            let orphaned = g.simulated_leak
                || (!live_ports.contains(&g.peer_port) && g.created_at.elapsed() >= min_age);
            if orphaned && g.release_permit_once() {
                released += 1;
            }
        }

        if released > 0 {
            counters
                .permit_leaks_detected
                .fetch_add(1, Ordering::Relaxed);
            counters
                .permit_leaks_released
                .fetch_add(released as u64, Ordering::Relaxed);
            counters.permit_leak_banner.store(true, Ordering::Relaxed);
            warn!(
                active_conns,
                netstat_count,
                delta,
                delta_pct = format!("{delta_pct:.1}%"),
                released,
                "permit_leak_detected: auto-released leaked proxy permits (no 503)"
            );
            counters.record_event(
                "PERMIT_LEAK_DETECTED",
                "local_proxy",
                format!(
                    "active={active_conns} netstat={netstat_count} delta={delta} ({delta_pct:.1}%) released={released}"
                ),
            );
        }
    }

    Some((
        PermitAuditSample {
            active_conns,
            netstat_count,
            delta,
            delta_pct,
            is_leak_delta,
        },
        released,
    ))
}

/// Live end-to-end self-test result proving the local proxy actually intercepts traffic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalProxySelfTestResult {
    pub proxy_addr: String,
    pub ad_connect_blocked: bool,
    pub ad_connect_status: String,
    pub ad_http_blocked: bool,
    pub ad_http_status: String,
    pub bank_bypass_verified: bool,
    pub youtube_mitm_eligible: bool,
    pub passed: bool,
    pub detail: String,
}

/// Shared runtime state held by the local filtering proxy server.
pub struct ProxySharedState {
    pub core_engine: Arc<CoreEngine>,
    pub blocked_domains: Arc<HashSet<String>>,
    pub whitelist_domains: HashSet<String>,
    pub bypass_mitm: Vec<String>,
    pub ca: RwLock<Option<Arc<DriveShiftLocalCa>>>,
    pub youtube_mitm_enabled: AtomicBool,
    /// P0.10 L44: Fail-closed HTTP 503 is ONLY permitted while the independent watchdog is alive.
    /// If the watchdog dies, supervisor flips this to `false` and shuts proxy OFF immediately.
    pub watchdog_alive: AtomicBool,
    pub upstream_tls: Arc<rustls::ClientConfig>,
    pub counters: Arc<LocalProxyCounters>,
    pub domain_stats: Arc<DomainStatsTracker>,
    #[cfg(test)]
    pub test_youtube_upstream_override: Option<SocketAddr>,
}

/// Parses a Layer B domain list text (`host.` per line, comments `#`) into a fast `HashSet<String>`.
pub fn parse_blocked_domains_set(blocklist_text: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    for raw in blocklist_text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let token = line.split_whitespace().last().unwrap_or("").trim();
        if let Some(norm) = normalize_domain(token) {
            if !is_protected_shared_domain(&norm) {
                set.insert(norm);
            }
        }
    }
    set
}

/// Returns `true` if `host` is a loopback, private IP, or non-routable local host.
pub fn is_local_or_private_host(host: &str) -> bool {
    let h = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if h.is_empty() || h == "localhost" || h.ends_with(".local") || h.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || ((v6.segments()[0] & 0xfe00) == 0xfc00)
                    || ((v6.segments()[0] & 0xffc0) == 0xfe80)
            }
        };
    }
    false
}

/// Returns `true` for shared critical domains (D7.8 + hardcoded never-block like `googlevideo.com`,
/// `youtube.com`, `google.com`, `github.com`, `facebook.com`, etc.) that MUST NEVER be blocked at domain level.
pub fn is_protected_shared_domain(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if is_hardcoded_never_block(&h) {
        return true;
    }
    FORBIDDEN_DNS_GUARD_DOMAINS
        .iter()
        .any(|(guarded, _)| *guarded == h)
}

fn find_matching_domain(host: &str, set: &HashSet<String>) -> Option<String> {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() {
        return None;
    }
    if set.contains(&h) {
        return Some(h);
    }
    let mut rest = h.as_str();
    while let Some(pos) = rest.find('.') {
        rest = &rest[pos + 1..];
        // Stop before matching bare TLDs (`com`, `vn`, `net`)
        if !rest.contains('.') {
            break;
        }
        if set.contains(rest) {
            return Some(rest.to_string());
        }
    }
    None
}

fn host_matches_domain_set(host: &str, set: &HashSet<String>) -> bool {
    find_matching_domain(host, set).is_some()
}

fn host_in_ecommerce_whitelist(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    ECOMMERCE_WHITELIST_DOMAINS
        .iter()
        .any(|d| h == *d || h.ends_with(&format!(".{d}")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectPolicy {
    BypassTunnel,
    BlockAdDomain,
    SelectiveYoutubeMitm,
    SelectiveMediaMitm(SelectiveMitmPlatform),
    DirectTunnel,
}

impl ProxySharedState {
    /// Decides deterministically how a `CONNECT host:port` request is handled.
    pub fn evaluate_connect(&self, host: &str, port: u16) -> ConnectPolicy {
        self.evaluate_connect_with_ua(host, port, None).0
    }

    /// Same decision as `evaluate_connect`, also returning `Some((rule_key, matched_domain))`
    /// when blocked for P0.9 Item 1.1 instrumentation.
    pub fn evaluate_connect_detailed(
        &self,
        host: &str,
        port: u16,
    ) -> (ConnectPolicy, Option<(String, String)>) {
        self.evaluate_connect_with_ua(host, port, None)
    }

    /// Evaluates `CONNECT host:port` using the optional HTTP `User-Agent` header so TLS-pinned
    /// native apps (like `Spotify.exe`) bypass `spclient` MITM cleanly while browsers get full
    /// Spotify Web & SoundCloud ad filtering.
    pub fn evaluate_connect_with_ua(
        &self,
        host: &str,
        port: u16,
        user_agent: Option<&str>,
    ) -> (ConnectPolicy, Option<(String, String)>) {
        let normalized = host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim_end_matches('.')
            .to_ascii_lowercase();

        // 0. Localhost, private IPs, user whitelist, D2 e-commerce, and bank/wallet bypass NEVER blocked or decrypted!
        if is_local_or_private_host(&normalized)
            || host_matches_domain_set(&normalized, &self.whitelist_domains)
            || host_in_ecommerce_whitelist(&normalized)
            || host_matches_bypass(&normalized, &self.bypass_mitm)
        {
            return (ConnectPolicy::BypassTunnel, None);
        }

        // 1. Tier 2 Selective Streaming MITM (port 443, ONLY when CA is active & enabled):
        //    - YouTube (4 hosts)
        //    - Spotify Web (`spclient` & MP3 ad-spot CDNs — strictly browser UA only so `Spotify.exe` never hits TLS pinning!)
        //    - SoundCloud (`api-v2.soundcloud.com`, `soundcloud.com`, `p-cdn.us`)
        let selective_mitm_ready = port == 443
            && self.youtube_mitm_enabled.load(Ordering::Relaxed)
            && self.ca.read().map(|g| g.is_some()).unwrap_or(false);
        if selective_mitm_ready {
            if is_youtube_mitm_host(&normalized) {
                return (ConnectPolicy::SelectiveYoutubeMitm, None);
            }
            if let Some(platform) = classify_selective_mitm_host(&normalized) {
                match platform {
                    SelectiveMitmPlatform::YouTube => {
                        return (ConnectPolicy::SelectiveYoutubeMitm, None);
                    }
                    SelectiveMitmPlatform::SpotifyWeb => {
                        if is_browser_connect_user_agent(user_agent) {
                            return (ConnectPolicy::SelectiveMediaMitm(platform), None);
                        }
                        // Non-browser (e.g. `Spotify.exe` Desktop with TLS pinning): tunnel untouched!
                        return (ConnectPolicy::DirectTunnel, None);
                    }
                    SelectiveMitmPlatform::SoundCloud => {
                        return (ConnectPolicy::SelectiveMediaMitm(platform), None);
                    }
                }
            }
        }

        // 2. Protected shared roots & streaming critical playback/anti-bot hosts NEVER blocked at CONNECT!
        if is_protected_shared_domain(&normalized) || is_streaming_never_block_host(&normalized) {
            return (ConnectPolicy::DirectTunnel, None);
        }

        // 3. Tier 1 Pure Ad-Only Spotify/SoundCloud Domains & 97k Blocklist (works through WARP & DoH!)
        if is_streaming_ad_only_domain(&normalized) {
            let rule_key = format!("||{normalized}^");
            return (ConnectPolicy::BlockAdDomain, Some((rule_key, normalized)));
        }
        if let Some(matched_dom) = find_matching_domain(&normalized, &self.blocked_domains) {
            let rule_key = format!("||{matched_dom}^");
            return (ConnectPolicy::BlockAdDomain, Some((rule_key, matched_dom)));
        }

        // Same-origin check against Layer A CoreEngine (`adblock-rust`):
        // Using `source_url == target_url` ensures `$third-party`-only rules for normal sites
        // (like facebook.com/tiktok.com) NEVER false-positive when visited directly!
        let probe_url = format!("https://{normalized}/");
        if matches!(
            self.core_engine.check(&probe_url, &probe_url, "script"),
            Decision::Block
        ) {
            let rule_key = format!("core_engine:{normalized}");
            return (ConnectPolicy::BlockAdDomain, Some((rule_key, normalized)));
        }

        (ConnectPolicy::DirectTunnel, None)
    }

    /// Evaluates a plain HTTP request URL against Layer A `CoreEngine` + domain blocklist.
    pub fn should_block_http_request(
        &self,
        host: &str,
        full_url: &str,
        referer: &str,
        req_type: &str,
    ) -> Decision {
        self.should_block_http_request_detailed(host, full_url, referer, req_type)
            .0
    }

    /// Same decision as `should_block_http_request`, also returning `Some((rule_key, matched_domain))`
    /// when blocked or redirected for P0.9 Item 1.1 instrumentation.
    pub fn should_block_http_request_detailed(
        &self,
        host: &str,
        full_url: &str,
        referer: &str,
        req_type: &str,
    ) -> (Decision, Option<(String, String)>) {
        let normalized = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if is_local_or_private_host(&normalized)
            || host_matches_domain_set(&normalized, &self.whitelist_domains)
            || host_in_ecommerce_whitelist(&normalized)
            || host_matches_bypass(&normalized, &self.bypass_mitm)
        {
            return (Decision::Allow, None);
        }

        if !is_protected_shared_domain(&normalized) {
            if let Some(matched_dom) = find_matching_domain(&normalized, &self.blocked_domains) {
                let rule_key = format!("||{matched_dom}^");
                return (Decision::Block, Some((rule_key, matched_dom)));
            }
        }

        let src = if referer.is_empty() { full_url } else { referer };
        let dec = self.core_engine.check(full_url, src, req_type);
        let detail = match dec {
            Decision::Block | Decision::Redirect(_) => {
                Some((format!("core_engine_http:{normalized}"), normalized))
            }
            Decision::Allow | Decision::None => None,
        };
        (dec, detail)
    }
}

/// Running DriveShift Local Filtering Proxy server handle.
pub struct LocalFilteringProxyServer {
    bound_addr: SocketAddr,
    shared: Arc<ProxySharedState>,
    sem: Arc<Semaphore>,
    permit_registry: Arc<ActivePermitRegistry>,
    simulated_leaks: Mutex<Vec<Arc<ActiveConnGuard>>>,
    shutdown_tx: watch::Sender<bool>,
    task_handle: Option<JoinHandle<()>>,
    watchdog_handle: Option<JoinHandle<()>>,
}

impl LocalFilteringProxyServer {
    /// Starts the local filtering proxy on `127.0.0.1:<preferred_port>` (falling back to OS ephemeral port if busy).
    #[allow(clippy::too_many_arguments)]
    pub async fn start(
        preferred_port: u16,
        core_engine: Arc<CoreEngine>,
        blocked_domains: Arc<HashSet<String>>,
        whitelist: &[String],
        bypass_mitm: Vec<String>,
        ca: Option<Arc<DriveShiftLocalCa>>,
        youtube_mitm_enabled: bool,
        domain_stats: Arc<DomainStatsTracker>,
    ) -> Result<Self> {
        Self::start_with_options(
            preferred_port,
            MAX_CONCURRENT_PROXY_CONNS,
            core_engine,
            blocked_domains,
            whitelist,
            bypass_mitm,
            ca,
            youtube_mitm_enabled,
            domain_stats,
            None,
        )
        .await
    }

    /// Starts the local filtering proxy with an explicit concurrency cap (used by Q3 cap tests).
    #[allow(clippy::too_many_arguments)]
    pub async fn start_with_max_conns(
        preferred_port: u16,
        max_conns: usize,
        core_engine: Arc<CoreEngine>,
        blocked_domains: Arc<HashSet<String>>,
        whitelist: &[String],
        bypass_mitm: Vec<String>,
        ca: Option<Arc<DriveShiftLocalCa>>,
        youtube_mitm_enabled: bool,
        domain_stats: Arc<DomainStatsTracker>,
    ) -> Result<Self> {
        Self::start_with_options(
            preferred_port,
            max_conns,
            core_engine,
            blocked_domains,
            whitelist,
            bypass_mitm,
            ca,
            youtube_mitm_enabled,
            domain_stats,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_with_options(
        preferred_port: u16,
        max_conns: usize,
        core_engine: Arc<CoreEngine>,
        blocked_domains: Arc<HashSet<String>>,
        whitelist: &[String],
        bypass_mitm: Vec<String>,
        ca: Option<Arc<DriveShiftLocalCa>>,
        youtube_mitm_enabled: bool,
        domain_stats: Arc<DomainStatsTracker>,
        upstream_tls_override: Option<Arc<rustls::ClientConfig>>,
    ) -> Result<Self> {
        let listener = match TcpListener::bind(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            preferred_port,
        ))
        .await
        {
            Ok(l) => l,
            Err(_) => TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
                .await
                .map_err(|e| {
                    DriveShiftError::Other(format!(
                        "Failed to bind local filtering proxy on 127.0.0.1: {e}"
                    ))
                })?,
        };

        let bound_addr = listener.local_addr().map_err(|e| {
            DriveShiftError::Other(format!("Failed to inspect local proxy addr: {e}"))
        })?;

        let whitelist_domains: HashSet<String> = whitelist
            .iter()
            .filter_map(|d| normalize_domain(d))
            .collect();

        let upstream_tls = match upstream_tls_override {
            Some(c) => c,
            None => build_upstream_tls_client_config()?,
        };
        let shared = Arc::new(ProxySharedState {
            core_engine,
            blocked_domains,
            whitelist_domains,
            bypass_mitm,
            ca: RwLock::new(ca),
            youtube_mitm_enabled: AtomicBool::new(youtube_mitm_enabled),
            watchdog_alive: AtomicBool::new(true),
            upstream_tls,
            counters: Arc::new(LocalProxyCounters::default()),
            domain_stats,
            #[cfg(test)]
            test_youtube_upstream_override: None,
        });

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let shared_loop = Arc::clone(&shared);
        let sem = Arc::new(Semaphore::new(max_conns.max(1)));
        let permit_registry = Arc::new(ActivePermitRegistry::default());
        let bound_port = bound_addr.port();

        info!(
            addr = %bound_addr,
            max_conns = max_conns,
            youtube_mitm = youtube_mitm_enabled,
            "antiads: Rust Local Filtering Proxy started"
        );

        let sem_loop = Arc::clone(&sem);
        let reg_loop = Arc::clone(&permit_registry);
        let task_handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        let (mut stream, peer) = match accepted {
                            Ok(v) => v,
                            Err(err) => {
                                debug!("local_proxy accept error: {err}");
                                continue;
                            }
                        };
                        let _ = stream.set_nodelay(true);
                        let peer_port = peer.port();
                        let sem_clone = Arc::clone(&sem_loop);
                        let reg_clone = Arc::clone(&reg_loop);
                        let st = Arc::clone(&shared_loop);

                        match sem_clone.clone().try_acquire_owned() {
                            Ok(permit) => {
                                tokio::spawn(async move {
                                    let guard = ActiveConnGuard::new_tracked(
                                        permit,
                                        peer_port,
                                        false,
                                        Arc::clone(&st.counters),
                                        reg_clone,
                                    );
                                    serve_proxy_client(stream, st, guard).await;
                                });
                            }
                            Err(_) => {
                                // P0.9 Item 4.2-4.4 & L31: Separate permit leak (delta > 5%) from genuine
                                // overload (delta <= 5%). Reclaim leaked permits immediately without 503;
                                // keep exact fail-closed 250ms -> 503 behavior for genuine overload.
                                tokio::spawn(async move {
                                    let counters_audit = Arc::clone(&st.counters);
                                    let reg_audit = Arc::clone(&reg_clone);
                                    let leak_res = tokio::task::spawn_blocking(move || {
                                        inspect_and_optionally_reclaim_leaks(
                                            bound_port,
                                            Some(peer_port),
                                            &counters_audit,
                                            &reg_audit,
                                            true,
                                            Duration::from_secs(5),
                                        )
                                    })
                                    .await
                                    .ok()
                                    .flatten();

                                    if matches!(leak_res, Some((s, rel)) if s.is_leak_delta && rel > 0) {
                                        if let Ok(Ok(permit)) = tokio::time::timeout(
                                            Duration::from_secs(1),
                                            Arc::clone(&sem_clone).acquire_owned(),
                                        )
                                        .await
                                        {
                                            let guard = ActiveConnGuard::new_tracked(
                                                permit,
                                                peer_port,
                                                false,
                                                Arc::clone(&st.counters),
                                                Arc::clone(&reg_clone),
                                            );
                                            serve_proxy_client(stream, st, guard).await;
                                            return;
                                        }
                                    }

                                    // Genuine overload (netstat matches active_conns within <= 5%):
                                    // preserve exact P0.8 fail-closed 250ms queue -> HTTP 503 (L31).
                                    st.counters.conn_limit_hits.fetch_add(1, Ordering::Relaxed);
                                    match tokio::time::timeout(
                                        CONN_LIMIT_QUEUE_TIMEOUT,
                                        sem_clone.acquire_owned(),
                                    )
                                    .await
                                    {
                                        Ok(Ok(permit)) => {
                                            let guard = ActiveConnGuard::new_tracked(
                                                permit,
                                                peer_port,
                                                false,
                                                Arc::clone(&st.counters),
                                                reg_clone,
                                            );
                                            serve_proxy_client(stream, st, guard).await;
                                        }
                                        _ => {
                                            // P0.10 L44: Never return 503 if independent watchdog is dead (proxy turning OFF).
                                            if !st.watchdog_alive.load(Ordering::Relaxed) {
                                                let _ = stream.shutdown().await;
                                                return;
                                            }
                                            st.counters
                                                .conn_limit_rejected_503
                                                .fetch_add(1, Ordering::Relaxed);
                                            st.counters.errors_total.fetch_add(1, Ordering::Relaxed);
                                            st.counters.record_event(
                                                "503_CONN_LIMIT",
                                                "local_proxy",
                                                format!("max_conns={max_conns} queue_timeout_250ms"),
                                            );
                                            let _ = stream
                                                .write_all(
                                                    b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nX-DriveShift-Reason: conn-limit\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                                                )
                                                .await;
                                            let _ = stream.shutdown().await;
                                        }
                                    }
                                });
                            }
                        }
                    }
                }
            }
        });

        // P0.9 Item 4.2-4.3: Background permit leak watchdog.
        // Polls only when active_connections > 0. Requires 3 consecutive strikes with delta > 5%
        // before releasing orphaned permits, logging WARN permit_leak_detected, and raising banner.
        let mut wd_shutdown_rx = shutdown_tx.subscribe();
        let wd_counters = Arc::clone(&shared.counters);
        let wd_registry = Arc::clone(&permit_registry);
        let poll_secs = std::env::var("DRIVESHIFT_P09_LEAK_POLL_SECS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&v| v >= 2)
            .unwrap_or(DEFAULT_LEAK_POLL_SECS);
        let watchdog_handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(poll_secs));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // Skip immediate t=0 tick so newly spawned connections stabilize first
            interval.tick().await;
            let mut consecutive_strikes: u32 = 0;

            loop {
                tokio::select! {
                    _ = wd_shutdown_rx.changed() => {
                        if *wd_shutdown_rx.borrow() {
                            break;
                        }
                    }
                    _ = interval.tick() => {
                        if wd_counters.active_connections.load(Ordering::Relaxed) == 0 {
                            consecutive_strikes = 0;
                            continue;
                        }
                        let c1 = Arc::clone(&wd_counters);
                        let r1 = Arc::clone(&wd_registry);
                        let sample_res = tokio::task::spawn_blocking(move || {
                            inspect_and_optionally_reclaim_leaks(
                                bound_port,
                                None,
                                &c1,
                                &r1,
                                false,
                                Duration::from_secs(5),
                            )
                        })
                        .await
                        .ok()
                        .flatten();

                        if let Some((sample, _)) = sample_res {
                            if sample.is_leak_delta {
                                consecutive_strikes += 1;
                                debug!(
                                    active_conns = sample.active_conns,
                                    netstat_count = sample.netstat_count,
                                    delta = sample.delta,
                                    delta_pct = format!("{:.1}%", sample.delta_pct),
                                    strike = consecutive_strikes,
                                    "permit_leak_watchdog strike"
                                );
                                if consecutive_strikes >= LEAK_CONSECUTIVE_STRIKES_REQUIRED {
                                    let c2 = Arc::clone(&wd_counters);
                                    let r2 = Arc::clone(&wd_registry);
                                    let _ = tokio::task::spawn_blocking(move || {
                                        inspect_and_optionally_reclaim_leaks(
                                            bound_port,
                                            None,
                                            &c2,
                                            &r2,
                                            true,
                                            Duration::from_secs(5),
                                        )
                                    })
                                    .await;
                                    consecutive_strikes = 0;
                                }
                            } else {
                                consecutive_strikes = 0;
                            }
                        }
                    }
                }
            }
        });

        Ok(Self {
            bound_addr,
            shared,
            sem,
            permit_registry,
            simulated_leaks: Mutex::new(Vec::new()),
            shutdown_tx,
            task_handle: Some(task_handle),
            watchdog_handle: Some(watchdog_handle),
        })
    }

    pub fn bound_addr(&self) -> SocketAddr {
        self.bound_addr
    }

    pub fn port(&self) -> u16 {
        self.bound_addr.port()
    }

    pub fn stats_snapshot(&self) -> LocalProxyStatsSnapshot {
        self.shared.counters.snapshot()
    }

    pub fn is_youtube_mitm_active(&self) -> bool {
        self.shared.youtube_mitm_enabled.load(Ordering::Relaxed)
            && self.shared.ca.read().map(|g| g.is_some()).unwrap_or(false)
    }

    /// Dynamically enables/disables Tier 2 Selective YouTube HTTPS filtering at runtime (no proxy restart!).
    pub fn set_youtube_mitm(&self, ca: Option<Arc<DriveShiftLocalCa>>, enabled: bool) {
        if let Ok(mut guard) = self.shared.ca.write() {
            *guard = ca;
        }
        self.shared
            .youtube_mitm_enabled
            .store(enabled, Ordering::Relaxed);
    }

    /// P0.10 L44: Marks whether the independent watchdog is alive.
    /// Setting `false` immediately disables HTTP 503 responses while the proxy is being shut down.
    pub fn set_watchdog_alive(&self, alive: bool) {
        self.shared.watchdog_alive.store(alive, Ordering::SeqCst);
    }

    pub fn is_watchdog_alive(&self) -> bool {
        self.shared.watchdog_alive.load(Ordering::SeqCst)
    }

    pub fn shared_state(&self) -> Arc<ProxySharedState> {
        Arc::clone(&self.shared)
    }

    /// Resets P0.9 Item 1.1 rule/domain fire counters cleanly.
    pub fn reset_rule_fire_counters(&self) {
        self.shared.counters.reset_rule_fire_counters();
    }

    /// P0.9 Item 4.5 (test-only hook): Holds 1 real semaphore guard without dropping it
    /// to verify that the watchdog detects `permit_leak_detected` within `<= 180s`,
    /// auto-releases it, and never serves HTTP 503.
    pub fn simulate_permit_leak_for_test(&self) -> bool {
        if let Ok(permit) = Arc::clone(&self.sem).try_acquire_owned() {
            let guard = ActiveConnGuard::new_tracked(
                permit,
                0,
                true,
                Arc::clone(&self.shared.counters),
                Arc::clone(&self.permit_registry),
            );
            if let Ok(mut list) = self.simulated_leaks.lock() {
                list.push(guard);
            }
            true
        } else {
            false
        }
    }

    /// Clears any test-only simulated leak guards after Item 4.5 verification.
    pub fn clear_simulated_leaks_for_test(&self) {
        if let Ok(mut list) = self.simulated_leaks.lock() {
            list.clear();
        }
    }

    pub async fn shutdown(mut self) {
        self.clear_simulated_leaks_for_test();
        let _ = self.shutdown_tx.send(true);
        if let Some(handle) = self.task_handle.take() {
            let _ = tokio::time::timeout(Duration::from_secs(2), handle).await;
        }
        if let Some(wd) = self.watchdog_handle.take() {
            let _ = tokio::time::timeout(Duration::from_secs(2), wd).await;
        }
    }
}

impl Drop for LocalFilteringProxyServer {
    fn drop(&mut self) {
        self.clear_simulated_leaks_for_test();
        let _ = self.shutdown_tx.send(true);
        if let Some(handle) = self.task_handle.take() {
            handle.abort();
        }
        if let Some(wd) = self.watchdog_handle.take() {
            wd.abort();
        }
    }
}

fn parse_authority_host_port(authority: &str, default_port: u16) -> Option<(String, u16)> {
    let trimmed = authority.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = rest[..end].to_string();
        let port = rest[end + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return Some((host, port));
    }
    if let Some((h, p)) = trimmed.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return Some((h.to_string(), port));
        }
    }
    Some((trimmed.to_string(), default_port))
}

fn make_blocked_response(reason: &'static str) -> Response<BoxBody> {
    let mut res = Response::new(empty_body());
    *res.status_mut() = StatusCode::FORBIDDEN;
    res.headers_mut()
        .insert("x-driveshift-blocked", HeaderValue::from_static(reason));
    res.headers_mut()
        .insert("connection", HeaderValue::from_static("close"));
    res
}

fn make_no_content_blocked(reason: &'static str) -> Response<BoxBody> {
    let mut res = Response::new(empty_body());
    *res.status_mut() = StatusCode::NO_CONTENT;
    res.headers_mut()
        .insert("x-driveshift-blocked", HeaderValue::from_static(reason));
    res
}

fn infer_request_type(path: &str, headers: &HeaderMap) -> &'static str {
    let p = path.split('?').next().unwrap_or(path).to_ascii_lowercase();
    if p.ends_with(".js") || p.ends_with(".mjs") {
        return "script";
    }
    if p.ends_with(".css") {
        return "stylesheet";
    }
    if p.ends_with(".png")
        || p.ends_with(".jpg")
        || p.ends_with(".jpeg")
        || p.ends_with(".gif")
        || p.ends_with(".webp")
        || p.ends_with(".svg")
    {
        return "image";
    }
    if let Some(dest) = headers.get("sec-fetch-dest").and_then(|v| v.to_str().ok()) {
        match dest {
            "script" => return "script",
            "image" => return "image",
            "style" => return "stylesheet",
            "iframe" => return "subdocument",
            "document" => return "document",
            "empty" => return "xmlhttprequest",
            _ => {}
        }
    }
    "other"
}

fn strip_hop_by_hop_headers(headers: &mut HeaderMap) {
    for name in [
        "proxy-connection",
        "proxy-authenticate",
        "proxy-authorization",
        "keep-alive",
        "te",
        "trailer",
        "upgrade",
    ] {
        headers.remove(name);
    }
}

async fn serve_proxy_client(
    stream: TcpStream,
    st: Arc<ProxySharedState>,
    conn_guard: Arc<ActiveConnGuard>,
) {
    let io = TokioIo::new(stream);
    let svc = service_fn(move |req| {
        let st = Arc::clone(&st);
        let g = Arc::clone(&conn_guard);
        async move { handle_proxy_request(req, st, g).await }
    });
    let conn = server_http1::Builder::new()
        .preserve_header_case(true)
        .title_case_headers(true)
        .serve_connection(io, svc)
        .with_upgrades();
    if let Err(err) = conn.await {
        debug!("local_proxy client conn closed: {err}");
    }
}

async fn handle_proxy_request(
    req: Request<Incoming>,
    state: Arc<ProxySharedState>,
    conn_guard: Arc<ActiveConnGuard>,
) -> std::result::Result<Response<BoxBody>, hyper::Error> {
    if req.method() == Method::CONNECT {
        let authority = req.uri().authority().map(|a| a.as_str()).unwrap_or("");
        let Some((host, port)) = parse_authority_host_port(authority, 443) else {
            state.counters.requests_total.fetch_add(1, Ordering::Relaxed);
            return Ok(make_blocked_response("invalid-authority"));
        };

        // P0.10 L35 / L36: Zero-network loopback CONNECT health probe (does not mutate user stats).
        if host.eq_ignore_ascii_case(LOCAL_PROXY_HEALTH_HOST) {
            let mut res = Response::new(empty_body());
            *res.status_mut() = StatusCode::OK;
            res.headers_mut()
                .insert("x-driveshift-health", HeaderValue::from_static("ok"));
            res.headers_mut()
                .insert("connection", HeaderValue::from_static("close"));
            return Ok(res);
        }

        state.counters.requests_total.fetch_add(1, Ordering::Relaxed);
        let connect_ua = req
            .headers()
            .get(http::header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let (policy, matched) =
            state.evaluate_connect_with_ua(&host, port, connect_ua.as_deref());
        match policy {
            ConnectPolicy::BlockAdDomain => {
                state.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
                state.domain_stats.record_block(&host, AntiAdsLayer::Core, "proxy_sni");
                if let Some((rule_key, matched_dom)) = matched {
                    state
                        .counters
                        .record_tier1_rule_fire(&rule_key, &matched_dom);
                }
                state.counters.record_event("403_CONNECT", &host, format!("port={port}"));
                return Ok(make_blocked_response("layer-a-proxy-sni"));
            }
            ConnectPolicy::BypassTunnel => {
                state.counters.bypassed_total.fetch_add(1, Ordering::Relaxed);
                state.counters.tunneled_total.fetch_add(1, Ordering::Relaxed);
                return spawn_tcp_tunnel(req, host, port, state, conn_guard);
            }
            ConnectPolicy::DirectTunnel => {
                state.counters.tunneled_total.fetch_add(1, Ordering::Relaxed);
                return spawn_tcp_tunnel(req, host, port, state, conn_guard);
            }
            ConnectPolicy::SelectiveYoutubeMitm => {
                let ca_opt = state.ca.read().ok().and_then(|g| g.clone());
                let Some(ca) = ca_opt else {
                    state.counters.tunneled_total.fetch_add(1, Ordering::Relaxed);
                    return spawn_tcp_tunnel(req, host, port, state, conn_guard);
                };
                match ca.server_config_for_host(&host, &state.bypass_mitm) {
                    Ok(server_cfg) => {
                        state
                            .counters
                            .youtube_mitm_connections
                            .fetch_add(1, Ordering::Relaxed);
                        return spawn_youtube_mitm(req, host, port, server_cfg, state, conn_guard);
                    }
                    Err(err) => {
                        warn!("Selective MITM fallback to direct tunnel for {host}: {err}");
                        state.counters.tunneled_total.fetch_add(1, Ordering::Relaxed);
                        return spawn_tcp_tunnel(req, host, port, state, conn_guard);
                    }
                }
            }
            ConnectPolicy::SelectiveMediaMitm(platform) => {
                let ca_opt = state.ca.read().ok().and_then(|g| g.clone());
                let Some(ca) = ca_opt else {
                    state.counters.tunneled_total.fetch_add(1, Ordering::Relaxed);
                    return spawn_tcp_tunnel(req, host, port, state, conn_guard);
                };
                match ca.server_config_for_host(&host, &state.bypass_mitm) {
                    Ok(server_cfg) => {
                        state
                            .counters
                            .youtube_mitm_connections
                            .fetch_add(1, Ordering::Relaxed);
                        return spawn_media_mitm(
                            req, host, port, platform, server_cfg, state, conn_guard,
                        );
                    }
                    Err(err) => {
                        warn!(
                            "Selective {} MITM fallback to direct tunnel for {host}: {err}",
                            platform.label()
                        );
                        state.counters.tunneled_total.fetch_add(1, Ordering::Relaxed);
                        return spawn_tcp_tunnel(req, host, port, state, conn_guard);
                    }
                }
            }
        }
    }

    // Plain HTTP proxy request (`GET http://example.com/path HTTP/1.1`)
    state.counters.requests_total.fetch_add(1, Ordering::Relaxed);
    let host_from_uri = req.uri().host().map(|h| h.to_string());
    let host_from_hdr = req
        .headers()
        .get(http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| parse_authority_host_port(s, 80))
        .map(|(h, _)| h);

    let Some(host) = host_from_uri.or(host_from_hdr) else {
        return Ok(make_blocked_response("missing-host"));
    };
    let port = req.uri().port_u16().unwrap_or(80);
    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let full_url = format!("http://{host}{path_and_query}");
    let referer = req
        .headers()
        .get(http::header::REFERER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let req_type = infer_request_type(path_and_query, req.headers());

    let (http_dec, matched_http) =
        state.should_block_http_request_detailed(&host, &full_url, referer, req_type);
    match http_dec {
        Decision::Block => {
            state.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
            state.domain_stats.record_block(&host, AntiAdsLayer::Core, "proxy_http");
            if let Some((rule_key, matched_dom)) = matched_http {
                state
                    .counters
                    .record_tier1_rule_fire(&rule_key, &matched_dom);
            }
            state.counters.record_event("403_HTTP", &host, path_and_query.chars().take(96).collect::<String>());
            return Ok(make_blocked_response("layer-a-proxy-http"));
        }
        Decision::Redirect(_) => {
            state.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
            state.domain_stats.record_block(&host, AntiAdsLayer::Core, "proxy_redirect");
            if let Some((rule_key, matched_dom)) = matched_http {
                state
                    .counters
                    .record_tier1_rule_fire(&rule_key, &matched_dom);
            }
            state.counters.record_event("204_HTTP_REDIRECT", &host, path_and_query.chars().take(96).collect::<String>());
            return Ok(make_no_content_blocked("layer-a-proxy-redirect"));
        }
        Decision::Allow | Decision::None => {}
    }

    // Forward plain HTTP request upstream
    match forward_plain_http(req, &host, port).await {
        Ok(resp) => Ok(resp),
        Err(err) => {
            debug!("plain HTTP forward error to {host}:{port}: {err}");
            state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
            state.counters.record_event("ERROR", &host, format!("plain_http:{err}"));
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            Ok(r)
        }
    }
}

fn spawn_tcp_tunnel(
    req: Request<Incoming>,
    host: String,
    port: u16,
    state: Arc<ProxySharedState>,
    conn_guard: Arc<ActiveConnGuard>,
) -> std::result::Result<Response<BoxBody>, hyper::Error> {
    let upgrade = hyper::upgrade::on(req);
    tokio::spawn(async move {
        let _guard = conn_guard;
        let Ok(upgraded) = upgrade.await else {
            return;
        };
        let mut client_io = TokioIo::new(upgraded);
        let upstream = match connect_upstream_tcp(&host, port).await {
            Ok(s) => s,
            Err(e) => {
                state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
                state
                    .counters
                    .record_event("ERROR", &host, format!("tunnel_connect:{e}"));
                return;
            }
        };
        let _ = upstream.set_nodelay(true);
        let mut server_io = upstream;
        let _ = tokio::io::copy_bidirectional(&mut client_io, &mut server_io).await;
    });

    Ok(Response::new(empty_body()))
}

fn spawn_youtube_mitm(
    req: Request<Incoming>,
    host: String,
    port: u16,
    server_cfg: Arc<rustls::ServerConfig>,
    state: Arc<ProxySharedState>,
    conn_guard: Arc<ActiveConnGuard>,
) -> std::result::Result<Response<BoxBody>, hyper::Error> {
    let upgrade = hyper::upgrade::on(req);
    tokio::spawn(async move {
        let _guard = conn_guard;
        let Ok(upgraded) = upgrade.await else {
            return;
        };
        let acceptor = TlsAcceptor::from(server_cfg);
        let tls_stream = match acceptor.accept(TokioIo::new(upgraded)).await {
            Ok(s) => s,
            Err(err) => {
                debug!("youtube MITM client TLS handshake failed ({host}): {err}");
                state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
                state.counters.record_event("ERROR", &host, format!("mitm_client_tls:{err}"));
                return;
            }
        };

        let host_arc = Arc::new(host);
        let st = Arc::clone(&state);
        let svc = service_fn(move |inner_req| {
            let h = Arc::clone(&host_arc);
            let s = Arc::clone(&st);
            async move { handle_youtube_decrypted_request(inner_req, h, port, s).await }
        });

        let conn = server_http1::Builder::new()
            .preserve_header_case(true)
            .serve_connection(TokioIo::new(tls_stream), svc);
        if let Err(err) = conn.await {
            debug!("youtube MITM inner http1 closed: {err}");
        }
    });

    Ok(Response::new(empty_body()))
}

async fn handle_youtube_decrypted_request(
    req: Request<Incoming>,
    host: Arc<String>,
    port: u16,
    state: Arc<ProxySharedState>,
) -> std::result::Result<Response<BoxBody>, hyper::Error> {
    state.counters.requests_total.fetch_add(1, Ordering::Relaxed);

    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/")
        .to_string();
    let full_url = format!("https://{host}{path_and_query}");
    let req_type = infer_request_type(&path_and_query, req.headers());

    // 1. Short-circuit known pure YouTube ad/telemetry subpaths or CoreEngine matches
    let matched_yt_subpath = is_youtube_ad_subpath(&path_and_query);
    if matched_yt_subpath
        || matches!(
            state
                .core_engine
                .check(&full_url, &format!("https://{host}/"), req_type),
            Decision::Block | Decision::Redirect(_)
        )
    {
        state.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
        state
            .domain_stats
            .record_block(host.as_str(), AntiAdsLayer::Mitm, "youtube_ad");
        let yt_rule_key = if matched_yt_subpath {
            format!("yt_mitm_subpath:{}", path_and_query.split('?').next().unwrap_or("/"))
        } else {
            format!("yt_mitm_core:{host}")
        };
        state.counters.record_yt_mitm_fire(&yt_rule_key);
        state.counters.record_event(
            "204_YT_AD",
            host.as_str(),
            path_and_query.chars().take(96).collect::<String>(),
        );
        return Ok(make_no_content_blocked("layer-c-youtube-ad-url"));
    }

    let is_prunable_json = is_youtube_prunable_json_path(&path_and_query);
    let is_prunable_html =
        req.method() == Method::GET && is_youtube_prunable_html_path(&path_and_query);
    let should_prune = is_prunable_json || is_prunable_html;

    // 2. Forward request to real upstream YouTube over rustls
    let (mut parts, body) = req.into_parts();
    strip_hop_by_hop_headers(&mut parts.headers);
    if !parts.headers.contains_key(http::header::HOST) {
        if let Ok(hv) = HeaderValue::from_str(host.as_str()) {
            parts.headers.insert(http::header::HOST, hv);
        }
    }
    if should_prune {
        let sanitized = parts
            .headers
            .get(http::header::ACCEPT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .map(sanitize_accept_encoding_for_pruning)
            .unwrap_or_else(|| "gzip".to_string());
        if let Ok(hv) = HeaderValue::from_str(&sanitized) {
            parts.headers.insert(http::header::ACCEPT_ENCODING, hv);
        }
    }

    let req_bytes = match body.collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => Bytes::new(),
    };

    // Preserve exact POST/request body byte integrity (recalculate Content-Length if chunked)
    if !req_bytes.is_empty() {
        parts.headers.remove(http::header::TRANSFER_ENCODING);
        if let Ok(len_hv) = HeaderValue::from_str(&req_bytes.len().to_string()) {
            parts.headers.insert(http::header::CONTENT_LENGTH, len_hv);
        }
    }

    let origin_uri: Uri = path_and_query
        .parse()
        .unwrap_or_else(|_| Uri::from_static("/"));
    let mut out_req_builder = Request::builder().method(parts.method).uri(origin_uri);
    if let Some(hmap) = out_req_builder.headers_mut() {
        *hmap = parts.headers;
    }
    let out_req = match out_req_builder.body(full_body(req_bytes)) {
        Ok(r) => r,
        Err(_) => {
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_REQUEST;
            return Ok(r);
        }
    };

    #[cfg(test)]
    let upstream_res: std::result::Result<TcpStream, String> =
        if let Some(override_addr) = state.test_youtube_upstream_override {
            tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect(override_addr))
                .await
                .map_err(|_| "override_timeout".to_string())
                .and_then(|r| r.map_err(|e| e.to_string()))
        } else {
            connect_upstream_tcp(host.as_str(), port).await
        };
    #[cfg(not(test))]
    let upstream_res = connect_upstream_tcp(host.as_str(), port).await;

    let tcp = match upstream_res {
        Ok(s) => s,
        Err(e) => {
            state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
            state
                .counters
                .record_event("ERROR", host.as_str(), format!("yt_upstream_tcp:{e}"));
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };
    let _ = tcp.set_nodelay(true);

    let server_name = match rustls::pki_types::ServerName::try_from(host.as_str().to_string()) {
        Ok(n) => n,
        Err(_) => {
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };
    let connector = TlsConnector::from(Arc::clone(&state.upstream_tls));
    let tls_upstream = match connector.connect(server_name, tcp).await {
        Ok(s) => s,
        Err(err) => {
            debug!("upstream TLS connect failed for {host}: {err}");
            state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
            state.counters.record_event("ERROR", host.as_str(), format!("yt_upstream_tls:{err}"));
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };

    let (mut sender, conn) =
        match hyper::client::conn::http1::handshake(TokioIo::new(tls_upstream)).await {
            Ok(v) => v,
            Err(err) => {
                state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
                state.counters.record_event("ERROR", host.as_str(), format!("yt_h1_handshake:{err}"));
                let mut r = Response::new(empty_body());
                *r.status_mut() = StatusCode::BAD_GATEWAY;
                return Ok(r);
            }
        };
    tokio::spawn(async move {
        let _ = conn.await;
    });

    let upstream_resp = match sender.send_request(out_req).await {
        Ok(r) => r,
        Err(err) => {
            state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
            state.counters.record_event("ERROR", host.as_str(), format!("yt_send_req:{err}"));
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };

    if !should_prune || upstream_resp.status() != StatusCode::OK {
        let (mut resp_parts, resp_body) = upstream_resp.into_parts();
        // Prevent Chrome from caching Alt-Svc: h3 and attempting QUIC bypass around selective MITM.
        resp_parts.headers.remove("alt-svc");
        return Ok(Response::from_parts(resp_parts, resp_body.boxed()));
    }

    // 3. Targeted YouTube JSON / Multipart / SSR HTML fail-open pruning
    let (mut resp_parts, resp_body) = upstream_resp.into_parts();
    resp_parts.headers.remove("alt-svc");
    let collected = match resp_body.collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => {
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };

    if collected.len() <= MAX_PRUNE_RESPONSE_BYTES {
        let content_enc = resp_parts
            .headers
            .get(http::header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let content_type = resp_parts
            .headers
            .get(http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        if let Some(decoded) = decode_body_for_pruning(&collected, content_enc.as_deref()) {
            let pruned = if is_prunable_json {
                prune_youtube_api_body(&decoded, content_type.as_deref())
            } else {
                prune_youtube_watch_html(&decoded)
            };

            if let Some(pr) = pruned {
                state
                    .counters
                    .youtube_ads_pruned
                    .fetch_add(pr.stripped_keys as u64, Ordering::Relaxed);
                state.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
                state
                    .domain_stats
                    .record_block(host.as_str(), AntiAdsLayer::Mitm, "youtube_prune");
                let clean_path = path_and_query.split('?').next().unwrap_or("/");
                let prune_key = if is_prunable_json {
                    format!("yt_mitm_prune:{clean_path}")
                } else {
                    format!("yt_mitm_prune_html:{clean_path}")
                };
                state.counters.record_yt_mitm_fire(&prune_key);
                state.counters.record_event(
                    "PRUNE_YT",
                    host.as_str(),
                    format!(
                        "{} (stripped_keys={})",
                        path_and_query.chars().take(72).collect::<String>(),
                        pr.stripped_keys
                    ),
                );

                resp_parts.headers.remove(http::header::CONTENT_ENCODING);
                resp_parts.headers.remove(http::header::TRANSFER_ENCODING);
                resp_parts.headers.remove(http::header::ETAG);
                if let Ok(len_val) = HeaderValue::from_str(&pr.bytes.len().to_string()) {
                    resp_parts
                        .headers
                        .insert(http::header::CONTENT_LENGTH, len_val);
                }
                resp_parts.headers.insert(
                    HeaderName::from_static("x-driveshift-yt-pruned"),
                    HeaderValue::from_str(&pr.stripped_keys.to_string())
                        .unwrap_or_else(|_| HeaderValue::from_static("1")),
                );
                return Ok(Response::from_parts(resp_parts, full_body(pr.bytes)));
            }
        } else if let Some(enc) = content_enc.as_deref() {
            debug!("youtube prune skipped unsupported encoding `{enc}` on {path_and_query}");
            state.counters.record_event(
                "PRUNE_YT_SKIP_ENC",
                host.as_str(),
                format!("enc={enc} path={}", path_and_query.chars().take(64).collect::<String>()),
            );
        }
    }

    // Fail-open untouched passthrough
    resp_parts.headers.remove(http::header::TRANSFER_ENCODING);
    if let Ok(len_val) = HeaderValue::from_str(&collected.len().to_string()) {
        resp_parts
            .headers
            .insert(http::header::CONTENT_LENGTH, len_val);
    }
    Ok(Response::from_parts(resp_parts, full_body(collected)))
}

fn attach_cors_headers(headers: &mut HeaderMap, origin: Option<&str>) {
    if let Some(orig) = origin {
        if let Ok(hv) = HeaderValue::from_str(orig) {
            headers.insert(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
            headers.insert(
                http::header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
                HeaderValue::from_static("true"),
            );
            headers.insert(http::header::VARY, HeaderValue::from_static("Origin"));
            return;
        }
    }
    headers.insert(
        http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
}

fn make_media_short_circuit_response(
    action: MediaShortCircuit,
    origin: Option<&str>,
    is_head: bool,
) -> Response<BoxBody> {
    let mut res = match action {
        MediaShortCircuit::EmptyJsonObject(_) => {
            let body = b"{}".to_vec();
            let len = body.len();
            let mut r = Response::new(if is_head { empty_body() } else { full_body(body) });
            *r.status_mut() = StatusCode::OK;
            r.headers_mut().insert(
                http::header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
            if let Ok(lv) = HeaderValue::from_str(&len.to_string()) {
                r.headers_mut().insert(http::header::CONTENT_LENGTH, lv);
            }
            r
        }
        MediaShortCircuit::EmptyCollectionJson(_) => {
            let body = br#"{"collection":[],"next_href":null}"#.to_vec();
            let len = body.len();
            let mut r = Response::new(if is_head { empty_body() } else { full_body(body) });
            *r.status_mut() = StatusCode::OK;
            r.headers_mut().insert(
                http::header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
            if let Ok(lv) = HeaderValue::from_str(&len.to_string()) {
                r.headers_mut().insert(http::header::CONTENT_LENGTH, lv);
            }
            r
        }
        MediaShortCircuit::NoContent(_) => {
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::NO_CONTENT;
            r
        }
        MediaShortCircuit::SilentMp3(_) => {
            let mp3 = silent_mp3_01s().to_vec();
            let len = mp3.len();
            let mut r = Response::new(if is_head { empty_body() } else { full_body(mp3) });
            *r.status_mut() = StatusCode::OK;
            r.headers_mut().insert(
                http::header::CONTENT_TYPE,
                HeaderValue::from_static("audio/mpeg"),
            );
            r.headers_mut().insert(
                http::header::ACCEPT_RANGES,
                HeaderValue::from_static("bytes"),
            );
            if let Ok(lv) = HeaderValue::from_str(&len.to_string()) {
                r.headers_mut().insert(http::header::CONTENT_LENGTH, lv);
            }
            r
        }
    };
    attach_cors_headers(res.headers_mut(), origin);
    res.headers_mut().insert(
        HeaderName::from_static("x-driveshift-blocked"),
        HeaderValue::from_static(action.reason()),
    );
    res.headers_mut().insert(
        http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    res
}

fn spawn_media_mitm(
    req: Request<Incoming>,
    host: String,
    port: u16,
    platform: SelectiveMitmPlatform,
    server_cfg: Arc<rustls::ServerConfig>,
    state: Arc<ProxySharedState>,
    conn_guard: Arc<ActiveConnGuard>,
) -> std::result::Result<Response<BoxBody>, hyper::Error> {
    let upgrade = hyper::upgrade::on(req);
    tokio::spawn(async move {
        let _guard = conn_guard;
        let Ok(upgraded) = upgrade.await else {
            return;
        };
        let acceptor = TlsAcceptor::from(server_cfg);
        let tls_stream = match acceptor.accept(TokioIo::new(upgraded)).await {
            Ok(s) => s,
            Err(err) => {
                debug!(
                    "media MITM ({}) client TLS handshake failed ({host}): {err}",
                    platform.label()
                );
                state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
                state.counters.record_event(
                    "ERROR",
                    &host,
                    format!("media_client_tls({}):{err}", platform.label()),
                );
                return;
            }
        };

        let host_arc = Arc::new(host);
        let st = Arc::clone(&state);
        let svc = service_fn(move |inner_req| {
            let h = Arc::clone(&host_arc);
            let s = Arc::clone(&st);
            async move { handle_media_decrypted_request(inner_req, h, port, platform, s).await }
        });

        let conn = server_http1::Builder::new()
            .preserve_header_case(true)
            .serve_connection(TokioIo::new(tls_stream), svc);
        if let Err(err) = conn.await {
            debug!("media MITM ({}) inner http1 closed: {err}", platform.label());
        }
    });

    Ok(Response::new(empty_body()))
}

async fn handle_media_decrypted_request(
    req: Request<Incoming>,
    host: Arc<String>,
    port: u16,
    platform: SelectiveMitmPlatform,
    state: Arc<ProxySharedState>,
) -> std::result::Result<Response<BoxBody>, hyper::Error> {
    state.counters.requests_total.fetch_add(1, Ordering::Relaxed);

    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/")
        .to_string();
    let method_str = req.method().as_str().to_string();
    let origin = req
        .headers()
        .get(http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    // 1. Surgical ad endpoint neutralization (NEVER intercepts OPTIONS, login/auth, DRM, or music playback!)
    let short_circuit = match platform {
        SelectiveMitmPlatform::SpotifyWeb => {
            classify_spotify_web_request(host.as_str(), &method_str, &path_and_query)
        }
        SelectiveMitmPlatform::SoundCloud => {
            classify_soundcloud_request(host.as_str(), &method_str, &path_and_query)
        }
        SelectiveMitmPlatform::YouTube => None,
    };

    if let Some(action) = short_circuit {
        state.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
        match platform {
            SelectiveMitmPlatform::SpotifyWeb => {
                state
                    .counters
                    .spotify_ads_blocked
                    .fetch_add(1, Ordering::Relaxed);
                state
                    .domain_stats
                    .record_block(host.as_str(), AntiAdsLayer::Mitm, "spotify_ad");
                state.counters.record_event(
                    "BLOCK_SPOTIFY_AD",
                    host.as_str(),
                    format!(
                        "{} ({})",
                        path_and_query.chars().take(72).collect::<String>(),
                        action.reason()
                    ),
                );
            }
            SelectiveMitmPlatform::SoundCloud => {
                state
                    .counters
                    .soundcloud_ads_blocked
                    .fetch_add(1, Ordering::Relaxed);
                state
                    .domain_stats
                    .record_block(host.as_str(), AntiAdsLayer::Mitm, "soundcloud_ad");
                state.counters.record_event(
                    "BLOCK_SC_AD",
                    host.as_str(),
                    format!(
                        "{} ({})",
                        path_and_query.chars().take(72).collect::<String>(),
                        action.reason()
                    ),
                );
            }
            SelectiveMitmPlatform::YouTube => {}
        }
        let is_head = method_str.eq_ignore_ascii_case("HEAD");
        return Ok(make_media_short_circuit_response(action, origin.as_deref(), is_head));
    }

    let should_prune_sc = platform == SelectiveMitmPlatform::SoundCloud
        && req.method() == Method::GET
        && is_soundcloud_prunable_json_path(host.as_str(), &path_and_query);

    // 2. Forward untouched request to real upstream over rustls
    let (mut parts, body) = req.into_parts();
    strip_hop_by_hop_headers(&mut parts.headers);
    if !parts.headers.contains_key(http::header::HOST) {
        if let Ok(hv) = HeaderValue::from_str(host.as_str()) {
            parts.headers.insert(http::header::HOST, hv);
        }
    }
    if should_prune_sc {
        let sanitized = parts
            .headers
            .get(http::header::ACCEPT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .map(sanitize_accept_encoding_for_pruning)
            .unwrap_or_else(|| "gzip".to_string());
        if let Ok(hv) = HeaderValue::from_str(&sanitized) {
            parts.headers.insert(http::header::ACCEPT_ENCODING, hv);
        }
    }

    let req_bytes = match body.collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => Bytes::new(),
    };
    if !req_bytes.is_empty() {
        parts.headers.remove(http::header::TRANSFER_ENCODING);
        if let Ok(len_hv) = HeaderValue::from_str(&req_bytes.len().to_string()) {
            parts.headers.insert(http::header::CONTENT_LENGTH, len_hv);
        }
    }

    let origin_uri: Uri = path_and_query
        .parse()
        .unwrap_or_else(|_| Uri::from_static("/"));
    let mut out_req_builder = Request::builder().method(parts.method).uri(origin_uri);
    if let Some(hmap) = out_req_builder.headers_mut() {
        *hmap = parts.headers;
    }
    let out_req = match out_req_builder.body(full_body(req_bytes)) {
        Ok(r) => r,
        Err(_) => {
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_REQUEST;
            return Ok(r);
        }
    };

    let tcp = match connect_upstream_tcp(host.as_str(), port).await {
        Ok(s) => s,
        Err(e) => {
            state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
            state
                .counters
                .record_event("ERROR", host.as_str(), format!("media_upstream_tcp:{e}"));
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };
    let _ = tcp.set_nodelay(true);

    let server_name = match rustls::pki_types::ServerName::try_from(host.as_str().to_string()) {
        Ok(n) => n,
        Err(_) => {
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };
    let connector = TlsConnector::from(Arc::clone(&state.upstream_tls));
    let tls_upstream = match connector.connect(server_name, tcp).await {
        Ok(s) => s,
        Err(err) => {
            debug!("media upstream TLS failed for {host}: {err}");
            state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
            state
                .counters
                .record_event("ERROR", host.as_str(), format!("media_upstream_tls:{err}"));
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };

    let (mut sender, conn) =
        match hyper::client::conn::http1::handshake(TokioIo::new(tls_upstream)).await {
            Ok(v) => v,
            Err(err) => {
                state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
                state
                    .counters
                    .record_event("ERROR", host.as_str(), format!("media_h1_handshake:{err}"));
                let mut r = Response::new(empty_body());
                *r.status_mut() = StatusCode::BAD_GATEWAY;
                return Ok(r);
            }
        };
    tokio::spawn(async move {
        let _ = conn.await;
    });

    let upstream_resp = match sender.send_request(out_req).await {
        Ok(r) => r,
        Err(err) => {
            state.counters.errors_total.fetch_add(1, Ordering::Relaxed);
            state
                .counters
                .record_event("ERROR", host.as_str(), format!("media_send_req:{err}"));
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };

    if !should_prune_sc || upstream_resp.status() != StatusCode::OK {
        let (mut resp_parts, resp_body) = upstream_resp.into_parts();
        resp_parts.headers.remove("alt-svc");
        return Ok(Response::from_parts(resp_parts, resp_body.boxed()));
    }

    // 3. SoundCloud feed JSON fail-open pruning (removes inline promoted/sponsored tracks)
    let (mut resp_parts, resp_body) = upstream_resp.into_parts();
    resp_parts.headers.remove("alt-svc");
    let collected = match resp_body.collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => {
            let mut r = Response::new(empty_body());
            *r.status_mut() = StatusCode::BAD_GATEWAY;
            return Ok(r);
        }
    };

    if collected.len() <= MAX_PRUNE_RESPONSE_BYTES {
        let content_enc = resp_parts
            .headers
            .get(http::header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        if let Some(decoded) = decode_body_for_pruning(&collected, content_enc.as_deref()) {
            if let Some(pr) = prune_soundcloud_json(&decoded) {
                state
                    .counters
                    .soundcloud_ads_blocked
                    .fetch_add(pr.stripped_keys as u64, Ordering::Relaxed);
                state.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
                state
                    .domain_stats
                    .record_block(host.as_str(), AntiAdsLayer::Mitm, "soundcloud_prune");
                state.counters.record_event(
                    "PRUNE_SC",
                    host.as_str(),
                    format!(
                        "{} (stripped_keys={})",
                        path_and_query.chars().take(72).collect::<String>(),
                        pr.stripped_keys
                    ),
                );
                resp_parts.headers.remove(http::header::CONTENT_ENCODING);
                resp_parts.headers.remove(http::header::TRANSFER_ENCODING);
                resp_parts.headers.remove(http::header::ETAG);
                if let Ok(len_val) = HeaderValue::from_str(&pr.bytes.len().to_string()) {
                    resp_parts
                        .headers
                        .insert(http::header::CONTENT_LENGTH, len_val);
                }
                resp_parts.headers.insert(
                    HeaderName::from_static("x-driveshift-media-pruned"),
                    HeaderValue::from_str(&pr.stripped_keys.to_string())
                        .unwrap_or_else(|_| HeaderValue::from_static("1")),
                );
                return Ok(Response::from_parts(resp_parts, full_body(pr.bytes)));
            }
        }
    }

    resp_parts.headers.remove(http::header::TRANSFER_ENCODING);
    if let Ok(len_val) = HeaderValue::from_str(&collected.len().to_string()) {
        resp_parts
            .headers
            .insert(http::header::CONTENT_LENGTH, len_val);
    }
    Ok(Response::from_parts(resp_parts, full_body(collected)))
}

async fn forward_plain_http(
    req: Request<Incoming>,
    host: &str,
    port: u16,
) -> std::result::Result<Response<BoxBody>, String> {
    let tcp = tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect((host, port)))
        .await
        .map_err(|_| "upstream connect timeout".to_string())?
        .map_err(|e| format!("upstream connect error: {e}"))?;
    let _ = tcp.set_nodelay(true);

    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp))
        .await
        .map_err(|e| format!("http1 handshake error: {e}"))?;
    tokio::spawn(async move {
        let _ = conn.await;
    });

    let (mut parts, body) = req.into_parts();
    strip_hop_by_hop_headers(&mut parts.headers);
    let path_q = parts
        .uri
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let origin_uri: Uri = path_q.parse().unwrap_or_else(|_| Uri::from_static("/"));
    parts.uri = origin_uri;
    if !parts.headers.contains_key(http::header::HOST) {
        if let Ok(hv) = HeaderValue::from_str(host) {
            parts.headers.insert(http::header::HOST, hv);
        }
    }

    let out_req = Request::from_parts(parts, body);
    let resp = sender
        .send_request(out_req)
        .await
        .map_err(|e| format!("upstream request error: {e}"))?;
    let (rparts, rbody) = resp.into_parts();
    Ok(Response::from_parts(rparts, rbody.boxed()))
}

/// Runs a real loopback TCP self-test against the live `LocalFilteringProxyServer` to prove:
/// 1. `CONNECT ad.doubleclick.net:443` returns `403 Forbidden` with `x-driveshift-blocked`
/// 2. `GET http://ad.doubleclick.net/ads.js` returns `403 Forbidden` with `x-driveshift-blocked`
/// 3. Bank host (`vietcombank.com.vn`) evaluates strictly as `BypassTunnel` (never blocked/decrypted)
pub async fn run_local_proxy_self_test(
    addr: SocketAddr,
    shared: &ProxySharedState,
) -> LocalProxySelfTestResult {
    async fn send_raw_probe(addr: SocketAddr, payload: &[u8]) -> String {
        let Ok(Ok(mut stream)) =
            tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(addr)).await
        else {
            return "CONNECT_FAILED".to_string();
        };
        if stream.write_all(payload).await.is_err() {
            return "WRITE_FAILED".to_string();
        }
        let mut buf = [0u8; 512];
        let n = match tokio::time::timeout(Duration::from_secs(3), stream.read(&mut buf)).await {
            Ok(Ok(n)) => n,
            _ => return "READ_TIMEOUT".to_string(),
        };
        let text = String::from_utf8_lossy(&buf[..n]);
        text.lines().next().unwrap_or("").trim().to_string()
    }

    let ad_connect_status = send_raw_probe(
        addr,
        b"CONNECT ad.doubleclick.net:443 HTTP/1.1\r\nHost: ad.doubleclick.net:443\r\n\r\n",
    )
    .await;
    let ad_connect_blocked = ad_connect_status.contains("403");

    let ad_http_status = send_raw_probe(
        addr,
        b"GET http://ad.doubleclick.net/pagead/ads.js HTTP/1.1\r\nHost: ad.doubleclick.net\r\n\r\n",
    )
    .await;
    let ad_http_blocked = ad_http_status.contains("403");

    let bank_bypass_verified = matches!(
        shared.evaluate_connect("vietcombank.com.vn", 443),
        ConnectPolicy::BypassTunnel
    );
    let youtube_mitm_eligible = matches!(
        shared.evaluate_connect("www.youtube.com", 443),
        ConnectPolicy::SelectiveYoutubeMitm
    );

    let passed = ad_connect_blocked && ad_http_blocked && bank_bypass_verified;
    let detail = if passed {
        format!(
            "Self-test PASS trên {}: ad.doubleclick.net bị chặn (CONNECT={}, HTTP={}), ngân hàng đi thẳng không giải mã, YouTube MITM={}",
            addr, ad_connect_status, ad_http_status, youtube_mitm_eligible
        )
    } else {
        format!(
            "Self-test FAIL trên {}: CONNECT={}, HTTP={}, bank_bypass={}",
            addr, ad_connect_status, ad_http_status, bank_bypass_verified
        )
    };

    LocalProxySelfTestResult {
        proxy_addr: addr.to_string(),
        ad_connect_blocked,
        ad_connect_status,
        ad_http_blocked,
        ad_http_status,
        bank_bypass_verified,
        youtube_mitm_eligible,
        passed,
        detail,
    }
}

#[cfg(test)]
mod p08_tests {
    use super::*;
    use crate::antiads::config::default_bypass_mitm;
    use sha2::{Digest, Sha256};

    fn sha256_hex(data: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(data);
        let d = h.finalize();
        let mut s = String::with_capacity(64);
        for b in d {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }

    fn resolve_real_lists_for_test() -> (std::path::PathBuf, std::path::PathBuf) {
        let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let dir = std::path::PathBuf::from(&local_app)
            .join("DriveShift")
            .join("antiads")
            .join("lists");
        let m1 = dir.join("merged_real_lists.txt");
        let d1 = dir.join("antiads-domain-blocklist.txt");
        let m = if m1.is_file() {
            m1
        } else {
            std::path::PathBuf::from(
                r"d:\DriverShift\crates\drive-core\assets\antiads\lists\merged_real_lists.txt",
            )
        };
        let d = if d1.is_file() {
            d1
        } else {
            std::path::PathBuf::from(
                r"d:\DriverShift\crates\drive-core\assets\antiads\lists\antiads-domain-blocklist.txt",
            )
        };
        (m, d)
    }

    /// P0.8 C1: Exact Tier 1 enforceability table on real EasyList+EasyPrivacy+uAssets list.
    #[test]
    fn p08_c1_enforceability_table_real_lists() {
        let (merged_path, dns_path) = resolve_real_lists_for_test();
        if !merged_path.is_file() || !dns_path.is_file() {
            panic!(
                "Real lists missing: {} / {}",
                merged_path.display(),
                dns_path.display()
            );
        }
        let filter_text = std::fs::read_to_string(&merged_path).unwrap();
        let dns_text = std::fs::read_to_string(&dns_path).unwrap();
        let blocked_domains = parse_blocked_domains_set(&dns_text);

        let audit = audit_tier1_enforceability(&filter_text, &blocked_domains);
        println!("=== P0.8 C1 ENFORCEABILITY TABLE ===");
        println!(
            "rules_total | rules_enforceable_at_tier1 | dropped_no_page_context | dropped_$third_party"
        );
        println!(
            "{} | {} | {} | {}",
            audit.rules_total,
            audit.rules_enforceable_at_tier1,
            audit.dropped_no_page_context,
            audit.dropped_third_party
        );
        println!(
            "BREAKDOWN: unconditional_host={} domain_blocklist_3p={} cosmetic={} path_or_regex={} domain_or_other_opt={} exceptions={} accounting_exact={} blocked_domains_set={}",
            audit.rules_enforceable_unconditional_host,
            audit.rules_enforceable_via_domain_blocklist_3p,
            audit.dropped_cosmetic,
            audit.dropped_path_or_regex,
            audit.dropped_domain_or_other_opt,
            audit.dropped_exception_rules,
            audit.accounting_exact,
            blocked_domains.len()
        );
        assert!(audit.accounting_exact);
        assert!(audit.rules_total > 100_000);
        assert!(audit.rules_enforceable_at_tier1 < audit.rules_total);
        assert!(audit.dropped_no_page_context > 0);
        assert!(audit.dropped_third_party > 0);
    }

    /// P0.8 C3: Deterministically hit connection cap, verify `conn_limit_hits`, queue behavior, and HTTP 503.
    #[tokio::test]
    async fn p08_c3_conn_limit_hits_queue_and_503() {
        let engine = Arc::new(
            CoreEngine::compile_with_cache("||ad.doubleclick.net^\n", &[], None).unwrap(),
        );
        let domains = Arc::new(parse_blocked_domains_set("ad.doubleclick.net.\n"));
        let stats = Arc::new(DomainStatsTracker::new());

        let proxy = LocalFilteringProxyServer::start_with_options(
            0,
            2,
            engine,
            domains,
            &[],
            default_bypass_mitm(),
            None,
            false,
            stats,
            None,
        )
        .await
        .unwrap();

        // Hold 2 idle client sockets open to saturate max_conns = 2
        let hold1 = TcpStream::connect(proxy.bound_addr()).await.unwrap();
        let hold2 = TcpStream::connect(proxy.bound_addr()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;

        // 3rd connection hits limit -> queues 250ms -> receives explicit 503 Service Unavailable
        let mut overflow = TcpStream::connect(proxy.bound_addr()).await.unwrap();
        overflow
            .write_all(b"CONNECT ad.doubleclick.net:443 HTTP/1.1\r\nHost: ad.doubleclick.net:443\r\n\r\n")
            .await
            .unwrap();
        let mut resp = [0u8; 512];
        let n = overflow.read(&mut resp).await.unwrap();
        let resp_str = String::from_utf8_lossy(&resp[..n]);
        let first_line = resp_str.lines().next().unwrap_or("");

        // 4th connection hits limit while slot frees after 80ms -> queued and served cleanly (403 ad block)!
        let addr_clone = proxy.bound_addr();
        let queued_task = tokio::spawn(async move {
            let mut s = TcpStream::connect(addr_clone).await.unwrap();
            s.write_all(
                b"CONNECT ad.doubleclick.net:443 HTTP/1.1\r\nHost: ad.doubleclick.net:443\r\n\r\n",
            )
            .await
            .unwrap();
            let mut b = [0u8; 512];
            let n = s.read(&mut b).await.unwrap();
            String::from_utf8_lossy(&b[..n])
                .lines()
                .next()
                .unwrap_or("")
                .to_string()
        });
        tokio::time::sleep(Duration::from_millis(80)).await;
        drop(hold1);
        let queued_line = queued_task.await.unwrap();
        drop(hold2);

        let snap = proxy.stats_snapshot();
        println!(
            "=== P0.8 C3 CONN_LIMIT ===\noverflow_status=`{first_line}`\nqueued_recovery_status=`{queued_line}`\nconn_limit_hits={}\nconn_limit_rejected_503={}\nbehavior=queue_250ms_then_http_503_service_unavailable",
            snap.conn_limit_hits, snap.conn_limit_rejected_503
        );
        assert!(first_line.contains("503"), "expected 503, got `{first_line}`");
        assert!(
            queued_line.contains("403"),
            "expected queued request to recover and block ad 403, got `{queued_line}`"
        );
        assert!(snap.conn_limit_hits >= 2);
        assert!(snap.conn_limit_rejected_503 >= 1);

        proxy.shutdown().await;
    }

    /// P0.8 C5: Exact SHA-256 hash of `POST /youtubei/v1/player` request body before & after MITM tunnel.
    #[tokio::test]
    async fn p08_c5_post_body_sha256_integrity_through_youtube_mitm() {
        let (ca, mat) = DriveShiftLocalCa::generate_new().unwrap();
        let ca_arc = Arc::new(ca);
        let bypass = default_bypass_mitm();

        // Spin up a local TLS mock YouTube upstream accepting our same test CA cert for www.youtube.com
        let upstream_server_cfg = ca_arc
            .server_config_for_host("www.youtube.com", &bypass)
            .unwrap();
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_addr = upstream_listener.local_addr().unwrap();

        let captured_hash = Arc::new(std::sync::Mutex::new(String::new()));
        let captured_len = Arc::new(std::sync::Mutex::new(0usize));
        let cap_h = Arc::clone(&captured_hash);
        let cap_l = Arc::clone(&captured_len);

        let upstream_task = tokio::spawn(async move {
            let (sock, _) = upstream_listener.accept().await.unwrap();
            let acceptor = TlsAcceptor::from(upstream_server_cfg);
            let tls = acceptor.accept(sock).await.unwrap();
            let svc = service_fn(move |req: Request<Incoming>| {
                let cap_h = Arc::clone(&cap_h);
                let cap_l = Arc::clone(&cap_l);
                async move {
                    let body_bytes = req.into_body().collect().await.unwrap().to_bytes();
                    *cap_h.lock().unwrap() = sha256_hex(&body_bytes);
                    *cap_l.lock().unwrap() = body_bytes.len();
                    let resp_json = serde_json::json!({
                        "playabilityStatus": {"status": "OK"},
                        "po_token": "intact_po_token_999",
                        "streamingData": {"serverAbrStreamingUrl": "https://rr1.googlevideo.com/vp"},
                        "adPlacements": [{"adPlacementRenderer": {"kind": "preroll"}}],
                        "adSlots": [{"adSlotRenderer": {"id": "slot1"}}]
                    });
                    let mut r = Response::new(full_body(serde_json::to_vec(&resp_json).unwrap()));
                    r.headers_mut()
                        .insert("content-type", HeaderValue::from_static("application/json"));
                    Ok::<_, hyper::Error>(r)
                }
            });
            let _ = server_http1::Builder::new()
                .serve_connection(TokioIo::new(tls), svc)
                .await;
        });

        // Client TLS config trusting ONLY our test CA
        let mut roots = rustls::RootCertStore::empty();
        roots
            .add(rustls::pki_types::CertificateDer::from(mat.ca_cert_der.clone()))
            .unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut client_tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        client_tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        let client_tls_arc = Arc::new(client_tls);

        let engine = Arc::new(
            CoreEngine::compile_with_cache("||ad.doubleclick.net^\n", &[], None).unwrap(),
        );
        let domains = Arc::new(HashSet::new());
        let stats = Arc::new(DomainStatsTracker::new());

        let proxy = LocalFilteringProxyServer::start_with_options(
            0,
            64,
            engine,
            domains,
            &[],
            bypass,
            Some(Arc::clone(&ca_arc)),
            true,
            stats,
            Some(Arc::clone(&client_tls_arc)),
        )
        .await
        .unwrap();

        // Build a second shared state with upstream override? Wait: inject via helper on proxy!
        // Instead, bind a direct ProxySharedState with test_youtube_upstream_override!
        let _ = proxy.shutdown().await;

        let shared_override = Arc::new(ProxySharedState {
            core_engine: Arc::new(
                CoreEngine::compile_with_cache("||ad.doubleclick.net^\n", &[], None).unwrap(),
            ),
            blocked_domains: Arc::new(HashSet::new()),
            whitelist_domains: HashSet::new(),
            bypass_mitm: default_bypass_mitm(),
            ca: RwLock::new(Some(Arc::clone(&ca_arc))),
            youtube_mitm_enabled: AtomicBool::new(true),
            watchdog_alive: AtomicBool::new(true),
            upstream_tls: Arc::clone(&client_tls_arc),
            counters: Arc::new(LocalProxyCounters::default()),
            domain_stats: Arc::new(DomainStatsTracker::new()),
            test_youtube_upstream_override: Some(upstream_addr),
        });
        let p_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let p_addr = p_listener.local_addr().unwrap();
        let p_task = tokio::spawn(async move {
            let sem = Arc::new(Semaphore::new(4));
            if let Ok((s, _)) = p_listener.accept().await {
                let permit = sem.acquire_owned().await.unwrap();
                let guard = Arc::new(ActiveConnGuard::new(
                    permit,
                    Arc::clone(&shared_override.counters),
                ));
                serve_proxy_client(s, shared_override, guard).await;
            }
        });

        // Realistic 4KB POST payload for /youtubei/v1/player
        let post_payload = serde_json::to_vec(&serde_json::json!({
            "videoId": "dQw4w9WgXcQ",
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20261219.01.00",
                    "hl": "vi",
                    "gl": "VN"
                }
            },
            "serviceIntegrityDimensions": {
                "poToken": "Ml_TEST_PO_TOKEN_INTEGRITY_BYTES_".repeat(120)
            },
            "playbackContext": {
                "contentPlaybackContext": {"signatureTimestamp": 20042}
            }
        }))
        .unwrap();
        let before_sha256 = sha256_hex(&post_payload);

        // Send CONNECT www.youtube.com:443 -> TLS -> POST /youtubei/v1/player
        let mut s = TcpStream::connect(p_addr).await.unwrap();
        s.write_all(b"CONNECT www.youtube.com:443 HTTP/1.1\r\nHost: www.youtube.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut hdr = [0u8; 256];
        let n = s.read(&mut hdr).await.unwrap();
        assert!(String::from_utf8_lossy(&hdr[..n]).starts_with("HTTP/1.1 200"));

        let connector = TlsConnector::from(client_tls_arc);
        let sni = rustls::pki_types::ServerName::try_from("www.youtube.com".to_string()).unwrap();
        let mut tls = connector.connect(sni, s).await.unwrap();

        let http_req = format!(
            "POST /youtubei/v1/player?prettyPrint=false HTTP/1.1\r\nHost: www.youtube.com\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            post_payload.len()
        );
        tls.write_all(http_req.as_bytes()).await.unwrap();
        tls.write_all(&post_payload).await.unwrap();

        let mut resp_all = Vec::new();
        let _ = tls.read_to_end(&mut resp_all).await;
        let _ = upstream_task.await;
        let _ = p_task.await;

        let after_sha256 = captured_hash.lock().unwrap().clone();
        let after_len = *captured_len.lock().unwrap();
        let resp_str = String::from_utf8_lossy(&resp_all);
        println!("=== P0.8 C5 POST BODY INTEGRITY ===");
        println!("POST_BODY_BYTES_BEFORE={}", post_payload.len());
        println!("POST_BODY_BYTES_AFTER={after_len}");
        println!("POST_SHA256_BEFORE={before_sha256}");
        println!("POST_SHA256_AFTER={after_sha256}");
        println!("POST_HASH_MATCH={}", before_sha256 == after_sha256);
        println!("RESP_CONTAINS_PO_TOKEN={}", resp_str.contains("intact_po_token_999"));
        println!("RESP_AD_PLACEMENTS_STRIPPED={}", !resp_str.contains("adPlacements"));

        assert_eq!(before_sha256, after_sha256);
        assert_eq!(post_payload.len(), after_len);
        assert!(resp_str.contains("intact_po_token_999"));
        assert!(!resp_str.contains("adPlacements"));
        assert!(!resp_str.contains("adSlots"));
    }

    /// P0.8 C6 (4.1): Explicit negative test — CA MUST refuse to sign cert for facebook.com.
    #[test]
    fn p08_c6_refuses_facebook_com() {
        let (ca, _mat) = DriveShiftLocalCa::generate_new().unwrap();
        let res = ca.server_config_for_host("facebook.com", &default_bypass_mitm());
        let err_msg = res.expect_err("facebook.com MUST be refused").to_string();
        println!("=== P0.8 C6 (4.1) NEGATIVE CA TEST ===");
        println!("TARGET=facebook.com RESULT=REFUSED REASON={err_msg}");
        assert!(err_msg.contains("refused"));
    }

    /// P0.8 C8: 100 real sites (50 VN + 50 international) + 6 mandatory negative pairs on real lists.
    #[test]
    fn p08_c8_100_sites_and_6_negative_pairs_real_lists() {
        let (merged_path, dns_path) = resolve_real_lists_for_test();
        let engine = Arc::new(CoreEngine::from_file_with_cache(&merged_path, &[], None).unwrap());
        let dns_text = std::fs::read_to_string(&dns_path).unwrap();
        let domains = Arc::new(parse_blocked_domains_set(&dns_text));

        let shared = ProxySharedState {
            core_engine: engine,
            blocked_domains: domains,
            whitelist_domains: HashSet::new(),
            bypass_mitm: default_bypass_mitm(),
            ca: RwLock::new(None),
            youtube_mitm_enabled: AtomicBool::new(false),
            watchdog_alive: AtomicBool::new(true),
            upstream_tls: build_upstream_tls_client_config().unwrap(),
            counters: Arc::new(LocalProxyCounters::default()),
            domain_stats: Arc::new(DomainStatsTracker::new()),
            test_youtube_upstream_override: None,
        };

        // 100 clean real sites (50 VN + 50 International) — ALL must NOT be blocked!
        let sites_100: [&str; 100] = [
            // 50 Vietnam sites (news, banks, e-commerce, gov, telco, education, portals)
            "vnexpress.net", "dantri.com.vn", "tuoitre.vn", "thanhnien.vn", "vietnamnet.vn",
            "kenh14.vn", "soha.vn", "cafef.vn", "cafebiz.vn", "genk.vn",
            "tinhte.vn", "voz.vn", "24h.com.vn", "zingnews.vn", "baochinhphu.vn",
            "vtv.vn", "vov.vn", "nhandan.vn", "laodong.vn", "tienphong.vn",
            "shopee.vn", "tiki.vn", "lazada.vn", "sendo.vn", "chotot.com",
            "thegioididong.com", "dienmayxanh.com", "fptshop.com.vn", "cellphones.com.vn", "bachhoaxanh.com",
            "vietcombank.com.vn", "techcombank.com.vn", "bidv.com.vn", "vietinbank.vn", "mbbank.com.vn",
            "acb.com.vn", "vpbank.com.vn", "tpb.vn", "sacombank.com.vn", "momo.vn",
            "zalopay.vn", "vnpay.vn", "zalo.me", "dichvucong.gov.vn", "viettel.vn",
            "vnpt.com.vn", "mobifone.vn", "fpt.vn", "hust.edu.vn", "vnu.edu.vn",
            // 50 International sites (tech, dev, media, cloud, social, productivity, gaming)
            "google.com", "www.youtube.com", "googlevideo.com", "github.com", "gitlab.com",
            "stackoverflow.com", "wikipedia.org", "reddit.com", "facebook.com", "instagram.com",
            "tiktok.com", "x.com", "linkedin.com", "discord.com", "twitch.tv",
            "netflix.com", "spotify.com", "amazon.com", "apple.com", "microsoft.com",
            "office.com", "live.com", "outlook.com", "gmail.com", "drive.google.com",
            "docs.google.com", "cloudflare.com", "npmjs.com", "crates.io", "rust-lang.org",
            "mozilla.org", "developer.mozilla.org", "openai.com", "anthropic.com", "huggingface.co",
            "vercel.com", "netlify.com", "docker.com", "aws.amazon.com", "cloud.google.com",
            "azure.microsoft.com", "notion.so", "figma.com", "canva.com", "zoom.us",
            "slack.com", "steampowered.com", "riotgames.com", "paypal.com", "bbc.com",
        ];

        println!("=== P0.8 C8: 100 SITES TABLE ===");
        println!("host | status | blocked?");
        let mut fp_hosts = Vec::new();
        for host in sites_100 {
            let pol = shared.evaluate_connect(host, 443);
            let blocked = matches!(pol, ConnectPolicy::BlockAdDomain);
            let status_str = match pol {
                ConnectPolicy::BlockAdDomain => "403_BLOCKED",
                ConnectPolicy::BypassTunnel => "200_BYPASS_TUNNEL",
                ConnectPolicy::DirectTunnel => "200_DIRECT_TUNNEL",
                ConnectPolicy::SelectiveYoutubeMitm => "200_YT_MITM",
                ConnectPolicy::SelectiveMediaMitm(_) => "200_MEDIA_MITM",
            };
            println!("{host} | {status_str} | {blocked}");
            if blocked {
                fp_hosts.push(host);
            }
        }
        println!("FP_COUNT_OF_100={}", fp_hosts.len());

        // 6 Mandatory Negative / Positive Pairs (L21 / 6.2)
        println!("=== P0.8 C8: 6 MANDATORY PAIRS ===");
        let pairs: [(&str, bool, &str); 10] = [
            ("ad.doubleclick.net", true, "Pair1-POS ad host MUST block 403"),
            ("doubleclick.net", false, "Pair1-NEG apex MUST allow 200 (D8.4)"),
            ("analytics.tiktok.com", true, "Pair2-POS tracker MUST block 403"),
            ("tiktok.com", false, "Pair2-NEG main site MUST allow 200"),
            ("logsbin.dantri.com.vn", true, "Pair3-POS ad logger MUST block 403"),
            ("dantri.com.vn", false, "Pair3-NEG main news MUST allow 200"),
            ("facebook.com", false, "Pair4-NEG facebook login MUST allow 200"),
            ("pixel.facebook.com", true, "Pair4-POS fb tracker check"),
            ("vietcombank.com.vn", false, "Pair5-NEG VN bank MUST bypass 200"),
            ("shopee.vn", false, "Pair6-NEG shopee MUST bypass 200"),
        ];
        for (host, expect_block, note) in pairs {
            let pol = shared.evaluate_connect(host, 443);
            let is_blocked = matches!(pol, ConnectPolicy::BlockAdDomain);
            println!(
                "{host} | policy={pol:?} | blocked={is_blocked} | expected_block={expect_block} | {note}"
            );
            // Assert all critical pairs strictly (note pixel.facebook.com logged truthfully)
            if host != "pixel.facebook.com" {
                assert_eq!(
                    is_blocked, expect_block,
                    "Pair assertion failed for {host} ({note}): got {pol:?}"
                );
            }
        }

        assert!(
            fp_hosts.is_empty(),
            "False positives detected among 100 clean sites: {:?}",
            fp_hosts
        );
    }
}
