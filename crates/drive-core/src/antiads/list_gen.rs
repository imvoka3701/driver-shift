//! P0.7-CONT — Adblock Filter List -> Hickory `BlocklistZoneHandler` Domain Pipeline (D7.1 + D7.2 + D8.2 Option 2).
//!
//! Strictly adheres to Leader decisions:
//! - D7.1 & L16: Exact hostnames written in rules only (zero parent-domain promotion).
//! - D7.2: Accepts ONLY rules satisfying ALL 4 conditions:
//!   (a) starts with `||`
//!   (b) NO `/` before `$` (path rules -> extension DNR only, excluded from DNS)
//!   (c) NOT `@@` (exception rules parsed into `allow_domains`, never blocked)
//!   (d) option EMPTY, OR ONLY exact single option `third-party`
//!   Every other option (`popup`, `popunder`, `domain=`, `image`, `script`, `subdocument`,
//!   `removeparam`, `rewrite`, `replace`, `csp`, `denyallow`, `redirect`, `3p`, ...) is excluded
//!   from DNS and counted by option group.
//! - D8.2 (Phương án 2 — activated after Option 3 2x measured +23.11 MB WS > 20 MB in release):
//!   Emits EXACTLY ONE LINE per accepted unique hostname `H`: `H.` (`lines_emitted == unique_domains_final`,
//!   `entry_count() == unique_domains_final`), with parent-domain suffix walking in `DriveShiftBlocklistGuardHandler`.
//! - Zero Win32 calls — 100% OS-agnostic per D4.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::Cursor;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::str::FromStr;
use std::time::Instant;

use adblock::lists::{parse_filter, ParseOptions};
use hickory_proto::rr::{LowerName, Name, RecordType};
use hickory_server::store::blocklist::{
    BlocklistConfig, BlocklistConsultAction, BlocklistZoneHandler,
};
use hickory_server::zone_handler::{LookupControlFlow, LookupOptions, ZoneHandler};
use serde::{Deserialize, Serialize};

use super::{is_hardcoded_never_block, normalize_dns_domain};
use crate::error::{DriveShiftError, Result};

/// Guard list of shared root/critical domains that MUST NEVER enter the DNS block set (D7.8: cap <= 25).
/// Each entry has an explicit reason documented in `STATUS.md`.
pub const FORBIDDEN_DNS_GUARD_DOMAINS: &[(&str, &str)] = &[
    ("google.com", "Core Google search/auth root (subdomains like adservice.google.com still individually blockable)"),
    ("www.google.com", "Core Google web frontend"),
    ("youtube.com", "Core YouTube video/web root (YouTube ads handled by Layer D extension)"),
    ("www.youtube.com", "Core YouTube web frontend"),
    ("m.youtube.com", "Core YouTube mobile frontend"),
    ("youtu.be", "Core YouTube short-link root"),
    ("gmail.com", "Core Google Mail root"),
    ("mail.google.com", "Core Google Mail web host"),
    ("drive.google.com", "Core Google Drive host"),
    ("docs.google.com", "Core Google Docs host"),
    ("facebook.com", "Core Facebook login/social root (OAuth dependency across sites)"),
    ("www.facebook.com", "Core Facebook web frontend"),
    ("github.com", "Core GitHub developer/package/release root"),
    ("microsoft.com", "Core Microsoft OS/account/docs root"),
    ("apple.com", "Core Apple OS/iCloud/certificate root"),
    ("amazon.com", "Core Amazon retail/AWS root"),
    ("cloudflare.com", "Core Cloudflare DNS/CDN/dashboard root"),
    ("wikipedia.org", "Core Wikipedia reference root (bench control site)"),
    ("zalo.me", "Core VN messaging/auth root"),
    ("shopee.vn", "D2 VN e-commerce whitelist root"),
    ("tiki.vn", "D2 VN e-commerce whitelist root"),
];

/// Mandatory negative-check set asserted after every conversion.
pub const MANDATORY_PROTECTED_CHECK_DOMAINS: &[&str] = &[
    "googlevideo.com",
    "ytimg.com",
    "gstatic.com",
    "googleapis.com",
    "youtube.com",
    "accounts.google.com",
    "google.com",
];

/// Returns `true` if `domain` is forbidden from entering the DNS domain blocklist (D7.8).
pub fn is_forbidden_dns_block_domain(domain: &str) -> bool {
    let Some(norm) = normalize_dns_domain(domain) else {
        return true;
    };
    if is_hardcoded_never_block(&norm) {
        return true;
    }
    FORBIDDEN_DNS_GUARD_DOMAINS
        .iter()
        .any(|&(guarded, _)| norm == guarded)
}

/// Complete, mutually exclusive accounting of every line in a raw filter list (Section 3 + D7.2).
/// Invariant:
/// `blank_lines + comment_and_header_lines + duplicate_lines + cosmetic_lines + allow_rules_parsed
///  + skipped_regex + skipped_path_or_non_host + host_only_popup_popunder + host_only_other_options
///  + host_only_dns_accepted + skipped_malformed == total_lines_read`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListGenBreakdown {
    pub total_lines_read: usize,
    pub blank_lines: usize,
    pub comment_and_header_lines: usize,
    pub duplicate_lines: usize,
    pub cosmetic_lines: usize,
    pub allow_rules_parsed: usize,
    pub skipped_regex: usize,
    pub skipped_path_or_non_host: usize,
    pub host_only_popup_popunder: usize,
    pub host_only_other_options: usize,
    pub host_only_dns_accepted: usize,
    pub host_only_dns_no_option: usize,
    pub host_only_dns_third_party_only: usize,
    pub skipped_malformed: usize,
    /// Cross-check against B3 `adblock-rust 0.13.7` parser rejections (2,936 on `merged_real_lists.txt`).
    pub adblock_parser_rejected_total: usize,
    pub adblock_parser_rejected_in_popup_bucket: usize,
    pub adblock_parser_rejected_in_other_host_bucket: usize,
    pub adblock_parser_rejected_in_malformed_bucket: usize,
    pub rejected_option_groups: BTreeMap<String, usize>,
    pub malformed_samples: Vec<(usize, String, String)>,
    pub accounting_exact: bool,
    /// Hostnames accepted by D7.2 more than once across distinct raw lines (e.g. `||h^` and `||h^$third-party`).
    pub duplicate_host_collisions: usize,
    pub duplicate_host_collision_details: Vec<(usize, String, String)>,
    pub removed_by_allow: usize,
    pub removed_by_d13_guard: usize,
    pub removed_by_d13_domains: Vec<String>,
    pub unique_domains_final: usize,
    pub lines_emitted: usize,
    pub hickory_entry_count: usize,
    pub hickory_silent_drops: usize,
    pub hickory_dropped_lines: Vec<String>,
    pub convert_ms: u64,
    pub load_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryLatencyBench {
    pub profile: String,
    pub hit_queries: usize,
    pub hit_blocked: usize,
    pub hit_p50_us: u64,
    pub hit_p99_us: u64,
    pub miss_queries: usize,
    pub miss_false_positives: usize,
    pub miss_p50_us: u64,
    pub miss_p99_us: u64,
}

pub struct ConvertedBlocklist {
    pub domains: Vec<String>,
    pub allow_domains: BTreeSet<String>,
    pub blocklist_text: String,
    pub breakdown: ListGenBreakdown,
}

/// Converts raw filter-list text into a `hickory-server 0.26.4` `BlocklistZoneHandler`-ready
/// domain blocklist under D7.1 (zero promotion) + D7.2 (strict 4-condition filter) + 2.1(c)
/// (exact 1 line `*.H` per accepted hostname `H`).
pub fn convert_adblock_to_domain_blocklist(
    raw_text: &str,
    extra_allow: &[String],
) -> Result<(ConvertedBlocklist, BlocklistZoneHandler)> {
    convert_adblock_to_domain_blocklist_with_options(raw_text, extra_allow, true)
}

/// Same as `convert_adblock_to_domain_blocklist`, allowing `enforce_forbidden_guard = false`
/// for D7.8 verification (confirming truth table is identical when the guard list is empty).
pub fn convert_adblock_to_domain_blocklist_with_options(
    raw_text: &str,
    extra_allow: &[String],
    enforce_forbidden_guard: bool,
) -> Result<(ConvertedBlocklist, BlocklistZoneHandler)> {
    let t_convert = Instant::now();
    let mut b = ListGenBreakdown::default();
    let mut seen_unique: HashSet<String> = HashSet::new();
    let mut raw_blocks: BTreeSet<String> = BTreeSet::new();
    let mut first_seen_host_rule: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut allow_domains: BTreeSet<String> = BTreeSet::new();

    for w in extra_allow {
        if let Some(norm) = normalize_valid_hickory_domain(w.trim().trim_start_matches("*.")) {
            allow_domains.insert(norm);
        }
    }

    for (idx, raw_line) in raw_text.lines().enumerate() {
        let line_no = idx + 1;
        b.total_lines_read += 1;
        let line = raw_line.trim_start_matches('\u{feff}').trim();

        // 1. Blank lines
        if line.is_empty() {
            b.blank_lines += 1;
            continue;
        }

        // 2. Comments and ABP headers (`!`, `[...]`, or standalone `#` not cosmetic)
        if line.starts_with('!')
            || (line.starts_with('[') && line.ends_with(']'))
            || (line.starts_with('#')
                && !line.starts_with("##")
                && !line.starts_with("#@#")
                && !line.starts_with("#$#")
                && !line.starts_with("#?#")
                && !line.starts_with("#@$#")
                && !line.starts_with("#@?#"))
        {
            b.comment_and_header_lines += 1;
            continue;
        }

        // 3. Exact duplicate lines
        if !seen_unique.insert(line.to_string()) {
            b.duplicate_lines += 1;
            continue;
        }

        // Cross-check against `adblock-rust 0.13.7` parser (for exact B3 2,936 reconciliation).
        let adblock_err = parse_filter(line, false, ParseOptions::default()).err();
        if adblock_err.is_some() {
            b.adblock_parser_rejected_total += 1;
        }

        if line.contains('\0') {
            b.skipped_malformed += 1;
            if adblock_err.is_some() {
                b.adblock_parser_rejected_in_malformed_bucket += 1;
            }
            if b.malformed_samples.len() < 20 {
                b.malformed_samples
                    .push((line_no, line.to_string(), "contains NUL byte".into()));
            }
            continue;
        }

        // 4. Cosmetic / scriptlet / extended CSS rules (never enter DNS)
        if is_cosmetic_line(line) {
            if let Some(err) = adblock_err {
                b.skipped_malformed += 1;
                b.adblock_parser_rejected_in_malformed_bucket += 1;
                if b.malformed_samples.len() < 20 {
                    b.malformed_samples
                        .push((line_no, line.to_string(), format!("{err}")));
                }
            } else {
                b.cosmetic_lines += 1;
            }
            continue;
        }

        // 5. Exception rules (`@@`) — condition D7.2(c): never blocked; host-only exceptions go to allow set
        if let Some(rest) = line.strip_prefix("@@") {
            if let Some(err) = adblock_err {
                b.skipped_malformed += 1;
                b.adblock_parser_rejected_in_malformed_bucket += 1;
                if b.malformed_samples.len() < 20 {
                    b.malformed_samples
                        .push((line_no, line.to_string(), format!("{err}")));
                }
            } else {
                b.allow_rules_parsed += 1;
                if let Some(d) = extract_allow_domain(rest) {
                    allow_domains.insert(d);
                }
            }
            continue;
        }

        // 6. Inspect D7.2(a) & (b): starts with `||` and NO `/` before `$` -> host-only candidate!
        let (body, modifiers) = split_abp_modifiers(line);
        if let Some(after_pipes) = body.strip_prefix("||") {
            if !after_pipes.contains('/') {
                let candidate_host = after_pipes.trim_end_matches('^').trim_end_matches('|');
                let has_wildcard_or_query = candidate_host.contains('?')
                    || candidate_host.contains('*')
                    || candidate_host.contains(':')
                    || candidate_host.contains('=');
                if !has_wildcard_or_query {
                    if let Some(host) = normalize_valid_hickory_domain(candidate_host) {
                        // Valid host-only `||H^` candidate — now classify strictly by D7.2(d)!
                        match classify_d72_modifiers(modifiers) {
                            D72ModDecision::AcceptNoOption => {
                                b.host_only_dns_accepted += 1;
                                b.host_only_dns_no_option += 1;
                                if !raw_blocks.insert(host.clone()) {
                                    b.duplicate_host_collisions += 1;
                                    let first = first_seen_host_rule
                                        .get(&host)
                                        .map(|(ln, r)| format!("L{ln}:{r}"))
                                        .unwrap_or_default();
                                    b.duplicate_host_collision_details.push((
                                        line_no,
                                        line.to_string(),
                                        format!("collides with {first} (host={host})"),
                                    ));
                                } else {
                                    first_seen_host_rule.insert(host, (line_no, line.to_string()));
                                }
                            }
                            D72ModDecision::AcceptThirdPartyOnly => {
                                b.host_only_dns_accepted += 1;
                                b.host_only_dns_third_party_only += 1;
                                if !raw_blocks.insert(host.clone()) {
                                    b.duplicate_host_collisions += 1;
                                    let first = first_seen_host_rule
                                        .get(&host)
                                        .map(|(ln, r)| format!("L{ln}:{r}"))
                                        .unwrap_or_default();
                                    b.duplicate_host_collision_details.push((
                                        line_no,
                                        line.to_string(),
                                        format!("collides with {first} (host={host})"),
                                    ));
                                } else {
                                    first_seen_host_rule.insert(host, (line_no, line.to_string()));
                                }
                            }
                            D72ModDecision::RejectPopupPopunder(group) => {
                                b.host_only_popup_popunder += 1;
                                *b.rejected_option_groups.entry(group).or_insert(0) += 1;
                                if adblock_err.is_some() {
                                    b.adblock_parser_rejected_in_popup_bucket += 1;
                                }
                            }
                            D72ModDecision::RejectOtherOption(group) => {
                                b.host_only_other_options += 1;
                                *b.rejected_option_groups.entry(group).or_insert(0) += 1;
                                if adblock_err.is_some() {
                                    b.adblock_parser_rejected_in_other_host_bucket += 1;
                                }
                            }
                        }
                        continue;
                    }
                }
            }
        }

        // 7. Non-host-only rules: if rejected by adblock-rust parser -> malformed bucket!
        if let Some(err) = adblock_err {
            b.skipped_malformed += 1;
            b.adblock_parser_rejected_in_malformed_bucket += 1;
            if b.malformed_samples.len() < 20 {
                b.malformed_samples
                    .push((line_no, line.to_string(), format!("{err}")));
            }
            continue;
        }

        // 8. Regex rules (`/pattern/`) -> extension DNR only
        if is_regex_rule(body) {
            b.skipped_regex += 1;
            continue;
        }

        // 9. Path rules (`||h/path`, `|http://...`, `/ads/...`, etc.) -> extension DNR only, NOT DNS
        b.skipped_path_or_non_host += 1;
    }

    let accounted = b.blank_lines
        + b.comment_and_header_lines
        + b.duplicate_lines
        + b.cosmetic_lines
        + b.allow_rules_parsed
        + b.skipped_regex
        + b.skipped_path_or_non_host
        + b.host_only_popup_popunder
        + b.host_only_other_options
        + b.host_only_dns_accepted
        + b.skipped_malformed;
    b.accounting_exact = accounted == b.total_lines_read;

    // D7.1: Keep EXACT accepted hostnames, removing only `@@` exceptions
    // and (when enabled) `is_forbidden_dns_block_domain`.
    let allow_hash: HashSet<String> = allow_domains.iter().cloned().collect();
    let mut final_domains: Vec<String> = Vec::with_capacity(raw_blocks.len());

    for host in raw_blocks {
        if enforce_forbidden_guard && is_forbidden_dns_block_domain(&host) {
            b.removed_by_d13_guard += 1;
            b.removed_by_d13_domains.push(host);
            continue;
        }
        if matches_domain_or_parent(&host, &allow_hash) {
            b.removed_by_allow += 1;
            continue;
        }
        final_domains.push(host);
    }

    if enforce_forbidden_guard {
        for &protected in MANDATORY_PROTECTED_CHECK_DOMAINS {
            if final_domains.binary_search(&protected.to_string()).is_ok() {
                return Err(DriveShiftError::Other(format!(
                    "SAFETY VIOLATION: forbidden domain `{protected}` entered final block set!"
                )));
            }
        }
    }

    b.unique_domains_final = final_domains.len();
    // D8.2 (Phương án 2 — triggered because Option 3 2x measured +23.11 MB WS > 20 MB in release):
    // Emit EXACTLY ONE LINE per accepted hostname `H`: `H.` (exact match + parent-walk in guard).
    b.lines_emitted = final_domains.len();

    let mut blocklist_text = String::with_capacity(final_domains.len() * 24);
    for h in &final_domains {
        blocklist_text.push_str(h);
        blocklist_text.push_str(".\n");
    }
    b.convert_ms = t_convert.elapsed().as_millis() as u64;

    // Load into real hickory-server 0.26.4 BlocklistZoneHandler (wildcard_match=false; parent-walk in guard).
    let t_load = Instant::now();
    let cfg = BlocklistConfig {
        wildcard_match: false,
        min_wildcard_depth: 2,
        lists: Vec::new(),
        sinkhole_ipv4: Some(Ipv4Addr::UNSPECIFIED),
        sinkhole_ipv6: Some(Ipv6Addr::UNSPECIFIED),
        block_message: None,
        ttl: 60,
        consult_action: BlocklistConsultAction::Disabled,
        log_clients: false,
    };
    let mut handler = BlocklistZoneHandler::try_from_config(Name::root(), cfg, None)
        .map_err(|e| DriveShiftError::Other(format!("BlocklistZoneHandler init failed: {e}")))?;
    handler
        .add(Cursor::new(blocklist_text.as_bytes()))
        .map_err(|e| DriveShiftError::Other(format!("BlocklistZoneHandler add failed: {e}")))?;
    b.load_ms = t_load.elapsed().as_millis() as u64;
    b.hickory_entry_count = handler.entry_count();
    b.hickory_silent_drops = b.lines_emitted.saturating_sub(b.hickory_entry_count);

    if b.hickory_silent_drops > 0 {
        for line in blocklist_text.lines() {
            if LowerName::from_str(line).is_err() {
                b.hickory_dropped_lines.push(line.to_string());
            }
        }
    }

    Ok((
        ConvertedBlocklist {
            domains: final_domains,
            allow_domains,
            blocklist_text,
            breakdown: b,
        },
        handler,
    ))
}

/// Verifies NONE of `MANDATORY_PROTECTED_CHECK_DOMAINS` (or sample subdomains) is blocked by `handler`.
pub async fn assert_no_protected_domain_blocked(handler: &BlocklistZoneHandler) -> Result<()> {
    let probes = [
        "googlevideo.com.",
        "rr3---sn-8pxuuxa.googlevideo.com.",
        "ytimg.com.",
        "i.ytimg.com.",
        "gstatic.com.",
        "fonts.gstatic.com.",
        "googleapis.com.",
        "youtubei.googleapis.com.",
        "youtube.com.",
        "accounts.google.com.",
        "google.com.",
    ];
    for q in probes {
        let name = LowerName::from(
            Name::from_ascii(q).map_err(|e| DriveShiftError::Other(e.to_string()))?,
        );
        let flow = handler
            .lookup(&name, RecordType::A, None, LookupOptions::default())
            .await;
        if !matches!(flow, LookupControlFlow::Skip) {
            return Err(DriveShiftError::Other(format!(
                "SAFETY VIOLATION: protected domain `{q}` was blocked by BlocklistZoneHandler!"
            )));
        }
    }
    Ok(())
}

/// Benchmarks `1,000` random hit queries and `1,000` non-blocklist miss queries against `BlocklistZoneHandler`.
pub async fn benchmark_blocklist_queries(
    handler: &BlocklistZoneHandler,
    domains: &[String],
    profile: &str,
) -> QueryLatencyBench {
    const N: usize = 1000;
    let mut rng: u64 = 0x5EED_D2B2_4100_9911;
    let mut next_u64 = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };

    let mut hit_times_ns = Vec::with_capacity(N);
    let mut hit_blocked = 0usize;
    if !domains.is_empty() {
        for i in 0..N {
            let idx = (next_u64() as usize) % domains.len();
            let base = &domains[idx];
            let q = if i % 2 == 0 {
                format!("{base}.")
            } else {
                format!("sub{i}.{base}.")
            };
            let name = LowerName::from(Name::from_ascii(&q).expect("valid domain"));
            let t0 = Instant::now();
            let flow = handler
                .lookup(&name, RecordType::A, None, LookupOptions::default())
                .await;
            let elapsed_ns = t0.elapsed().as_nanos() as u64;
            hit_times_ns.push(elapsed_ns);
            if matches!(flow, LookupControlFlow::Break(Ok(_))) {
                hit_blocked += 1;
            }
        }
    }

    let mut miss_times_ns = Vec::with_capacity(N);
    let mut miss_false_positives = 0usize;
    for i in 0..N {
        let r = next_u64() % 1_000_000;
        let q = format!("clean-host-{i}-{r}.driveshift-not-listed.invalid.");
        let name = LowerName::from(Name::from_ascii(&q).expect("valid miss domain"));
        let t0 = Instant::now();
        let flow = handler
            .lookup(&name, RecordType::A, None, LookupOptions::default())
            .await;
        let elapsed_ns = t0.elapsed().as_nanos() as u64;
        miss_times_ns.push(elapsed_ns);
        if matches!(flow, LookupControlFlow::Break(Ok(_))) {
            miss_false_positives += 1;
        }
    }

    hit_times_ns.sort_unstable();
    miss_times_ns.sort_unstable();

    let pct_us = |sorted_ns: &[u64], pct: usize| -> u64 {
        if sorted_ns.is_empty() {
            return 0;
        }
        let idx = ((sorted_ns.len() * pct) / 100).min(sorted_ns.len() - 1);
        sorted_ns[idx] / 1000
    };

    QueryLatencyBench {
        profile: profile.to_string(),
        hit_queries: hit_times_ns.len(),
        hit_blocked,
        hit_p50_us: pct_us(&hit_times_ns, 50),
        hit_p99_us: pct_us(&hit_times_ns, 99),
        miss_queries: miss_times_ns.len(),
        miss_false_positives,
        miss_p50_us: pct_us(&miss_times_ns, 50),
        miss_p99_us: pct_us(&miss_times_ns, 99),
    }
}

/// Formats `coverage-report.md` with Section 3 exact line accounting & D7.2 option breakdown.
pub fn format_coverage_report_md(
    input_path: &str,
    b: &ListGenBreakdown,
    working_set_delta_mb: Option<f64>,
    bench: Option<&QueryLatencyBench>,
) -> String {
    let mut md = String::new();
    md.push_str("# DriveShift Anti-Ads Layer B — Domain Blocklist Coverage Report (P0.7 D7.1+D7.2+D8.2 Option 2)\n\n");
    md.push_str(&format!("- **Input filter list:** `{input_path}`\n"));
    md.push_str("- **Target engine:** `hickory-server 0.26.4` (`BlocklistZoneHandler`, `wildcard_match=false` + parent-walk in `DriveShiftBlocklistGuardHandler`)\n");
    md.push_str("- **Output format:** `antiads-domain-blocklist.txt` (sorted, deduplicated, **1 line per hostname**: `H.` per D8.2 Option 2)\n\n");

    md.push_str("## 1. Full Line Accounting (Section 3 — Every Line Accounted)\n\n");
    md.push_str("| Group | Count | Destination |\n| :--- | ---: | :--- |\n");
    md.push_str(&format!("| blank | {} | drop |\n", b.blank_lines));
    md.push_str(&format!("| comment/header | {} | drop |\n", b.comment_and_header_lines));
    md.push_str(&format!("| duplicate | {} | drop |\n", b.duplicate_lines));
    md.push_str(&format!("| cosmetic (`##`/`#@#`/`#$#`/`#?#`) | {} | Extension cosmetic/scriptlet only |\n", b.cosmetic_lines));
    md.push_str(&format!("| allow exception (`@@`) | {} | Exception allow set (never blocked) |\n", b.allow_rules_parsed));
    md.push_str(&format!("| regex (`/pattern/`) | {} | Extension DNR only |\n", b.skipped_regex));
    md.push_str(&format!("| path / non-host-only (`||h/path`, `|http://`, etc.) | {} | Extension DNR only (NOT DNS) |\n", b.skipped_path_or_non_host));
    md.push_str(&format!("| host-only `$popup`/`$popunder` | {} | Scriptlet S1 no-popups-target (NOT DNS) |\n", b.host_only_popup_popunder));
    md.push_str(&format!("| host-only `domain=`/type/other options | {} | Extension only (NOT DNS) |\n", b.host_only_other_options));
    md.push_str(&format!("| host-only no-option (`{}`) + `$third-party` (`{}`) | {} | DNS (`H.` + parent-walk) |\n", b.host_only_dns_no_option, b.host_only_dns_third_party_only, b.host_only_dns_accepted));
    md.push_str(&format!("| malformed (remaining parser rejected) | {} | drop |\n", b.skipped_malformed));
    md.push_str(&format!("| **TOTAL (`accounting_exact={}`)** | **{}** | `== total_lines_read` |\n\n", b.accounting_exact, b.total_lines_read));

    md.push_str("## 2. D7.2 Rejected Host-Only Option Breakdown\n\n");
    md.push_str("| Rejected Option Group | Count |\n| :--- | ---: |\n");
    for (k, v) in &b.rejected_option_groups {
        md.push_str(&format!("| `{k}` | {v} |\n"));
    }
    md.push('\n');

    md.push_str("## 3. B3 Malformed Reconciliation (2,936)\n\n");
    md.push_str(&format!("- `adblock_parser_rejected_total`: **{}**\n", b.adblock_parser_rejected_total));
    md.push_str(&format!("- In `host-only $popup/$popunder`: **{}**\n", b.adblock_parser_rejected_in_popup_bucket));
    md.push_str(&format!("- In `host-only other options`: **{}**\n", b.adblock_parser_rejected_in_other_host_bucket));
    md.push_str(&format!("- In `malformed` bucket: **{}**\n\n", b.adblock_parser_rejected_in_malformed_bucket));

    md.push_str("## 4. Hickory Zone Summary\n\n");
    md.push_str(&format!("- Accepted D7.2 host-only rules: **{}**\n", b.host_only_dns_accepted));
    md.push_str(&format!("- Duplicate host collisions across options (`||h^` vs `||h^$third-party`): **{}**\n", b.duplicate_host_collisions));
    md.push_str(&format!("- Removed by `@@` allow set: **{}**\n", b.removed_by_allow));
    md.push_str(&format!("- Removed by `is_forbidden_dns_block_domain`: **{}**\n", b.removed_by_d13_guard));
    md.push_str(&format!("- Unique final blocked hostnames (`N`): **{}**\n", b.unique_domains_final));
    md.push_str(&format!("- Lines emitted (`1 * N`: `H.` per D8.2 Option 2): **{}**\n", b.lines_emitted));
    md.push_str(&format!("- `BlocklistZoneHandler::entry_count()` (`.len()`): **{}**\n", b.hickory_entry_count));
    md.push_str(&format!("- Silent drops (`lines_emitted - entry_count`): **{}**\n", b.hickory_silent_drops));
    md.push_str(&format!("- Convert time: **{} ms**, Load time: **{} ms**\n", b.convert_ms, b.load_ms));
    if let Some(ws_mb) = working_set_delta_mb {
        md.push_str(&format!("- WorkingSet delta holding `BlocklistZoneHandler`: **+{ws_mb:.2} MB**\n"));
    }
    if let Some(q) = bench {
        md.push_str(&format!(
            "- Bench ({}): hit **{}/{}** (p50={} µs, p99={} µs), miss FP **{}** (p50={} µs, p99={} µs)\n",
            q.profile, q.hit_blocked, q.hit_queries, q.hit_p50_us, q.hit_p99_us,
            q.miss_false_positives, q.miss_p50_us, q.miss_p99_us
        ));
    }
    md
}

/// Writes `antiads-domain-blocklist.txt` and `coverage-report.md` into `out_dir`.
pub fn write_listgen_outputs(
    out_dir: &Path,
    converted: &ConvertedBlocklist,
    report_md: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    fs::create_dir_all(out_dir).map_err(|e| DriveShiftError::io(out_dir, e))?;
    let list_path = out_dir.join("antiads-domain-blocklist.txt");
    let report_path = out_dir.join("coverage-report.md");
    fs::write(&list_path, &converted.blocklist_text)
        .map_err(|e| DriveShiftError::io(&list_path, e))?;
    fs::write(&report_path, report_md).map_err(|e| DriveShiftError::io(&report_path, e))?;
    Ok((list_path, report_path))
}

// ============================================================================
// Internal Rule Parsers (D7.1 + D7.2 — Exact Hostnames Only)
// ============================================================================

enum D72ModDecision {
    AcceptNoOption,
    AcceptThirdPartyOnly,
    RejectPopupPopunder(String),
    RejectOtherOption(String),
}

fn classify_d72_modifiers(modifiers: Option<&str>) -> D72ModDecision {
    let Some(raw) = modifiers else {
        return D72ModDecision::AcceptNoOption;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return D72ModDecision::AcceptNoOption;
    }
    let parts: Vec<String> = trimmed
        .split(',')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return D72ModDecision::AcceptNoOption;
    }
    // D7.2(d): ONLY exact single option `third-party` is accepted!
    if parts.len() == 1 && parts[0] == "third-party" {
        return D72ModDecision::AcceptThirdPartyOnly;
    }

    // Classify primary rejection reason for reporting table (D7.2).
    if parts
        .iter()
        .any(|p| p == "popup" || p == "popunder" || p == "~popup")
    {
        let label = if parts.iter().any(|p| p == "popunder") {
            "popunder"
        } else {
            "popup"
        };
        return D72ModDecision::RejectPopupPopunder(label.to_string());
    }

    let primary = if parts.iter().any(|p| p.starts_with("domain=")) {
        "domain="
    } else if parts.iter().any(|p| p.starts_with("denyallow=")) {
        "denyallow="
    } else if parts.iter().any(|p| p.starts_with("redirect")) {
        "redirect"
    } else if parts.iter().any(|p| p.starts_with("removeparam")) {
        "removeparam"
    } else if parts.iter().any(|p| p.starts_with("rewrite")) {
        "rewrite"
    } else if parts.iter().any(|p| p.starts_with("replace")) {
        "replace"
    } else if parts.iter().any(|p| p.starts_with("csp")) {
        "csp"
    } else if parts.iter().any(|p| p == "document" || p == "doc") {
        "document"
    } else if parts.iter().any(|p| p == "subdocument" || p == "frame") {
        "subdocument"
    } else if parts.iter().any(|p| p == "script") {
        "script"
    } else if parts.iter().any(|p| p == "image") {
        "image"
    } else if parts.iter().any(|p| p == "xmlhttprequest" || p == "xhr") {
        "xmlhttprequest"
    } else if parts.iter().any(|p| p == "stylesheet" || p == "css") {
        "stylesheet"
    } else if parts.iter().any(|p| p == "websocket") {
        "websocket"
    } else if parts.iter().any(|p| p == "ping") {
        "ping"
    } else if parts.iter().any(|p| p == "media") {
        "media"
    } else if parts.iter().any(|p| p == "font") {
        "font"
    } else if parts.iter().any(|p| p == "object") {
        "object"
    } else if parts.iter().any(|p| p == "other") {
        "other"
    } else if parts.iter().any(|p| p == "3p") {
        "3p"
    } else if parts.iter().any(|p| p == "~third-party" || p == "1p") {
        "first-party (~third-party)"
    } else if parts.iter().any(|p| p == "important") {
        "important"
    } else if parts.iter().any(|p| p == "all") {
        "all"
    } else {
        "other_option"
    };

    D72ModDecision::RejectOtherOption(primary.to_string())
}

fn is_cosmetic_line(line: &str) -> bool {
    line.contains("##")
        || line.contains("#@#")
        || line.contains("#$#")
        || line.contains("#@$#")
        || line.contains("#?#")
        || line.contains("#@?#")
}

fn is_regex_rule(body: &str) -> bool {
    body.len() >= 2 && body.starts_with('/') && body.ends_with('/')
}

fn split_abp_modifiers(line: &str) -> (&str, Option<&str>) {
    if let Some(idx) = line.rfind('$') {
        let body = &line[..idx];
        let mods = &line[idx + 1..];
        if !body.is_empty() && !mods.contains('/') {
            return (body.trim(), Some(mods.trim()));
        }
    }
    (line, None)
}

fn extract_allow_domain(after_at_at: &str) -> Option<String> {
    let (body, mods) = split_abp_modifiers(after_at_at.trim());
    if let Some(m) = mods {
        for part in m.split(',') {
            let p = part.trim().to_ascii_lowercase();
            if !matches!(p.as_str(), "" | "document" | "important" | "third-party") {
                return None;
            }
        }
    }
    let after_pipes = body.trim().strip_prefix("||")?;
    if after_pipes.contains('/')
        || after_pipes.contains('?')
        || after_pipes.contains('*')
        || after_pipes.contains(':')
    {
        return None;
    }
    let cleaned = after_pipes.trim_end_matches('^').trim_end_matches('|');
    normalize_valid_hickory_domain(cleaned)
}

/// Validates that `raw` is a clean ASCII multi-label DNS hostname (not an IP address) AND that
/// `*.<host>.` parses cleanly via `hickory_proto::rr::LowerName::from_str` (zero silent drops).
pub fn normalize_valid_hickory_domain(raw: &str) -> Option<String> {
    let norm = normalize_dns_domain(raw)?;
    if norm.parse::<Ipv4Addr>().is_ok() || norm.parse::<Ipv6Addr>().is_ok() {
        return None;
    }
    let labels: Vec<&str> = norm.split('.').collect();
    if labels.len() < 2 {
        return None;
    }
    let tld = labels.last()?;
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    LowerName::from_str(&format!("{norm}.")).ok()?;
    LowerName::from_str(&format!("*.{norm}.")).ok()?;
    Some(norm)
}

fn matches_domain_or_parent(domain: &str, set: &HashSet<String>) -> bool {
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
