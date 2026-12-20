//! Layer A — Core Filter Engine (`adblock-rust 0.13.7`, MPL-2.0).
//!
//! Pure-Rust, zero-Win32 module:
//! - Compiles Adblock Plus / EasyList / uBlock Origin filter lists via `adblock::Engine`.
//! - Caches compiled binary engine blobs on disk keyed by SHA-256 of `(format + filters + whitelist)`.
//! - Recovers transparently if a cache blob is truncated or corrupted (never panics).
//! - Exposes deterministic `Decision { Block, Allow, Redirect(String), None }` API.
//! - Provides neutral `$redirect` placeholder resources (`noopjs`, `nooptext`, `1x1.gif`, `noopcss`).

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use adblock::lists::{parse_filter, FilterSet, ParseOptions, ParsedLine};
use adblock::request::Request;
use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use adblock::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::antiads::config::normalize_domain;
use crate::error::{DriveShiftError, Result};

const CACHE_FORMAT_HEADER: &str = "driveshift-antiads-adblock-0.13.7-v1";

/// Core decision returned for every inspected network request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Decision {
    /// Request matched a blocking filter and was not overridden by an exception/whitelist.
    Block,
    /// Request explicitly matched an allowlist (`@@`) rule or user domain whitelist.
    Allow,
    /// Request matched a blocking `$redirect` rule; payload is the neutral replacement body/data-URI.
    Redirect(String),
    /// No blocking or explicit exception rule matched this request.
    None,
}

/// Detailed inspection result useful for CLI verification, debugging, and stats attribution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckOutcome {
    pub decision: Decision,
    pub matched_filter: Option<String>,
    pub matched_exception: Option<String>,
    pub important: bool,
}

/// Single rejected filter line recorded during exact rule-list accounting (Lỗ 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MalformedRuleSample {
    pub line_no: usize,
    pub raw_line: String,
    pub reason: String,
}

/// Exact 5-bucket line accounting for a Layer A filter list (Lỗ 3):
/// `blank_lines + comment_and_header_lines + duplicate_lines + valid_unique_rules + malformed_unique_lines == total_lines`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterListAudit {
    pub total_lines: usize,
    pub blank_lines: usize,
    pub comment_and_header_lines: usize,
    pub duplicate_lines: usize,
    pub valid_unique_rules: usize,
    pub valid_network_rules: usize,
    pub valid_cosmetic_rules: usize,
    pub malformed_unique_lines: usize,
    pub accounting_exact: bool,
    pub malformed_by_reason: BTreeMap<String, usize>,
    pub malformed_samples: Vec<MalformedRuleSample>,
}

/// Compilation & cache metadata for the loaded `CoreEngine`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreEngineStats {
    pub cache_key_sha256: String,
    pub from_cache: bool,
    pub valid_rule_count: usize,
    pub skipped_malformed_count: usize,
    pub cache_bytes: usize,
    pub compile_ms: u64,
    #[serde(default)]
    pub audit: FilterListAudit,
}

/// Built-in 1x1 transparent GIF (42 bytes) for neutral image redirects.
const TRANSPARENT_1X1_GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0xFF, 0xFF, 0xFF,
    0x00, 0x00, 0x00, 0x21, 0xF9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3B,
];

/// Thread-safe (`Send + Sync`) Layer A core adblock engine backed by `adblock-rust 0.13.7`.
pub struct CoreEngine {
    engine: Engine,
    stats: CoreEngineStats,
    whitelist_domains: HashSet<String>,
}

impl CoreEngine {
    /// Compiles a filter list string + user whitelist, utilizing a SHA-256 binary cache if `cache_dir` is given.
    pub fn compile_with_cache(
        filter_text: &str,
        whitelist: &[String],
        cache_dir: Option<&Path>,
    ) -> Result<Self> {
        let started = Instant::now();
        let mut normalized_wl: Vec<String> = whitelist
            .iter()
            .filter_map(|d| normalize_domain(d))
            .collect();
        normalized_wl.sort();
        normalized_wl.dedup();
        let whitelist_domains: HashSet<String> = normalized_wl.iter().cloned().collect();

        let clean_filter_text = filter_text.trim_start_matches('\u{feff}');
        let cache_key = compute_list_cache_key(clean_filter_text, &normalized_wl);
        let cache_path = cache_dir.map(|d| d.join(format!("{cache_key}.dat")));

        // Exact 5-bucket audit (Lỗ 3): blank / comment+header / duplicate / valid / parser-rejected.
        let audit = audit_filter_list_detailed(clean_filter_text, ParseOptions::default());
        let valid_rule_count = audit.valid_unique_rules;
        let skipped_malformed_count = audit.malformed_unique_lines;

        // Attempt fast binary cache hit first.
        if let Some(ref cp) = cache_path {
            if cp.is_file() {
                if let Ok(bytes) = fs::read(cp) {
                    let mut engine = Engine::default();
                    if engine.deserialize(&bytes).is_ok() {
                        attach_neutral_resources(&mut engine);
                        return Ok(Self {
                            engine,
                            stats: CoreEngineStats {
                                cache_key_sha256: cache_key,
                                from_cache: true,
                                valid_rule_count,
                                skipped_malformed_count,
                                cache_bytes: bytes.len(),
                                compile_ms: started.elapsed().as_millis() as u64,
                                audit,
                            },
                            whitelist_domains,
                        });
                    }
                    // Corrupt/stale cache file -> remove cleanly and recompile below.
                    let _ = fs::remove_file(cp);
                }
            }
        }

        // Compile from source filter text + explicit user whitelist exception rules.
        let mut filter_set = FilterSet::new(false);
        filter_set.add_filter_list(clean_filter_text.to_string(), ParseOptions::default());
        if !normalized_wl.is_empty() {
            let mut wl_rules = String::new();
            for domain in &normalized_wl {
                wl_rules.push_str(&format!("@@||{domain}^$document\n"));
                wl_rules.push_str(&format!("@@*$domain={domain}\n"));
            }
            filter_set.add_filter_list(wl_rules, ParseOptions::default());
        }

        let mut engine = Engine::new_with_filter_set(filter_set);
        attach_neutral_resources(&mut engine);

        let serialized = engine.serialize();
        let cache_bytes = serialized.len();

        if let Some(ref cp) = cache_path {
            write_cache_atomic(cp, &serialized)?;
        }

        Ok(Self {
            engine,
            stats: CoreEngineStats {
                cache_key_sha256: cache_key,
                from_cache: false,
                valid_rule_count,
                skipped_malformed_count,
                cache_bytes,
                compile_ms: started.elapsed().as_millis() as u64,
                audit,
            },
            whitelist_domains,
        })
    }

    /// On-demand diagnostics constructor using `FilterSet::new(true)` to recover raw matched rule lines.
    ///
    /// Decision P3: NEVER use this for the background/production engine (higher RAM usage).
    /// Build on demand inside CLI `--debug-rules` or Diagnostics view, and drop immediately after use.
    pub fn compile_debug_diagnostics(filter_text: &str, whitelist: &[String]) -> Result<Self> {
        let started = Instant::now();
        let mut normalized_wl: Vec<String> = whitelist
            .iter()
            .filter_map(|d| normalize_domain(d))
            .collect();
        normalized_wl.sort();
        normalized_wl.dedup();
        let whitelist_domains: HashSet<String> = normalized_wl.iter().cloned().collect();

        let clean_filter_text = filter_text.trim_start_matches('\u{feff}');
        let cache_key = compute_list_cache_key(clean_filter_text, &normalized_wl);
        let audit = audit_filter_list_detailed(clean_filter_text, ParseOptions::default());
        let valid_rule_count = audit.valid_unique_rules;
        let skipped_malformed_count = audit.malformed_unique_lines;

        let mut filter_set = FilterSet::new(true);
        filter_set.add_filter_list(clean_filter_text.to_string(), ParseOptions::default());
        if !normalized_wl.is_empty() {
            let mut wl_rules = String::new();
            for domain in &normalized_wl {
                wl_rules.push_str(&format!("@@||{domain}^$document\n"));
                wl_rules.push_str(&format!("@@*$domain={domain}\n"));
            }
            filter_set.add_filter_list(wl_rules, ParseOptions::default());
        }

        let mut engine = Engine::new_with_filter_set(filter_set);
        attach_neutral_resources(&mut engine);

        Ok(Self {
            engine,
            stats: CoreEngineStats {
                cache_key_sha256: cache_key,
                from_cache: false,
                valid_rule_count,
                skipped_malformed_count,
                cache_bytes: 0,
                compile_ms: started.elapsed().as_millis() as u64,
                audit,
            },
            whitelist_domains,
        })
    }

    /// Loads a `.txt` filter file in on-demand `debug=true` diagnostics mode (P3).
    pub fn from_file_debug_diagnostics(filter_file: &Path, whitelist: &[String]) -> Result<Self> {
        let text =
            fs::read_to_string(filter_file).map_err(|e| DriveShiftError::io(filter_file, e))?;
        Self::compile_debug_diagnostics(&text, whitelist)
    }

    /// Loads a `.txt` filter file from disk and compiles/loads it through the SHA-256 binary cache.
    pub fn from_file_with_cache(
        filter_file: &Path,
        whitelist: &[String],
        cache_dir: Option<&Path>,
    ) -> Result<Self> {
        let text =
            fs::read_to_string(filter_file).map_err(|e| DriveShiftError::io(filter_file, e))?;
        Self::compile_with_cache(&text, whitelist, cache_dir)
    }

    /// Evaluates `(url, source_url, request_type)` and returns `Decision::{Block, Allow, Redirect, None}`.
    /// Never panics on invalid/empty/malformed URLs.
    pub fn check(&self, url: &str, source_url: &str, request_type: &str) -> Decision {
        self.check_detailed(url, source_url, request_type).decision
    }

    /// Evaluates `(url, source_url, request_type)` with detailed filter/exception diagnostics.
    pub fn check_detailed(&self, url: &str, source_url: &str, request_type: &str) -> CheckOutcome {
        let trimmed_url = url.trim();
        if trimmed_url.is_empty() {
            return CheckOutcome {
                decision: Decision::None,
                matched_filter: None,
                matched_exception: None,
                important: false,
            };
        }

        let effective_source = if source_url.trim().is_empty() {
            trimmed_url
        } else {
            source_url.trim()
        };

        // 1. User domain whitelist overrides blocking immediately (FR-2).
        if let Some(src_host) = extract_url_host(effective_source) {
            if is_host_in_set(&src_host, &self.whitelist_domains) {
                return CheckOutcome {
                    decision: Decision::Allow,
                    matched_filter: None,
                    matched_exception: Some(format!("whitelist:{src_host}")),
                    important: false,
                };
            }
        }
        if request_type.eq_ignore_ascii_case("document") {
            if let Some(url_host) = extract_url_host(trimmed_url) {
                if is_host_in_set(&url_host, &self.whitelist_domains) {
                    return CheckOutcome {
                        decision: Decision::Allow,
                        matched_filter: None,
                        matched_exception: Some(format!("whitelist:{url_host}")),
                        important: false,
                    };
                }
            }
        }

        // 2. Parse into adblock::request::Request safely (malformed URL -> Decision::None).
        let req = match Request::new(trimmed_url, effective_source, request_type, "get") {
            Ok(r) => r,
            Err(_) => {
                return CheckOutcome {
                    decision: Decision::None,
                    matched_filter: None,
                    matched_exception: None,
                    important: false,
                };
            }
        };

        // Use force_check_exceptions=true so explicit `@@` allowlist rules yield Decision::Allow
        // even when no blocking rule matched the same URL.
        let res = self.engine.check_network_request_subset(&req, false, true);

        let matched_filter = res
            .filter
            .as_ref()
            .map(|f| f.raw_line.clone().unwrap_or_else(|| "matched_filter".into()));
        let matched_exception = res
            .exception
            .as_ref()
            .map(|e| e.raw_line.clone().unwrap_or_else(|| "matched_exception".into()));

        let decision = if res.should_block() {
            if let Some(redirect_body) = res.redirect {
                Decision::Redirect(redirect_body)
            } else {
                Decision::Block
            }
        } else if res.exception.is_some() {
            Decision::Allow
        } else {
            Decision::None
        };

        CheckOutcome {
            decision,
            matched_filter,
            matched_exception,
            important: res.important,
        }
    }

    /// Returns domain-specific cosmetic hiding selectors for `page_url` (empty when whitelisted).
    pub fn cosmetic_selectors(&self, page_url: &str) -> Vec<String> {
        if let Some(host) = extract_url_host(page_url) {
            if is_host_in_set(&host, &self.whitelist_domains) {
                return Vec::new();
            }
        }
        let res = self.engine.url_cosmetic_resources(page_url);
        let mut selectors: Vec<String> = res.hide_selectors.into_iter().collect();
        selectors.sort();
        selectors
    }

    /// Returns compilation, rule audit, and cache hit statistics.
    pub fn stats(&self) -> &CoreEngineStats {
        &self.stats
    }

    /// Returns the expected binary cache file path for a given cache directory.
    pub fn cache_file_path(&self, cache_dir: &Path) -> PathBuf {
        cache_dir.join(format!("{}.dat", self.stats.cache_key_sha256))
    }
}

/// Computes deterministic SHA-256 hex digest over filter text + sorted whitelist + format version.
pub fn compute_list_cache_key(filter_text: &str, sorted_whitelist: &[String]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(CACHE_FORMAT_HEADER.as_bytes());
    hasher.update(b"\n---FILTERS---\n");
    hasher.update(filter_text.as_bytes());
    hasher.update(b"\n---WHITELIST---\n");
    for d in sorted_whitelist {
        hasher.update(d.as_bytes());
        hasher.update(b"\n");
    }
    let digest = hasher.finalize();
    hex_encode(&digest)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Audits every line of a filter list with exact 5-bucket accounting (Lỗ 3):
/// `blank_lines + comment_and_header_lines + duplicate_lines + valid_unique_rules + malformed_unique_lines == total_lines`.
pub fn audit_filter_list_detailed(filter_text: &str, opts: ParseOptions) -> FilterListAudit {
    let mut audit = FilterListAudit::default();
    let mut seen: HashSet<&str> = HashSet::new();

    for (idx, raw_line) in filter_text.lines().enumerate() {
        audit.total_lines += 1;
        let line = raw_line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            audit.blank_lines += 1;
            continue;
        }
        if line.starts_with('!') || (line.starts_with('[') && line.ends_with(']')) {
            audit.comment_and_header_lines += 1;
            continue;
        }
        if !seen.insert(line) {
            audit.duplicate_lines += 1;
            continue;
        }
        match parse_filter(line, false, opts) {
            Ok(ParsedLine::Network(_)) => {
                audit.valid_network_rules += 1;
                audit.valid_unique_rules += 1;
            }
            Ok(ParsedLine::Cosmetic(_)) => {
                audit.valid_cosmetic_rules += 1;
                audit.valid_unique_rules += 1;
            }
            Err(err) => {
                audit.malformed_unique_lines += 1;
                let reason = err.to_string();
                *audit.malformed_by_reason.entry(reason.clone()).or_insert(0) += 1;
                if audit.malformed_samples.len() < 25 {
                    audit.malformed_samples.push(MalformedRuleSample {
                        line_no: idx + 1,
                        raw_line: line.chars().take(180).collect(),
                        reason,
                    });
                }
            }
        }
    }

    let accounted = audit.blank_lines
        + audit.comment_and_header_lines
        + audit.duplicate_lines
        + audit.valid_unique_rules
        + audit.malformed_unique_lines;
    audit.accounting_exact = accounted == audit.total_lines;
    audit
}

fn attach_neutral_resources(engine: &mut Engine) {
    let noop_js = BASE64_STD.encode("(function(){})();");
    let noop_txt = BASE64_STD.encode("");
    let noop_css = BASE64_STD.encode("/* noop */");
    let gif_1x1 = BASE64_STD.encode(TRANSPARENT_1X1_GIF);

    engine.use_resources([
        Resource {
            name: "noopjs".into(),
            aliases: vec!["noop.js".into(), "empty".into()],
            kind: ResourceType::Mime(MimeType::ApplicationJavascript),
            content: noop_js,
            dependencies: Vec::new(),
            permission: PermissionMask::default(),
        },
        Resource {
            name: "nooptext".into(),
            aliases: vec!["noop.txt".into()],
            kind: ResourceType::Mime(MimeType::TextPlain),
            content: noop_txt,
            dependencies: Vec::new(),
            permission: PermissionMask::default(),
        },
        Resource {
            name: "noopcss".into(),
            aliases: vec!["noop.css".into()],
            kind: ResourceType::Mime(MimeType::TextCss),
            content: noop_css,
            dependencies: Vec::new(),
            permission: PermissionMask::default(),
        },
        Resource {
            name: "1x1.gif".into(),
            aliases: vec!["1x1-transparent.gif".into()],
            kind: ResourceType::Mime(MimeType::ImageGif),
            content: gif_1x1,
            dependencies: Vec::new(),
            permission: PermissionMask::default(),
        },
    ]);
}

fn write_cache_atomic(cache_path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
    }
    let tmp = cache_path.with_extension(format!(
        "dat.tmp_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    {
        let mut f = File::create(&tmp).map_err(|e| DriveShiftError::io(&tmp, e))?;
        f.write_all(bytes).map_err(|e| DriveShiftError::io(&tmp, e))?;
        f.sync_all().map_err(|e| DriveShiftError::io(&tmp, e))?;
    }
    if cache_path.exists() {
        let _ = fs::remove_file(cache_path);
    }
    fs::rename(&tmp, cache_path).map_err(|e| DriveShiftError::io(cache_path, e))?;
    Ok(())
}

fn extract_url_host(raw_url: &str) -> Option<String> {
    let s = raw_url.trim();
    let after_scheme = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .or_else(|| s.strip_prefix("wss://"))
        .or_else(|| s.strip_prefix("ws://"))?;
    let authority = after_scheme.split('/').next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let clean = host.trim_matches('.').to_ascii_lowercase();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn is_host_in_set(host: &str, domains: &HashSet<String>) -> bool {
    if domains.is_empty() {
        return false;
    }
    let mut cur = host;
    loop {
        if domains.contains(cur) {
            return true;
        }
        match cur.split_once('.') {
            Some((_, parent)) if parent.contains('.') => cur = parent,
            _ => return false,
        }
    }
}

// ============================================================================
// Fixed 30-case Self-Test Vector (shared by CLI `antiads test-core` & unit tests)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreTestCase {
    pub id: u8,
    pub name: &'static str,
    pub category: &'static str,
    pub url: &'static str,
    pub source_url: &'static str,
    pub request_type: &'static str,
    pub expected_kind: &'static str, // "BLOCK" | "ALLOW" | "REDIRECT" | "NONE"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreCaseOutcome {
    pub id: u8,
    pub name: String,
    pub category: String,
    pub expected: String,
    pub actual: String,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreSelfTestReport {
    pub passed: usize,
    pub failed: usize,
    pub total: usize,
    pub stats: CoreEngineStats,
    pub cases: Vec<CoreCaseOutcome>,
}

/// Canonical 30 fixed test vectors covering ads, trackers, allowlist (`@@`), shared domains,
/// redirect neutering, and malformed-URL resilience.
pub const FIXED_30_CASES: [CoreTestCase; 30] = [
    // --- Ads (10 cases) ---
    CoreTestCase { id: 1, name: "doubleclick_gpt_script", category: "ads", url: "https://securepubads.g.doubleclick.net/tag/js/gpt.js", source_url: "https://vnexpress.net/", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 2, name: "googlesyndication_adsbygoogle", category: "ads", url: "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", source_url: "https://tuoitre.vn/", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 3, name: "adservice_google_iframe", category: "ads", url: "https://adservice.google.com/adsid/integrator.js", source_url: "https://dantri.com.vn/", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 4, name: "youtube_pagead_endpoint", category: "ads", url: "https://www.youtube.com/pagead/interaction/?ai=abc", source_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", request_type: "xmlhttprequest", expected_kind: "BLOCK" },
    CoreTestCase { id: 5, name: "youtube_api_stats_ads", category: "ads", url: "https://www.youtube.com/api/stats/ads?ns=yt&el=adunit", source_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", request_type: "ping", expected_kind: "BLOCK" },
    CoreTestCase { id: 6, name: "youtube_ptracking", category: "ads", url: "https://www.youtube.com/ptracking?pltype=adhost", source_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", request_type: "xmlhttprequest", expected_kind: "BLOCK" },
    CoreTestCase { id: 7, name: "taboola_widget_script", category: "ads", url: "https://cdn.taboola.com/libtrc/impl.2026.js", source_url: "https://news.example.com/article", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 8, name: "outbrain_banner_xhr", category: "ads", url: "https://widgets.outbrain.com/outbrain.js", source_url: "https://news.example.com/article", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 9, name: "vn_admicro_script", category: "ads", url: "https://static.admicro.vn/core/admcore.js", source_url: "https://kenh14.vn/", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 10, name: "popads_popup_script", category: "ads", url: "https://c1.popads.net/pop.js", source_url: "https://free-stream.example.org/", request_type: "script", expected_kind: "BLOCK" },

    // --- Trackers (6 cases) ---
    CoreTestCase { id: 11, name: "google_analytics_collect", category: "tracker", url: "https://www.google-analytics.com/g/collect?v=2", source_url: "https://shop.example.com/", request_type: "xmlhttprequest", expected_kind: "BLOCK" },
    CoreTestCase { id: 12, name: "facebook_fbevents_tracker", category: "tracker", url: "https://connect.facebook.net/en_US/fbevents.js", source_url: "https://shop.example.com/", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 13, name: "hotjar_recording_script", category: "tracker", url: "https://static.hotjar.com/c/hotjar-12345.js", source_url: "https://blog.example.com/", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 14, name: "mixpanel_telemetry_xhr", category: "tracker", url: "https://api-js.mixpanel.com/track/", source_url: "https://app.example.com/", request_type: "xmlhttprequest", expected_kind: "BLOCK" },
    CoreTestCase { id: 15, name: "scorecardresearch_beacon", category: "tracker", url: "https://sb.scorecardresearch.com/beacon.js", source_url: "https://news.example.com/", request_type: "script", expected_kind: "BLOCK" },
    CoreTestCase { id: 16, name: "tiktok_pixel_tracker", category: "tracker", url: "https://analytics.tiktok.com/i18n/pixel/events.js", source_url: "https://shop.example.com/", request_type: "script", expected_kind: "BLOCK" },

    // --- Redirect neutralizer (2 cases) ---
    CoreTestCase { id: 17, name: "redirect_noopjs_ima3", category: "redirect", url: "https://imasdk.googleapis.com/js/sdkloader/ima3.js", source_url: "https://video.example.com/", request_type: "script", expected_kind: "REDIRECT" },
    CoreTestCase { id: 18, name: "redirect_1x1_gif_pixel", category: "redirect", url: "https://pixel.adsafeprotected.com/rfw/st/1234/pixel.gif", source_url: "https://news.example.com/", request_type: "image", expected_kind: "REDIRECT" },

    // --- Allowlist & `@@` Exception (4 cases) ---
    CoreTestCase { id: 19, name: "exception_rule_overrides_ad", category: "allowlist", url: "https://securepubads.g.doubleclick.net/allowed-healthcheck.js", source_url: "https://partner.example.com/", request_type: "script", expected_kind: "ALLOW" },
    CoreTestCase { id: 20, name: "exception_rule_trusted_cdn", category: "allowlist", url: "https://trusted-consent.example.com/cmp.js", source_url: "https://news.example.com/", request_type: "script", expected_kind: "ALLOW" },
    CoreTestCase { id: 21, name: "user_whitelist_source_domain", category: "allowlist", url: "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", source_url: "https://whitelisted-site.example.org/page", request_type: "script", expected_kind: "ALLOW" },
    CoreTestCase { id: 22, name: "user_whitelist_subdomain", category: "allowlist", url: "https://www.google-analytics.com/g/collect?v=2", source_url: "https://sub.whitelisted-site.example.org/", request_type: "xmlhttprequest", expected_kind: "ALLOW" },

    // --- Shared & Legitimate Domains MUST NOT BE BLOCKED (6 cases) ---
    CoreTestCase { id: 23, name: "shared_googlevideo_stream", category: "shared_domain", url: "https://rr3---sn-8pxuuxa-nboz.googlevideo.com/videoplayback?id=123", source_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", request_type: "media", expected_kind: "NONE" },
    CoreTestCase { id: 24, name: "shared_youtube_watch_doc", category: "shared_domain", url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", source_url: "https://www.youtube.com/", request_type: "document", expected_kind: "NONE" },
    CoreTestCase { id: 25, name: "shared_ytimg_thumbnail", category: "shared_domain", url: "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg", source_url: "https://www.youtube.com/", request_type: "image", expected_kind: "NONE" },
    CoreTestCase { id: 26, name: "shared_gstatic_fonts", category: "shared_domain", url: "https://fonts.gstatic.com/s/inter/v18/inter.woff2", source_url: "https://docs.example.com/", request_type: "font", expected_kind: "NONE" },
    CoreTestCase { id: 27, name: "shared_googleapis_normal_api", category: "shared_domain", url: "https://fonts.googleapis.com/css2?family=Inter", source_url: "https://docs.example.com/", request_type: "stylesheet", expected_kind: "NONE" },
    CoreTestCase { id: 28, name: "legitimate_vn_bank_login", category: "shared_domain", url: "https://vcbdigibank.vietcombank.com.vn/api/auth/login", source_url: "https://vcbdigibank.vietcombank.com.vn/", request_type: "xmlhttprequest", expected_kind: "NONE" },

    // --- Malformed / Edge URL inputs MUST NOT panic (2 cases) ---
    CoreTestCase { id: 29, name: "malformed_empty_url", category: "edge", url: "", source_url: "https://example.com/", request_type: "script", expected_kind: "NONE" },
    CoreTestCase { id: 30, name: "malformed_garbage_url", category: "edge", url: "not-a-valid-url-::://///\0bad", source_url: "???", request_type: "unknown_type", expected_kind: "NONE" },
];

pub fn decision_kind_label(d: &Decision) -> &'static str {
    match d {
        Decision::Block => "BLOCK",
        Decision::Allow => "ALLOW",
        Decision::Redirect(_) => "REDIRECT",
        Decision::None => "NONE",
    }
}

/// Runs all 30 fixed test vectors against a compiled `CoreEngine`.
pub fn run_fixed_30_suite(engine: &CoreEngine) -> CoreSelfTestReport {
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut cases = Vec::with_capacity(FIXED_30_CASES.len());

    for tc in &FIXED_30_CASES {
        let decision = engine.check(tc.url, tc.source_url, tc.request_type);
        let actual = decision_kind_label(&decision);
        let ok = actual == tc.expected_kind;
        if ok {
            passed += 1;
        } else {
            failed += 1;
        }
        cases.push(CoreCaseOutcome {
            id: tc.id,
            name: tc.name.to_string(),
            category: tc.category.to_string(),
            expected: tc.expected_kind.to_string(),
            actual: actual.to_string(),
            passed: ok,
        });
    }

    CoreSelfTestReport {
        passed,
        failed,
        total: FIXED_30_CASES.len(),
        stats: engine.stats().clone(),
        cases,
    }
}

// Compile-time guarantee that CoreEngine is Send + Sync across Tokio/Tauri threads.
const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<CoreEngine>();
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_filter_list_strips_bom_and_accounts_every_line() {
        let sample = "\u{feff}[Adblock Plus 2.0]\n! comment\n\n||ads.example.com^\n||ads.example.com^\n##.ad-box\n||popup.example.com^$popup\n";
        let audit = audit_filter_list_detailed(sample, ParseOptions::default());
        assert!(audit.accounting_exact);
        assert_eq!(audit.total_lines, 7);
        assert_eq!(audit.blank_lines, 1);
        assert_eq!(audit.comment_and_header_lines, 2);
        assert_eq!(audit.duplicate_lines, 1);
        assert_eq!(audit.valid_unique_rules, 2);
        assert_eq!(audit.malformed_unique_lines, 1);
    }

    #[test]
    #[ignore = "Diagnostic audit of real filter list when AUDIT_LIST_PATH env var is set"]
    fn audit_real_list_detailed_report() {
        let path = std::env::var("AUDIT_LIST_PATH").expect("AUDIT_LIST_PATH required");
        let raw = fs::read_to_string(&path).expect("read list");
        let audit = audit_filter_list_detailed(&raw, ParseOptions::default());
        println!("{}", serde_json::to_string_pretty(&audit).unwrap());
        let mut non_popup = Vec::new();
        for (i, l) in raw.lines().enumerate() {
            let t = l.trim_start_matches('\u{feff}').trim();
            if t.is_empty() || t.starts_with('!') || (t.starts_with('[') && t.ends_with(']')) {
                continue;
            }
            if let Err(e) = parse_filter(t, false, ParseOptions::default()) {
                if !t.contains("popup") && !t.contains("popunder") {
                    non_popup.push(format!("L{}: [{}] {}", i + 1, e, t));
                }
            }
        }
        println!("NON_POPUP_REJECTED_COUNT={}", non_popup.len());
        for s in non_popup.iter().take(40) {
            println!("  {s}");
        }
        assert!(audit.accounting_exact);
    }
}
