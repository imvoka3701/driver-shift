//! P0.10 Net-Safety Gate Integration Tests (strictly using ISOLATED HKCU test subkey per L41).
//! NEVER writes to `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` on the host!
//!
//! Covers:
//! - G5: Refuses with `"REFUSED: no watchdog"` when independent watchdog is not running.
//! - L35: Refuses when proxy port is NOT listening / CONNECT health fails.
//! - L33 + L34 + L40 + G1 (isolated reg): Real detached `driveshift-watchdog.exe` (outside process tree)
//!   restores all 4 original WinINET values within `<= 10s` after `taskkill /F` on monitored PID.
//! - L36 + L37 + G2 (isolated reg): Real detached `driveshift-watchdog.exe` restores all 4 original values
//!   within `<= 30s` when monitored process stays ALIVE (hung / Not Responding) without heartbeats.
//! - L38 + L39 + G3 (isolated reg): `driveshift-watchdog.exe --boot-check` immediately restores stranded WAL.
//! - L44: Local proxy NEVER returns HTTP 503 once `set_watchdog_alive(false)`.

use std::collections::HashSet;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use drive_core::antiads::core_engine::CoreEngine;
use drive_core::antiads::local_proxy::LocalFilteringProxyServer;
use drive_core::antiads::stats_log::DomainStatsTracker;
use driveshift_app_lib::antiads::win_ffi::utc_now_rfc3339;
use driveshift_app_lib::antiads::win_proxy::{
    apply_local_proxy_with_wal, ensure_independent_watchdog_started, find_watchdog_exe,
    get_parent_pid, probe_local_proxy_health, proxy_audit_log_path, proxy_wal_path,
    read_current_wininet_proxy, write_app_heartbeat, write_wininet_proxy_snapshot,
    WinInetProxySnapshot, ENV_DISABLE_WATCHDOG_LAUNCH, ENV_WININET_REG_SUBKEY,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

struct IsolatedRegGuard {
    subkey: String,
    state_dir: std::path::PathBuf,
}

impl IsolatedRegGuard {
    fn new(tag: &str) -> Self {
        let uid = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let subkey = format!("Software\\DriveShift\\P010Iso_{tag}_{uid}");
        let state_dir = std::env::temp_dir().join(format!("ds-p010-{tag}-{uid}"));
        std::fs::create_dir_all(&state_dir).unwrap();
        std::env::set_var(ENV_WININET_REG_SUBKEY, &subkey);
        Self { subkey, state_dir }
    }
}

impl Drop for IsolatedRegGuard {
    fn drop(&mut self) {
        std::env::remove_var(ENV_WININET_REG_SUBKEY);
        std::env::remove_var(ENV_DISABLE_WATCHDOG_LAUNCH);
        let _ = Command::new("reg")
            .args(["delete", &format!("HKCU\\{}", self.subkey), "/f"])
            .output();
        let _ = std::fs::remove_dir_all(&self.state_dir);
    }
}

async fn start_ephemeral_test_proxy() -> LocalFilteringProxyServer {
    let engine = Arc::new(CoreEngine::compile_with_cache("||ad.doubleclick.net^\n", &[], None).unwrap());
    LocalFilteringProxyServer::start_with_max_conns(
        0,
        8,
        engine,
        Arc::new(HashSet::new()),
        &[],
        Vec::new(),
        None,
        false,
        Arc::new(DomainStatsTracker::new()),
    )
    .await
    .expect("start ephemeral proxy")
}

fn spawn_dummy_monitored_process() -> std::process::Child {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        Command::new("powershell")
            .args(["-NoProfile", "-Command", "Start-Sleep -Seconds 120"])
            .creation_flags(0x0800_0000)
            .spawn()
            .expect("spawn dummy monitored process")
    }
    #[cfg(not(windows))]
    {
        Command::new("sleep").arg("120").spawn().unwrap()
    }
}

/// Gate G5 + L33 + L35 + L40:
/// 1. Without watchdog -> `apply_local_proxy_with_wal` MUST return `"REFUSED: no watchdog"`,
///    write `REFUSED_NO_WATCHDOG` to `proxy_audit.log`, and leave `ProxyEnable == 0`.
/// 2. With real detached watchdog running, calling on a DEAD port MUST fail L35 health check
///    and leave `ProxyEnable == 0`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn p010_g5_refuse_without_watchdog_and_l35_health_gate() {
    let iso = IsolatedRegGuard::new("g5");
    let orig = WinInetProxySnapshot {
        proxy_enable: 0,
        proxy_server: Some("10.10.10.1:8080".into()),
        proxy_override: Some("corp.local;<local>".into()),
        auto_config_url: Some("http://pac.corp.local/wpad.dat".into()),
        captured_at: utc_now_rfc3339(),
    };
    write_wininet_proxy_snapshot(&orig).unwrap();

    // 1. G5: No watchdog running -> MUST refuse!
    std::env::set_var(ENV_DISABLE_WATCHDOG_LAUNCH, "1");
    let wd_err = ensure_independent_watchdog_started(&iso.state_dir, std::process::id(), 49217)
        .expect_err("must refuse when launch disabled and no watchdog");
    assert!(wd_err.contains("REFUSED: no watchdog"), "got: {wd_err}");

    let err = apply_local_proxy_with_wal(&iso.state_dir, 49217, std::process::id())
        .expect_err("apply_local_proxy_with_wal MUST refuse without watchdog");
    assert_eq!(err, "REFUSED: no watchdog");

    let after_g5 = read_current_wininet_proxy().unwrap();
    assert_eq!(after_g5.proxy_enable, 0);
    assert_eq!(after_g5.proxy_server, orig.proxy_server);
    assert!(!proxy_wal_path(&iso.state_dir).exists(), "WAL must not exist on refusal");

    let audit = std::fs::read_to_string(proxy_audit_log_path(&iso.state_dir)).unwrap();
    println!("=== P0.10 G5 AUDIT LOG ===\n{audit}");
    assert!(audit.contains("REFUSED_NO_WATCHDOG"));
    assert!(audit.contains("REFUSED: no watchdog"));

    // 2. L35: Dead port health probe fails even with live detached watchdog
    std::env::remove_var(ENV_DISABLE_WATCHDOG_LAUNCH);
    let mut dummy = spawn_dummy_monitored_process();
    let dummy_pid = dummy.id();
    let ws = ensure_independent_watchdog_started(&iso.state_dir, dummy_pid, 1)
        .expect("real driveshift-watchdog.exe must start");
    let wd_ppid = get_parent_pid(ws.watchdog_pid);
    println!(
        "L33_INDEPENDENCE: app_pid={} | watchdog_pid={} | watchdog_ppid={:?}",
        std::process::id(),
        ws.watchdog_pid,
        wd_ppid
    );
    assert_ne!(wd_ppid, Some(std::process::id()), "watchdog MUST NOT be in app process tree!");

    let l35_err = apply_local_proxy_with_wal(&iso.state_dir, 1, dummy_pid)
        .expect_err("dead port MUST be refused by L35 CONNECT check");
    println!("L35_DEAD_PORT_REFUSAL={l35_err}");
    assert!(l35_err.contains("REFUSED: proxy not healthy"));
    assert_eq!(read_current_wininet_proxy().unwrap().proxy_enable, 0);

    let _ = dummy.kill();
    let _ = dummy.wait();
    let _ = Command::new("taskkill")
        .args(["/F", "/PID", &ws.watchdog_pid.to_string()])
        .output();
}

/// Gate G1 + L33 + L34 + L40 (isolated registry):
/// Real detached `driveshift-watchdog.exe` monitors a real dummy process -> `taskkill /F` dummy process ->
/// within `<= 10s` (sampled at t=0s, t=5s, t=10s) restores ALL 4 original WinINET values automatically!
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn p010_g1_isolated_taskkill_restores_within_10s() {
    let iso = IsolatedRegGuard::new("g1");
    let orig = WinInetProxySnapshot {
        proxy_enable: 0,
        proxy_server: Some("10.20.30.40:3128".into()),
        proxy_override: Some("intranet.vn;<local>".into()),
        auto_config_url: Some("http://pac.vn/proxy.pac".into()),
        captured_at: utc_now_rfc3339(),
    };
    write_wininet_proxy_snapshot(&orig).unwrap();

    let proxy = start_ephemeral_test_proxy().await;
    let port = proxy.port();
    assert!(probe_local_proxy_health(port).is_ok(), "L35 health probe must pass on live proxy");

    let mut dummy = spawn_dummy_monitored_process();
    let dummy_pid = dummy.id();
    let ws = ensure_independent_watchdog_started(&iso.state_dir, dummy_pid, port)
        .expect("spawn independent watchdog");
    assert_ne!(ws.watchdog_pid, std::process::id());
    assert_ne!(get_parent_pid(ws.watchdog_pid), Some(std::process::id()));

    apply_local_proxy_with_wal(&iso.state_dir, port, dummy_pid).expect("apply proxy with WAL");
    let active_snap = read_current_wininet_proxy().unwrap();
    assert_eq!(active_snap.proxy_enable, 1);
    assert_eq!(active_snap.proxy_server.as_deref(), Some(format!("127.0.0.1:{port}").as_str()));

    // Kill monitored process hard with taskkill /F (G1!)
    let t0 = Instant::now();
    let tk = Command::new("taskkill")
        .args(["/F", "/PID", &dummy_pid.to_string()])
        .output()
        .expect("run taskkill /F");
    assert!(tk.status.success());
    let _ = dummy.wait();

    let snap_t0 = read_current_wininet_proxy().unwrap();
    println!("G1_ISO_REG[t=0s]:  {}", snap_t0.format_four_values());

    let mut restored_secs = None;
    let mut snap_t10 = snap_t0.clone();
    let mut logged_t5 = false;
    while t0.elapsed() <= Duration::from_secs(10) {
        let s = read_current_wininet_proxy().unwrap();
        if restored_secs.is_none() && s.proxy_enable == 0 && s.proxy_server == orig.proxy_server {
            restored_secs = Some(t0.elapsed().as_secs_f64());
        }
        if !logged_t5 && t0.elapsed() >= Duration::from_secs(5) {
            println!("G1_ISO_REG[t=5s]:  {}", s.format_four_values());
            logged_t5 = true;
        }
        snap_t10 = s;
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    println!("G1_ISO_REG[t=10s]: {}", snap_t10.format_four_values());
    println!("G1_ISO_RESTORED_AT_SECS={:?}", restored_secs);

    let audit = std::fs::read_to_string(proxy_audit_log_path(&iso.state_dir)).unwrap_or_default();
    println!("=== G1_ISO AUDIT LOG ===\n{audit}");

    proxy.shutdown().await;
    let _ = Command::new("taskkill")
        .args(["/F", "/PID", &ws.watchdog_pid.to_string()])
        .output();

    let sec = restored_secs.expect("watchdog MUST restore within <= 10s after taskkill /F");
    assert!(sec <= 10.0, "restored too slowly: {sec}s");
    assert_eq!(snap_t10.proxy_enable, orig.proxy_enable);
    assert_eq!(snap_t10.proxy_server, orig.proxy_server);
    assert_eq!(snap_t10.proxy_override, orig.proxy_override);
    assert_eq!(snap_t10.auto_config_url, orig.auto_config_url);
    assert!(audit.contains("RESTORE_APP_CRASH_OR_KILL"));
}

/// Gate G2 + L37 (isolated registry):
/// Monitored process stays ALIVE (NOT killed, simulating UI/app hang for 60s) while heartbeats stop.
/// Real detached `driveshift-watchdog.exe` MUST restore WinINET within `<= 30s`!
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn p010_g2_isolated_hung_app_heartbeat_timeout_within_30s() {
    let iso = IsolatedRegGuard::new("g2");
    let orig = WinInetProxySnapshot {
        proxy_enable: 0,
        proxy_server: None,
        proxy_override: Some("local.test;<local>".into()),
        auto_config_url: None,
        captured_at: utc_now_rfc3339(),
    };
    write_wininet_proxy_snapshot(&orig).unwrap();

    let proxy = start_ephemeral_test_proxy().await;
    let port = proxy.port();

    // Dummy process stays ALIVE throughout the entire test (NEVER killed!)
    let mut dummy = spawn_dummy_monitored_process();
    let dummy_pid = dummy.id();
    let ws = ensure_independent_watchdog_started(&iso.state_dir, dummy_pid, port)
        .expect("spawn independent watchdog");

    apply_local_proxy_with_wal(&iso.state_dir, port, dummy_pid).expect("apply proxy");
    write_app_heartbeat(&iso.state_dir, dummy_pid, port).unwrap();
    let t0 = Instant::now();
    // Now STOP writing heartbeats while dummy stays alive AND proxy stays alive (pure UI hang!)
    let mut restored_at = None;
    while t0.elapsed() <= Duration::from_secs(30) {
        let cur = read_current_wininet_proxy().unwrap();
        if cur.proxy_enable == 0 {
            restored_at = Some(t0.elapsed().as_secs_f64());
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    let final_snap = read_current_wininet_proxy().unwrap();
    let audit = std::fs::read_to_string(proxy_audit_log_path(&iso.state_dir)).unwrap_or_default();
    println!("G2_ISO_RESTORED_AT_SECS={:?} (budget <= 30s)", restored_at);
    println!("G2_ISO_FINAL_REG: {}", final_snap.format_four_values());
    println!("=== G2_ISO AUDIT LOG ===\n{audit}");

    let _ = dummy.kill();
    let _ = dummy.wait();
    proxy.shutdown().await;
    let _ = Command::new("taskkill")
        .args(["/F", "/PID", &ws.watchdog_pid.to_string()])
        .output();

    let sec = restored_at.expect("watchdog MUST restore hung app within <= 30s");
    assert!(sec <= 30.0);
    assert_eq!(final_snap.proxy_enable, 0);
    assert_eq!(final_snap.proxy_override, orig.proxy_override);
    assert!(audit.contains("RESTORE_HEARTBEAT_TIMEOUT_15S"));
}

/// Gate G3 + L38 + L39 (isolated registry) + L44 (no 503 when watchdog dead):
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn p010_g3_boot_check_and_l44_no_503_when_watchdog_dead() {
    let iso = IsolatedRegGuard::new("g3_l44");
    let orig = WinInetProxySnapshot {
        proxy_enable: 0,
        proxy_server: None,
        proxy_override: Some("corp.boot;<local>".into()),
        auto_config_url: None,
        captured_at: utc_now_rfc3339(),
    };
    // Simulate machine reboot leaving stranded WAL (dead PID 999999) + ProxyEnable=1!
    let stranded = WinInetProxySnapshot {
        proxy_enable: 1,
        proxy_server: Some("127.0.0.1:49217".into()),
        proxy_override: Some("localhost;<local>".into()),
        auto_config_url: None,
        captured_at: utc_now_rfc3339(),
    };
    write_wininet_proxy_snapshot(&stranded).unwrap();
    let wal_json = serde_json::json!({
        "schema_version": 2,
        "pid": 999999,
        "watchdog_pid": 999998,
        "proxy_port": 49217,
        "applied_proxy_server": "127.0.0.1:49217",
        "original": orig,
        "active": true,
        "written_at": utc_now_rfc3339()
    });
    std::fs::write(
        proxy_wal_path(&iso.state_dir),
        serde_json::to_string_pretty(&wal_json).unwrap(),
    )
    .unwrap();

    let wd_exe = find_watchdog_exe().expect("driveshift-watchdog.exe must exist");
    let out = Command::new(&wd_exe)
        .args(["--boot-check", "--state-dir", &iso.state_dir.to_string_lossy()])
        .output()
        .expect("run driveshift-watchdog --boot-check");
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("G3_ISO_BOOT_CHECK_STDOUT={}", stdout.trim());
    assert!(out.status.success());

    let after_boot = read_current_wininet_proxy().unwrap();
    println!("G3_ISO_AFTER_BOOT_CHECK: {}", after_boot.format_four_values());
    assert_eq!(after_boot.proxy_enable, 0);
    assert_eq!(after_boot.proxy_server, None);
    assert_eq!(after_boot.proxy_override, orig.proxy_override);
    assert!(!proxy_wal_path(&iso.state_dir).exists());

    // L44: Verify LocalFilteringProxyServer NEVER returns HTTP 503 when watchdog_alive=false!
    let engine = Arc::new(CoreEngine::compile_with_cache("", &[], None).unwrap());
    let srv = LocalFilteringProxyServer::start_with_max_conns(
        0,
        1,
        engine,
        Arc::new(HashSet::new()),
        &[],
        Vec::new(),
        None,
        false,
        Arc::new(DomainStatsTracker::new()),
    )
    .await
    .unwrap();
    let _hold = TcpStream::connect(srv.bound_addr()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    srv.set_watchdog_alive(false);

    let mut overflow = TcpStream::connect(srv.bound_addr()).await.unwrap();
    overflow
        .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
        .await
        .unwrap();
    let mut buf = [0u8; 256];
    let n = overflow.read(&mut buf).await.unwrap_or(0);
    let reply = String::from_utf8_lossy(&buf[..n]).to_string();
    let snap = srv.stats_snapshot();
    println!(
        "L44_WATCHDOG_DEAD_OVERFLOW: bytes_read={n} reply=`{reply}` conn_limit_rejected_503={}",
        snap.conn_limit_rejected_503
    );
    assert!(!reply.contains("503"), "L44 VIOLATION: returned 503 while watchdog dead!");
    assert_eq!(snap.conn_limit_rejected_503, 0);
    srv.shutdown().await;
}
