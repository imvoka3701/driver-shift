//! DriveShift P0.8-CONT Verification Tests (Step 4 X.509, Step 1 Q1 Units/Diff, Step 3 Q3a Chrome Cap).
//! Strictly within Extended L23 allowlist (`crates/drive-core/tests/p08_*.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use adblock::lists::{parse_filter, ParseOptions, ParsedLine};
use drive_core::antiads::ca_cert::{
    DriveShiftLocalCa, MAX_LEAF_VALIDITY_DAYS, ROOT_CA_NOT_AFTER_YMD, ROOT_CA_NOT_BEFORE_YMD,
};
use drive_core::antiads::config::{default_bypass_mitm, normalize_domain};
use drive_core::antiads::core_engine::CoreEngine;
use drive_core::antiads::dns_sinkhole::list_gen::convert_adblock_to_domain_blocklist;
use drive_core::antiads::dns_sinkhole::DnsSinkholeServer;
use drive_core::antiads::local_proxy::{
    audit_tier1_enforceability, is_protected_shared_domain, parse_blocked_domains_set,
    LocalFilteringProxyServer, ECOMMERCE_WHITELIST_DOMAINS,
};
use drive_core::antiads::stats_log::DomainStatsTracker;
use tokio::net::TcpStream;

fn canonical_list_paths() -> (PathBuf, PathBuf) {
    let dir = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into()))
        .join("DriveShift")
        .join("antiads")
        .join("lists");
    (
        dir.join("merged_real_lists.txt"),
        dir.join("antiads-domain-blocklist.txt"),
    )
}

/// Step 4 (Item 4.4): Dump real X.509 properties of production leaf cert (now-1d..now+365d)
/// and Root CA via Windows X509Certificate2 (exact notBefore, notAfter, validity_days, SAN[], EKU, basicConstraints).
#[test]
fn p08_step4_x509_leaf_and_root_props() {
    let (ca, mat) = DriveShiftLocalCa::generate_new().expect("generate Root CA");
    let bypass = default_bypass_mitm();

    // Negative check: facebook.com MUST still be refused
    let fb_err = ca
        .mint_leaf_der_for_host("facebook.com", &bypass)
        .expect_err("facebook.com MUST be refused");
    println!("STEP4_NEGATIVE_FACEBOOK={fb_err}");
    assert!(
        ca.mint_synthetic_local_test_leaf("facebook.com", 1, 1459)
            .is_err(),
        "synthetic local helper MUST refuse real domains"
    );

    let leaf_der = ca
        .mint_leaf_der_for_host("www.youtube.com", &bypass)
        .expect("mint www.youtube.com leaf DER");

    let tmp_dir = std::env::temp_dir().join(format!(
        "ds-p08-x509-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let root_cer = tmp_dir.join("root.cer");
    let leaf_cer = tmp_dir.join("leaf.cer");
    std::fs::write(&root_cer, &mat.ca_cert_der).unwrap();
    std::fs::write(&leaf_cer, &leaf_der).unwrap();

    let ps_script = format!(
        r#"
$ErrorActionPreference = 'Stop'
function Inspect-Cert([string]$Label, [string]$Path) {{
  $c = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($Path)
  $nb = $c.NotBefore.ToUniversalTime()
  $na = $c.NotAfter.ToUniversalTime()
  $days = [math]::Round(($na - $nb).TotalDays, 2)
  $bc = ($c.Extensions | Where-Object {{ $_.Oid.Value -eq '2.5.29.19' }} | ForEach-Object {{ $_.Format($false) }}) -join '; '
  $eku = ($c.Extensions | Where-Object {{ $_.Oid.Value -eq '2.5.29.37' }} | ForEach-Object {{ $_.Format($false) }}) -join '; '
  $san = ($c.Extensions | Where-Object {{ $_.Oid.Value -eq '2.5.29.17' }} | ForEach-Object {{ $_.Format($false) }}) -join '; '
  Write-Output ("=== X509_" + $Label + " ===")
  Write-Output ("subject=" + $c.Subject)
  Write-Output ("issuer=" + $c.Issuer)
  Write-Output ("notBefore=" + $nb.ToString("yyyy-MM-ddTHH:mm:ssZ"))
  Write-Output ("notAfter=" + $na.ToString("yyyy-MM-ddTHH:mm:ssZ"))
  Write-Output ("validity_days=" + $days)
  Write-Output ("SAN=[" + $san + "]")
  Write-Output ("EKU=" + $eku)
  Write-Output ("basicConstraints=" + $bc)
  Write-Output ("serial=" + $c.SerialNumber)
}}
Inspect-Cert "LEAF" "{}"
Inspect-Cert "ROOT_CA" "{}"
"#,
        leaf_cer.display().to_string().replace('\\', "\\\\"),
        root_cer.display().to_string().replace('\\', "\\\\")
    );

    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_script])
        .output()
        .expect("run powershell X509Certificate2 inspector");

    let _ = std::fs::remove_dir_all(&tmp_dir);

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    println!("{stdout}");
    println!(
        "CHAIN_ARCHITECTURE=2_LEVEL_DIRECT (Root CA -> Leaf; intermediate_ca=false; root_window={:?}..{:?})",
        ROOT_CA_NOT_BEFORE_YMD, ROOT_CA_NOT_AFTER_YMD
    );
    assert!(
        out.status.success(),
        "PowerShell X509 inspection failed: {stderr}"
    );

    // Parse exact validity_days from X509_LEAF section
    let mut in_leaf = false;
    let mut leaf_days: Option<f64> = None;
    let mut leaf_san = String::new();
    let mut leaf_eku = String::new();
    let mut leaf_bc = String::new();
    for line in stdout.lines() {
        let t = line.trim();
        if t == "=== X509_LEAF ===" {
            in_leaf = true;
            continue;
        }
        if t == "=== X509_ROOT_CA ===" {
            in_leaf = false;
            continue;
        }
        if in_leaf {
            if let Some(v) = t.strip_prefix("validity_days=") {
                leaf_days = v.parse::<f64>().ok();
            } else if let Some(v) = t.strip_prefix("SAN=") {
                leaf_san = v.to_string();
            } else if let Some(v) = t.strip_prefix("EKU=") {
                leaf_eku = v.to_string();
            } else if let Some(v) = t.strip_prefix("basicConstraints=") {
                leaf_bc = v.to_string();
            }
        }
    }

    let days = leaf_days.expect("parsed leaf validity_days");
    assert!(
        days > 0.0 && days <= MAX_LEAF_VALIDITY_DAYS as f64,
        "Leaf validity_days ({days}) MUST be <= {MAX_LEAF_VALIDITY_DAYS}"
    );
    assert!(
        leaf_san.contains("www.youtube.com"),
        "Leaf SAN must contain www.youtube.com, got: {leaf_san}"
    );
    assert!(
        leaf_eku.contains("1.3.6.1.5.5.7.3.1") || leaf_eku.to_ascii_lowercase().contains("server"),
        "Leaf EKU must include serverAuth, got: {leaf_eku}"
    );
    let bc_low = leaf_bc.to_ascii_lowercase();
    assert!(
        bc_low.contains("end entity") || bc_low.contains("ca=false") || bc_low.contains("ca:false"),
        "Leaf basicConstraints must be CA:false / End Entity, got: {leaf_bc}"
    );
}

/// Step 1 (Q1): Exact unit-separated accounting table + exhaustive host-by-host discrepancy list
/// between `unique_domains_final (host)` (97,410), `blocked_domains_set (host)`, `host_entry_count (entry, .len())`,
/// and `rules_enforceable_at_tier1 (rule)`.
#[tokio::test]
async fn p08_step1_q1_units_and_host_discrepancies() {
    let (merged_path, dns_path) = canonical_list_paths();
    assert!(
        merged_path.is_file() && dns_path.is_file(),
        "Canonical lists missing: {} / {}",
        merged_path.display(),
        dns_path.display()
    );

    let merged_text = std::fs::read_to_string(&merged_path).unwrap();
    let dns_text = std::fs::read_to_string(&dns_path).unwrap();

    // 1. Re-run Layer B list generator on merged_real_lists.txt (exact host-only pipeline)
    let (converted, _zone) =
        convert_adblock_to_domain_blocklist(&merged_text, &[]).expect("convert real list");

    // 2. Load real `antiads-domain-blocklist.txt` into Hickory `BlocklistZoneHandler` and read real `.len()`
    let srv = DnsSinkholeServer::start_from_blocklist_text(
        Ipv4Addr::LOCALHOST,
        0,
        None,
        false,
        &dns_text,
        &[],
        vec![IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))],
        Arc::new(DomainStatsTracker::new()),
        false,
    )
    .await
    .expect("start hickory BlocklistZoneHandler");
    let host_entry_count = srv.hickory_entries();
    srv.shutdown().await;

    // 3. Parse blocked_domains_set used by Tier 1 LocalProxy and run Tier 1 enforceability audit
    let blocked_domains_set = parse_blocked_domains_set(&dns_text);
    let audit = audit_tier1_enforceability(&merged_text, &blocked_domains_set);

    // 4. Build exact source line index from merged_real_lists.txt for every host-only rule
    let mut host_source_lines: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    let mut seen_rule_lines: HashSet<&str> = HashSet::new();
    let mut tier1_enforced_hosts: BTreeSet<String> = BTreeSet::new();
    let mut tier1_host_rule_counts: BTreeMap<String, usize> = BTreeMap::new();

    for (idx, raw_line) in merged_text
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
    {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with('!')
            || line.starts_with('[')
            || line.starts_with("# ")
            || line == "#"
        {
            continue;
        }
        if !seen_rule_lines.insert(line) {
            continue;
        }
        let Ok(parsed) = parse_filter(line, false, ParseOptions::default()) else {
            continue;
        };
        if let ParsedLine::Network(_) = parsed {
            if line.starts_with("@@") {
                continue;
            }
            let (pattern, opt_str) = match line.split_once('$') {
                Some((p, o)) => (p, Some(o)),
                None => (line, None),
            };
            let opts: Vec<&str> = opt_str
                .map(|s| s.split(',').map(str::trim).filter(|o| !o.is_empty()).collect())
                .unwrap_or_default();
            let valid_opt =
                opts.is_empty() || (opts.len() == 1 && opts[0].eq_ignore_ascii_case("third-party"));
            if !valid_opt {
                continue;
            }
            if let Some(rest) = pattern.strip_prefix("||") {
                if !rest.contains('/') && !rest.contains('*') {
                    let host_part = rest.strip_suffix('^').unwrap_or(rest);
                    if let Some(norm) = normalize_domain(host_part) {
                        host_source_lines
                            .entry(norm.clone())
                            .or_default()
                            .push((line_no, line.to_string()));
                        // Mirror audit_tier1_enforceability exact condition:
                        let has_caret = rest.ends_with('^');
                        let safe = !is_protected_shared_domain(&norm)
                            && !ECOMMERCE_WHITELIST_DOMAINS
                                .iter()
                                .any(|d| norm == *d || norm.ends_with(&format!(".{d}")));
                        if has_caret && safe && blocked_domains_set.contains(&norm) {
                            tier1_enforced_hosts.insert(norm.clone());
                            *tier1_host_rule_counts.entry(norm).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
    }

    let mut dns_file_hosts: BTreeSet<String> = BTreeSet::new();
    let mut rejected_by_normalize_domain: Vec<(usize, String)> = Vec::new();
    for (idx, raw) in dns_text.lines().enumerate() {
        let l = raw.split('#').next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        match normalize_domain(l) {
            Some(norm) => {
                dns_file_hosts.insert(norm);
            }
            None => {
                rejected_by_normalize_domain.push((idx + 1, l.to_string()));
            }
        }
    }

    println!("=== Q1 EXACT UNIT-SEPARATED TABLE (L24) ===");
    println!("rules_total (rule)                     = {}", audit.rules_total);
    println!(
        "rules_enforceable_at_tier1 (rule)      = {}",
        audit.rules_enforceable_at_tier1
    );
    println!(
        "dropped_no_page_context (rule)         = {}",
        audit.dropped_no_page_context
    );
    println!(
        "dropped_$third_party (rule)            = {}",
        audit.dropped_third_party
    );
    println!(
        "host_only_valid (host)                 = {}",
        converted.breakdown.host_only_dns_accepted
    );
    println!(
        "unique_domains_final (host)            = {}",
        converted.breakdown.unique_domains_final
    );
    println!(
        "host_entry_count (entry, .len())       = {}  [D8.2 Option 2: 1x host exact entry `H.` + parent-walk in guard; 2x wildcard mode was ruled out at +23.11 MB RAM]",
        host_entry_count
    );
    println!(
        "tier1_blocked_domains_set (host)       = {}",
        blocked_domains_set.len()
    );
    println!(
        "tier1_unique_enforced_hosts (host)     = {}",
        tier1_enforced_hosts.len()
    );
    println!(
        "tier1_duplicate_host_rules (rule)      = {}",
        audit.rules_enforceable_at_tier1 - tier1_enforced_hosts.len()
    );

    println!("\n=== DIFF 0: lines in antiads-domain-blocklist.txt ({}) REJECTED by config::normalize_domain ===",
        converted.breakdown.unique_domains_final
    );
    println!("dns_line | raw_entry | reason | source_lines_in_merged_real_lists.txt");
    for (ln, raw_entry) in &rejected_by_normalize_domain {
        let needle = raw_entry.trim_end_matches('.');
        let hits: Vec<String> = merged_text
            .trim_start_matches('\u{feff}')
            .lines()
            .enumerate()
            .filter(|(_, l)| l.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()))
            .take(4)
            .map(|(i, l)| format!("L{}:`{}`", i + 1, l.trim()))
            .collect();
        println!(
            "DNS_L{ln} | {raw_entry} | rejected_by_config::normalize_domain (e.g. contains underscore or non-LDH char accepted by hickory LowerName) | {}",
            hits.join("; ")
        );
    }
    println!("DIFF_0_REJECTED_BY_NORMALIZE={}", rejected_by_normalize_domain.len());

    println!("\n=== DIFF A: dns_file_hosts ({}) MINUS tier1_blocked_domains_set ({}) ===",
        dns_file_hosts.len(),
        blocked_domains_set.len()
    );
    println!("host | reason | source_lines_in_merged_real_lists.txt");
    for h in &dns_file_hosts {
        if !blocked_domains_set.contains(h) {
            let reason = if is_protected_shared_domain(h) {
                "filtered_by_is_protected_shared_domain (is_hardcoded_never_block or FORBIDDEN_DNS_GUARD_DOMAINS)"
            } else {
                "other_parse_filter"
            };
            let lines = host_source_lines
                .get(h)
                .map(|v| {
                    v.iter()
                        .map(|(ln, txt)| format!("L{ln}:`{txt}`"))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .unwrap_or_else(|| "<not found>".into());
            println!("{h} | {reason} | {lines}");
        }
    }

    println!(
        "\n=== DIFF B: dns_file_hosts ({}) MINUS tier1_unique_enforced_hosts ({}) ===",
        dns_file_hosts.len(),
        tier1_enforced_hosts.len()
    );
    println!("host | reason | source_lines_in_merged_real_lists.txt");
    let mut diff_b_count = 0usize;
    for h in &dns_file_hosts {
        if !tier1_enforced_hosts.contains(h) {
            diff_b_count += 1;
            let srcs = host_source_lines.get(h);
            let reason = if is_protected_shared_domain(h) {
                "is_protected_shared_domain (hardcoded never-block)"
            } else if ECOMMERCE_WHITELIST_DOMAINS
                .iter()
                .any(|d| h == d || h.ends_with(&format!(".{d}")))
            {
                "D2_ECOMMERCE_WHITELIST_DOMAINS"
            } else if let Some(v) = srcs {
                let any_no_caret = v.iter().any(|(_, txt)| {
                    let pat = txt.split('$').next().unwrap_or(txt);
                    !pat.ends_with('^')
                });
                if any_no_caret {
                    "missing_trailing_caret_in_source_rule (e.g. ||host without ^ -> counted in dropped_path_or_regex by audit_tier1_enforceability, but ACCEPTED by Layer B list_gen)"
                } else {
                    "other_rule_filter"
                }
            } else {
                "not_matched_in_adblock_parse_filter (e.g. raw line rejected by adblock-rust parse_filter or syntax variant)"
            };
            let lines = srcs
                .map(|v| {
                    v.iter()
                        .map(|(ln, txt)| format!("L{ln}:`{txt}`"))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .unwrap_or_else(|| {
                    // Fallback grep in merged_real_lists.txt
                    let hits: Vec<String> = merged_text
                        .trim_start_matches('\u{feff}')
                        .lines()
                        .enumerate()
                        .filter(|(_, l)| l.contains(h.as_str()))
                        .take(4)
                        .map(|(i, l)| format!("L{}:`{}`", i + 1, l.trim()))
                        .collect();
                    if hits.is_empty() {
                        "<no raw line match>".into()
                    } else {
                        hits.join("; ")
                    }
                });
            println!("{h} | {reason} | {lines}");
        }
    }
    println!("DIFF_B_TOTAL_HOSTS={diff_b_count}");

    println!(
        "\n=== DIFF C: hosts with >1 rule counted in rules_enforceable_at_tier1 (rule vs unique host delta) ==="
    );
    let mut multi_rule_extra = 0usize;
    for (h, cnt) in &tier1_host_rule_counts {
        if *cnt > 1 {
            multi_rule_extra += cnt - 1;
            let lines = host_source_lines
                .get(h)
                .map(|v| {
                    v.iter()
                        .map(|(ln, txt)| format!("L{ln}:`{txt}`"))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .unwrap_or_default();
            println!("{h} | rule_count={cnt} (+{} rule) | {lines}", cnt - 1);
        }
    }
    let norm_rejected = rejected_by_normalize_domain.len();
    println!(
        "RECONCILIATION: unique_domains_final({}) - DIFF_0_NORM_REJECTED({}) - DIFF_B_HOSTS({}) + MULTI_RULE_EXTRA({}) = {} == rules_enforceable_at_tier1({})",
        converted.breakdown.unique_domains_final,
        norm_rejected,
        diff_b_count,
        multi_rule_extra,
        converted.breakdown.unique_domains_final - norm_rejected - diff_b_count + multi_rule_extra,
        audit.rules_enforceable_at_tier1
    );

    assert!(audit.accounting_exact);
    assert!(
        converted.breakdown.unique_domains_final >= 90_000,
        "expected >= 90,000 unique domains from real lists, got {}",
        converted.breakdown.unique_domains_final
    );
    assert_eq!(host_entry_count, converted.breakdown.unique_domains_final);
    assert_eq!(
        converted.breakdown.unique_domains_final - norm_rejected - diff_b_count + multi_rule_extra,
        audit.rules_enforceable_at_tier1
    );
}

/// Step 3 (Q3a): Spin up real LocalFilteringProxyServer with max_conns=2, saturate both slots,
/// launch REAL HEADED Chrome against it, capture screenshot + DOM error text proving exactly what Chrome renders!
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Launches real headed Chrome; run explicitly with --ignored --nocapture"]
async fn p08_q3a_chrome_screenshot_on_conn_limit_503() {
    let engine = Arc::new(CoreEngine::compile_with_cache("", &[], None).unwrap());
    let srv = LocalFilteringProxyServer::start_with_max_conns(
        0,
        2,
        engine,
        Arc::new(HashSet::new()),
        &[],
        Vec::new(),
        None,
        false,
        Arc::new(DomainStatsTracker::new()),
    )
    .await
    .expect("start low-cap proxy");
    let addr = srv.bound_addr();

    // Hold BOTH 2 slots open continuously so any Chrome request hits cap -> 250ms queue -> HTTP 503!
    let _hold1 = TcpStream::connect(addr).await.unwrap();
    let _hold2 = TcpStream::connect(addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(120)).await;

    let screenshot_out = std::env::var("P08_Q3A_SCREENSHOT")
        .unwrap_or_else(|_| r"d:\DriverShift\dist\p08\q3a_chrome_conn_limit_503.png".to_string());
    if let Some(parent) = std::path::Path::new(&screenshot_out).parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let js_path = std::env::temp_dir().join("ds-p08-q3a-chrome.cjs");
    let ud_path = std::env::temp_dir().join(format!(
        "ds-p08-q3a-ud-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    let js_code = r#"
const fs = require("node:fs");
const { spawn, execSync } = require("node:child_process");
(async () => {
  const proxyAddr = process.argv[2];
  const ud = process.argv[3];
  const shotPath = process.argv[4];
  const port = 9644;
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${port}`,
    `--proxy-server=http://${proxyAddr}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--window-size=1100,760",
    "about:blank"
  ], { stdio: "ignore" });
  try {
    let target = null;
    for (let i = 0; i < 60; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${port}/json/list`);
        const list = await r.json();
        target = list.find(t => t.type === "page");
        if (target) break;
      } catch {}
      await new Promise(r => setTimeout(r, 250));
    }
    if (!target) throw new Error("CDP target not found");
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let id = 1; const pending = new Map();
    const events = [];
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (m.method === "Network.responseReceived") {
        events.push(`RESP:${m.params.response.status}:${m.params.response.statusText}:${m.params.response.url}`);
      }
      if (m.method === "Network.loadingFailed") {
        events.push(`FAIL:${m.params.errorText}:${m.params.type}`);
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++;
      const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
      pending.set(i, (v) => { clearTimeout(t); res(v); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");
    // 1) Navigate to HTTPS site (CONNECT hits 503 Service Unavailable)
    await send("Page.navigate", { url: "https://example.com/" });
    await new Promise(r => setTimeout(r, 2500));
    const domText = (await send("Runtime.evaluate", {
      returnByValue: true,
      expression: "document.body ? document.body.innerText.replace(/\\s+/g, ' ').trim() : ''"
    }))?.result?.value || "";
    const shot = await send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(shotPath, Buffer.from(shot.data, "base64"));
    console.log("Q3A_CHROME_EVENTS=" + JSON.stringify(events));
    console.log("Q3A_CHROME_DOM_TEXT=" + domText);
    console.log("Q3A_SCREENSHOT_SAVED=" + shotPath);
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
"#;
    std::fs::write(&js_path, js_code).unwrap();

    let js_arg = js_path.to_string_lossy().to_string();
    let addr_arg = addr.to_string();
    let ud_arg = ud_path.to_string_lossy().to_string();
    let shot_arg = screenshot_out.clone();
    let out = tokio::task::spawn_blocking(move || {
        Command::new("node")
            .args([&js_arg, &addr_arg, &ud_arg, &shot_arg])
            .output()
    })
    .await
    .unwrap()
    .expect("run node Q3a Chrome harness");

    let _ = std::fs::remove_file(&js_path);
    let _ = std::fs::remove_dir_all(&ud_path);

    let snap = srv.stats_snapshot();
    println!("{}", String::from_utf8_lossy(&out.stdout));
    if !out.stderr.is_empty() {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    }
    println!(
        "Q3A_PROXY_STATS: active={} peak={} conn_limit_hits={} conn_limit_rejected_503={}",
        snap.active_connections,
        snap.peak_active_connections,
        snap.conn_limit_hits,
        snap.conn_limit_rejected_503
    );

    assert!(out.status.success(), "Q3a Chrome harness failed");
    assert!(snap.conn_limit_hits >= 1);
    assert!(snap.conn_limit_rejected_503 >= 1);
    assert!(std::path::Path::new(&screenshot_out).is_file());

    srv.shutdown().await;
}
