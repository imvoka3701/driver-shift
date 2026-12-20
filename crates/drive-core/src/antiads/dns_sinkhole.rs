//! Layer B — Loopback DNS Sinkhole (`hickory-server 0.26.4` + `BlocklistZoneHandler` + `ForwardZoneHandler`).
//!
//! Architecture & Safety Invariants:
//! - Uses `hickory-server 0.26.4` `zone_handler::ZoneHandler` & `store::blocklist::BlocklistZoneHandler`
//!   chained in front of `store::forwarder::ForwardZoneHandler` inside `zone_handler::Catalog`.
//! - IMPORTANT (`hickory-server 0.26.4` `src/store/blocklist.rs:49-50`): exclusion lists (`@@`) are a
//!   TODO and NOT implemented inside `BlocklistZoneHandler`. DriveShift enforces both the hardcoded
//!   D13 never-block list (+ `bypass_mitm_default.json` banks) AND `@@` exceptions / user whitelist
//!   BEFORE loading domains into `BlocklistZoneHandler` AND again inside `DriveShiftBlocklistGuardHandler`
//!   prior to every lookup.
//! - D7: Default bind `127.0.0.1:53` (+ best-effort `[::1]:53`), fallback `53535` if port 53 is occupied.
//! - D8: Upstream forwarder uses ONLY explicit non-loopback snapshot IPs (fallback `1.1.1.1`, `8.8.8.8`),
//!   NEVER OS system DNS (prevents infinite self-query loop).
//! - D9: Dual-stack IPv4 (`127.0.0.1`) + IPv6 (`::1`) adapter configuration.
//! - D10 + L12: Write-Ahead Log (`%APPDATA%\DriveShift\antiads\dns_pending.json`) + RAII `Drop`
//!   rollback guard + startup crash-recovery when process is killed.
//! - D11: 20s health watchdog -> 2 consecutive failures auto-restore DNS & transition to `Degraded`.
//! - D12: Real Windows / Chrome / Edge / Firefox DoH & VPN-DNS bypass detection.
//! - D13: Hardcoded never-block guard checked strictly BEFORE any filter match.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use hickory_proto::op::Query;
use hickory_proto::rr::rdata::{A, AAAA};
use hickory_proto::rr::{LowerName, Name, RData, Record, RecordType, TSigResponseContext};
use hickory_resolver::config::{
    ConnectionConfig, NameServerConfig, ResolveHosts, ResolverConfig, ResolverOpts,
};
use hickory_resolver::lookup::Lookup;
use hickory_resolver::Resolver;
use hickory_server::net::runtime::TokioRuntimeProvider;
use hickory_server::server::{Request, RequestInfo};
use hickory_server::store::blocklist::{
    BlocklistConfig, BlocklistConsultAction, BlocklistZoneHandler,
};
use hickory_server::store::forwarder::{ForwardConfig, ForwardZoneHandler};
use hickory_server::zone_handler::{
    AuthLookup, AxfrPolicy, Catalog, LookupControlFlow, LookupError, LookupOptions, ZoneHandler,
    ZoneTransfer, ZoneType,
};
use hickory_server::Server;
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, UdpSocket};
use tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::antiads::config::{
    load_or_init_config, save_config_idempotent, DnsAdapterSnapshot, DEFAULT_DNS_FALLBACK_PORT,
    DEFAULT_DNS_PRIMARY_PORT,
};
use crate::antiads::stats_log::DomainStatsTracker;
use crate::antiads::{AntiAdsLayer, LayerHealth, LayerStatus};
use crate::error::{DriveShiftError, Result};

pub const DNS_PENDING_WAL_FILENAME: &str = "dns_pending.json";
pub const DNS_APPLY_RESULT_FILENAME: &str = "dns_apply_result.json";

#[path = "list_gen.rs"]
pub mod list_gen;
pub const WATCHDOG_INTERVAL_SECS: u64 = 20;
pub const WATCHDOG_MAX_CONSECUTIVE_FAILURES: u32 = 2;
pub const DOH_BYPASS_WARNING_VI: &str = "DNS của bạn đang đi vòng qua lớp chặn tên miền";

const BYPASS_MITM_DEFAULT_JSON: &str =
    include_str!("../../assets/antiads/bypass_mitm_default.json");

// ============================================================================
// D13: Hardcoded Never-Block Guard (checked strictly BEFORE any filter match)
// ============================================================================

/// Hardcoded shared-infrastructure, video, auth, update, and payment domains that Layer B
/// MUST NEVER block (nor any of their subdomains). Cannot be bypassed by editing user config.
pub const HARDCODED_NEVER_BLOCK_DOMAINS: &[&str] = &[
    "googlevideo.com",
    "ytimg.com",
    "ggpht.com",
    "gstatic.com",
    "googleapis.com",
    "googleusercontent.com",
    "accounts.google.com",
    "oauth2.googleapis.com",
    "clients1.google.com",
    "windowsupdate.com",
    "update.microsoft.com",
    "login.microsoftonline.com",
    "steampowered.com",
    "steamcontent.com",
    "vnpay.vn",
    "momo.vn",
    "zalopay.vn",
    "vietcombank.com.vn",
];

/// Hardcoded OCSP/CRL hostname prefixes used by Certificate Authorities for TLS revocation checks.
const HARDCODED_NEVER_BLOCK_PREFIXES: &[&str] = &["ocsp.", "crl."];

#[derive(Debug, Deserialize)]
struct BypassDefaultFile {
    domains: Vec<String>,
}

fn bypass_default_suffixes() -> &'static [String] {
    static CACHE: OnceLock<Vec<String>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut out = Vec::new();
        if let Ok(parsed) = serde_json::from_str::<BypassDefaultFile>(BYPASS_MITM_DEFAULT_JSON) {
            for raw in parsed.domains {
                let clean = raw
                    .trim()
                    .trim_start_matches("*.")
                    .trim_matches('.')
                    .to_ascii_lowercase();
                if !clean.is_empty() && clean.contains('.') {
                    out.push(clean);
                }
            }
        }
        out
    })
}

/// Returns `true` if `domain` (or any parent domain of `domain`) is protected by D13's hardcoded
/// never-block list, CA OCSP/CRL prefixes, or `bypass_mitm_default.json` bank/wallet entries.
pub fn is_hardcoded_never_block(domain: &str) -> bool {
    let Some(norm) = normalize_dns_domain(domain) else {
        return false;
    };
    if HARDCODED_NEVER_BLOCK_PREFIXES
        .iter()
        .any(|p| norm.starts_with(p))
    {
        return true;
    }
    if HARDCODED_NEVER_BLOCK_DOMAINS
        .iter()
        .any(|s| domain_matches_suffix(&norm, s))
    {
        return true;
    }
    bypass_default_suffixes()
        .iter()
        .any(|s| domain_matches_suffix(&norm, s))
}

/// Default pure-ad domain blocklist for Layer B (contains ONLY pure ad/tracker domains, never shared domains).
pub const DEFAULT_DNS_AD_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "scorecardresearch.com",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "adnxs.com",
    "adsrvr.org",
    "pubmatic.com",
    "rubiconproject.com",
    "casalemedia.com",
    "moatads.com",
    "serving-sys.com",
    "zedo.com",
    "smartadserver.com",
    "3lift.com",
    "bidswitch.net",
    "sharethrough.com",
    "admicro.vn",
    "popads.net",
    "googleadservices.com",
];

// ============================================================================
// Pure Decision Layer (OS-agnostic, zero network — L11 Tier 1)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DnsDecision {
    /// Domain matched the pure-ad DNS blocklist and is neither protected nor excepted.
    Block,
    /// Domain explicitly matched an `@@` exception rule or user domain whitelist.
    AllowException,
    /// Domain (or an ancestor) is in D13's hardcoded never-block list; cannot be blocked.
    ProtectedNeverBlock,
    /// Domain is not blocked; forward normally to upstream snapshot DNS.
    Forward,
}

impl DnsDecision {
    pub fn is_blocked(self) -> bool {
        matches!(self, Self::Block)
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Block => "BLOCK",
            Self::AllowException => "ALLOW(@@)",
            Self::ProtectedNeverBlock => "ALLOW(D13_GUARD)",
            Self::Forward => "ALLOW(FORWARD)",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DnsPolicyStats {
    pub blocked_domains_loaded: usize,
    pub exception_domains_loaded: usize,
    pub skipped_protected_count: usize,
    pub skipped_path_or_non_dns_count: usize,
    pub skipped_malformed_count: usize,
}

/// Deterministic DNS blocklist + exception policy evaluated before and alongside `BlocklistZoneHandler`.
#[derive(Debug, Clone)]
pub struct DnsBlocklistPolicy {
    blocked: HashSet<String>,
    exceptions: HashSet<String>,
    stats: DnsPolicyStats,
}

impl DnsBlocklistPolicy {
    /// Builds the default Layer B policy from `DEFAULT_DNS_AD_DOMAINS` + optional user whitelist.
    pub fn with_defaults(whitelist: &[String]) -> Self {
        let mut text = String::new();
        for d in DEFAULT_DNS_AD_DOMAINS {
            text.push_str(d);
            text.push('\n');
        }
        Self::from_filter_text(&text, whitelist)
    }

    /// Parses ABP domain rules (`||domain^`), exceptions (`@@||domain^`), hosts lines (`0.0.0.0 domain`),
    /// wildcard lines (`*.domain`), and plain domain lines without panicking on hostile syntax.
    pub fn from_filter_text(filter_text: &str, whitelist: &[String]) -> Self {
        let mut raw_blocked = HashSet::new();
        let mut exceptions = HashSet::new();
        let mut stats = DnsPolicyStats::default();

        for w in whitelist {
            if let Some(norm) = normalize_dns_domain(w) {
                exceptions.insert(norm);
            }
        }

        for raw_line in filter_text.lines() {
            let line = raw_line.trim();
            if line.is_empty()
                || line.starts_with('!')
                || line.starts_with('#')
                || (line.starts_with('[') && line.ends_with(']'))
            {
                continue;
            }
            if line.contains('\0') {
                stats.skipped_malformed_count += 1;
                continue;
            }
            // Skip cosmetic rules (`##`, `#@#`, `#?#`) — handled by Layer A/D, not DNS.
            if line.contains("##") || line.contains("#@#") || line.contains("#?#") {
                stats.skipped_path_or_non_dns_count += 1;
                continue;
            }

            if let Some(rest) = line.strip_prefix("@@") {
                match parse_abp_or_plain_domain(rest) {
                    ParsedDomainRule::Domain(d) => {
                        exceptions.insert(d);
                    }
                    ParsedDomainRule::NonDnsPathRule => {
                        stats.skipped_path_or_non_dns_count += 1;
                    }
                    ParsedDomainRule::Malformed => {
                        stats.skipped_malformed_count += 1;
                    }
                }
                continue;
            }

            match parse_block_line(line) {
                ParsedDomainRule::Domain(d) => {
                    if is_hardcoded_never_block(&d) {
                        stats.skipped_protected_count += 1;
                    } else {
                        raw_blocked.insert(d);
                    }
                }
                ParsedDomainRule::NonDnsPathRule => {
                    stats.skipped_path_or_non_dns_count += 1;
                }
                ParsedDomainRule::Malformed => {
                    stats.skipped_malformed_count += 1;
                }
            }
        }

        // Remove any blocked entry directly covered by an exception BEFORE loading into hickory.
        raw_blocked.retain(|d| !matches_domain_set(d, &exceptions));

        stats.blocked_domains_loaded = raw_blocked.len();
        stats.exception_domains_loaded = exceptions.len();

        Self {
            blocked: raw_blocked,
            exceptions,
            stats,
        }
    }

    /// Combines default pure-ad domains with extra custom filter text (e.g., user overrides / `@@` rules).
    pub fn with_defaults_and_extra(extra_text: &str, whitelist: &[String]) -> Self {
        let mut combined = String::new();
        for d in DEFAULT_DNS_AD_DOMAINS {
            combined.push_str(d);
            combined.push('\n');
        }
        combined.push_str(extra_text);
        combined.push('\n');
        Self::from_filter_text(&combined, whitelist)
    }

    /// Deterministic domain decision (L11 Tier 1 — no network I/O).
    /// Order of precedence:
    /// 1. D13 hardcoded never-block (+ `bypass_mitm_default.json`)
    /// 2. `@@` exception / user whitelist
    /// 3. Blocklist match (exact or parent-domain wildcard)
    /// 4. Forward
    pub fn should_block(&self, domain: &str) -> DnsDecision {
        let Some(norm) = normalize_dns_domain(domain) else {
            return DnsDecision::Forward;
        };
        if is_hardcoded_never_block(&norm) {
            return DnsDecision::ProtectedNeverBlock;
        }
        if matches_domain_set(&norm, &self.exceptions) {
            return DnsDecision::AllowException;
        }
        if matches_domain_set(&norm, &self.blocked) {
            return DnsDecision::Block;
        }
        DnsDecision::Forward
    }

    pub fn stats(&self) -> &DnsPolicyStats {
        &self.stats
    }

    /// Exports pre-filtered blocklist text compatible with `hickory_server::store::blocklist::BlocklistZoneHandler::add`.
    /// Under D8.2 Option 2, each domain is emitted as a single exact line (`domain.`) and
    /// `DriveShiftBlocklistGuardHandler` performs parent-domain suffix walking during lookup,
    /// halving `BlocklistZoneHandler` memory while preserving exact subdomain blocking.
    pub fn to_hickory_blocklist_text(&self) -> String {
        let mut domains: Vec<&String> = self.blocked.iter().collect();
        domains.sort();
        let mut raw = String::with_capacity(domains.len() * 24);
        for d in domains {
            raw.push_str(d);
            raw.push_str(".\n");
        }
        let (filtered, _excluded) = filter_hickory_blocklist_lines(&raw, &self.exceptions);
        filtered
    }
}

/// P0.3 List-Generation Exclusion Filter for `hickory-server 0.26.4` (`BlocklistZoneHandler`).
///
/// Because `hickory-server 0.26.4` `src/store/blocklist.rs:46-51` explicitly leaves exclusion lists
/// as `TODO: Add support for an exclusion list`, DriveShift strips every entry matching `allow_domains`
/// (exact OR subdomain: allowing `"example.com"` removes `"example.com"`, `"*.example.com"`,
/// `"0.0.0.0 a.b.example.com"`, and `"*.a.b.example.com"`) AND every D13 protected domain BEFORE
/// feeding the blocklist text into `BlocklistZoneHandler::add`.
///
/// Returns `(filtered_text, excluded_entry_count)`.
pub fn filter_hickory_blocklist_lines(
    raw_entries: &str,
    allow_domains: &HashSet<String>,
) -> (String, usize) {
    let normalized_allow: HashSet<String> = allow_domains
        .iter()
        .filter_map(|d| normalize_dns_domain(d.trim().trim_start_matches("*.")))
        .collect();

    let mut out = String::with_capacity(raw_entries.len());
    let mut excluded_count = 0usize;

    for raw_line in raw_entries.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let without_comment = trimmed.split('#').next().unwrap_or("").trim();
        if without_comment.is_empty() {
            continue;
        }

        // Extract domain token from plain (`domain`), wildcard (`*.domain`), or hosts (`0.0.0.0 domain`).
        let token = match without_comment.split_once(char::is_whitespace) {
            Some((prefix, rest))
                if matches!(prefix.trim(), "0.0.0.0" | "127.0.0.1" | "::" | "::1") =>
            {
                rest.trim()
            }
            Some(_) => continue, // Invalid multi-token line skipped safely
            None => without_comment,
        };

        let bare = token.trim_start_matches("*.").trim_end_matches('.');
        let Some(norm) = normalize_dns_domain(bare) else {
            continue;
        };

        if list_gen::is_forbidden_dns_block_domain(&norm)
            || matches_domain_set(&norm, &normalized_allow)
        {
            excluded_count += 1;
            continue;
        }

        out.push_str(without_comment);
        out.push('\n');
    }

    (out, excluded_count)
}

enum ParsedDomainRule {
    Domain(String),
    NonDnsPathRule,
    Malformed,
}

fn parse_block_line(line: &str) -> ParsedDomainRule {
    // Strip trailing inline `#` comment (hosts format)
    let without_comment = line.split('#').next().unwrap_or("").trim();
    if without_comment.is_empty() {
        return ParsedDomainRule::Malformed;
    }

    // Hosts format: `0.0.0.0 example.com` or `127.0.0.1 example.com` or `:: example.com`
    let mut parts = without_comment.split_whitespace();
    if let (Some(first), Some(second)) = (parts.next(), parts.next()) {
        if matches!(first, "0.0.0.0" | "127.0.0.1" | "::" | "::1") && parts.next().is_none() {
            return match normalize_dns_domain(second) {
                Some(d) => ParsedDomainRule::Domain(d),
                None => ParsedDomainRule::Malformed,
            };
        }
        return ParsedDomainRule::Malformed;
    }

    parse_abp_or_plain_domain(without_comment)
}

fn parse_abp_or_plain_domain(raw: &str) -> ParsedDomainRule {
    let s = raw.trim();
    if s.is_empty() {
        return ParsedDomainRule::Malformed;
    }
    // Regex rules `/.../` are not pure domain rules for DNS.
    if s.starts_with('/') {
        return ParsedDomainRule::Malformed;
    }

    // Strip optional `$options` suffix (reject if `$` leaves empty body or unsupported regex).
    let (body, _opts) = match s.split_once('$') {
        Some((b, o)) => {
            if o.trim().is_empty() {
                return ParsedDomainRule::Malformed;
            }
            (b.trim(), Some(o.trim()))
        }
        None => (s, None),
    };

    if let Some(after_pipes) = body.strip_prefix("||") {
        // Pure domain ABP rule looks like `||example.com^` or `||example.com` (NO `/` path!).
        if after_pipes.contains('/') || after_pipes.contains('?') || after_pipes.contains('*') {
            return ParsedDomainRule::NonDnsPathRule;
        }
        let cleaned = after_pipes.trim_end_matches('^').trim_end_matches('|');
        return match normalize_dns_domain(cleaned) {
            Some(d) => ParsedDomainRule::Domain(d),
            None => ParsedDomainRule::Malformed,
        };
    }

    // Reject URL path rules (`example.com/ads.js`) so we never over-block entire domains.
    if body.contains('/') || body.contains('?') {
        return ParsedDomainRule::NonDnsPathRule;
    }

    let cleaned = body.trim_start_matches("*.").trim_end_matches('^');
    match normalize_dns_domain(cleaned) {
        Some(d) => ParsedDomainRule::Domain(d),
        None => ParsedDomainRule::Malformed,
    }
}

pub fn normalize_dns_domain(raw: &str) -> Option<String> {
    let s = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if s.is_empty() || s.len() > 253 || !s.contains('.') {
        return None;
    }
    for label in s.split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return None;
        }
        if !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return None;
        }
    }
    Some(s)
}

fn domain_matches_suffix(domain: &str, suffix: &str) -> bool {
    if domain == suffix {
        return true;
    }
    domain.len() > suffix.len()
        && domain.ends_with(suffix)
        && domain.as_bytes()[domain.len() - suffix.len() - 1] == b'.'
}

fn matches_domain_set(domain: &str, set: &HashSet<String>) -> bool {
    if set.is_empty() {
        return false;
    }
    let mut cur = domain;
    loop {
        if set.contains(cur) {
            return true;
        }
        match cur.split_once('.') {
            Some((_, parent)) if parent.contains('.') => cur = parent,
            _ => return false,
        }
    }
}

// ============================================================================
// Upstream Sanitization (D8: NEVER forward to loopback or system DNS)
// ============================================================================

/// Filters raw DNS IP strings to retain ONLY routable non-loopback upstream servers.
/// Falls back to `["1.1.1.1", "8.8.8.8"]` if empty (D8).
pub fn sanitize_upstream_ips(raw_ips: &[String]) -> Vec<IpAddr> {
    let mut out = Vec::new();
    for raw in raw_ips {
        let trimmed = raw.trim();
        let Ok(ip) = trimmed.parse::<IpAddr>() else {
            continue;
        };
        if !is_usable_upstream_ip(ip) {
            continue;
        }
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    if out.is_empty() {
        out.push(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)));
        out.push(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)));
    }
    out
}

fn is_usable_upstream_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !v4.is_loopback() && !v4.is_unspecified() && !v4.is_broadcast() && !v4.is_multicast()
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() {
                return false;
            }
            if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                return is_usable_upstream_ip(IpAddr::V4(mapped_v4));
            }
            let segs = v6.segments();
            // Reject Windows auto site-local placeholder DNS fec0:0:0:ffff::*
            !(segs[0] == 0xfec0 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0xffff)
        }
    }
}

// ============================================================================
// Hickory-Server 0.26.4 ZoneHandler Wrapper (`BlocklistZoneHandler` + Guard)
// ============================================================================

/// Thin `ZoneHandler` wrapper around `hickory_server::store::blocklist::BlocklistZoneHandler`.
///
/// Architecture (P0.7-CONT / D8.1 + 2.2):
/// 1. Holds ONLY `BlocklistZoneHandler` + tiny `exceptions: HashSet<String>` (`@@` / user whitelist) —
///    NO duplicate 97k-entry `DnsBlocklistPolicy.blocked` `HashSet<String>` retained in RAM!
/// 2. Enforces live toggle (`AtomicBool`), D13 + `FORBIDDEN_DNS_GUARD_DOMAINS` guard (when `enforce_guard=true`),
///    and `exceptions` STRICTLY BEFORE delegating to `BlocklistZoneHandler::lookup`.
/// 3. For non-A/AAAA record types (`HTTPS`=65, `SVCB`=64, `TXT`, `CNAME`, `MX`), converts blocked
///    answers into clean `AuthLookup::Empty` (NOERROR + ANCOUNT=0 = NODATA).
/// 4. Records blocked domain counts into `DomainStatsTracker`.
pub struct DriveShiftBlocklistGuardHandler {
    inner: BlocklistZoneHandler,
    exceptions: HashSet<String>,
    enforce_guard: bool,
    enabled: Arc<AtomicBool>,
    stats: Arc<DomainStatsTracker>,
    log_queries: Arc<AtomicBool>,
}

impl DriveShiftBlocklistGuardHandler {
    pub fn new(
        policy: Arc<DnsBlocklistPolicy>,
        enabled: Arc<AtomicBool>,
        stats: Arc<DomainStatsTracker>,
    ) -> Result<Self> {
        Self::new_with_logging(policy, enabled, stats, Arc::new(AtomicBool::new(false)))
    }

    pub fn new_with_logging(
        policy: Arc<DnsBlocklistPolicy>,
        enabled: Arc<AtomicBool>,
        stats: Arc<DomainStatsTracker>,
        log_queries: Arc<AtomicBool>,
    ) -> Result<Self> {
        let sanitized = policy.to_hickory_blocklist_text();
        let exceptions = policy.exceptions.clone();
        // Drop `policy` immediately after extracting sanitized text & tiny exceptions set!
        Self::from_blocklist_text_with_options(
            &sanitized,
            exceptions,
            true,
            false, // already sanitized by `to_hickory_blocklist_text`
            enabled,
            stats,
            log_queries,
        )
    }

    /// Constructs `DriveShiftBlocklistGuardHandler` directly from pre-generated blocklist text
    /// (`H.` 1 line per host per D8.2 Option 2) WITHOUT allocating any duplicate
    /// `DnsBlocklistPolicy.blocked` HashSet. Subdomains are matched via parent-domain suffix walk
    /// inside `lookup()` with `wildcard_match = false` on `BlocklistZoneHandler`.
    ///
    /// - `enforce_guard`: enables lookup-time D13 / `is_forbidden_dns_block_domain` guard (C21 test).
    /// - `filter_on_load`: when `true`, strips guarded/excepted entries before `BlocklistZoneHandler::add`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_blocklist_text_with_options(
        raw_blocklist_text: &str,
        exceptions: HashSet<String>,
        enforce_guard: bool,
        filter_on_load: bool,
        enabled: Arc<AtomicBool>,
        stats: Arc<DomainStatsTracker>,
        log_queries: Arc<AtomicBool>,
    ) -> Result<Self> {
        let cfg = BlocklistConfig {
            wildcard_match: false,
            min_wildcard_depth: 2,
            lists: Vec::new(),
            sinkhole_ipv4: Some(Ipv4Addr::UNSPECIFIED), // 0.0.0.0
            sinkhole_ipv6: Some(Ipv6Addr::UNSPECIFIED), // ::
            block_message: None,
            ttl: 60,
            consult_action: BlocklistConsultAction::Disabled,
            log_clients: false,
        };
        let mut inner = BlocklistZoneHandler::try_from_config(Name::root(), cfg, None)
            .map_err(|e| DriveShiftError::Other(format!("BlocklistZoneHandler init failed: {e}")))?;

        let clean = raw_blocklist_text.trim_start_matches('\u{feff}');
        if filter_on_load {
            let (filtered, _excluded) = filter_hickory_blocklist_lines(clean, &exceptions);
            inner
                .add(Cursor::new(filtered.as_bytes()))
                .map_err(|e| DriveShiftError::Other(format!("BlocklistZoneHandler add failed: {e}")))?;
        } else {
            inner
                .add(Cursor::new(clean.as_bytes()))
                .map_err(|e| DriveShiftError::Other(format!("BlocklistZoneHandler add failed: {e}")))?;
        }

        Ok(Self {
            inner,
            exceptions,
            enforce_guard,
            enabled,
            stats,
            log_queries,
        })
    }

    /// Real runtime `BlocklistZoneHandler::entry_count()` (`.len()` of internal HashMap, L18).
    pub fn hickory_entry_count(&self) -> usize {
        self.inner.entry_count()
    }

    /// Forges a sinkhole DNS response whose answer RR owner name strictly equals the originally
    /// queried `orig_name` (crucial for D8.2 Option 2 parent-walk matches so Windows DNS client
    /// accepts the answer for subdomains like `x.ad.foo.com.`).
    fn build_sinkhole_auth_lookup(orig_name: Name, rtype: RecordType) -> AuthLookup {
        const SINKHOLE_TTL: u32 = 60;
        let record = match rtype {
            RecordType::A => Record::from_rdata(
                orig_name.clone(),
                SINKHOLE_TTL,
                RData::A(A(Ipv4Addr::UNSPECIFIED)),
            ),
            RecordType::AAAA => Record::from_rdata(
                orig_name.clone(),
                SINKHOLE_TTL,
                RData::AAAA(AAAA(Ipv6Addr::UNSPECIFIED)),
            ),
            // P0.4.4: Non-A/AAAA queries (HTTPS=65, SVCB=64, TXT, CNAME, MX) return clean NODATA.
            _ => return AuthLookup::Empty,
        };
        AuthLookup::from(Lookup::new_with_deadline(
            Query::query(orig_name, rtype),
            vec![record],
            Instant::now() + Duration::from_secs(u64::from(SINKHOLE_TTL)),
        ))
    }
}

#[async_trait::async_trait]
impl ZoneHandler for DriveShiftBlocklistGuardHandler {
    fn zone_type(&self) -> ZoneType {
        self.inner.zone_type()
    }

    fn axfr_policy(&self) -> AxfrPolicy {
        self.inner.axfr_policy()
    }

    fn origin(&self) -> &LowerName {
        self.inner.origin()
    }

    async fn lookup(
        &self,
        name: &LowerName,
        rtype: RecordType,
        request_info: Option<&RequestInfo<'_>>,
        lookup_options: LookupOptions,
    ) -> LookupControlFlow<AuthLookup> {
        let client_str = request_info
            .map(|i| i.src.to_string())
            .unwrap_or_else(|| "direct".into());
        let qname = name.to_string();

        if !self.enabled.load(Ordering::Relaxed) {
            if self.log_queries.load(Ordering::Relaxed) {
                println!(
                    "[{}] [DNS-SINKHOLE] client={client_str} qname={qname} qtype={rtype} decision=DISABLED response=FORWARD",
                    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                );
            }
            return LookupControlFlow::Skip;
        }

        if let Some(norm) = normalize_dns_domain(&qname) {
            if self.enforce_guard && list_gen::is_forbidden_dns_block_domain(&norm) {
                if self.log_queries.load(Ordering::Relaxed) {
                    println!(
                        "[{}] [DNS-SINKHOLE] client={client_str} qname={qname} qtype={rtype} decision=ALLOW(D13_GUARD) response=FORWARD",
                        Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                    );
                }
                return LookupControlFlow::Skip;
            }
            if matches_domain_set(&norm, &self.exceptions) {
                if self.log_queries.load(Ordering::Relaxed) {
                    println!(
                        "[{}] [DNS-SINKHOLE] client={client_str} qname={qname} qtype={rtype} decision=ALLOW(@@) response=FORWARD",
                        Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                    );
                }
                return LookupControlFlow::Skip;
            }
        }

        // D8.2 Option 2: Exact lookup first, then walk parent suffixes down to 2 labels (`a.b.c.` -> `b.c.`).
        // Never checks single-label TLDs (`labels >= 2`), never mutates the queried name in the forged Answer RR.
        let mut flow = self
            .inner
            .lookup(name, rtype, request_info, lookup_options)
            .await;

        if matches!(flow, LookupControlFlow::Skip) {
            let orig_name = Name::from(name);
            let total_labels = orig_name.num_labels();
            if total_labels >= 3 {
                for parent_labels in (2..total_labels).rev() {
                    let parent = LowerName::from(orig_name.trim_to(parent_labels as usize));
                    if self.enforce_guard {
                        if let Some(p_norm) = normalize_dns_domain(&parent.to_string()) {
                            if list_gen::is_forbidden_dns_block_domain(&p_norm) {
                                continue;
                            }
                        }
                    }
                    let parent_flow = self
                        .inner
                        .lookup(&parent, rtype, request_info, lookup_options)
                        .await;
                    if matches!(parent_flow, LookupControlFlow::Break(Ok(_))) {
                        flow = LookupControlFlow::Break(Ok(Self::build_sinkhole_auth_lookup(
                            orig_name, rtype,
                        )));
                        break;
                    }
                }
            }
        }

        if matches!(flow, LookupControlFlow::Break(Ok(_))) {
            self.stats
                .record_block(&qname, AntiAdsLayer::Dns, "dns_sinkhole");
            let forged_label = match rtype {
                RecordType::A => "0.0.0.0",
                RecordType::AAAA => "::",
                _ => "NODATA(NOERROR)",
            };
            if self.log_queries.load(Ordering::Relaxed) {
                println!(
                    "[{}] [DNS-SINKHOLE] client={client_str} qname={qname} qtype={rtype} decision=BLOCK response={forged_label}",
                    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                );
            }
            // P0.4.4: Keep A -> 0.0.0.0 and AAAA -> :: from BlocklistZoneHandler; return clean
            // NOERROR + empty answers (NODATA) for ALL other query types (HTTPS=65, SVCB=64, TXT,
            // CNAME, MX).
            if !matches!(rtype, RecordType::A | RecordType::AAAA) {
                return LookupControlFlow::Break(Ok(AuthLookup::Empty));
            }
        } else if self.log_queries.load(Ordering::Relaxed) {
            println!(
                "[{}] [DNS-SINKHOLE] client={client_str} qname={qname} qtype={rtype} decision=ALLOW(FORWARD) response=FORWARD",
                Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            );
        }

        flow
    }

    async fn search(
        &self,
        request: &Request,
        lookup_options: LookupOptions,
    ) -> (LookupControlFlow<AuthLookup>, Option<TSigResponseContext>) {
        let request_info = match request.request_info() {
            Ok(info) => info,
            Err(e) => return (LookupControlFlow::Break(Err(e)), None),
        };
        (
            self.lookup(
                request_info.query.name(),
                request_info.query.query_type(),
                Some(&request_info),
                lookup_options,
            )
            .await,
            None,
        )
    }

    async fn zone_transfer(
        &self,
        _request: &Request,
        _lookup_options: LookupOptions,
        _now: u64,
    ) -> Option<(
        std::result::Result<ZoneTransfer, LookupError>,
        Option<TSigResponseContext>,
    )> {
        None
    }

    async fn nsec_records(
        &self,
        name: &LowerName,
        lookup_options: LookupOptions,
    ) -> LookupControlFlow<AuthLookup> {
        self.inner.nsec_records(name, lookup_options).await
    }

    fn metrics_label(&self) -> &'static str {
        "driveshift_blocklist_guard"
    }
}

/// Builds the chained `Catalog` (`[DriveShiftBlocklistGuardHandler, ForwardZoneHandler]`)
/// with explicit non-loopback upstream servers only (D8).
pub fn build_sinkhole_catalog(
    policy: Arc<DnsBlocklistPolicy>,
    enabled: Arc<AtomicBool>,
    stats: Arc<DomainStatsTracker>,
    upstream_ips: &[IpAddr],
) -> Result<(Catalog, usize)> {
    build_sinkhole_catalog_with_logging(
        policy,
        enabled,
        stats,
        upstream_ips,
        Arc::new(AtomicBool::new(false)),
    )
}

pub fn build_sinkhole_catalog_with_logging(
    policy: Arc<DnsBlocklistPolicy>,
    enabled: Arc<AtomicBool>,
    stats: Arc<DomainStatsTracker>,
    upstream_ips: &[IpAddr],
    log_queries: Arc<AtomicBool>,
) -> Result<(Catalog, usize)> {
    let guard_handler =
        DriveShiftBlocklistGuardHandler::new_with_logging(policy, enabled, stats, log_queries)?;
    build_sinkhole_catalog_from_guard(guard_handler, upstream_ips)
}

/// Builds the chained `Catalog` directly from pre-generated D8.1 blocklist text (`H.` + `*.H.`)
/// WITHOUT constructing any duplicate `DnsBlocklistPolicy.blocked` `HashSet<String>` (2.2 / D8.2).
pub fn build_sinkhole_catalog_from_blocklist_text(
    raw_blocklist_text: &str,
    whitelist: &[String],
    enabled: Arc<AtomicBool>,
    stats: Arc<DomainStatsTracker>,
    upstream_ips: &[IpAddr],
    log_queries: Arc<AtomicBool>,
) -> Result<(Catalog, usize)> {
    let exceptions: HashSet<String> = whitelist
        .iter()
        .filter_map(|w| normalize_dns_domain(w))
        .collect();
    let guard_handler = DriveShiftBlocklistGuardHandler::from_blocklist_text_with_options(
        raw_blocklist_text,
        exceptions,
        true,
        true,
        enabled,
        stats,
        log_queries,
    )?;
    build_sinkhole_catalog_from_guard(guard_handler, upstream_ips)
}

fn build_sinkhole_catalog_from_guard(
    guard_handler: DriveShiftBlocklistGuardHandler,
    upstream_ips: &[IpAddr],
) -> Result<(Catalog, usize)> {
    let entry_count = guard_handler.hickory_entry_count();

    let effective_upstreams = if upstream_ips.is_empty() {
        vec![
            IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
            IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        ]
    } else {
        upstream_ips.to_vec()
    };

    let name_servers: Vec<NameServerConfig> = effective_upstreams
        .iter()
        .map(|&ip| {
            NameServerConfig::new(
                ip,
                true,
                vec![ConnectionConfig::udp(), ConnectionConfig::tcp()],
            )
        })
        .collect();

    let mut opts = ResolverOpts::default();
    opts.timeout = Duration::from_secs(3);
    opts.attempts = 2;
    opts.use_hosts_file = ResolveHosts::Never;
    // Prevent Windows Firewall prompts on random source ports (`hickory-resolver/src/config.rs:611-614`).
    opts.os_port_selection = true;
    opts.preserve_intermediates = true;

    let forwarder = ForwardZoneHandler::builder_tokio(ForwardConfig {
        name_servers,
        options: Some(opts),
    })
    .with_origin(Name::root())
    .build()
    .map_err(|e| DriveShiftError::Other(format!("ForwardZoneHandler build failed: {e}")))?;

    let mut catalog = Catalog::new();
    catalog.upsert(
        LowerName::from(Name::root()),
        vec![Arc::new(guard_handler), Arc::new(forwarder)],
    );

    Ok((catalog, entry_count))
}

// ============================================================================
// Live Loopback DNS Sinkhole Server (UDP + TCP, Dual-Stack IPv4 + IPv6)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum DnsLayerState {
    Disabled,
    Running {
        listen_addr: String,
        listen_port: u16,
        ipv6_bound: bool,
        upstream: Vec<String>,
        doh_warning: Option<String>,
    },
    Degraded {
        reason: String,
        listen_port: Option<u16>,
        manual_command: Option<String>,
    },
}

impl DnsLayerState {
    pub fn to_layer_health(&self) -> LayerHealth {
        match self {
            Self::Disabled => LayerHealth {
                layer: AntiAdsLayer::Dns,
                enabled: false,
                status: LayerStatus::Disabled,
                reason: None,
            },
            Self::Running {
                doh_warning: Some(warn_msg),
                ..
            } => LayerHealth {
                layer: AntiAdsLayer::Dns,
                enabled: true,
                status: LayerStatus::Degraded,
                reason: Some(warn_msg.clone()),
            },
            Self::Running {
                doh_warning: None, ..
            } => LayerHealth {
                layer: AntiAdsLayer::Dns,
                enabled: true,
                status: LayerStatus::Active,
                reason: None,
            },
            Self::Degraded { reason, .. } => LayerHealth {
                layer: AntiAdsLayer::Dns,
                enabled: true,
                status: LayerStatus::Degraded,
                reason: Some(reason.clone()),
            },
        }
    }
}

/// Running `hickory-server 0.26.4` loopback DNS sinkhole handle.
pub struct DnsSinkholeServer {
    bound_ipv4: SocketAddr,
    bound_ipv6: Option<SocketAddr>,
    port_53_fallback_used: bool,
    hickory_entries: usize,
    upstream_ips: Vec<IpAddr>,
    enabled: Arc<AtomicBool>,
    log_queries: Arc<AtomicBool>,
    stats: Arc<DomainStatsTracker>,
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl DnsSinkholeServer {
    /// Starts the loopback DNS sinkhole.
    /// Per D7: attempts `preferred_port` (default 53) first; if occupied and `fallback_port` is provided
    /// (default 53535), binds `fallback_port` and sets `port_53_fallback_used = true`.
    pub async fn start(
        bind_ipv4: Ipv4Addr,
        preferred_port: u16,
        fallback_port: Option<u16>,
        bind_ipv6: bool,
        policy: Arc<DnsBlocklistPolicy>,
        upstream_ips: Vec<IpAddr>,
        stats: Arc<DomainStatsTracker>,
    ) -> Result<Self> {
        Self::start_with_logging(
            bind_ipv4,
            preferred_port,
            fallback_port,
            bind_ipv6,
            policy,
            upstream_ips,
            stats,
            false,
        )
        .await
    }

    /// Starts the loopback DNS sinkhole directly from pre-generated D8.1 blocklist text
    /// (`H.` + `*.H.`) WITHOUT allocating any duplicate `DnsBlocklistPolicy.blocked` `HashSet<String>`!
    #[allow(clippy::too_many_arguments)]
    pub async fn start_from_blocklist_text(
        bind_ipv4: Ipv4Addr,
        preferred_port: u16,
        fallback_port: Option<u16>,
        bind_ipv6: bool,
        raw_blocklist_text: &str,
        whitelist: &[String],
        upstream_ips: Vec<IpAddr>,
        stats: Arc<DomainStatsTracker>,
        enable_query_log: bool,
    ) -> Result<Self> {
        let enabled = Arc::new(AtomicBool::new(true));
        let log_queries = Arc::new(AtomicBool::new(enable_query_log));
        let (catalog, hickory_entries) = build_sinkhole_catalog_from_blocklist_text(
            raw_blocklist_text,
            whitelist,
            Arc::clone(&enabled),
            Arc::clone(&stats),
            &upstream_ips,
            Arc::clone(&log_queries),
        )?;
        Self::bind_and_spawn_catalog(
            bind_ipv4,
            preferred_port,
            fallback_port,
            bind_ipv6,
            catalog,
            hickory_entries,
            upstream_ips,
            enabled,
            log_queries,
            stats,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_with_logging(
        bind_ipv4: Ipv4Addr,
        preferred_port: u16,
        fallback_port: Option<u16>,
        bind_ipv6: bool,
        policy: Arc<DnsBlocklistPolicy>,
        upstream_ips: Vec<IpAddr>,
        stats: Arc<DomainStatsTracker>,
        enable_query_log: bool,
    ) -> Result<Self> {
        let enabled = Arc::new(AtomicBool::new(true));
        let log_queries = Arc::new(AtomicBool::new(enable_query_log));
        let (catalog, hickory_entries) = build_sinkhole_catalog_with_logging(
            Arc::clone(&policy),
            Arc::clone(&enabled),
            Arc::clone(&stats),
            &upstream_ips,
            Arc::clone(&log_queries),
        )?;
        Self::bind_and_spawn_catalog(
            bind_ipv4,
            preferred_port,
            fallback_port,
            bind_ipv6,
            catalog,
            hickory_entries,
            upstream_ips,
            enabled,
            log_queries,
            stats,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn bind_and_spawn_catalog(
        bind_ipv4: Ipv4Addr,
        preferred_port: u16,
        fallback_port: Option<u16>,
        bind_ipv6: bool,
        catalog: Catalog,
        hickory_entries: usize,
        upstream_ips: Vec<IpAddr>,
        enabled: Arc<AtomicBool>,
        log_queries: Arc<AtomicBool>,
        stats: Arc<DomainStatsTracker>,
    ) -> Result<Self> {

        let (udp_v4, port_53_fallback_used) =
            match UdpSocket::bind(SocketAddr::new(IpAddr::V4(bind_ipv4), preferred_port)).await {
                Ok(sock) => (sock, false),
                Err(primary_err) => {
                    if let Some(fb) = fallback_port {
                        warn!(
                            "Port {preferred_port} unavailable on {bind_ipv4} ({primary_err}); falling back to port {fb}"
                        );
                        let sock = UdpSocket::bind(SocketAddr::new(IpAddr::V4(bind_ipv4), fb))
                            .await
                            .map_err(|fb_err| {
                                DriveShiftError::Other(format!(
                                    "Failed to bind DNS UDP on {bind_ipv4}:{preferred_port} ({primary_err}) and fallback :{fb} ({fb_err})"
                                ))
                            })?;
                        (sock, true)
                    } else {
                        return Err(DriveShiftError::Other(format!(
                            "Failed to bind DNS UDP on {bind_ipv4}:{preferred_port}: {primary_err}"
                        )));
                    }
                }
            };

        let bound_ipv4 = udp_v4
            .local_addr()
            .map_err(|e| DriveShiftError::Other(format!("local_addr failed: {e}")))?;
        let bound_port = bound_ipv4.port();

        let mut server = Server::new(catalog);
        server.register_socket(udp_v4);

        if let Ok(tcp_v4) =
            TcpListener::bind(SocketAddr::new(IpAddr::V4(bind_ipv4), bound_port)).await
        {
            server.register_listener(tcp_v4, Duration::from_secs(5), 1024);
        }

        let mut bound_ipv6 = None;
        if bind_ipv6 {
            let v6_addr = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), bound_port);
            if let Ok(udp_v6) = UdpSocket::bind(v6_addr).await {
                if let Ok(local) = udp_v6.local_addr() {
                    bound_ipv6 = Some(local);
                }
                server.register_socket(udp_v6);
                if let Ok(tcp_v6) = TcpListener::bind(v6_addr).await {
                    server.register_listener(tcp_v6, Duration::from_secs(5), 1024);
                }
            }
        }

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            let token = server.shutdown_token().clone();
            let cancel_task = tokio::spawn(async move {
                let _ = shutdown_rx.await;
                token.cancel();
            });
            if let Err(e) = server.block_until_done().await {
                warn!("DNS sinkhole server terminated with error: {e}");
            }
            cancel_task.abort();
        });

        info!(
            "DriveShift DNS sinkhole listening on {} (ipv6={:?}, fallback={}, entries={})",
            bound_ipv4, bound_ipv6, port_53_fallback_used, hickory_entries
        );

        Ok(Self {
            bound_ipv4,
            bound_ipv6,
            port_53_fallback_used,
            hickory_entries,
            upstream_ips,
            enabled,
            log_queries,
            stats,
            shutdown_tx: Some(shutdown_tx),
            task: Some(task),
        })
    }

    pub fn set_query_logging(&self, on: bool) {
        self.log_queries.store(on, Ordering::Relaxed);
    }

    pub fn bound_ipv4(&self) -> SocketAddr {
        self.bound_ipv4
    }

    pub fn bound_ipv6(&self) -> Option<SocketAddr> {
        self.bound_ipv6
    }

    pub fn bound_port(&self) -> u16 {
        self.bound_ipv4.port()
    }

    pub fn port_53_fallback_used(&self) -> bool {
        self.port_53_fallback_used
    }

    pub fn hickory_entries(&self) -> usize {
        self.hickory_entries
    }

    pub fn upstream_ips(&self) -> &[IpAddr] {
        &self.upstream_ips
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn stats(&self) -> &Arc<DomainStatsTracker> {
        &self.stats
    }

    /// Gracefully stops the server and releases sockets.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.task.take() {
            let _ = tokio::time::timeout(Duration::from_secs(3), handle).await;
        }
    }
}

impl Drop for DnsSinkholeServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

/// Sends a real DNS query to a specific `target` socket address (used by watchdog & tests).
pub async fn query_dns_server_direct(
    target: SocketAddr,
    domain: &str,
    rtype: RecordType,
    timeout: Duration,
) -> std::result::Result<Vec<String>, String> {
    let mut conn = ConnectionConfig::udp();
    conn.port = target.port();
    let ns = NameServerConfig::new(target.ip(), true, vec![conn]);
    let cfg = ResolverConfig::from_parts(None, vec![], vec![ns]);
    let mut builder = Resolver::builder_with_config(cfg, TokioRuntimeProvider::default());
    builder.options_mut().timeout = timeout;
    builder.options_mut().attempts = 1;
    builder.options_mut().use_hosts_file = ResolveHosts::Never;
    builder.options_mut().os_port_selection = true;
    let resolver = builder
        .build()
        .map_err(|e| format!("probe resolver build failed: {e}"))?;

    match resolver.lookup(domain, rtype).await {
        Ok(lookup) => Ok(lookup
            .answers()
            .iter()
            .map(|r| r.data.to_string())
            .collect()),
        Err(e) => Err(e.to_string()),
    }
}

// ============================================================================
// Write-Ahead Log (`dns_pending.json`), RAII Drop Guard & System DNS Executor
// ============================================================================

/// Write-ahead log persisted to `%APPDATA%\DriveShift\antiads\dns_pending.json` BEFORE mutating DNS (D10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsPendingWal {
    pub schema_version: u32,
    pub adapter_name: String,
    pub ipv4_is_dhcp: bool,
    pub ipv4_servers: Vec<String>,
    pub ipv6_is_dhcp: bool,
    pub ipv6_servers: Vec<String>,
    pub target_ipv4: String,
    pub target_ipv6: String,
    pub pid: u32,
    pub created_at: String,
    pub dns_guard_doh_disabled_by_antiads: bool,
}

impl DnsPendingWal {
    pub fn from_snapshot(snapshot: &DnsAdapterSnapshot, pid: u32) -> Self {
        Self {
            schema_version: 1,
            adapter_name: snapshot.adapter_name.clone(),
            ipv4_is_dhcp: snapshot.ipv4_is_dhcp,
            ipv4_servers: snapshot.ipv4_servers.clone(),
            ipv6_is_dhcp: snapshot.ipv6_is_dhcp,
            ipv6_servers: snapshot.ipv6_servers.clone(),
            target_ipv4: "127.0.0.1".into(),
            target_ipv6: "::1".into(),
            pid,
            created_at: Utc::now().to_rfc3339(),
            dns_guard_doh_disabled_by_antiads: true,
        }
    }

    pub fn to_snapshot(&self) -> DnsAdapterSnapshot {
        DnsAdapterSnapshot {
            adapter_name: self.adapter_name.clone(),
            ipv4_is_dhcp: self.ipv4_is_dhcp,
            ipv4_servers: self.ipv4_servers.clone(),
            ipv6_is_dhcp: self.ipv6_is_dhcp,
            ipv6_servers: self.ipv6_servers.clone(),
            captured_at: self.created_at.clone(),
        }
    }
}

pub fn wal_path_for(state_root: &Path) -> PathBuf {
    state_root.join(DNS_PENDING_WAL_FILENAME)
}

pub fn write_wal_atomic(state_root: &Path, wal: &DnsPendingWal) -> Result<PathBuf> {
    fs::create_dir_all(state_root).map_err(|e| DriveShiftError::io(state_root, e))?;
    let path = wal_path_for(state_root);
    let mut bytes = serde_json::to_vec_pretty(wal)
        .map_err(|e| DriveShiftError::Other(format!("Serialize dns_pending.json failed: {e}")))?;
    bytes.push(b'\n');

    let tmp = state_root.join(format!(
        "{DNS_PENDING_WAL_FILENAME}.tmp_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    {
        let mut f = File::create(&tmp).map_err(|e| DriveShiftError::io(&tmp, e))?;
        f.write_all(&bytes)
            .map_err(|e| DriveShiftError::io(&tmp, e))?;
        f.sync_all().map_err(|e| DriveShiftError::io(&tmp, e))?;
    }
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| DriveShiftError::io(&path, e))?;
    Ok(path)
}

pub fn read_wal(state_root: &Path) -> Result<Option<DnsPendingWal>> {
    let path = wal_path_for(state_root);
    if !path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path).map_err(|e| DriveShiftError::io(&path, e))?;
    let clean = raw.trim_start_matches('\u{feff}');
    let wal: DnsPendingWal = serde_json::from_str(clean)
        .map_err(|e| DriveShiftError::Other(format!("Invalid dns_pending.json: {e}")))?;
    Ok(Some(wal))
}

pub fn remove_wal(state_root: &Path) -> Result<()> {
    let path = wal_path_for(state_root);
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| DriveShiftError::io(&path, e))?;
    }
    Ok(())
}

/// Generates the exact dual-stack `netsh` commands to apply Layer B on `adapter_name` (D9).
pub fn build_apply_netsh_commands(adapter_name: &str) -> Vec<String> {
    vec![
        format!("netsh interface ip set dns name=\"{adapter_name}\" static 127.0.0.1 primary"),
        format!("netsh interface ipv6 set dnsservers \"{adapter_name}\" static ::1 primary"),
    ]
}

/// Generates the exact dual-stack `netsh` commands to restore `snapshot` faithfully (DHCP vs ordered static, D10).
pub fn build_restore_netsh_commands(snapshot: &DnsAdapterSnapshot) -> Vec<String> {
    let mut cmds = Vec::new();
    let name = &snapshot.adapter_name;

    if snapshot.ipv4_is_dhcp || snapshot.ipv4_servers.is_empty() {
        cmds.push(format!(
            "netsh interface ip set dns name=\"{name}\" source=dhcp"
        ));
    } else {
        cmds.push(format!(
            "netsh interface ip set dns name=\"{name}\" static {} primary",
            snapshot.ipv4_servers[0]
        ));
        for (idx, ip) in snapshot.ipv4_servers.iter().skip(1).enumerate() {
            cmds.push(format!(
                "netsh interface ip add dns name=\"{name}\" {ip} index={}",
                idx + 2
            ));
        }
    }

    if snapshot.ipv6_is_dhcp || snapshot.ipv6_servers.is_empty() {
        cmds.push(format!(
            "netsh interface ipv6 set dnsservers \"{name}\" source=dhcp"
        ));
    } else {
        cmds.push(format!(
            "netsh interface ipv6 set dnsservers \"{name}\" static {} primary",
            snapshot.ipv6_servers[0]
        ));
        for (idx, ip) in snapshot.ipv6_servers.iter().skip(1).enumerate() {
            cmds.push(format!(
                "netsh interface ipv6 add dnsservers \"{name}\" {ip} index={}",
                idx + 2
            ));
        }
    }

    cmds
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsDryRunPlan {
    pub adapter_name: String,
    pub current_snapshot: DnsAdapterSnapshot,
    pub chosen_upstream: Vec<String>,
    pub port_53_available: bool,
    pub planned_listen_port: u16,
    pub apply_commands: Vec<String>,
    pub restore_commands: Vec<String>,
    pub already_pointing_to_loopback: bool,
    pub doh_report: DohBypassReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsApplyOutcome {
    Applied,
    AlreadyApplied,
    DegradedElevationRequired,
    DegradedError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsApplyReport {
    pub outcome: DnsApplyOutcome,
    pub message: String,
    pub adapter_name: String,
    pub netsh_invocations: usize,
    pub wal_path: String,
    pub upstream: Vec<String>,
    pub manual_commands: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsRestoreReport {
    pub restored: bool,
    pub already_clean: bool,
    pub adapter_name: Option<String>,
    pub message: String,
    pub commands: Vec<String>,
}

/// Execution error returned by `DnsSystemExecutor`.
#[derive(Debug, Clone)]
pub struct DnsExecError {
    pub needs_admin: bool,
    pub message: String,
}

/// Abstract OS DNS executor (real `WindowsNetshExecutor` in production, mockable in unit tests).
pub trait DnsSystemExecutor: Send + Sync {
    fn list_active_adapters(&self) -> Result<Vec<String>>;
    fn snapshot_adapter(&self, adapter_name: &str) -> Result<DnsAdapterSnapshot>;
    fn apply_loopback(&self, adapter_name: &str) -> std::result::Result<usize, DnsExecError>;
    fn restore_snapshot(
        &self,
        snapshot: &DnsAdapterSnapshot,
    ) -> std::result::Result<usize, DnsExecError>;
    fn flush_cache(&self);
    fn is_pid_alive(&self, pid: u32) -> bool;
}

/// RAII rollback guard (L12): guarantees any error or panic unwind mid-apply restores original DNS.
struct DnsRollbackGuard<'a, E: DnsSystemExecutor + ?Sized> {
    armed: bool,
    state_root: &'a Path,
    snapshot: &'a DnsAdapterSnapshot,
    executor: &'a E,
}

impl<'a, E: DnsSystemExecutor + ?Sized> DnsRollbackGuard<'a, E> {
    fn new(state_root: &'a Path, snapshot: &'a DnsAdapterSnapshot, executor: &'a E) -> Self {
        Self {
            armed: true,
            state_root,
            snapshot,
            executor,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl<E: DnsSystemExecutor + ?Sized> Drop for DnsRollbackGuard<'_, E> {
    fn drop(&mut self) {
        if self.armed {
            warn!(
                "DnsRollbackGuard triggered for adapter `{}` — restoring original DNS",
                self.snapshot.adapter_name
            );
            let _ = self.executor.restore_snapshot(self.snapshot);
            self.executor.flush_cache();
            let _ = remove_wal(self.state_root);
        }
    }
}

/// Returns `true` if `snapshot` already points strictly to `127.0.0.1` (IPv4) and `::1` (IPv6).
///
/// Windows 11 Build 26300 quirk verified on real hardware: when `netsh interface ipv6 show dnsservers`
/// runs from an unelevated (`asInvoker`) process, Windows prints `"DNS servers configured through DHCP: ::1"`
/// even though the elevated process configured `::1` statically (elevated `netsh` prints
/// `"Statically Configured DNS Servers: ::1"`). Because no DHCP/SLAAC router or WARP/VPN ever assigns
/// loopback `127.0.0.1` / `::1`, checking the actual live DNS server addresses is exact under BOTH
/// elevated and non-elevated tokens while still catching WARP (`127.0.2.2`), ISP DHCP, and IPv6 leaks.
pub fn is_snapshot_already_loopback(snapshot: &DnsAdapterSnapshot) -> bool {
    let v4_ok = !snapshot.ipv4_servers.is_empty()
        && snapshot.ipv4_servers.iter().all(|s| s == "127.0.0.1");
    let v6_ok = snapshot.ipv6_servers.is_empty()
        || snapshot.ipv6_servers.iter().all(|s| s == "::1");
    v4_ok && v6_ok
}

/// Applies Layer B loopback DNS (`127.0.0.1` + `::1`) with WAL (D10), RAII `Drop` rollback (L12),
/// and strict idempotency (L8: 2nd call returns `AlreadyApplied` with `netsh_invocations == 0`).
pub fn apply_dns_with_wal<E: DnsSystemExecutor + ?Sized>(
    state_root: &Path,
    adapter_name: &str,
    executor: &E,
) -> Result<DnsApplyReport> {
    let clean_adapter = crate::network_dns::validate_adapter_name(adapter_name)?;
    let live_snapshot = executor.snapshot_adapter(&clean_adapter)?;
    let wal_file = wal_path_for(state_root);
    let existing_wal = read_wal(state_root)?;

    // Idempotency check (L8): NEVER invoke netsh again or overwrite WAL with 127.0.0.1!
    if is_snapshot_already_loopback(&live_snapshot) {
        let upstream = existing_wal
            .as_ref()
            .map(|w| {
                sanitize_upstream_ips(&w.ipv4_servers)
                    .into_iter()
                    .map(|ip| ip.to_string())
                    .collect()
            })
            .unwrap_or_else(|| vec!["1.1.1.1".into(), "8.8.8.8".into()]);

        return Ok(DnsApplyReport {
            outcome: DnsApplyOutcome::AlreadyApplied,
            message: format!(
                "already applied (adapter `{clean_adapter}` already uses 127.0.0.1 / ::1; netsh skipped)"
            ),
            adapter_name: clean_adapter,
            netsh_invocations: 0,
            wal_path: wal_file.display().to_string(),
            upstream,
            manual_commands: Vec::new(),
        });
    }

    // Preserve pre-existing WAL original snapshot if one exists for the same adapter and is non-loopback.
    let base_snapshot = match existing_wal {
        Some(ref w)
            if w.adapter_name.eq_ignore_ascii_case(&clean_adapter)
                && !is_snapshot_already_loopback(&w.to_snapshot()) =>
        {
            w.to_snapshot()
        }
        _ => live_snapshot.clone(),
    };

    let mut raw_upstreams = base_snapshot.ipv4_servers.clone();
    raw_upstreams.extend(base_snapshot.ipv6_servers.clone());
    let upstream_ips: Vec<String> = sanitize_upstream_ips(&raw_upstreams)
        .into_iter()
        .map(|ip| ip.to_string())
        .collect();

    // D10: Write-Ahead Log MUST hit disk (fsynced) BEFORE the very first netsh call.
    let wal = DnsPendingWal::from_snapshot(&base_snapshot, std::process::id());
    write_wal_atomic(state_root, &wal)?;

    // L12: Arm RAII Drop guard so any error or panic unwind restores original DNS immediately.
    let mut guard = DnsRollbackGuard::new(state_root, &base_snapshot, executor);

    match executor.apply_loopback(&clean_adapter) {
        Ok(netsh_calls) => {
            executor.flush_cache();
            guard.disarm(); // Keep dns_pending.json on disk until clean disable/restore (D10).
            drop(guard);

            if let Ok(mut cfg) = load_or_init_config(state_root) {
                cfg.layers.dns = true;
                cfg.dns.enabled = true;
                cfg.dns.upstream = upstream_ips.clone();
                cfg.dns.last_snapshot = Some(base_snapshot);
                cfg.dns.dns_guard_doh_disabled_by_antiads = true;
                let _ = save_config_idempotent(state_root, &cfg);
            }

            Ok(DnsApplyReport {
                outcome: DnsApplyOutcome::Applied,
                message: format!(
                    "Applied dual-stack loopback DNS (127.0.0.1 / ::1) on `{clean_adapter}`"
                ),
                adapter_name: clean_adapter,
                netsh_invocations: netsh_calls,
                wal_path: wal_file.display().to_string(),
                upstream: upstream_ips,
                manual_commands: Vec::new(),
            })
        }
        Err(err) => {
            // Note: guard remains armed -> Drop restores original DNS & removes WAL cleanly.
            drop(guard);
            let manual_commands = build_apply_netsh_commands(&clean_adapter);
            let outcome = if err.needs_admin {
                DnsApplyOutcome::DegradedElevationRequired
            } else {
                DnsApplyOutcome::DegradedError
            };
            Ok(DnsApplyReport {
                outcome,
                message: err.message,
                adapter_name: clean_adapter,
                netsh_invocations: 1,
                wal_path: wal_file.display().to_string(),
                upstream: upstream_ips,
                manual_commands,
            })
        }
    }
}

/// Disables Layer B and restores the adapter's exact original IPv4 + IPv6 DNS (DHCP or static),
/// flushes the Windows DNS cache, and removes `dns_pending.json`.
pub fn disable_dns_and_restore<E: DnsSystemExecutor + ?Sized>(
    state_root: &Path,
    executor: &E,
) -> Result<DnsRestoreReport> {
    let wal_opt = read_wal(state_root)?;
    let cfg_opt = load_or_init_config(state_root).ok();

    let snapshot = match wal_opt {
        Some(wal) => wal.to_snapshot(),
        None => match cfg_opt.as_ref().and_then(|c| c.dns.last_snapshot.clone()) {
            Some(snap) => snap,
            None => {
                return Ok(DnsRestoreReport {
                    restored: false,
                    already_clean: true,
                    adapter_name: None,
                    message: "already clean (no pending WAL or stored DNS snapshot)".into(),
                    commands: Vec::new(),
                });
            }
        },
    };

    let commands = build_restore_netsh_commands(&snapshot);
    match executor.restore_snapshot(&snapshot) {
        Ok(_) => {
            executor.flush_cache();
            remove_wal(state_root)?;
            if let Some(mut cfg) = cfg_opt {
                cfg.layers.dns = false;
                cfg.dns.enabled = false;
                cfg.dns.dns_guard_doh_disabled_by_antiads = false;
                let _ = save_config_idempotent(state_root, &cfg);
            }
            Ok(DnsRestoreReport {
                restored: true,
                already_clean: false,
                adapter_name: Some(snapshot.adapter_name.clone()),
                message: format!(
                    "Restored original DNS on `{}` and removed dns_pending.json",
                    snapshot.adapter_name
                ),
                commands,
            })
        }
        Err(err) => Err(DriveShiftError::Other(format!(
            "Failed to restore DNS on `{}` (needs_admin={}): {}",
            snapshot.adapter_name, err.needs_admin, err.message
        ))),
    }
}

/// D10 Startup Crash Recovery: if `dns_pending.json` exists and its owning PID is dead (or `force=true`),
/// immediately restores the original DNS before opening UI or doing anything else.
pub fn recover_pending_dns_on_startup<E: DnsSystemExecutor + ?Sized>(
    state_root: &Path,
    executor: &E,
    force: bool,
) -> Result<Option<DnsRestoreReport>> {
    let Some(wal) = read_wal(state_root)? else {
        return Ok(None);
    };

    if !force && wal.pid != std::process::id() && executor.is_pid_alive(wal.pid) {
        return Ok(None);
    }

    let snapshot = wal.to_snapshot();
    let commands = build_restore_netsh_commands(&snapshot);
    executor
        .restore_snapshot(&snapshot)
        .map_err(|e| DriveShiftError::Other(format!("Startup DNS WAL recovery failed: {}", e.message)))?;
    executor.flush_cache();
    remove_wal(state_root)?;

    if let Ok(mut cfg) = load_or_init_config(state_root) {
        cfg.dns.dns_guard_doh_disabled_by_antiads = false;
        let _ = save_config_idempotent(state_root, &cfg);
    }

    Ok(Some(DnsRestoreReport {
        restored: true,
        already_clean: false,
        adapter_name: Some(snapshot.adapter_name.clone()),
        message: format!(
            "Recovered orphaned dns_pending.json (dead pid={}) and restored original DNS on `{}`",
            wal.pid, snapshot.adapter_name
        ),
        commands,
    }))
}

/// Builds a non-mutating `--dry-run` plan showing exact adapter, snapshot, upstream, and `netsh` commands.
pub fn build_dry_run_plan<E: DnsSystemExecutor + ?Sized>(
    adapter_override: Option<&str>,
    executor: &E,
) -> Result<DnsDryRunPlan> {
    let adapter = match adapter_override {
        Some(name) => crate::network_dns::validate_adapter_name(name)?,
        None => select_primary_adapter(executor)?,
    };
    let snapshot = executor.snapshot_adapter(&adapter)?;
    let mut raw_upstreams = snapshot.ipv4_servers.clone();
    raw_upstreams.extend(snapshot.ipv6_servers.clone());
    let chosen_upstream: Vec<String> = sanitize_upstream_ips(&raw_upstreams)
        .into_iter()
        .map(|ip| ip.to_string())
        .collect();

    let port_53_available = probe_udp_port_available(Ipv4Addr::LOCALHOST, DEFAULT_DNS_PRIMARY_PORT);
    let planned_listen_port = if port_53_available {
        DEFAULT_DNS_PRIMARY_PORT
    } else {
        DEFAULT_DNS_FALLBACK_PORT
    };

    let apply_commands = build_apply_netsh_commands(&adapter);
    let restore_commands = build_restore_netsh_commands(&snapshot);
    let already_pointing_to_loopback = is_snapshot_already_loopback(&snapshot);
    let doh_report = inspect_doh_bypass_risks();

    Ok(DnsDryRunPlan {
        adapter_name: adapter,
        current_snapshot: snapshot,
        chosen_upstream,
        port_53_available,
        planned_listen_port,
        apply_commands,
        restore_commands,
        already_pointing_to_loopback,
        doh_report,
    })
}

pub fn select_primary_adapter<E: DnsSystemExecutor + ?Sized>(executor: &E) -> Result<String> {
    let adapters = executor.list_active_adapters()?;
    // Prefer Wi-Fi or Ethernet over virtual/vEthernet adapters when auto-selecting.
    if let Some(preferred) = adapters.iter().find(|a| {
        let lower = a.to_ascii_lowercase();
        (lower == "wi-fi" || lower == "ethernet" || lower.starts_with("wi-fi"))
            && !lower.contains("vethernet")
    }) {
        return Ok(preferred.clone());
    }
    adapters
        .into_iter()
        .find(|a| !a.to_ascii_lowercase().contains("vethernet"))
        .ok_or_else(|| {
            DriveShiftError::Other("No active non-virtual network adapter found.".into())
        })
}

pub fn probe_udp_port_available(ip: Ipv4Addr, port: u16) -> bool {
    std::net::UdpSocket::bind(SocketAddr::new(IpAddr::V4(ip), port)).is_ok()
}

// ============================================================================
// D11: Health Watchdog (20s interval; 2 consecutive failures -> auto-restore & Degraded)
// ============================================================================

/// Runs a deterministic watchdog loop checking `probe_fn` every `interval`.
/// After `max_consecutive_failures` (default 2), triggers `disable_dns_and_restore`, transitions
/// `shared_state` to `DnsLayerState::Degraded`, and stops cleanly (NEVER loops forever!).
pub async fn run_dns_watchdog<E, F, Fut>(
    state_root: PathBuf,
    executor: Arc<E>,
    shared_state: Arc<RwLock<DnsLayerState>>,
    interval: Duration,
    max_consecutive_failures: u32,
    mut shutdown_rx: tokio::sync::oneshot::Receiver<()>,
    mut probe_fn: F,
) where
    E: DnsSystemExecutor + 'static,
    F: FnMut() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = std::result::Result<(), String>> + Send,
{
    let mut consecutive_failures: u32 = 0;

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => {
                info!("DNS watchdog stopped cleanly");
                break;
            }
            _ = tokio::time::sleep(interval) => {
                match probe_fn().await {
                    Ok(()) => {
                        consecutive_failures = 0;
                    }
                    Err(reason) => {
                        consecutive_failures += 1;
                        warn!(
                            "DNS watchdog probe failure {consecutive_failures}/{max_consecutive_failures}: {reason}"
                        );
                        if consecutive_failures >= max_consecutive_failures {
                            let restore_note = match disable_dns_and_restore(&state_root, executor.as_ref()) {
                                Ok(rep) => rep.message,
                                Err(e) => format!("auto-restore error: {e}"),
                            };
                            let final_reason = format!(
                                "Watchdog fail {consecutive_failures} lần liên tiếp ({reason}); đã tự khôi phục DNS ({restore_note})"
                            );
                            if let Ok(mut guard) = shared_state.write() {
                                *guard = DnsLayerState::Degraded {
                                    reason: final_reason,
                                    listen_port: None,
                                    manual_command: None,
                                };
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
}

/// Real probe used by the production 20s watchdog: checks loopback server responds AND resolves a
/// non-blocked domain (`cloudflare.com`) to at least one IP within 3 seconds.
pub async fn default_watchdog_probe(bound_addr: SocketAddr) -> std::result::Result<(), String> {
    let ips = query_dns_server_direct(
        bound_addr,
        "cloudflare.com",
        RecordType::A,
        Duration::from_secs(3),
    )
    .await?;
    if ips.is_empty() {
        return Err("probe returned 0 A records for cloudflare.com".into());
    }
    Ok(())
}

// ============================================================================
// D12: Real DoH & Local VPN-DNS Bypass Detection (Windows + Chrome/Edge + Firefox)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DohProbeEntry {
    pub source: String,
    pub path: String,
    pub detected_value: String,
    pub bypasses_layer_b: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DohBypassReport {
    pub bypass_detected: bool,
    pub warning_vi: Option<String>,
    pub probes: Vec<DohProbeEntry>,
}

/// Inspects real local browser configs (Chrome/Edge `Local State`, Firefox `prefs.js`),
/// browser policies, and Windows adapter/VPN DNS state to detect DoH bypasses honestly (D12).
pub fn inspect_doh_bypass_risks() -> DohBypassReport {
    let mut probes = Vec::new();

    // 1. Chromium-family `Local State` (`dns_over_https` key)
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local_app_data);
        for (browser, rel) in [
            ("Microsoft Edge", r"Microsoft\Edge\User Data\Local State"),
            ("Google Chrome", r"Google\Chrome\User Data\Local State"),
            (
                "Brave Browser",
                r"BraveSoftware\Brave-Browser\User Data\Local State",
            ),
        ] {
            let p = base.join(rel);
            if p.is_file() {
                probes.push(inspect_chromium_local_state(browser, &p));
            }
        }
    }

    // 2. Firefox `prefs.js` (`network.trr.mode`)
    if let Ok(app_data) = std::env::var("APPDATA") {
        let ff_profiles = PathBuf::from(app_data)
            .join("Mozilla")
            .join("Firefox")
            .join("Profiles");
        if ff_profiles.is_dir() {
            if let Ok(entries) = fs::read_dir(&ff_profiles) {
                for entry in entries.flatten() {
                    let prefs = entry.path().join("prefs.js");
                    if prefs.is_file() {
                        probes.push(inspect_firefox_prefs(&prefs));
                    }
                }
            }
        } else {
            probes.push(DohProbeEntry {
                source: "Mozilla Firefox".into(),
                path: ff_profiles.display().to_string(),
                detected_value: "not_installed_or_no_profile".into(),
                bypasses_layer_b: false,
            });
        }
    }

    // 3. Windows active adapter check for local VPN/WARP DNS interceptors (e.g. Cloudflare WARP 127.0.2.2)
    if let Ok(status) = crate::network_dns::inspect_dns_status() {
        for adapter in status.adapters {
            let ips: Vec<String> = adapter
                .dns_servers
                .iter()
                .map(|d| d.address.clone())
                .collect();
            let has_warp_or_other_loopback = ips.iter().any(|ip| {
                (ip.starts_with("127.") && ip != "127.0.0.1")
                    || (ip.starts_with("::ffff:127.") && ip != "::ffff:127.0.0.1")
            });
            if has_warp_or_other_loopback {
                probes.push(DohProbeEntry {
                    source: format!("Windows Adapter `{}`", adapter.friendly_name),
                    path: "Win32 GetAdaptersAddresses".into(),
                    detected_value: format!(
                        "local_vpn_or_warp_dns_active ({})",
                        ips.join(", ")
                    ),
                    bypasses_layer_b: true,
                });
            }
        }
    }

    let bypass_detected = probes.iter().any(|p| p.bypasses_layer_b);
    let warning_vi = if bypass_detected {
        Some(DOH_BYPASS_WARNING_VI.to_string())
    } else {
        None
    };

    DohBypassReport {
        bypass_detected,
        warning_vi,
        probes,
    }
}

pub fn inspect_chromium_local_state(browser: &str, path: &Path) -> DohProbeEntry {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            return DohProbeEntry {
                source: browser.into(),
                path: path.display().to_string(),
                detected_value: format!("read_error: {e}"),
                bypasses_layer_b: false,
            };
        }
    };
    let parsed: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            return DohProbeEntry {
                source: browser.into(),
                path: path.display().to_string(),
                detected_value: format!("json_parse_error: {e}"),
                bypasses_layer_b: false,
            };
        }
    };

    if let Some(doh) = parsed.get("dns_over_https") {
        let mode = doh
            .get("mode")
            .and_then(|v| v.as_str())
            .unwrap_or("unspecified");
        let templates = doh
            .get("templates")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        // `secure` always bypasses OS DNS; `automatic` with custom templates can also bypass.
        let bypasses = mode.eq_ignore_ascii_case("secure")
            || (mode.eq_ignore_ascii_case("automatic") && !templates.trim().is_empty());
        DohProbeEntry {
            source: browser.into(),
            path: path.display().to_string(),
            detected_value: format!("dns_over_https.mode={mode}, templates={templates:?}"),
            bypasses_layer_b: bypasses,
        }
    } else {
        DohProbeEntry {
            source: browser.into(),
            path: path.display().to_string(),
            detected_value: "dns_over_https=<absent> (Chromium default: automatic; follows OS DNS when OS DNS is 127.0.0.1)".into(),
            bypasses_layer_b: false,
        }
    }
}

pub fn inspect_firefox_prefs(path: &Path) -> DohProbeEntry {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            return DohProbeEntry {
                source: "Mozilla Firefox".into(),
                path: path.display().to_string(),
                detected_value: format!("read_error: {e}"),
                bypasses_layer_b: false,
            };
        }
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("user_pref(\"network.trr.mode\"") {
            let mode_val = trimmed
                .split(',')
                .nth(1)
                .map(|s| s.trim().trim_end_matches(");").trim())
                .unwrap_or("unknown");
            // Firefox TRR modes: 0=default/off, 1=deprecated, 2=TRR first (DoH), 3=TRR only (DoH), 5=off by user
            let bypasses = matches!(mode_val, "2" | "3");
            return DohProbeEntry {
                source: "Mozilla Firefox".into(),
                path: path.display().to_string(),
                detected_value: format!("network.trr.mode={mode_val}"),
                bypasses_layer_b: bypasses,
            };
        }
    }
    DohProbeEntry {
        source: "Mozilla Firefox".into(),
        path: path.display().to_string(),
        detected_value: "network.trr.mode=<default>".into(),
        bypasses_layer_b: false,
    }
}

// ============================================================================
// Real Windows `netsh` Executor + On-Demand UAC Helper (D2, D9, D10)
// ============================================================================

#[cfg(windows)]
pub struct WindowsNetshExecutor;

#[cfg(windows)]
impl WindowsNetshExecutor {
    fn netsh_exe() -> String {
        format!(
            r"{}\System32\netsh.exe",
            std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
        )
    }

    fn run_netsh(args: &[&str]) -> std::result::Result<String, DnsExecError> {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let exe = Self::netsh_exe();
        let out = Command::new(&exe)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| DnsExecError {
                needs_admin: false,
                message: format!("Failed to spawn netsh.exe: {e}"),
            })?;

        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        let combined = format!("{} {}", stdout.trim(), stderr.trim())
            .trim()
            .to_string();

        if out.status.success() {
            Ok(stdout)
        } else {
            let lower = combined.to_ascii_lowercase();
            let needs_admin = lower.contains("elevation")
                || lower.contains("administrator")
                || lower.contains("access is denied")
                || lower.contains("requested operation requires");
            Err(DnsExecError {
                needs_admin,
                message: if combined.is_empty() {
                    format!("netsh exited with status {}", out.status)
                } else {
                    combined
                },
            })
        }
    }
}

/// Parses `netsh interface ip show dns name="..."` or `netsh interface ipv6 show dnsservers name="..."`
/// output into `(is_dhcp, ordered_servers)`. Pure parser so it can be unit-tested cleanly.
pub fn parse_netsh_dns_output(stdout: &str) -> (bool, Vec<String>) {
    let mut is_dhcp = true;
    let mut servers = Vec::new();
    let mut in_dns_section = false;

    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("register with which suffix") {
            in_dns_section = false;
            continue;
        }
        if lower.contains("statically configured dns servers") {
            is_dhcp = false;
            in_dns_section = true;
            if let Some((_, rhs)) = line.split_once(':') {
                let candidate = strip_ipv6_zone(rhs.trim());
                if candidate.parse::<IpAddr>().is_ok() && !servers.contains(&candidate) {
                    servers.push(candidate);
                }
            }
            continue;
        }
        if lower.contains("dns servers configured through dhcp") {
            is_dhcp = true;
            in_dns_section = true;
            if let Some((_, rhs)) = line.split_once(':') {
                let candidate = strip_ipv6_zone(rhs.trim());
                if candidate.parse::<IpAddr>().is_ok() && !servers.contains(&candidate) {
                    servers.push(candidate);
                }
            }
            continue;
        }
        if in_dns_section {
            let candidate = strip_ipv6_zone(line);
            if candidate.parse::<IpAddr>().is_ok() && !servers.contains(&candidate) {
                servers.push(candidate);
            }
        }
    }

    (is_dhcp, servers)
}

fn strip_ipv6_zone(raw: &str) -> String {
    raw.split('%').next().unwrap_or(raw).trim().to_string()
}

#[cfg(windows)]
impl DnsSystemExecutor for WindowsNetshExecutor {
    fn list_active_adapters(&self) -> Result<Vec<String>> {
        let report = crate::network_dns::inspect_dns_status()?;
        Ok(report
            .adapters
            .into_iter()
            .map(|a| a.friendly_name)
            .collect())
    }

    fn snapshot_adapter(&self, adapter_name: &str) -> Result<DnsAdapterSnapshot> {
        let clean = crate::network_dns::validate_adapter_name(adapter_name)?;
        let name_arg = format!("name={clean}");

        let v4_out = Self::run_netsh(&["interface", "ip", "show", "dns", &name_arg])
            .map_err(|e| DriveShiftError::Other(format!("netsh show ip dns failed: {}", e.message)))?;
        let (ipv4_is_dhcp, ipv4_servers) = parse_netsh_dns_output(&v4_out);

        let (ipv6_is_dhcp, ipv6_servers) =
            match Self::run_netsh(&["interface", "ipv6", "show", "dnsservers", &name_arg]) {
                Ok(v6_out) => parse_netsh_dns_output(&v6_out),
                Err(_) => (true, Vec::new()),
            };

        Ok(DnsAdapterSnapshot {
            adapter_name: clean,
            ipv4_is_dhcp,
            ipv4_servers,
            ipv6_is_dhcp,
            ipv6_servers,
            captured_at: Utc::now().to_rfc3339(),
        })
    }

    fn apply_loopback(&self, adapter_name: &str) -> std::result::Result<usize, DnsExecError> {
        let name_arg = format!("name={adapter_name}");
        Self::run_netsh(&[
            "interface",
            "ip",
            "set",
            "dns",
            &name_arg,
            "static",
            "127.0.0.1",
            "primary",
        ])?;
        Self::run_netsh(&[
            "interface",
            "ipv6",
            "set",
            "dnsservers",
            adapter_name,
            "static",
            "::1",
            "primary",
        ])?;
        Ok(2)
    }

    fn restore_snapshot(
        &self,
        snapshot: &DnsAdapterSnapshot,
    ) -> std::result::Result<usize, DnsExecError> {
        let mut calls = 0usize;
        let name = &snapshot.adapter_name;
        let name_arg = format!("name={name}");

        if snapshot.ipv4_is_dhcp || snapshot.ipv4_servers.is_empty() {
            Self::run_netsh(&["interface", "ip", "set", "dns", &name_arg, "source=dhcp"])?;
            calls += 1;
        } else {
            Self::run_netsh(&[
                "interface",
                "ip",
                "set",
                "dns",
                &name_arg,
                "static",
                &snapshot.ipv4_servers[0],
                "primary",
            ])?;
            calls += 1;
            for (idx, ip) in snapshot.ipv4_servers.iter().skip(1).enumerate() {
                let idx_arg = format!("index={}", idx + 2);
                Self::run_netsh(&["interface", "ip", "add", "dns", &name_arg, ip, &idx_arg])?;
                calls += 1;
            }
        }

        if snapshot.ipv6_is_dhcp || snapshot.ipv6_servers.is_empty() {
            Self::run_netsh(&["interface", "ipv6", "set", "dnsservers", name, "source=dhcp"])?;
            calls += 1;
        } else {
            Self::run_netsh(&[
                "interface",
                "ipv6",
                "set",
                "dnsservers",
                name,
                "static",
                &snapshot.ipv6_servers[0],
                "primary",
            ])?;
            calls += 1;
            for (idx, ip) in snapshot.ipv6_servers.iter().skip(1).enumerate() {
                let idx_arg = format!("index={}", idx + 2);
                Self::run_netsh(&["interface", "ipv6", "add", "dnsservers", name, ip, &idx_arg])?;
                calls += 1;
            }
        }

        Ok(calls)
    }

    fn flush_cache(&self) {
        let _ = crate::network_dns::flush_dns_cache();
    }

    fn is_pid_alive(&self, pid: u32) -> bool {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        const STILL_ACTIVE: u32 = 259;

        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return false;
        };
        let mut exit_code: u32 = 0;
        let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) }.is_ok();
        unsafe {
            let _ = CloseHandle(handle);
        }
        ok && exit_code == STILL_ACTIVE
    }
}

// ============================================================================
// P0.1: On-Demand UAC Helper via `ShellExecuteExW("runas")` + Job/Result JSON
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ElevatedDnsAction {
    Apply,
    Off,
    Recover,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsApplyJob {
    pub schema_version: u32,
    pub action: ElevatedDnsAction,
    pub adapter_name: Option<String>,
    pub state_root: String,
    pub result_path: String,
    pub requested_pid: u32,
    #[serde(default)]
    pub force: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsApplyResultFile {
    pub ok: bool,
    pub already_applied: bool,
    pub action: ElevatedDnsAction,
    pub adapter: String,
    pub before: Option<DnsAdapterSnapshot>,
    pub after: Option<DnsAdapterSnapshot>,
    pub netsh_invocations: usize,
    pub error: Option<String>,
    pub timestamp: String,
}

pub fn dns_apply_result_path(state_root: &Path) -> PathBuf {
    state_root.join(DNS_APPLY_RESULT_FILENAME)
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
    }
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| DriveShiftError::Other(format!("JSON serialize failed: {e}")))?;
    bytes.push(b'\n');
    let tmp = path.with_extension(format!(
        "json.tmp_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    {
        let mut f = File::create(&tmp).map_err(|e| DriveShiftError::io(&tmp, e))?;
        f.write_all(&bytes).map_err(|e| DriveShiftError::io(&tmp, e))?;
        f.sync_all().map_err(|e| DriveShiftError::io(&tmp, e))?;
    }
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| DriveShiftError::io(path, e))?;
    Ok(())
}

/// Executes a `DnsApplyJob` (invoked inside `--elevated` mode or deterministic tests), captures
/// real `before` and `after` adapter DNS snapshots, and writes `dns_apply_result.json` atomically.
pub fn execute_elevated_dns_job<E: DnsSystemExecutor + ?Sized>(
    job_path: &Path,
    result_path_override: Option<&Path>,
    executor: &E,
) -> Result<DnsApplyResultFile> {
    let raw = fs::read_to_string(job_path).map_err(|e| DriveShiftError::io(job_path, e))?;
    let job: DnsApplyJob = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|e| DriveShiftError::Other(format!("Invalid DnsApplyJob JSON: {e}")))?;
    let state_root = PathBuf::from(&job.state_root);
    let result_path = result_path_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(&job.result_path));

    let adapter = match job.adapter_name.clone() {
        Some(a) => a,
        None => {
            if let Ok(Some(w)) = read_wal(&state_root) {
                w.adapter_name
            } else {
                select_primary_adapter(executor)?
            }
        }
    };

    let before = executor.snapshot_adapter(&adapter).ok();

    let (ok, already_applied, netsh_invocations, error) = match job.action {
        ElevatedDnsAction::Apply => match apply_dns_with_wal(&state_root, &adapter, executor) {
            Ok(rep) => match rep.outcome {
                DnsApplyOutcome::Applied => (true, false, rep.netsh_invocations, None),
                DnsApplyOutcome::AlreadyApplied => (true, true, 0, None),
                DnsApplyOutcome::DegradedElevationRequired | DnsApplyOutcome::DegradedError => {
                    (false, false, rep.netsh_invocations, Some(rep.message))
                }
            },
            Err(e) => (false, false, 0, Some(e.to_string())),
        },
        ElevatedDnsAction::Off => match disable_dns_and_restore(&state_root, executor) {
            Ok(rep) => (true, rep.already_clean, rep.commands.len(), None),
            Err(e) => (false, false, 0, Some(e.to_string())),
        },
        ElevatedDnsAction::Recover => {
            match recover_pending_dns_on_startup(&state_root, executor, job.force) {
                Ok(Some(rep)) => (true, false, rep.commands.len(), None),
                Ok(None) => (true, true, 0, None),
                Err(e) => (false, false, 0, Some(e.to_string())),
            }
        }
    };

    let after = executor.snapshot_adapter(&adapter).ok();
    let res = DnsApplyResultFile {
        ok,
        already_applied,
        action: job.action,
        adapter,
        before,
        after,
        netsh_invocations,
        error,
        timestamp: Utc::now().to_rfc3339(),
    };
    write_json_atomic(&result_path, &res)?;
    let _ = fs::remove_file(job_path);
    Ok(res)
}

/// P0.1: Launches `exe_path` elevated via Win32 `ShellExecuteExW` (`verb = "runas"`), passes
/// `--elevated --job <job_json> --result <result_json>`, and waits up to `timeout` (default 60s)
/// for `%APPDATA%\DriveShift\antiads\dns_apply_result.json`.
#[cfg(windows)]
pub fn run_elevated_dns_apply_via_uac(
    exe_path: &Path,
    job: &DnsApplyJob,
    timeout: Duration,
) -> Result<DnsApplyResultFile> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::WaitForSingleObject;
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NO_CONSOLE, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use crate::win_api::to_wide_null;

    let state_root = PathBuf::from(&job.state_root);
    let result_path = PathBuf::from(&job.result_path);
    fs::create_dir_all(&state_root).map_err(|e| DriveShiftError::io(&state_root, e))?;

    // Remove any stale result file before launching elevated helper.
    if result_path.exists() {
        let _ = fs::remove_file(&result_path);
    }

    let job_path = state_root.join(format!(
        "dns_apply_job_{}.json",
        &uuid::Uuid::new_v4().simple().to_string()[..12]
    ));
    write_json_atomic(&job_path, job)?;

    let params = format!(
        "antiads dns-apply --elevated --job \"{}\" --result \"{}\"",
        job_path.display(),
        result_path.display()
    );
    let verb_w = to_wide_null("runas");
    let file_w = to_wide_null(exe_path);
    let params_w = to_wide_null(&params);

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE,
        lpVerb: PCWSTR(verb_w.as_ptr()),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: PCWSTR(params_w.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    if let Err(e) = unsafe { ShellExecuteExW(&mut sei) } {
        let _ = fs::remove_file(&job_path);
        return Err(DriveShiftError::Other(format!(
            "UAC ShellExecuteExW(runas) failed or canceled by user: {e}"
        )));
    }

    let deadline = Instant::now() + timeout;
    let h_proc = sei.hProcess;
    let mut proc_exited = false;

    while Instant::now() < deadline {
        if !h_proc.is_invalid() {
            let wait = unsafe { WaitForSingleObject(h_proc, 150) };
            if wait == WAIT_OBJECT_0 {
                proc_exited = true;
                break;
            }
        } else {
            std::thread::sleep(Duration::from_millis(150));
        }
        if result_path.is_file() {
            break;
        }
    }

    if !h_proc.is_invalid() {
        unsafe {
            let _ = CloseHandle(h_proc);
        }
    }

    // Brief grace window for atomic rename if process just exited.
    if !result_path.is_file() && proc_exited {
        std::thread::sleep(Duration::from_millis(150));
    }

    if !result_path.is_file() {
        let _ = fs::remove_file(&job_path);
        return Err(DriveShiftError::Other(format!(
            "Timed out ({}s) or elevated helper exited without writing {}",
            timeout.as_secs(),
            result_path.display()
        )));
    }

    let raw = fs::read_to_string(&result_path).map_err(|e| DriveShiftError::io(&result_path, e))?;
    let parsed: DnsApplyResultFile = serde_json::from_str(&raw).map_err(|e| {
        DriveShiftError::Other(format!(
            "Failed to parse {}: {e}",
            result_path.display()
        ))
    })?;
    Ok(parsed)
}

/// Legacy single-arg elevated launcher retained for `antiads dns apply --elevate`.
#[cfg(windows)]
pub fn launch_elevated_dns_helper(exe_path: &Path, args: &str) -> Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use crate::win_api::to_wide_null;

    let verb = to_wide_null("runas");
    let file = to_wide_null(exe_path);
    let params = to_wide_null(args);

    let rc = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_HIDE,
        )
    };
    if (rc.0 as isize) <= 32 {
        return Err(DriveShiftError::Other(format!(
            "UAC elevation canceled or failed (ShellExecuteW code={})",
            rc.0 as isize
        )));
    }
    Ok(())
}

// ============================================================================
// Fixed 40-Domain Test Vector (Section 5.2 — 20 MUST BLOCK, 20 MUST PASS)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsTestCase {
    pub domain: &'static str,
    pub expect_block: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsCaseResult {
    pub domain: String,
    pub expected: String,
    pub actual: String,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dns40TestReport {
    pub passed: usize,
    pub failed: usize,
    pub total: usize,
    pub elapsed_ms: u64,
    pub rows: Vec<DnsCaseResult>,
}

/// Exact 40-domain verification vector mandated by B2 Section 5.2 (20 block / 20 allow).
pub const FIXED_40_DNS_CASES: [DnsTestCase; 40] = [
    // --- 20 domains MUST BLOCK ---
    DnsTestCase { domain: "doubleclick.net", expect_block: true },
    DnsTestCase { domain: "googlesyndication.com", expect_block: true },
    DnsTestCase { domain: "adservice.google.com", expect_block: true },
    DnsTestCase { domain: "pagead2.googlesyndication.com", expect_block: true },
    DnsTestCase { domain: "scorecardresearch.com", expect_block: true },
    DnsTestCase { domain: "taboola.com", expect_block: true },
    DnsTestCase { domain: "outbrain.com", expect_block: true },
    DnsTestCase { domain: "criteo.com", expect_block: true },
    DnsTestCase { domain: "adnxs.com", expect_block: true },
    DnsTestCase { domain: "adsrvr.org", expect_block: true },
    DnsTestCase { domain: "pubmatic.com", expect_block: true },
    DnsTestCase { domain: "rubiconproject.com", expect_block: true },
    DnsTestCase { domain: "casalemedia.com", expect_block: true },
    DnsTestCase { domain: "moatads.com", expect_block: true },
    DnsTestCase { domain: "serving-sys.com", expect_block: true },
    DnsTestCase { domain: "zedo.com", expect_block: true },
    DnsTestCase { domain: "smartadserver.com", expect_block: true },
    DnsTestCase { domain: "3lift.com", expect_block: true },
    DnsTestCase { domain: "bidswitch.net", expect_block: true },
    DnsTestCase { domain: "sharethrough.com", expect_block: true },
    // --- 20 domains MUST PASS (video, payment, auth, core web) ---
    DnsTestCase { domain: "googlevideo.com", expect_block: false },
    DnsTestCase { domain: "ytimg.com", expect_block: false },
    DnsTestCase { domain: "gstatic.com", expect_block: false },
    DnsTestCase { domain: "googleapis.com", expect_block: false },
    DnsTestCase { domain: "accounts.google.com", expect_block: false },
    DnsTestCase { domain: "www.google.com", expect_block: false },
    DnsTestCase { domain: "youtube.com", expect_block: false },
    DnsTestCase { domain: "github.com", expect_block: false },
    DnsTestCase { domain: "shopee.vn", expect_block: false },
    DnsTestCase { domain: "vnpay.vn", expect_block: false },
    DnsTestCase { domain: "momo.vn", expect_block: false },
    DnsTestCase { domain: "vietcombank.com.vn", expect_block: false },
    DnsTestCase { domain: "windowsupdate.com", expect_block: false },
    DnsTestCase { domain: "login.microsoftonline.com", expect_block: false },
    DnsTestCase { domain: "steampowered.com", expect_block: false },
    DnsTestCase { domain: "cloudflare.com", expect_block: false },
    DnsTestCase { domain: "wikipedia.org", expect_block: false },
    DnsTestCase { domain: "gmail.com", expect_block: false },
    DnsTestCase { domain: "drive.google.com", expect_block: false },
    DnsTestCase { domain: "zalo.me", expect_block: false },
];

pub fn run_fixed_40_dns_suite(policy: &DnsBlocklistPolicy) -> Dns40TestReport {
    let started = Instant::now();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut rows = Vec::with_capacity(FIXED_40_DNS_CASES.len());

    for tc in &FIXED_40_DNS_CASES {
        let decision = policy.should_block(tc.domain);
        let ok = decision.is_blocked() == tc.expect_block;
        if ok {
            passed += 1;
        } else {
            failed += 1;
        }
        rows.push(DnsCaseResult {
            domain: tc.domain.to_string(),
            expected: if tc.expect_block { "BLOCK" } else { "ALLOW" }.to_string(),
            actual: decision.short_label().to_string(),
            passed: ok,
        });
    }

    Dns40TestReport {
        passed,
        failed,
        total: FIXED_40_DNS_CASES.len(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        rows,
    }
}

#[cfg(test)]
mod loopback_snapshot_tests {
    use super::*;

    fn mk_snap(v4_dhcp: bool, v4: &[&str], v6_dhcp: bool, v6: &[&str]) -> DnsAdapterSnapshot {
        DnsAdapterSnapshot {
            adapter_name: "Wi-Fi".into(),
            ipv4_is_dhcp: v4_dhcp,
            ipv4_servers: v4.iter().map(|s| (*s).to_string()).collect(),
            ipv6_is_dhcp: v6_dhcp,
            ipv6_servers: v6.iter().map(|s| (*s).to_string()).collect(),
            captured_at: "2026-12-18T00:00:00Z".into(),
        }
    }

    #[test]
    fn win11_non_admin_ipv6_dhcp_label_with_loopback_servers_is_recognized_and_leaks_rejected() {
        // Real Win11 Build 26300 asInvoker output after elevated netsh apply:
        assert!(is_snapshot_already_loopback(&mk_snap(
            false,
            &["127.0.0.1"],
            true,
            &["::1"],
        )));
        // Elevated output:
        assert!(is_snapshot_already_loopback(&mk_snap(
            false,
            &["127.0.0.1"],
            false,
            &["::1"],
        )));
        // IPv4-only adapter:
        assert!(is_snapshot_already_loopback(&mk_snap(
            false,
            &["127.0.0.1"],
            true,
            &[],
        )));
        // IPv6 ISP DNS leak MUST be rejected:
        assert!(!is_snapshot_already_loopback(&mk_snap(
            false,
            &["127.0.0.1"],
            true,
            &["2402:800:20ff:109c::1"],
        )));
        // WARP override MUST be rejected:
        assert!(!is_snapshot_already_loopback(&mk_snap(
            false,
            &["127.0.2.2", "127.0.2.3"],
            true,
            &["::ffff:127.0.2.2", "::ffff:127.0.2.3"],
        )));
        // Normal ISP DHCP MUST be rejected:
        assert!(!is_snapshot_already_loopback(&mk_snap(
            true,
            &["116.97.90.124", "116.97.90.125"],
            true,
            &["2402:800:20ff:109c::1"],
        )));
    }
}
