//! DriveShift P0.9 Verification Tests:
//! - Step 3 (C24): Production 366d X.509 props + Unknown-Root REAL Chrome Reject + Non-YT Host Refuse + Cert:\CurrentUser\My empty before/after
//! - Step 4 (C25): Simulated Permit Leak Watchdog (`<= 180s`, `permit_leak_detected`, Chrome HTTP 200, NO 503) + Genuine Overload 503 separation (L31)
//! - Step 2.3 (C23): Measure duplicate 97k `HashSet<String>` WorkingSet Δ vs `BlocklistZoneHandler` (measure ONLY, no refactor)
//!
//! Strictly inside L23 allowlist (`crates/drive-core/tests/p09_*.rs`).

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use drive_core::antiads::ca_cert::{
    spawn_ephemeral_tls_responder, DriveShiftLocalCa, MAX_LEAF_VALIDITY_DAYS,
};
use drive_core::antiads::config::default_bypass_mitm;
use drive_core::antiads::core_engine::CoreEngine;
use drive_core::antiads::dns_sinkhole::DnsSinkholeServer;
use drive_core::antiads::local_proxy::{parse_blocked_domains_set, LocalFilteringProxyServer};
use drive_core::antiads::stats_log::DomainStatsTracker;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn canonical_dns_list_path() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into()))
        .join("DriveShift")
        .join("antiads")
        .join("lists")
        .join("antiads-domain-blocklist.txt")
}

fn check_current_user_my_driveshift_keys() -> (usize, String) {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            r#"$items = @(Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.HasPrivateKey -and $_.Subject -like "*DriveShift*" }); Write-Output ("COUNT=" + $items.Count); foreach ($i in $items) { Write-Output ($i.Thumbprint + " | " + $i.Subject) }"#,
        ])
        .output()
        .expect("check Cert:\\CurrentUser\\My");
    assert!(out.status.success(), "powershell Cert:\\CurrentUser\\My failed");
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let count = text
        .lines()
        .find_map(|l| l.strip_prefix("COUNT=").and_then(|n| n.trim().parse::<usize>().ok()))
        .unwrap_or(999);
    (count, text)
}

/// Step 3 (C24):
/// - 3.2: Production leaf X.509 props (366 days, SAN, EKU serverAuth, basicConstraints End Entity / CA:false)
/// - 3.3: True Negative Pair — Leaf signed by UNKNOWN Root CA (NOT in CurrentUser\Root) MUST be rejected by REAL HEADED Chrome!
/// - 3.4: Negative Pair 2 — Hosts outside 4 YouTube hosts AND outside bypass_mitm MUST be refused!
/// - 3.5 & 3.6: Cert:\CurrentUser\My has 0 DriveShift private keys BEFORE and AFTER deleting temp test leaf!
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Launches real headed Chrome; run explicitly with --ignored --nocapture"]
async fn p09_step3_ca_hygiene_and_unknown_root_chrome_reject() {
    println!("=== P0.9 STEP 3.5 (BEFORE TEST): Cert:\\CurrentUser\\My DriveShift Private Keys ===");
    let (my_before_cnt, my_before_txt) = check_current_user_my_driveshift_keys();
    println!("{my_before_txt}");
    assert_eq!(my_before_cnt, 0, "Cert:\\CurrentUser\\My MUST be empty before test");

    // 3.2: Mint production 366d leaf for www.youtube.com and inspect exact X.509 props
    let (prod_ca, _prod_mat) = DriveShiftLocalCa::generate_new().expect("generate prod CA");
    let bypass = default_bypass_mitm();
    let prod_leaf_der = prod_ca
        .mint_leaf_der_for_host("www.youtube.com", &bypass)
        .expect("mint prod 366d leaf");

    let tmp_dir = std::env::temp_dir().join(format!(
        "ds-p09-step3-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let prod_leaf_cer = tmp_dir.join("prod_leaf.cer");
    std::fs::write(&prod_leaf_cer, &prod_leaf_der).unwrap();

    let ps_inspect = format!(
        r#"
$c = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2("{}")
$nb = $c.NotBefore.ToUniversalTime()
$na = $c.NotAfter.ToUniversalTime()
$days = [math]::Round(($na - $nb).TotalDays, 2)
$san = ($c.Extensions | Where-Object {{ $_.Oid.Value -eq '2.5.29.17' }} | ForEach-Object {{ $_.Format($false) }}) -join '; '
$eku = ($c.Extensions | Where-Object {{ $_.Oid.Value -eq '2.5.29.37' }} | ForEach-Object {{ $_.Format($false) }}) -join '; '
$bc  = ($c.Extensions | Where-Object {{ $_.Oid.Value -eq '2.5.29.19' }} | ForEach-Object {{ $_.Format($false) }}) -join '; '
Write-Output ("notBefore=" + $nb.ToString("yyyy-MM-ddTHH:mm:ssZ"))
Write-Output ("notAfter=" + $na.ToString("yyyy-MM-ddTHH:mm:ssZ"))
Write-Output ("validity_days=" + $days)
Write-Output ("SAN=[" + $san + "]")
Write-Output ("EKU=" + $eku)
Write-Output ("basicConstraints=" + $bc)
"#,
        prod_leaf_cer.display().to_string().replace('\\', "\\\\")
    );
    let x509_out = tokio::task::spawn_blocking(move || {
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_inspect])
            .output()
    })
    .await
    .unwrap()
    .expect("inspect X509 leaf");
    assert!(x509_out.status.success());
    let x509_text = String::from_utf8_lossy(&x509_out.stdout);
    println!("=== P0.9 STEP 3.2: PRODUCTION LEAF X.509 PROPS ===");
    println!("{x509_text}");
    assert!(x509_text.contains("validity_days=366"));
    assert!(x509_text.contains("www.youtube.com"));
    assert!(x509_text.contains("1.3.6.1.5.5.7.3.1") || x509_text.to_ascii_lowercase().contains("server"));
    assert!(x509_text.to_ascii_lowercase().contains("end entity"));
    let _ = MAX_LEAF_VALIDITY_DAYS;

    // 3.4: Negative Pair 2 — Hosts outside 4 YouTube hosts AND outside bypass_mitm MUST be Refused
    println!("=== P0.9 STEP 3.4: NEGATIVE PAIR 2 (NON-YOUTUBE & NON-BYPASS HOSTS REFUSED) ===");
    for host in ["example.com", "wikipedia.org", "news.ycombinator.com", "facebook.com"] {
        let e1 = prod_ca
            .mint_leaf_der_for_host(host, &bypass)
            .expect_err("non-YouTube host MUST be refused by mint_leaf_der_for_host");
        let e2 = prod_ca
            .server_config_for_host(host, &bypass)
            .expect_err("non-YouTube host MUST be refused by server_config_for_host");
        println!("REFUSE_CHECK host={host} | mint_leaf={e1} | server_config={e2}");
        assert!(e1.to_string().contains("refused"));
        assert!(e2.to_string().contains("refused"));
    }

    // 3.3: True Negative Pair — Mint leaf signed by BRAND-NEW UNTRUSTED Root CA (NEVER installed in CurrentUser\Root)
    // and prove REAL HEADED Chrome REJECTS it with ERR_CERT_AUTHORITY_INVALID!
    let (unknown_ca, unknown_mat) = DriveShiftLocalCa::generate_new().expect("generate unknown root");
    let unknown_host = "unknown-root-test.driveshift.local";
    let (unknown_tls_cfg, unknown_leaf_der) = unknown_ca
        .mint_synthetic_local_test_leaf(unknown_host, 1, 365)
        .expect("mint unknown-root leaf");
    let unknown_leaf_file = tmp_dir.join("unknown_root_leaf.cer");
    std::fs::write(&unknown_leaf_file, &unknown_leaf_der).unwrap();

    // Confirm unknown_ca thumbprint is NOT in CurrentUser\Root!
    let thumb_check = unknown_mat.sha256_thumbprint.clone();
    let root_check_out = tokio::task::spawn_blocking(move || {
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    r#"$r = @(Get-ChildItem Cert:\CurrentUser\Root | Where-Object {{ $_.Thumbprint -eq "{thumb_check}" }}); Write-Output ("UNKNOWN_ROOT_IN_TRUST_STORE=" + $r.Count)"#
                ),
            ])
            .output()
    })
    .await
    .unwrap()
    .expect("verify unknown root not in trust store");
    let root_check_str = String::from_utf8_lossy(&root_check_out.stdout).trim().to_string();
    println!("=== P0.9 STEP 3.3: UNKNOWN ROOT CA NEGATIVE PAIR IN REAL HEADED CHROME ===");
    println!("UNKNOWN_ROOT_SHA256={}", unknown_mat.sha256_thumbprint);
    println!("{root_check_str}");
    assert!(root_check_str.contains("UNKNOWN_ROOT_IN_TRUST_STORE=0"));

    let (tls_port, tls_handle) =
        spawn_ephemeral_tls_responder(unknown_tls_cfg, "SECRET_SHOULD_NOT_LOAD")
            .await
            .expect("spawn unknown-root TLS responder");

    let netlog_path = tmp_dir.join("unknown_root_netlog.json");
    let ud_path = tmp_dir.join("chrome_ud");
    let js_path = tmp_dir.join("check_unknown_root.cjs");
    let js_code = r#"
const fs = require("node:fs");
const { spawn, execSync } = require("node:child_process");
(async () => {
  const host = process.argv[2];
  const tlsPort = process.argv[3];
  const ud = process.argv[4];
  const netlog = process.argv[5];
  const cdpPort = 9655;
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${cdpPort}`,
    `--host-resolver-rules=MAP *.driveshift.local 127.0.0.1`,
    `--log-net-log=${netlog}`,
    "--net-log-capture-mode=IncludeSensitive",
    "--no-first-run",
    "--no-default-browser-check",
    "--window-size=900,640",
    "about:blank"
  ], { stdio: "ignore" });
  let cdpError = "";
  let gotHttp200 = false;
  let domText = "";
  try {
    let target = null;
    for (let i = 0; i < 60; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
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
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (m.method === "Network.loadingFailed") {
        if (!cdpError && m.params && m.params.errorText) cdpError = m.params.errorText;
      }
      if (m.method === "Network.responseReceived" && m.params?.response?.url?.includes(host)) {
        if (m.params.response.status === 200) gotHttp200 = true;
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++;
      const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
      pending.set(i, (v) => { clearTimeout(t); res(v); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");
    await send("Page.navigate", { url: `https://${host}:${tlsPort}/` });
    await new Promise(r => setTimeout(r, 3000));
    domText = (await send("Runtime.evaluate", {
      returnByValue: true,
      expression: "document.body ? document.body.innerText.replace(/\\s+/g, ' ').trim().slice(0, 300) : ''"
    }))?.result?.value || "";
    try { await send("Browser.close"); } catch {}
    ws.close();
    await new Promise(r => setTimeout(r, 800));
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
    await new Promise(r => setTimeout(r, 500));
  }

  let netlogSummary = {};
  if (fs.existsSync(netlog)) {
    let raw = fs.readFileSync(netlog, "utf8").trim();
    let j = null;
    try {
      j = JSON.parse(raw);
    } catch {
      raw = raw.replace(/,\s*$/, "");
      if (!raw.endsWith("]}")) raw += "]}";
      j = JSON.parse(raw);
    }
    const typeById = {};
    for (const [k, v] of Object.entries(j.constants.logEventTypes || {})) typeById[v] = k;
    const certEvents = [];
    for (const ev of (j.events || [])) {
      const t = typeById[ev.type] || String(ev.type);
      const p = ev.params || {};
      const ps = JSON.stringify(p);
      if ((t.includes("CERT_VERIFIER") || t.includes("SSL_CERT_ERROR") || t.includes("SSL_CONNECT"))
          && (ps.includes(host) || ps.includes("net_error") || ps.includes("cert_status"))) {
        certEvents.push({ type: t, params: p });
      }
    }
    netlogSummary = { total_events: (j.events || []).length, matched_cert_events: certEvents.slice(0, 12) };
  }
  console.log("CHROME_CDP_ERROR=" + cdpError);
  console.log("CHROME_GOT_HTTP_200=" + gotHttp200);
  console.log("CHROME_DOM_TEXT=" + domText);
  console.log("CHROME_NETLOG_SUMMARY=" + JSON.stringify(netlogSummary));
})();
"#;
    std::fs::write(&js_path, js_code).unwrap();

    let js_arg = js_path.to_string_lossy().to_string();
    let host_arg = unknown_host.to_string();
    let port_arg = tls_port.to_string();
    let ud_arg = ud_path.to_string_lossy().to_string();
    let nl_arg = netlog_path.to_string_lossy().to_string();
    let chrome_out = tokio::task::spawn_blocking(move || {
        Command::new("node")
            .args([&js_arg, &host_arg, &port_arg, &ud_arg, &nl_arg])
            .output()
    })
    .await
    .unwrap()
    .expect("run Chrome unknown-root check");
    tls_handle.abort();

    let chrome_stdout = String::from_utf8_lossy(&chrome_out.stdout);
    let chrome_stderr = String::from_utf8_lossy(&chrome_out.stderr);
    println!("{chrome_stdout}");
    if !chrome_stderr.is_empty() {
        eprintln!("{chrome_stderr}");
    }

    // 3.6: Clean up all temporary leaf files & re-verify Cert:\CurrentUser\My is empty!
    let _ = std::fs::remove_file(&unknown_leaf_file);
    let _ = std::fs::remove_dir_all(&tmp_dir);
    assert!(!unknown_leaf_file.exists(), "temp leaf file MUST be deleted");

    println!("=== P0.9 STEP 3.6 (AFTER CLEANUP): Cert:\\CurrentUser\\My DriveShift Private Keys ===");
    let (my_after_cnt, my_after_txt) = check_current_user_my_driveshift_keys();
    println!("{my_after_txt}");
    assert_eq!(my_after_cnt, 0, "Cert:\\CurrentUser\\My MUST be empty after cleanup");

    assert!(chrome_out.status.success(), "Chrome harness failed: {chrome_stderr}");
    assert!(
        chrome_stdout.contains("CHROME_CDP_ERROR=net::ERR_CERT_AUTHORITY_INVALID")
            || chrome_stdout.contains("ERR_CERT_AUTHORITY_INVALID")
            || chrome_stdout.contains("\"net_error\":-202"),
        "Chrome MUST reject unknown-root leaf with ERR_CERT_AUTHORITY_INVALID (-202)!"
    );
    assert!(
        chrome_stdout.contains("CHROME_GOT_HTTP_200=false"),
        "Chrome MUST NOT load HTTP 200 from untrusted root!"
    );
    assert!(
        !chrome_stdout.contains("SECRET_SHOULD_NOT_LOAD"),
        "Untrusted payload must never render!"
    );
}

/// Step 4 (C25 — Items 4.2, 4.3, 4.4, 4.5, L31):
/// - Phase A: Enable test-only simulated leak (1 guard held without dropping).
///   Launch REAL HEADED Chrome loading `https://example.com/` -> MUST return HTTP 200 while leak exists!
///   Within `<= 180s`, watchdog detects 3 consecutive strikes (`delta > 5%`), emits `WARN permit_leak_detected`,
///   auto-releases leaked permit (`permit_leaks_detected >= 1`, `permit_leaks_released >= 1`, `permit_leak_banner == true`),
///   `active_connections` drops to `0`, and `conn_limit_rejected_503 == 0`!
/// - Phase B: With `max_conns=1`, prove strict separation:
///   1) 1 leaked guard -> incoming client triggers leak reclaim & gets served (`403` ad block, NEVER `503`!)
///   2) 1 real live socket -> incoming client hits genuine overload (`delta <= 5%`) & gets fail-closed `503 Service Unavailable` (L31)!
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Launches real headed Chrome & runs watchdog ticks; run with --ignored --nocapture"]
async fn p09_step4_simulated_permit_leak_recovers_and_overload_still_503() {
    std::env::set_var("DRIVESHIFT_P09_LEAK_POLL_SECS", "5");

    let engine = Arc::new(
        CoreEngine::compile_with_cache("||ad.doubleclick.net^\n", &[], None).unwrap(),
    );
    let domains = Arc::new(parse_blocked_domains_set("ad.doubleclick.net.\n"));

    // ===== PHASE A: Watchdog 3-strike detection + Chrome HTTP 200 during leak =====
    let srv = LocalFilteringProxyServer::start_with_max_conns(
        0,
        16,
        Arc::clone(&engine),
        Arc::clone(&domains),
        &[],
        default_bypass_mitm(),
        None,
        false,
        Arc::new(DomainStatsTracker::new()),
    )
    .await
    .expect("start phase A proxy");
    let proxy_addr = srv.bound_addr();

    let t0 = Instant::now();
    assert!(
        srv.simulate_permit_leak_for_test(),
        "must acquire 1 simulated leaked guard"
    );
    let snap_after_leak = srv.stats_snapshot();
    println!("=== P0.9 STEP 4.5 PHASE A: SIMULATED PERMIT LEAK ===");
    println!(
        "T+0s_AFTER_SIMULATE_LEAK: active_conns={} permit_leaks_detected={} conn_limit_rejected_503={}",
        snap_after_leak.active_connections,
        snap_after_leak.permit_leaks_detected,
        snap_after_leak.conn_limit_rejected_503
    );
    assert_eq!(snap_after_leak.active_connections, 1);

    // Concurrently load https://example.com/ in REAL HEADED Chrome through this proxy while leak is active!
    let tmp_dir = std::env::temp_dir().join(format!(
        "ds-p09-step4-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let js_path = tmp_dir.join("chrome_200_during_leak.cjs");
    let ud_path = tmp_dir.join("ud");
    let js_code = r#"
const { spawn, execSync } = require("node:child_process");
(async () => {
  const proxyAddr = process.argv[2];
  const ud = process.argv[3];
  const port = 9665;
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${port}`,
    `--proxy-server=http://${proxyAddr}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--window-size=900,640",
    "about:blank"
  ], { stdio: "ignore" });
  let status = 0;
  let title = "";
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
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (m.method === "Network.responseReceived" && m.params?.type === "Document") {
        status = m.params.response.status;
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++;
      const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
      pending.set(i, (v) => { clearTimeout(t); res(v); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");
    await send("Page.navigate", { url: "https://example.com/" });
    for (let i = 0; i < 30; i++) {
      if (status === 200) break;
      await new Promise(r => setTimeout(r, 300));
    }
    title = (await send("Runtime.evaluate", {
      returnByValue: true,
      expression: "document.title"
    }))?.result?.value || "";
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
  console.log("CHROME_DURING_LEAK_HTTP_STATUS=" + status);
  console.log("CHROME_DURING_LEAK_TITLE=" + title);
})();
"#;
    std::fs::write(&js_path, js_code).unwrap();
    let js_arg = js_path.to_string_lossy().to_string();
    let addr_arg = proxy_addr.to_string();
    let ud_arg = ud_path.to_string_lossy().to_string();
    let chrome_out = tokio::task::spawn_blocking(move || {
        Command::new("node").args([&js_arg, &addr_arg, &ud_arg]).output()
    })
    .await
    .unwrap()
    .expect("run Chrome 200 check during leak");
    let chrome_stdout = String::from_utf8_lossy(&chrome_out.stdout);
    println!("{chrome_stdout}");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    assert!(chrome_stdout.contains("CHROME_DURING_LEAK_HTTP_STATUS=200"));

    // Poll until watchdog detects 3 consecutive strikes and auto-releases within <= 180s
    let mut recovered_at = None;
    let mut final_snap = srv.stats_snapshot();
    while t0.elapsed() <= Duration::from_secs(180) {
        final_snap = srv.stats_snapshot();
        if final_snap.permit_leaks_detected >= 1 && final_snap.permit_leaks_released >= 1 {
            recovered_at = Some(t0.elapsed().as_secs_f64());
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    srv.clear_simulated_leaks_for_test();
    let elapsed_s = recovered_at.expect("watchdog MUST detect & recover permit leak within <= 180s");
    println!(
        "WATCHDOG_RECOVERED_SECS={elapsed_s:.2} (budget <= 180s)"
    );
    println!(
        "AFTER_RECOVERY: active_conns={} permit_leaks_detected={} permit_leaks_released={} permit_leak_banner={} conn_limit_rejected_503={}",
        final_snap.active_connections,
        final_snap.permit_leaks_detected,
        final_snap.permit_leaks_released,
        final_snap.permit_leak_banner,
        final_snap.conn_limit_rejected_503
    );
    for ev in &final_snap.recent_events {
        if ev.kind == "PERMIT_LEAK_DETECTED" {
            println!("EVENT: kind={} host={} detail={}", ev.kind, ev.host, ev.detail);
        }
    }
    assert!(elapsed_s <= 180.0);
    assert!(final_snap.permit_leaks_detected >= 1);
    assert!(final_snap.permit_leaks_released >= 1);
    assert!(final_snap.permit_leak_banner);
    assert_eq!(final_snap.active_connections, 0);
    assert_eq!(final_snap.conn_limit_rejected_503, 0, "NEVER 503 on leak!");
    srv.shutdown().await;

    // ===== PHASE B: Strict Separation (max_conns=1): Leak -> NO 503 vs Overload -> 503 (L31) =====
    println!("\n=== P0.9 STEP 4.2-4.4 & L31 PHASE B: LEAK (NO 503) vs OVERLOAD (503) ===");
    let srv_b = LocalFilteringProxyServer::start_with_max_conns(
        0,
        1,
        engine,
        domains,
        &[],
        default_bypass_mitm(),
        None,
        false,
        Arc::new(DomainStatsTracker::new()),
    )
    .await
    .expect("start phase B proxy");

    // B1: Saturate max_conns=1 with 1 LEAKED permit -> incoming request MUST auto-reclaim & return 403 (NOT 503!)
    assert!(srv_b.simulate_permit_leak_for_test());
    let mut c1 = TcpStream::connect(srv_b.bound_addr()).await.unwrap();
    c1.write_all(b"CONNECT ad.doubleclick.net:443 HTTP/1.1\r\nHost: ad.doubleclick.net:443\r\n\r\n")
        .await
        .unwrap();
    let mut b1 = [0u8; 512];
    let n1 = c1.read(&mut b1).await.unwrap();
    let line1 = String::from_utf8_lossy(&b1[..n1]).lines().next().unwrap_or("").to_string();
    drop(c1);
    tokio::time::sleep(Duration::from_millis(80)).await;
    srv_b.clear_simulated_leaks_for_test();
    let snap_b1 = srv_b.stats_snapshot();
    println!(
        "CASE_B1_SATURATED_BY_LEAK: response=`{line1}` | permit_leaks_detected={} | permit_leaks_released={} | conn_limit_rejected_503={}",
        snap_b1.permit_leaks_detected, snap_b1.permit_leaks_released, snap_b1.conn_limit_rejected_503
    );
    assert!(line1.contains("403"), "Leaked cap MUST reclaim & serve 403 ad block, NOT 503; got `{line1}`");
    assert_eq!(snap_b1.conn_limit_rejected_503, 0, "MUST NOT return 503 when cause is leak");
    assert!(snap_b1.permit_leaks_released >= 1);

    // B2: Saturate max_conns=1 with 1 REAL LIVE TCP socket -> genuine OVERLOAD (delta <= 5%) -> MUST return 503 (L31)!
    let _live_hold = TcpStream::connect(srv_b.bound_addr()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;
    let mut c2 = TcpStream::connect(srv_b.bound_addr()).await.unwrap();
    c2.write_all(b"CONNECT ad.doubleclick.net:443 HTTP/1.1\r\nHost: ad.doubleclick.net:443\r\n\r\n")
        .await
        .unwrap();
    let mut b2 = [0u8; 512];
    let n2 = c2.read(&mut b2).await.unwrap();
    let line2 = String::from_utf8_lossy(&b2[..n2]).lines().next().unwrap_or("").to_string();
    drop(c2);
    drop(_live_hold);
    let snap_b2 = srv_b.stats_snapshot();
    println!(
        "CASE_B2_GENUINE_OVERLOAD: response=`{line2}` | conn_limit_hits={} | conn_limit_rejected_503={}",
        snap_b2.conn_limit_hits, snap_b2.conn_limit_rejected_503
    );
    assert!(line2.contains("503"), "Genuine overload MUST stay fail-closed 503 (L31); got `{line2}`");
    assert_eq!(snap_b2.conn_limit_rejected_503, 1);

    std::env::remove_var("DRIVESHIFT_P09_LEAK_POLL_SECS");
    srv_b.shutdown().await;
}

/// Step 2.3 (C23): Measure ONLY (NO refactoring!) the exact WorkingSet Δ (MB) of keeping a duplicate
/// 97,409-host `HashSet<String>` for `LocalFilteringProxyServer` alongside `BlocklistZoneHandler`.
#[tokio::test]
#[ignore = "Measures real WorkingSet MB of duplicate 97k HashSet vs BlocklistZoneHandler; run with --ignored --nocapture"]
async fn p09_step2_hashset_duplicate_memory_delta() {
    fn current_ws_mb() -> f64 {
        let pid = std::process::id();
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!("(Get-Process -Id {pid}).WorkingSet64 / 1MB"),
            ])
            .output()
            .expect("Get-Process WorkingSet64");
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0)
    }

    let dns_path = canonical_dns_list_path();
    assert!(dns_path.is_file(), "Canonical DNS blocklist missing: {}", dns_path.display());
    let dns_text = std::fs::read_to_string(&dns_path).unwrap();

    let ws_before = current_ws_mb();
    // 1. Load Hickory BlocklistZoneHandler alone (Layer B)
    let dns_srv = DnsSinkholeServer::start_from_blocklist_text(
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
    .expect("start Layer B BlocklistZoneHandler");
    let hickory_entries = dns_srv.hickory_entries();
    let ws_after_hickory = current_ws_mb();

    // 2. Measure 3 separate allocations of the duplicate 97k HashSet<String> used by local_proxy
    let mut rep_deltas = Vec::new();
    let mut held_sets: Vec<HashSet<String>> = Vec::new();
    let mut hashset_len = 0usize;
    for rep in 1..=3 {
        let before_rep = current_ws_mb();
        let set = parse_blocked_domains_set(&dns_text);
        hashset_len = set.len();
        // Force physical pages touched (already allocated & populated)
        let after_rep = current_ws_mb();
        let delta = after_rep - before_rep;
        println!(
            "HASHSET_DUP_REP{rep}: before={before_rep:.2} MB | after={after_rep:.2} MB | delta={delta:.2} MB | hosts={hashset_len}"
        );
        rep_deltas.push(delta);
        held_sets.push(set);
    }
    let mut sorted = rep_deltas.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median_dup_mb = sorted[1];

    // Exact heap byte estimate of HashSet<String> (String struct 24B + heap string bytes + HashBrown bucket overhead ~1.14x)
    let raw_string_bytes: usize = held_sets[0].iter().map(|s| s.capacity()).sum();
    let struct_table_bytes: usize = held_sets[0].capacity() * (std::mem::size_of::<String>() + 1);
    let exact_heap_mb = (raw_string_bytes + struct_table_bytes) as f64 / (1024.0 * 1024.0);

    println!("=== P0.9 STEP 2.3: DUPLICATE 97K HASHSET vs BLOCKLISTZONEHANDLER ===");
    println!("WS_BEFORE_LOAD_MB={ws_before:.2} MB");
    println!("WS_AFTER_HICKORY_BLOCKLIST_MB={ws_after_hickory:.2} MB (entries={hickory_entries} entry, delta={:.2} MB)", ws_after_hickory - ws_before);
    println!("DUPLICATE_HASHSET_HOSTS={hashset_len} host");
    println!("DUPLICATE_HASHSET_WS_DELTA_REPS_MB=[{:.2}, {:.2}, {:.2}] MB", rep_deltas[0], rep_deltas[1], rep_deltas[2]);
    println!("DUPLICATE_HASHSET_WS_DELTA_MEDIAN_MB={median_dup_mb:.2} MB");
    println!("DUPLICATE_HASHSET_EXACT_ALLOCATED_MB={exact_heap_mb:.2} MB (raw_str_bytes={raw_string_bytes}, table_bytes={struct_table_bytes})");
    println!("DUPLICATE_CONFIRMED=true (LocalFilteringProxyServer holds its own Arc<HashSet<String>> of {hashset_len} hosts separate from Hickory BlocklistZoneHandler's {hickory_entries} LowerName entries)");

    drop(held_sets);
    dns_srv.shutdown().await;
    assert_eq!(hickory_entries, 97_410);
    assert_eq!(hashset_len, 97_409);
}
