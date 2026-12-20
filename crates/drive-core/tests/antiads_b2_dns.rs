//! Batch B2 — Layer B Loopback DNS Sinkhole (`hickory-server 0.26.4`) Test Suite.
//!
//! Strictly obeys L11 (two-tier testing):
//! - Tier 1 (default `cargo test -p drive-core antiads_b2_dns -- --nocapture`):
//!   100% deterministic, zero network dependency — 40-domain table, D13 hardcoded never-block +
//!   subdomain guard, `@@` exception override, malformed rule safety, `ZoneHandler` A/AAAA/HTTPS/TXT
//!   dispatch, upstream loopback sanitization, WAL idempotency, RAII `Drop` panic/error rollback,
//!   killed-PID startup crash-recovery, 2-strike watchdog auto-restore, config v1 compatibility,
//!   netsh output parser, and browser DoH bypass parser.
//! - Tier 2 (`#[ignore]`, live network):
//!   Real loopback UDP/TCP `hickory-server 0.26.4` resolution (`doubleclick.net -> 0.0.0.0`,
//!   `googlevideo.com -> real IP`, `NXDOMAIN` without hanging, live toggle OFF -> real IP).

use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use drive_core::antiads::config::{AntiAdsConfig, DnsAdapterSnapshot, CONFIG_SCHEMA_VERSION};
use drive_core::antiads::dns_sinkhole::{
    apply_dns_with_wal, build_apply_netsh_commands, build_restore_netsh_commands,
    disable_dns_and_restore, dns_apply_result_path, execute_elevated_dns_job,
    filter_hickory_blocklist_lines, inspect_chromium_local_state, inspect_firefox_prefs,
    is_hardcoded_never_block, parse_netsh_dns_output, query_dns_server_direct, read_wal,
    recover_pending_dns_on_startup, run_dns_watchdog, run_fixed_40_dns_suite,
    sanitize_upstream_ips, write_wal_atomic, DnsApplyJob, DnsApplyOutcome, DnsApplyResultFile,
    DnsBlocklistPolicy, DnsDecision, DnsExecError, DnsLayerState, DnsPendingWal,
    DnsSinkholeServer, DnsSystemExecutor, DriveShiftBlocklistGuardHandler, ElevatedDnsAction,
};
use drive_core::antiads::stats_log::DomainStatsTracker;
use drive_core::error::Result;
use hickory_proto::rr::{LowerName, Name, RData, RecordType};
use hickory_server::zone_handler::{LookupControlFlow, LookupOptions, ZoneHandler};
use tempfile::TempDir;

// ============================================================================
// Mock OS DNS Executor for Deterministic WAL / Idempotency / Watchdog / Crash Tests
// ============================================================================

#[derive(Debug)]
struct MockDnsExecutor {
    snapshot: Mutex<DnsAdapterSnapshot>,
    apply_calls: AtomicUsize,
    restore_calls: AtomicUsize,
    flush_calls: AtomicUsize,
    fail_apply_with: Mutex<Option<DnsExecError>>,
    panic_on_apply: AtomicBool,
    alive_pids: Mutex<Vec<u32>>,
}

impl MockDnsExecutor {
    fn new(initial: DnsAdapterSnapshot) -> Self {
        Self {
            snapshot: Mutex::new(initial),
            apply_calls: AtomicUsize::new(0),
            restore_calls: AtomicUsize::new(0),
            flush_calls: AtomicUsize::new(0),
            fail_apply_with: Mutex::new(None),
            panic_on_apply: AtomicBool::new(false),
            alive_pids: Mutex::new(Vec::new()),
        }
    }

    fn current_snapshot(&self) -> DnsAdapterSnapshot {
        self.snapshot.lock().unwrap().clone()
    }
}

impl DnsSystemExecutor for MockDnsExecutor {
    fn list_active_adapters(&self) -> Result<Vec<String>> {
        Ok(vec![self.current_snapshot().adapter_name])
    }

    fn snapshot_adapter(&self, _adapter_name: &str) -> Result<DnsAdapterSnapshot> {
        Ok(self.current_snapshot())
    }

    fn apply_loopback(&self, _adapter_name: &str) -> std::result::Result<usize, DnsExecError> {
        self.apply_calls.fetch_add(1, Ordering::SeqCst);
        if self.panic_on_apply.load(Ordering::SeqCst) {
            // Mutate partially before panicking to prove RAII Drop guard restores!
            let mut s = self.snapshot.lock().unwrap();
            s.ipv4_is_dhcp = false;
            s.ipv4_servers = vec!["127.0.0.1".into()];
            drop(s);
            panic!("simulated mid-apply panic");
        }
        if let Some(err) = self.fail_apply_with.lock().unwrap().clone() {
            return Err(err);
        }
        let mut s = self.snapshot.lock().unwrap();
        s.ipv4_is_dhcp = false;
        s.ipv4_servers = vec!["127.0.0.1".into()];
        s.ipv6_is_dhcp = false;
        s.ipv6_servers = vec!["::1".into()];
        Ok(2)
    }

    fn restore_snapshot(
        &self,
        snapshot: &DnsAdapterSnapshot,
    ) -> std::result::Result<usize, DnsExecError> {
        self.restore_calls.fetch_add(1, Ordering::SeqCst);
        let mut s = self.snapshot.lock().unwrap();
        *s = snapshot.clone();
        Ok(2)
    }

    fn flush_cache(&self) {
        self.flush_calls.fetch_add(1, Ordering::SeqCst);
    }

    fn is_pid_alive(&self, pid: u32) -> bool {
        self.alive_pids.lock().unwrap().contains(&pid)
    }
}

// ============================================================================
// Tier 1: Deterministic Tests (ZERO network — run by default in `cargo test`)
// ============================================================================

#[test]
fn antiads_b2_dns_01_40_domain_decision_table() {
    let policy = DnsBlocklistPolicy::with_defaults(&[]);
    let report = run_fixed_40_dns_suite(&policy);

    println!();
    println!("=== B2 LAYER B DNS 40-DOMAIN TABLE (20 BLOCK / 20 ALLOW) ===");
    println!(
        "{:<34} | {:<8} | {:<18} | PASS/FAIL",
        "domain", "mong đợi", "kết quả thật"
    );
    println!("{}", "-".repeat(78));
    for row in &report.rows {
        println!(
            "{:<34} | {:<8} | {:<18} | {}",
            row.domain,
            row.expected,
            row.actual,
            if row.passed { "PASS" } else { "FAIL" }
        );
    }
    println!(
        "TOTAL: {}/{} passed, {} failed ({} ms)",
        report.passed, report.total, report.failed, report.elapsed_ms
    );

    assert_eq!(report.total, 40);
    assert_eq!(report.failed, 0, "40-domain DNS suite had failures");
    assert_eq!(report.passed, 40);
}

#[test]
fn antiads_b2_dns_02_d13_hardcoded_never_block_and_subdomains() {
    // Hostile blocklist attempting to block EVERY D13 protected domain AND subdomains!
    let hostile_list = "\
||googlevideo.com^
||rr3---sn-8pxuuxa-nboz.googlevideo.com^
||ytimg.com^
||i.ytimg.com^
||ggpht.com^
||yt3.ggpht.com^
||gstatic.com^
||fonts.gstatic.com^
||googleapis.com^
||youtubei.googleapis.com^
||googleusercontent.com^
||lh3.googleusercontent.com^
||accounts.google.com^
||oauth2.googleapis.com^
||clients1.google.com^
||ocsp.digicert.com^
||crl.globalsign.com^
||windowsupdate.com^
||download.windowsupdate.com^
||update.microsoft.com^
||login.microsoftonline.com^
||steampowered.com^
||store.steampowered.com^
||steamcontent.com^
||cache1.steamcontent.com^
||vnpay.vn^
||pay.vnpay.vn^
||momo.vn^
||api.momo.vn^
||zalopay.vn^
||sbgateway.zalopay.vn^
||vietcombank.com.vn^
||vcbdigibank.vietcombank.com.vn^
||techcombank.com.vn^
||ebank.techcombank.com.vn^
||bidv.com.vn^
||smartbanking.bidv.com.vn^
||doubleclick.net^
";

    let policy = DnsBlocklistPolicy::from_filter_text(hostile_list, &[]);
    assert!(
        policy.stats().skipped_protected_count >= 35,
        "protected domains must be rejected during ingestion: {:?}",
        policy.stats()
    );

    let must_never_block = [
        "googlevideo.com",
        "rr3---sn-8pxuuxa-nboz.googlevideo.com",
        "ytimg.com",
        "i.ytimg.com",
        "ggpht.com",
        "yt3.ggpht.com",
        "gstatic.com",
        "fonts.gstatic.com",
        "googleapis.com",
        "youtubei.googleapis.com",
        "googleusercontent.com",
        "lh3.googleusercontent.com",
        "accounts.google.com",
        "sub.accounts.google.com",
        "oauth2.googleapis.com",
        "clients1.google.com",
        "ocsp.digicert.com",
        "ocsp.pki.goog",
        "crl.globalsign.com",
        "windowsupdate.com",
        "download.windowsupdate.com",
        "update.microsoft.com",
        "fe2.update.microsoft.com",
        "login.microsoftonline.com",
        "steampowered.com",
        "store.steampowered.com",
        "steamcontent.com",
        "cache1.steamcontent.com",
        "vnpay.vn",
        "pay.vnpay.vn",
        "momo.vn",
        "api.momo.vn",
        "zalopay.vn",
        "sbgateway.zalopay.vn",
        "vietcombank.com.vn",
        "vcbdigibank.vietcombank.com.vn",
        "ebank.techcombank.com.vn",
        "smartbanking.bidv.com.vn",
    ];

    for d in must_never_block {
        assert!(
            is_hardcoded_never_block(d),
            "D13 helper must mark `{d}` as hardcoded never-block"
        );
        assert_eq!(
            policy.should_block(d),
            DnsDecision::ProtectedNeverBlock,
            "D13 FAIL: `{d}` MUST NEVER be blocked by Layer B!"
        );
    }

    // Exported hickory blocklist text MUST NOT contain any protected domain!
    let hickory_txt = policy.to_hickory_blocklist_text();
    assert!(!hickory_txt.contains("googlevideo.com"));
    assert!(!hickory_txt.contains("vietcombank.com.vn"));
    assert!(!hickory_txt.contains("momo.vn"));
    assert!(!hickory_txt.contains("vnpay.vn"));
    assert!(hickory_txt.contains("doubleclick.net."));
    assert_eq!(policy.should_block("doubleclick.net"), DnsDecision::Block);
}

#[test]
fn antiads_b2_dns_03_exception_rule_allows_doubleclick_and_subdomains() {
    let policy =
        DnsBlocklistPolicy::with_defaults_and_extra("@@||doubleclick.net^\n", &[]);
    assert_eq!(
        policy.should_block("doubleclick.net"),
        DnsDecision::AllowException
    );
    assert_eq!(
        policy.should_block("securepubads.g.doubleclick.net"),
        DnsDecision::AllowException
    );
    // Unrelated ad domains still block!
    assert_eq!(policy.should_block("taboola.com"), DnsDecision::Block);
    assert!(!policy.to_hickory_blocklist_text().contains("doubleclick.net"));
}

#[test]
fn antiads_b2_dns_04_malformed_and_path_rules_never_panic_or_overblock() {
    let hostile = "\
[Adblock Plus 2.0]
! comment
# hosts comment
/[unclosed-regex(
\0\0null-byte-rule
---bad-label-.com
0.0.0.0 not a single domain extra tokens
||youtube.com/pagead/
||youtube.com/api/stats/ads
youtube.com##ytd-ad-slot-renderer
||bad-empty-opt.example.com^$
||valid-dns-ad.example.org^
0.0.0.0 hosts-ad.example.net # inline comment
";
    let policy = DnsBlocklistPolicy::from_filter_text(hostile, &[]);
    assert!(policy.stats().skipped_malformed_count >= 4);
    assert!(policy.stats().skipped_path_or_non_dns_count >= 3);
    // Path rule `||youtube.com/pagead/` MUST NOT block `youtube.com` at DNS layer!
    assert_eq!(policy.should_block("youtube.com"), DnsDecision::Forward);
    // Valid domain-level rules still block!
    assert_eq!(
        policy.should_block("valid-dns-ad.example.org"),
        DnsDecision::Block
    );
    assert_eq!(
        policy.should_block("sub.valid-dns-ad.example.org"),
        DnsDecision::Block
    );
    assert_eq!(
        policy.should_block("hosts-ad.example.net"),
        DnsDecision::Block
    );
}

#[test]
fn antiads_b2_dns_05_hickory_zone_handler_handles_a_aaaa_https_txt_and_toggle() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");

    rt.block_on(async {
        let policy = Arc::new(DnsBlocklistPolicy::with_defaults_and_extra(
            "@@||allowed-sub.taboola.com^\n",
            &[],
        ));
        let enabled = Arc::new(AtomicBool::new(true));
        let stats = Arc::new(DomainStatsTracker::new());

        let handler = DriveShiftBlocklistGuardHandler::new(
            Arc::clone(&policy),
            Arc::clone(&enabled),
            Arc::clone(&stats),
        )
        .expect("guard handler");
        assert!(handler.hickory_entry_count() >= 20);

        let ad_name = LowerName::from(Name::from_ascii("doubleclick.net.").unwrap());
        let ad_sub = LowerName::from(Name::from_ascii("ad.g.doubleclick.net.").unwrap());
        let video_name =
            LowerName::from(Name::from_ascii("rr1---sn-test.googlevideo.com.").unwrap());
        let exc_sub = LowerName::from(Name::from_ascii("allowed-sub.taboola.com.").unwrap());

        // 1. A query -> forged 0.0.0.0
        match handler
            .lookup(&ad_name, RecordType::A, None, LookupOptions::default())
            .await
        {
            LookupControlFlow::Break(Ok(lookup)) => {
                let addrs: Vec<Ipv4Addr> = lookup
                    .iter()
                    .filter_map(|r| match &r.data {
                        RData::A(a) => Some(a.0),
                        _ => None,
                    })
                    .collect();
                assert_eq!(addrs, vec![Ipv4Addr::UNSPECIFIED]);
            }
            other => panic!("expected Break(Ok(0.0.0.0)) for A doubleclick.net, got {other}"),
        }

        // 2. AAAA query on wildcard subdomain -> forged ::
        match handler
            .lookup(&ad_sub, RecordType::AAAA, None, LookupOptions::default())
            .await
        {
            LookupControlFlow::Break(Ok(lookup)) => {
                let has_unspec_v6 = lookup.iter().any(|r| match &r.data {
                    RData::AAAA(aaaa) => aaaa.0.is_unspecified(),
                    _ => false,
                });
                assert!(has_unspec_v6, "expected :: for AAAA subdomain block");
            }
            other => panic!("expected Break(Ok(::)) for AAAA ad.g.doubleclick.net, got {other}"),
        }

        // 3. HTTPS & TXT queries on blocked domain -> clean NODATA (no crash, no bogus A record)
        for rtype in [RecordType::HTTPS, RecordType::TXT] {
            match handler
                .lookup(&ad_name, rtype, None, LookupOptions::default())
                .await
            {
                LookupControlFlow::Break(Ok(lookup)) => {
                    assert!(
                        lookup.is_empty(),
                        "expected empty NODATA for blocked {rtype:?} query"
                    );
                }
                other => panic!("expected clean Break(Ok(Empty)) for {rtype:?}, got {other}"),
            }
        }

        // 4. Protected googlevideo.com subdomain -> Skip (forwarded to upstream)
        assert!(matches!(
            handler
                .lookup(&video_name, RecordType::A, None, LookupOptions::default())
                .await,
            LookupControlFlow::Skip
        ));

        // 5. `@@` subdomain exception overrides parent `*.taboola.com` wildcard in BlocklistZoneHandler!
        assert!(matches!(
            handler
                .lookup(&exc_sub, RecordType::A, None, LookupOptions::default())
                .await,
            LookupControlFlow::Skip
        ));

        // 6. Stats tracker recorded exact per-domain counts under layer `dns`
        let snap = stats.snapshot();
        assert_eq!(snap.total_blocked, 4);
        assert_eq!(snap.by_layer.get("dns").copied(), Some(4));
        assert_eq!(snap.by_domain.get("doubleclick.net").copied(), Some(3));
        assert_eq!(
            snap.by_domain.get("ad.g.doubleclick.net").copied(),
            Some(1)
        );

        // 7. Live toggle OFF -> doubleclick.net immediately returns Skip!
        enabled.store(false, Ordering::Relaxed);
        assert!(matches!(
            handler
                .lookup(&ad_name, RecordType::A, None, LookupOptions::default())
                .await,
            LookupControlFlow::Skip
        ));
    });
}

#[test]
fn antiads_b2_dns_06_upstream_sanitization_never_loops_to_loopback() {
    let loopback_only = vec![
        "127.0.0.1".to_string(),
        "127.0.2.2".to_string(),
        "127.0.2.3".to_string(),
        "::1".to_string(),
        "::ffff:127.0.2.2".to_string(),
        "fec0:0:0:ffff::1".to_string(),
        "not-an-ip".to_string(),
    ];
    let fallback = sanitize_upstream_ips(&loopback_only);
    assert_eq!(
        fallback,
        vec![
            IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
            IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        ]
    );

    let mixed = vec![
        "127.0.0.1".to_string(),
        "192.168.1.1".to_string(),
        "8.8.8.8".to_string(),
        "192.168.1.1".to_string(),
    ];
    let kept = sanitize_upstream_ips(&mixed);
    assert_eq!(
        kept,
        vec![
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)),
            IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        ]
    );
}

#[test]
fn antiads_b2_dns_07_wal_apply_is_idempotent_and_skips_second_netsh() {
    let tmp = TempDir::new().expect("tempdir");
    let state_root = tmp.path().join("antiads");

    let orig = DnsAdapterSnapshot {
        adapter_name: "Wi-Fi".into(),
        ipv4_is_dhcp: false,
        ipv4_servers: vec!["8.8.8.8".into(), "1.1.1.1".into()],
        ipv6_is_dhcp: true,
        ipv6_servers: Vec::new(),
        captured_at: "2026-12-17T00:00:00Z".into(),
    };
    let exec = MockDnsExecutor::new(orig.clone());

    // 1st apply: writes WAL first, invokes netsh, switches adapter to 127.0.0.1 / ::1
    let r1 = apply_dns_with_wal(&state_root, "Wi-Fi", &exec).expect("1st apply");
    assert_eq!(r1.outcome, DnsApplyOutcome::Applied);
    assert_eq!(r1.netsh_invocations, 2);
    assert_eq!(exec.apply_calls.load(Ordering::SeqCst), 1);
    assert_eq!(exec.current_snapshot().ipv4_servers, vec!["127.0.0.1"]);
    assert_eq!(exec.current_snapshot().ipv6_servers, vec!["::1"]);
    let wal1 = read_wal(&state_root).expect("read wal").expect("wal exists");
    assert_eq!(wal1.ipv4_servers, vec!["8.8.8.8", "1.1.1.1"]);

    // 2nd apply: MUST print `already applied` and MUST NOT invoke netsh again or overwrite WAL!
    let r2 = apply_dns_with_wal(&state_root, "Wi-Fi", &exec).expect("2nd apply");
    assert_eq!(r2.outcome, DnsApplyOutcome::AlreadyApplied);
    assert!(
        r2.message.contains("already applied"),
        "expected `already applied` message, got: {}",
        r2.message
    );
    assert_eq!(r2.netsh_invocations, 0);
    assert_eq!(
        exec.apply_calls.load(Ordering::SeqCst),
        1,
        "netsh must NOT be called on 2nd idempotent apply"
    );
    let wal2 = read_wal(&state_root).expect("read wal").expect("wal kept");
    assert_eq!(
        wal2.ipv4_servers,
        vec!["8.8.8.8", "1.1.1.1"],
        "WAL must retain original DNS, never 127.0.0.1"
    );

    // Disable restores exact original snapshot & deletes WAL.
    let off = disable_dns_and_restore(&state_root, &exec).expect("disable");
    assert!(off.restored);
    assert_eq!(exec.current_snapshot().ipv4_servers, orig.ipv4_servers);
    assert!(exec.current_snapshot().ipv6_is_dhcp);
    assert!(read_wal(&state_root).expect("wal removed").is_none());
}

#[test]
fn antiads_b2_dns_08_raii_drop_guard_rolls_back_on_error_and_panic() {
    let tmp = TempDir::new().expect("tempdir");
    let state_root = tmp.path().join("antiads");

    let orig = DnsAdapterSnapshot {
        adapter_name: "Ethernet".into(),
        ipv4_is_dhcp: true,
        ipv4_servers: vec!["192.168.1.1".into()],
        ipv6_is_dhcp: true,
        ipv6_servers: Vec::new(),
        captured_at: "2026-12-17T00:00:00Z".into(),
    };

    // Case A: Elevation error -> returns DegradedElevationRequired, Drop guard restores & cleans WAL
    let exec_err = MockDnsExecutor::new(orig.clone());
    *exec_err.fail_apply_with.lock().unwrap() = Some(DnsExecError {
        needs_admin: true,
        message: "The requested operation requires elevation (Run as administrator).".into(),
    });
    let rep = apply_dns_with_wal(&state_root, "Ethernet", &exec_err).expect("apply err report");
    assert_eq!(rep.outcome, DnsApplyOutcome::DegradedElevationRequired);
    assert_eq!(exec_err.restore_calls.load(Ordering::SeqCst), 1);
    assert!(read_wal(&state_root).unwrap().is_none());

    // Case B: Mid-apply panic -> RAII Drop unwind restores original DNS & removes WAL (L12)!
    let exec_panic = MockDnsExecutor::new(orig.clone());
    exec_panic.panic_on_apply.store(true, Ordering::SeqCst);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = apply_dns_with_wal(&state_root, "Ethernet", &exec_panic);
    }));
    assert!(caught.is_err(), "panic must propagate after rollback");
    assert_eq!(exec_panic.restore_calls.load(Ordering::SeqCst), 1);
    assert!(exec_panic.current_snapshot().ipv4_is_dhcp);
    assert_eq!(exec_panic.current_snapshot().ipv4_servers, orig.ipv4_servers);
    assert!(read_wal(&state_root).unwrap().is_none());
}

#[test]
fn antiads_b2_dns_09_wal_startup_crash_recovery_after_killed_child_process() {
    let tmp = TempDir::new().expect("tempdir");
    let state_root = tmp.path().join("antiads");

    // Spawn a real OS process and forcibly kill it to simulate abrupt crash / TerminateProcess!
    #[cfg(windows)]
    let mut child = std::process::Command::new("cmd.exe")
        .args(["/C", "ping -n 30 127.0.0.1 >NUL"])
        .spawn()
        .expect("spawn dummy child");
    #[cfg(not(windows))]
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .expect("spawn dummy child");

    let killed_pid = child.id();
    child.kill().expect("kill child");
    let _ = child.wait();

    // Verify real OS PID check sees the killed child as dead.
    #[cfg(windows)]
    {
        let real_exec = drive_core::antiads::dns_sinkhole::WindowsNetshExecutor;
        assert!(
            !real_exec.is_pid_alive(killed_pid),
            "killed child PID {killed_pid} must report not alive"
        );
    }

    // Adapter is currently stuck at 127.0.0.1 / ::1 with orphaned WAL pointing to killed_pid.
    let orig_static = DnsAdapterSnapshot {
        adapter_name: "Ethernet 2".into(),
        ipv4_is_dhcp: false,
        ipv4_servers: vec!["8.8.8.8".into(), "1.1.1.1".into()],
        ipv6_is_dhcp: false,
        ipv6_servers: vec![
            "2001:4860:4860::8888".into(),
            "2001:4860:4860::8844".into(),
        ],
        captured_at: "2026-12-17T00:00:00Z".into(),
    };
    let stuck_loopback = DnsAdapterSnapshot {
        adapter_name: "Ethernet 2".into(),
        ipv4_is_dhcp: false,
        ipv4_servers: vec!["127.0.0.1".into()],
        ipv6_is_dhcp: false,
        ipv6_servers: vec!["::1".into()],
        captured_at: "2026-12-17T00:01:00Z".into(),
    };
    let wal = DnsPendingWal::from_snapshot(&orig_static, killed_pid);
    write_wal_atomic(&state_root, &wal).expect("write wal");

    let exec = MockDnsExecutor::new(stuck_loopback);
    let recovered = recover_pending_dns_on_startup(&state_root, &exec, false)
        .expect("startup recovery")
        .expect("must recover orphaned WAL");

    assert!(recovered.restored);
    assert_eq!(exec.current_snapshot().ipv4_servers, orig_static.ipv4_servers);
    assert_eq!(exec.current_snapshot().ipv6_servers, orig_static.ipv6_servers);
    assert!(read_wal(&state_root).unwrap().is_none());

    // Verify generated netsh commands match exact ordered static restore & DHCP restore.
    let static_cmds = build_restore_netsh_commands(&orig_static);
    assert_eq!(
        static_cmds[0],
        "netsh interface ip set dns name=\"Ethernet 2\" static 8.8.8.8 primary"
    );
    assert_eq!(
        static_cmds[1],
        "netsh interface ip add dns name=\"Ethernet 2\" 1.1.1.1 index=2"
    );
    assert_eq!(
        static_cmds[2],
        "netsh interface ipv6 set dnsservers \"Ethernet 2\" static 2001:4860:4860::8888 primary"
    );
    assert_eq!(
        static_cmds[3],
        "netsh interface ipv6 add dnsservers \"Ethernet 2\" 2001:4860:4860::8844 index=2"
    );

    let dhcp_snap = DnsAdapterSnapshot {
        adapter_name: "Wi-Fi".into(),
        ipv4_is_dhcp: true,
        ipv4_servers: Vec::new(),
        ipv6_is_dhcp: true,
        ipv6_servers: Vec::new(),
        captured_at: "2026-12-17T00:00:00Z".into(),
    };
    let dhcp_cmds = build_restore_netsh_commands(&dhcp_snap);
    assert_eq!(
        dhcp_cmds,
        vec![
            "netsh interface ip set dns name=\"Wi-Fi\" source=dhcp",
            "netsh interface ipv6 set dnsservers \"Wi-Fi\" source=dhcp",
        ]
    );
    let apply_cmds = build_apply_netsh_commands("Wi-Fi");
    assert_eq!(
        apply_cmds,
        vec![
            "netsh interface ip set dns name=\"Wi-Fi\" static 127.0.0.1 primary",
            "netsh interface ipv6 set dnsservers \"Wi-Fi\" static ::1 primary",
        ]
    );
}

#[test]
fn antiads_b2_dns_10_watchdog_two_consecutive_failures_auto_restores_and_degrades() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");

    rt.block_on(async {
        let tmp = TempDir::new().expect("tempdir");
        let state_root = tmp.path().join("antiads");

        let orig = DnsAdapterSnapshot {
            adapter_name: "Wi-Fi".into(),
            ipv4_is_dhcp: true,
            ipv4_servers: vec!["192.168.1.1".into()],
            ipv6_is_dhcp: true,
            ipv6_servers: Vec::new(),
            captured_at: "2026-12-17T00:00:00Z".into(),
        };
        let exec = Arc::new(MockDnsExecutor::new(orig.clone()));
        let applied = apply_dns_with_wal(&state_root, "Wi-Fi", exec.as_ref()).expect("apply");
        assert_eq!(applied.outcome, DnsApplyOutcome::Applied);

        let shared_state = Arc::new(RwLock::new(DnsLayerState::Running {
            listen_addr: "127.0.0.1".into(),
            listen_port: 53,
            ipv6_bound: true,
            upstream: vec!["192.168.1.1".into()],
            doh_warning: None,
        }));

        // Sequence: fail(1) -> ok(reset to 0) -> fail(1) -> fail(2 -> auto-restore & stop!)
        let step = Arc::new(AtomicUsize::new(0));
        let step_c = Arc::clone(&step);
        let (_tx, rx) = tokio::sync::oneshot::channel::<()>();

        run_dns_watchdog(
            state_root.clone(),
            Arc::clone(&exec),
            Arc::clone(&shared_state),
            Duration::from_millis(15),
            2,
            rx,
            move || {
                let s = step_c.fetch_add(1, Ordering::SeqCst);
                async move {
                    match s {
                        0 => Err("transient timeout 1".into()),
                        1 => Ok(()),
                        2 => Err("upstream down 1".into()),
                        _ => Err("upstream down 2".into()),
                    }
                }
            },
        )
        .await;

        assert_eq!(step.load(Ordering::SeqCst), 4);
        assert_eq!(exec.restore_calls.load(Ordering::SeqCst), 1);
        assert!(exec.current_snapshot().ipv4_is_dhcp);
        assert!(read_wal(&state_root).unwrap().is_none());

        let final_state = shared_state.read().unwrap().clone();
        match final_state {
            DnsLayerState::Degraded { reason, .. } => {
                assert!(reason.contains("Watchdog fail 2"));
            }
            other => panic!("expected Degraded state after 2 consecutive failures, got {other:?}"),
        }
    });
}

#[test]
fn antiads_b2_dns_11_config_compat_netsh_parser_and_doh_detectors() {
    // 1. B1 schema_version=1 config WITHOUT `dns` block still parses cleanly.
    let b1_json = r#"{
      "schema_version": 1,
      "master_enabled": true,
      "layers": { "core": true, "dns": true, "mitm": false, "extension": true },
      "whitelist": ["example.com"]
    }"#;
    let parsed: AntiAdsConfig = serde_json::from_str(b1_json).expect("backward-compatible parse");
    assert_eq!(parsed.schema_version, CONFIG_SCHEMA_VERSION);
    assert_eq!(parsed.dns.listen_addr, "127.0.0.1");
    assert_eq!(parsed.dns.listen_port, 53);
    assert!(!parsed.dns.dns_guard_doh_disabled_by_antiads);

    // 2. Parse real Windows `netsh interface ip show dns` static & DHCP outputs.
    let sample_static = "\
Configuration for interface \"Ethernet 2\"
    Statically Configured DNS Servers:    8.8.8.8
                                          1.1.1.1
    Register with which suffix:           Primary only
";
    assert_eq!(
        parse_netsh_dns_output(sample_static),
        (false, vec!["8.8.8.8".into(), "1.1.1.1".into()])
    );

    let sample_dhcp_v6 = "\
Configuration for interface \"Wi-Fi\"
    DNS servers configured through DHCP:  fec0:0:0:ffff::1%1
                                          2001:4860:4860::8888
    Register with which suffix:           Primary only
";
    assert_eq!(
        parse_netsh_dns_output(sample_dhcp_v6),
        (
            true,
            vec!["fec0:0:0:ffff::1".into(), "2001:4860:4860::8888".into()]
        )
    );

    // 3. Browser DoH bypass detectors catch Chromium `secure` and Firefox `network.trr.mode=2|3`.
    let tmp = TempDir::new().expect("tempdir");
    let chrome_state = tmp.path().join("Local State");
    fs::write(
        &chrome_state,
        r#"{"dns_over_https":{"mode":"secure","templates":"https://dns.google/dns-query"}}"#,
    )
    .unwrap();
    let chrome_probe = inspect_chromium_local_state("Google Chrome", &chrome_state);
    assert!(chrome_probe.bypasses_layer_b);

    let ff_prefs = tmp.path().join("prefs.js");
    fs::write(&ff_prefs, "user_pref(\"network.trr.mode\", 3);\n").unwrap();
    let ff_probe = inspect_firefox_prefs(&ff_prefs);
    assert!(ff_probe.bypasses_layer_b);
}

// ============================================================================
// P0.3 List-Generation Exclusion Filter & P0.1 Elevated Job/Result Tests
// ============================================================================

#[test]
fn antiads_b2_dns_12_p03_listgen_exclusion_allow_beats_block_subdomains_hosts_and_wildcards() {
    use std::collections::HashSet;
    use std::io::Cursor;
    use hickory_server::store::blocklist::{
        BlocklistConfig, BlocklistConsultAction, BlocklistZoneHandler,
    };

    let raw_blocklist = "\
# comment should be ignored
example.com
*.example.com
0.0.0.0 example.com
0.0.0.0 a.b.example.com
*.a.b.example.com
0.0.0.0 deep.sub.example.com # inline comment
0.0.0.0 ads.other.net
*.ads.other.net
tracker.other.org
";

    let mut allow = HashSet::new();
    allow.insert("example.com".to_string());

    let (filtered, excluded_count) = filter_hickory_blocklist_lines(raw_blocklist, &allow);
    assert_eq!(
        excluded_count, 6,
        "all 6 example.com exact/subdomain/hosts/wildcard entries must be stripped; filtered=\n{filtered}"
    );
    assert!(!filtered.contains("example.com"));
    assert!(filtered.contains("0.0.0.0 ads.other.net"));
    assert!(filtered.contains("*.ads.other.net"));
    assert!(filtered.contains("tracker.other.org"));

    // Feed filtered output DIRECTLY into raw hickory BlocklistZoneHandler (WITHOUT our guard wrapper)
    // to prove exclusion happened at list-generation time before hickory ever sees the entries!
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");
    rt.block_on(async {
        let cfg = BlocklistConfig {
            wildcard_match: true,
            min_wildcard_depth: 2,
            lists: Vec::new(),
            sinkhole_ipv4: Some(Ipv4Addr::UNSPECIFIED),
            sinkhole_ipv6: Some(Ipv6Addr::UNSPECIFIED),
            block_message: None,
            ttl: 60,
            consult_action: BlocklistConsultAction::Disabled,
            log_clients: false,
        };
        let mut hickory_bl = BlocklistZoneHandler::try_from_config(Name::root(), cfg, None)
            .expect("raw BlocklistZoneHandler");
        hickory_bl
            .add(Cursor::new(filtered.as_bytes()))
            .expect("add filtered blocklist");

        // Allow beats block (exact & deeply nested subdomain)
        for allowed_host in ["example.com.", "a.b.example.com.", "x.y.z.example.com."] {
            let name = LowerName::from(Name::from_ascii(allowed_host).unwrap());
            let flow = hickory_bl
                .lookup(&name, RecordType::A, None, LookupOptions::default())
                .await;
            assert!(
                matches!(flow, LookupControlFlow::Skip),
                "excluded host `{allowed_host}` MUST return Skip directly from BlocklistZoneHandler"
            );
        }

        // Non-excluded hosts & wildcards remain blocked
        for blocked_host in ["ads.other.net.", "cdn.ads.other.net.", "tracker.other.org."] {
            let name = LowerName::from(Name::from_ascii(blocked_host).unwrap());
            let flow = hickory_bl
                .lookup(&name, RecordType::A, None, LookupOptions::default())
                .await;
            assert!(
                matches!(flow, LookupControlFlow::Break(Ok(_))),
                "non-excluded host `{blocked_host}` MUST be blocked by BlocklistZoneHandler"
            );
        }
    });
}

#[test]
fn antiads_b2_dns_13_p01_elevated_job_writes_before_after_result_json_and_idempotency() {
    let tmp = TempDir::new().expect("tempdir");
    let state_root = tmp.path().join("antiads");
    let result_path = dns_apply_result_path(&state_root);

    let orig = DnsAdapterSnapshot {
        adapter_name: "Ethernet 2".into(),
        ipv4_is_dhcp: false,
        ipv4_servers: vec!["8.8.8.8".into(), "1.1.1.1".into()],
        ipv6_is_dhcp: false,
        ipv6_servers: vec!["2001:4860:4860::8888".into()],
        captured_at: "2026-12-17T00:00:00Z".into(),
    };
    let exec = MockDnsExecutor::new(orig.clone());

    // 1. Apply job via elevated worker path
    let job1_path = state_root.join("job1.json");
    fs::create_dir_all(&state_root).unwrap();
    let job1 = DnsApplyJob {
        schema_version: 1,
        action: ElevatedDnsAction::Apply,
        adapter_name: Some("Ethernet 2".into()),
        state_root: state_root.display().to_string(),
        result_path: result_path.display().to_string(),
        requested_pid: std::process::id(),
        force: false,
        created_at: "1700000000".into(),
    };
    fs::write(&job1_path, serde_json::to_vec_pretty(&job1).unwrap()).unwrap();

    let r1 = execute_elevated_dns_job(&job1_path, None, &exec).expect("job1");
    assert!(r1.ok);
    assert!(!r1.already_applied);
    assert_eq!(r1.netsh_invocations, 2);
    assert_eq!(r1.before.as_ref().unwrap().ipv4_servers, vec!["8.8.8.8", "1.1.1.1"]);
    assert_eq!(r1.after.as_ref().unwrap().ipv4_servers, vec!["127.0.0.1"]);
    assert_eq!(r1.after.as_ref().unwrap().ipv6_servers, vec!["::1"]);
    assert!(result_path.is_file());
    let persisted: DnsApplyResultFile =
        serde_json::from_str(&fs::read_to_string(&result_path).unwrap()).unwrap();
    assert_eq!(persisted, r1);

    // 2. Second apply job -> idempotent `already_applied: true`, `netsh_invocations: 0`
    let job2_path = state_root.join("job2.json");
    fs::write(&job2_path, serde_json::to_vec_pretty(&job1).unwrap()).unwrap();
    let r2 = execute_elevated_dns_job(&job2_path, None, &exec).expect("job2");
    assert!(r2.ok);
    assert!(r2.already_applied);
    assert_eq!(r2.netsh_invocations, 0);

    // 3. Off/restore job -> restores exact original IPv4 + IPv6
    let job3_path = state_root.join("job3.json");
    let job3 = DnsApplyJob {
        action: ElevatedDnsAction::Off,
        ..job1
    };
    fs::write(&job3_path, serde_json::to_vec_pretty(&job3).unwrap()).unwrap();
    let r3 = execute_elevated_dns_job(&job3_path, None, &exec).expect("job3");
    assert!(r3.ok);
    assert_eq!(r3.after.as_ref().unwrap().ipv4_servers, orig.ipv4_servers);
    assert_eq!(r3.after.as_ref().unwrap().ipv6_servers, orig.ipv6_servers);
}

// ============================================================================
// P0.4.1 (20-Case Subdomain & Hickory Behavior Proof + 1,000-Query Latency)
// & P0.4.4 (Wire-Level HTTPS=65 / SVCB=64 / TXT / CNAME / MX NOERROR NODATA)
// ============================================================================

#[test]
fn antiads_b2_dns_14_p04_1_subdomain_20_cases_and_latency() {
    use std::io::Cursor;
    use std::time::Instant;
    use hickory_server::store::blocklist::{
        BlocklistConfig, BlocklistConsultAction, BlocklistZoneHandler,
    };

    let make_bl = |entries: &str| -> BlocklistZoneHandler {
        let cfg = BlocklistConfig {
            wildcard_match: true,
            min_wildcard_depth: 2,
            lists: Vec::new(),
            sinkhole_ipv4: Some(Ipv4Addr::UNSPECIFIED),
            sinkhole_ipv6: Some(Ipv6Addr::UNSPECIFIED),
            block_message: None,
            ttl: 60,
            consult_action: BlocklistConsultAction::Disabled,
            log_clients: false,
        };
        let mut h = BlocklistZoneHandler::try_from_config(Name::root(), cfg, None).unwrap();
        h.add(Cursor::new(entries.as_bytes())).unwrap();
        h
    };

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");

    rt.block_on(async {
        let bl_apex_only = make_bl("doubleclick.net\n");
        let bl_wild_only = make_bl("*.doubleclick.net\n");
        let bl_both = make_bl("doubleclick.net\n*.doubleclick.net\n");
        let bl_child_only = make_bl("ads.example.org\n*.ads.example.org\n");
        let bl_raw_abp = make_bl("||doubleclick.net^\n");
        let bl_tld_wild = make_bl("*.com\n");

        // Case 17 (h): raw ABP `||doubleclick.net^` silently dropped -> entry_count() == 0
        assert_eq!(bl_raw_abp.entry_count(), 0);
        assert_eq!(bl_apex_only.entry_count(), 1);
        assert_eq!(bl_wild_only.entry_count(), 1);
        assert_eq!(bl_both.entry_count(), 2);

        async fn is_blocked(h: &BlocklistZoneHandler, q: &str) -> bool {
            let n = LowerName::from(Name::from_ascii(q).unwrap());
            matches!(
                h.lookup(&n, RecordType::A, None, LookupOptions::default()).await,
                LookupControlFlow::Break(Ok(_))
            )
        }

        let cases: Vec<(&str, bool, bool)> = vec![
            ("01_apex_only_query_apex (a)", true, is_blocked(&bl_apex_only, "doubleclick.net.").await),
            ("02_apex_only_NO_wild_query_sub1 (g_lock_crate_behavior)", false, is_blocked(&bl_apex_only, "ads.doubleclick.net.").await),
            ("03_apex_only_NO_wild_query_sub2 (g_lock_crate_behavior)", false, is_blocked(&bl_apex_only, "a.b.doubleclick.net.").await),
            ("04_wild_only_query_sub1 (b)", true, is_blocked(&bl_wild_only, "ads.doubleclick.net.").await),
            ("05_wild_only_query_sub3 (c)", true, is_blocked(&bl_wild_only, "a.b.c.doubleclick.net.").await),
            ("06_wild_only_query_apex_no_match", false, is_blocked(&bl_wild_only, "doubleclick.net.").await),
            ("07_both_query_apex", true, is_blocked(&bl_both, "doubleclick.net.").await),
            ("08_both_query_sub1", true, is_blocked(&bl_both, "ads.doubleclick.net.").await),
            ("09_both_query_sub3", true, is_blocked(&bl_both, "x.y.z.doubleclick.net.").await),
            ("10_both_query_notdoubleclick_label_boundary (d)", false, is_blocked(&bl_both, "notdoubleclick.net.").await),
            ("11_both_query_sub_notdoubleclick (d)", false, is_blocked(&bl_both, "sub.notdoubleclick.net.").await),
            ("12_both_query_doubleclick_net_evil_com (e)", false, is_blocked(&bl_both, "doubleclick.net.evil.com.").await),
            ("13_both_query_a_doubleclick_net_evil_com (e)", false, is_blocked(&bl_both, "a.doubleclick.net.evil.com.").await),
            ("14_child_only_query_parent_no_reverse_block (f)", false, is_blocked(&bl_child_only, "example.org.").await),
            ("15_child_only_query_sibling_no_block (f)", false, is_blocked(&bl_child_only, "other.example.org.").await),
            ("16_child_only_query_grandchild", true, is_blocked(&bl_child_only, "deep.ads.example.org.").await),
            ("17_raw_abp_silently_dropped_entry_count_0 (h)", true, bl_raw_abp.entry_count() == 0),
            ("18_tld_wild_blocked_by_min_wildcard_depth_2", false, is_blocked(&bl_tld_wild, "example.com.").await),
            ("19_case_insensitive_uppercase_sub", true, is_blocked(&bl_both, "ADS.DOUBLECLICK.NET.").await),
        ];

        // Case 20: Guard handler suffix-walk check + 1,000-query latency measurement (p50 / p99).
        let policy = Arc::new(DnsBlocklistPolicy::with_defaults(&[]));
        let enabled = Arc::new(AtomicBool::new(true));
        let stats = Arc::new(DomainStatsTracker::new());
        let guard = DriveShiftBlocklistGuardHandler::new(policy, enabled, stats).expect("guard");

        let guard_not_dc = matches!(
            guard
                .lookup(
                    &LowerName::from(Name::from_ascii("notdoubleclick.net.").unwrap()),
                    RecordType::A,
                    None,
                    LookupOptions::default()
                )
                .await,
            LookupControlFlow::Skip
        );
        let guard_evil = matches!(
            guard
                .lookup(
                    &LowerName::from(Name::from_ascii("doubleclick.net.evil.com.").unwrap()),
                    RecordType::A,
                    None,
                    LookupOptions::default()
                )
                .await,
            LookupControlFlow::Skip
        );
        let guard_sub_block = matches!(
            guard
                .lookup(
                    &LowerName::from(Name::from_ascii("a.b.c.doubleclick.net.").unwrap()),
                    RecordType::A,
                    None,
                    LookupOptions::default()
                )
                .await,
            LookupControlFlow::Break(Ok(_))
        );

        let mut all_cases = cases;
        all_cases.push((
            "20_guard_suffix_walk_and_boundary",
            true,
            guard_not_dc && guard_evil && guard_sub_block,
        ));

        println!("\n=== P0.4.1 SUBDOMAIN 20-CASE VERIFICATION ===");
        let mut pass_cnt = 0usize;
        for (label, expected, actual) in &all_cases {
            let ok = expected == actual;
            if ok {
                pass_cnt += 1;
            }
            println!(
                "  {:<56} | exp={:<5} | act={:<5} | {}",
                label,
                expected,
                actual,
                if ok { "PASS" } else { "FAIL" }
            );
            assert_eq!(expected, actual, "P0.4.1 case failed: {label}");
        }
        assert_eq!(pass_cnt, 20);

        // Measure 1,000-query latency on DriveShiftBlocklistGuardHandler (direction A + guard B).
        let probe_names: Vec<LowerName> = [
            "doubleclick.net.",
            "ads.doubleclick.net.",
            "a.b.c.taboola.com.",
            "notdoubleclick.net.",
            "googlevideo.com.",
        ]
        .iter()
        .map(|s| LowerName::from(Name::from_ascii(s).unwrap()))
        .collect();

        let mut latencies_ns = Vec::with_capacity(1000);
        for i in 0..1000 {
            let q = &probe_names[i % probe_names.len()];
            let t0 = Instant::now();
            let _ = guard
                .lookup(q, RecordType::A, None, LookupOptions::default())
                .await;
            latencies_ns.push(t0.elapsed().as_nanos() as u64);
        }
        latencies_ns.sort_unstable();
        let p50_us = latencies_ns[500] / 1000;
        let p99_us = latencies_ns[990] / 1000;
        println!(
            "P0.4.1 SUMMARY: 20/20 PASS | guard_hickory_entry_count={} | 1000-query latency: p50={} us, p99={} us",
            guard.hickory_entry_count(),
            p50_us,
            p99_us
        );
    });
}

#[test]
fn antiads_b2_dns_15_p04_4_https_svcb_txt_cname_mx_wire_noerror_nodata() {
    use hickory_proto::op::{Message, MessageType, OpCode, Query, ResponseCode};
    use hickory_proto::serialize::binary::{BinDecodable, BinEncodable};
    use tokio::net::UdpSocket;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio rt");

    rt.block_on(async {
        let policy = Arc::new(DnsBlocklistPolicy::with_defaults(&[]));
        let stats = Arc::new(DomainStatsTracker::new());
        let server = DnsSinkholeServer::start(
            Ipv4Addr::LOCALHOST,
            0,
            None,
            false,
            policy,
            vec![IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))],
            stats,
        )
        .await
        .expect("start loopback dns");
        let target = server.bound_ipv4();

        let sock = UdpSocket::bind("127.0.0.1:0").await.expect("bind client udp");

        for (idx, rtype) in [
            RecordType::HTTPS,
            RecordType::SVCB,
            RecordType::TXT,
            RecordType::CNAME,
            RecordType::MX,
        ]
        .iter()
        .enumerate()
        {
            let mut req = Message::new(0x4100 + idx as u16, MessageType::Query, OpCode::Query);
            req.metadata.recursion_desired = true;
            req.add_query(Query::query(
                Name::from_ascii("doubleclick.net.").unwrap(),
                *rtype,
            ));
            let wire_req = req.to_bytes().expect("encode dns query");
            sock.send_to(&wire_req, target).await.expect("send udp");

            let mut buf = [0u8; 2048];
            let (n, _) = tokio::time::timeout(Duration::from_secs(2), sock.recv_from(&mut buf))
                .await
                .expect("recv timeout")
                .expect("recv udp");
            let resp = Message::from_bytes(&buf[..n]).expect("decode dns response");

            assert_eq!(
                resp.response_code,
                ResponseCode::NoError,
                "blocked {rtype:?} query MUST return NOERROR (NODATA), got {:?}",
                resp.response_code
            );
            assert!(
                resp.answers.is_empty(),
                "blocked {rtype:?} query MUST have 0 answers (NO leaked RData::A!), got {:?}",
                resp.answers
            );
        }

        server.shutdown().await;
    });
}

// ============================================================================
// Tier 2: Live Loopback DNS Resolution Test (`#[ignore]` — requires network, L11)
// ============================================================================

#[test]
#[ignore = "Requires live internet access to verify upstream forwarding & NXDOMAIN (L11)"]
fn antiads_b2_dns_live_loopback_resolve_nxdomain_and_toggle() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio rt");

    rt.block_on(async {
        let policy = Arc::new(DnsBlocklistPolicy::with_defaults(&[]));
        let stats = Arc::new(DomainStatsTracker::new());
        let upstreams = vec![
            IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
            IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        ];

        // Bind ephemeral port 0 so test never conflicts with system port 53.
        let server = DnsSinkholeServer::start(
            Ipv4Addr::LOCALHOST,
            0,
            None,
            true,
            policy,
            upstreams,
            Arc::clone(&stats),
        )
        .await
        .expect("start loopback sinkhole");

        let addr = server.bound_ipv4();
        println!("LIVE LOOPBACK SERVER BOUND AT: {addr} (ipv6={:?})", server.bound_ipv6());

        // 1. Blocked domain -> 0.0.0.0
        let ad_a = query_dns_server_direct(addr, "doubleclick.net", RecordType::A, Duration::from_secs(3))
            .await
            .expect("query doubleclick.net A");
        println!("doubleclick.net A (ON)  -> {ad_a:?}");
        assert_eq!(ad_a, vec!["0.0.0.0".to_string()]);

        // 2. Protected domain googlevideo.com -> REAL IP, NEVER 0.0.0.0!
        let video_a = query_dns_server_direct(addr, "googlevideo.com", RecordType::A, Duration::from_secs(5))
            .await
            .expect("query googlevideo.com A");
        println!("googlevideo.com A (ON)  -> {video_a:?}");
        assert!(!video_a.is_empty());
        assert!(!video_a.iter().any(|ip| ip == "0.0.0.0"));

        // 3. Query types HTTPS & TXT on blocked domain -> no crash, returns empty/no-record promptly
        let _ = query_dns_server_direct(addr, "doubleclick.net", RecordType::HTTPS, Duration::from_secs(3)).await;
        let _ = query_dns_server_direct(addr, "doubleclick.net", RecordType::TXT, Duration::from_secs(3)).await;

        // 4. Nonexistent domain -> NXDOMAIN error promptly (does NOT hang!)
        let nx = query_dns_server_direct(
            addr,
            "nonexistent-driveshift-b2-nxdomain-998877.invalid",
            RecordType::A,
            Duration::from_secs(5),
        )
        .await;
        println!("NXDOMAIN probe          -> {nx:?}");
        assert!(nx.is_err(), "nonexistent domain must return NXDOMAIN error, not hang or succeed");

        // 5. Toggle OFF -> doubleclick.net resolves to REAL IP (not 0.0.0.0)!
        server.set_enabled(false);
        let ad_off = query_dns_server_direct(addr, "doubleclick.net", RecordType::A, Duration::from_secs(5))
            .await
            .expect("query doubleclick.net A when OFF");
        println!("doubleclick.net A (OFF) -> {ad_off:?}");
        assert!(!ad_off.is_empty());
        assert!(!ad_off.iter().any(|ip| ip == "0.0.0.0"));

        server.shutdown().await;
    });
}
