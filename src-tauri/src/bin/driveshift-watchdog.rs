//! DriveShift Independent Net-Safety Proxy Watchdog (`driveshift-watchdog.exe`).
//!
//! Runs strictly OUTSIDE `driveshift-app.exe`'s process tree (double-fork detached spawn via
//! `--spawn-detached` -> `--daemon`) so `taskkill /F` or `taskkill /F /T` on the main app NEVER
//! kills the watchdog (P0.10 L33).
//!
//! Responsibilities:
//! - `--spawn-detached`: Spawns detached `--daemon` child and exits immediately (orphaning daemon
//!   so its parent PID is dead and outside app process tree).
//! - `--daemon`: Monitors app PID (1s poll -> G1 <= 10s), app heartbeat (15s timeout -> L37 / G2 <= 30s),
//!   and proxy loopback CONNECT dead-man switch (every 5s, 3 consecutive failures -> L36 / G2 <= 30s).
//!   On ANY trigger, immediately restores 4 original WinINET values from WAL, flushes `InternetSetOptionW`,
//!   writes mandatory L40 audit log, and deletes WAL.
//! - `--boot-check`: Registered in `HKCU\...\Run` for login auto-restore (L38/L39/G3). NEVER enables
//!   proxy at boot (L43); strictly restores any stranded WAL / loopback proxy after reboot/power-loss.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::Command;
use std::time::{Duration, Instant};

use drive_core::antiads::config::resolve_antiads_dir;
use drive_core::antiads::local_proxy::DEFAULT_LOCAL_PROXY_PORT;
use driveshift_app_lib::antiads::win_ffi::{is_pid_alive, utc_now_rfc3339};
use driveshift_app_lib::antiads::win_proxy::{
    get_parent_pid, now_epoch_ms, probe_local_proxy_health, read_app_heartbeat,
    read_current_wininet_proxy, read_proxy_wal, restore_proxy_from_wal_with_reason,
    watchdog_state_path, write_watchdog_state, WatchdogState, APP_HEARTBEAT_TIMEOUT_MS,
};

const HEALTH_PROBE_INTERVAL: Duration = Duration::from_secs(5);
const HEALTH_CONSECUTIVE_FAIL_LIMIT: u32 = 3;
const STATE_REFRESH_INTERVAL: Duration = Duration::from_secs(2);

struct CliArgs {
    mode: Mode,
    state_dir: PathBuf,
    freeze_wal: PathBuf,
    app_pid: u32,
    proxy_port: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    SpawnDetached,
    Daemon,
    BootCheck,
    FreezeGuard,
}

fn parse_args() -> CliArgs {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut mode = Mode::BootCheck;
    let mut state_dir = resolve_antiads_dir();
    let mut freeze_wal = drive_core::deep_freeze::default_deep_freeze_wal_path();
    let mut app_pid: u32 = 0;
    let mut proxy_port: u16 = DEFAULT_LOCAL_PROXY_PORT;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--spawn-detached" => mode = Mode::SpawnDetached,
            "--daemon" => mode = Mode::Daemon,
            "--boot-check" => mode = Mode::BootCheck,
            "--freeze-guard" => mode = Mode::FreezeGuard,
            "--state-dir" => {
                if let Some(v) = args.get(i + 1) {
                    state_dir = PathBuf::from(v);
                    i += 1;
                }
            }
            "--wal-path" => {
                if let Some(v) = args.get(i + 1) {
                    freeze_wal = PathBuf::from(v);
                    i += 1;
                }
            }
            "--app-pid" => {
                if let Some(v) = args.get(i + 1) {
                    app_pid = v.parse::<u32>().unwrap_or(0);
                    i += 1;
                }
            }
            "--proxy-port" => {
                if let Some(v) = args.get(i + 1) {
                    proxy_port = v.parse::<u16>().unwrap_or(DEFAULT_LOCAL_PROXY_PORT);
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    CliArgs {
        mode,
        state_dir,
        freeze_wal,
        app_pid,
        proxy_port,
    }
}

fn spawn_detached_daemon(cli: &CliArgs) -> i32 {
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("watchdog spawn-detached: failed to resolve current_exe");
        return 1;
    };

    let daemon_args = [
        "--daemon".to_string(),
        "--state-dir".to_string(),
        cli.state_dir.to_string_lossy().to_string(),
        "--app-pid".to_string(),
        cli.app_pid.to_string(),
        "--proxy-port".to_string(),
        cli.proxy_port.to_string(),
    ];

    #[cfg(windows)]
    {
        use windows::core::{PCWSTR, PWSTR};
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
            DETACHED_PROCESS, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
        };

        let quote = |s: &str| format!("\"{}\"", s.replace('"', "\\\""));
        let mut cmd_str = quote(&exe.to_string_lossy());
        for a in &daemon_args {
            cmd_str.push(' ');
            cmd_str.push_str(&quote(a));
        }

        let spawn_try = |flags: PROCESS_CREATION_FLAGS| -> std::result::Result<u32, String> {
            let mut cmd_w: Vec<u16> = cmd_str.encode_utf16().chain(std::iter::once(0)).collect();
            let si = STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOW>() as u32,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            // CRITICAL: bInheritHandles = false so detached daemon NEVER inherits parent stdout/stderr pipes!
            let res = unsafe {
                CreateProcessW(
                    PCWSTR::null(),
                    PWSTR(cmd_w.as_mut_ptr()),
                    None,
                    None,
                    false,
                    flags,
                    None,
                    PCWSTR::null(),
                    &si,
                    &mut pi,
                )
            };
            match res {
                Ok(()) => {
                    let pid = pi.dwProcessId;
                    let _ = unsafe { CloseHandle(pi.hThread) };
                    let _ = unsafe { CloseHandle(pi.hProcess) };
                    Ok(pid)
                }
                Err(e) => Err(e.to_string()),
            }
        };

        let primary_flags =
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB;
        let fallback_flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;

        match spawn_try(primary_flags).or_else(|_| spawn_try(fallback_flags)) {
            Ok(pid) => {
                println!("WATCHDOG_SPAWNED_PID={pid}");
                0
            }
            Err(e) => {
                eprintln!("watchdog spawn-detached CreateProcessW failed: {e}");
                1
            }
        }
    }

    #[cfg(not(windows))]
    {
        match Command::new(&exe).args(&daemon_args).spawn() {
            Ok(c) => {
                println!("WATCHDOG_SPAWNED_PID={}", c.id());
                0
            }
            Err(e) => {
                eprintln!("watchdog spawn-detached failed: {e}");
                1
            }
        }
    }
}

fn run_boot_check(state_dir: &Path) -> i32 {
    // Also auto-thaw any stranded Deep-Freeze WAL and restore orphaned Game Net-Boost WAL on login
    let thawed = drive_core::deep_freeze::recover_orphaned_deep_freeze_wal();
    if thawed > 0 {
        eprintln!("BOOT_CHECK_DEEP_FREEZE_AUTO_THAWED={thawed}");
    }
    let _ = drive_core::net_boost::recover_orphaned_net_boost_on_startup();

    // L38 / L39 / L43: NEVER enables proxy at boot; strictly restores any stranded WAL or loopback proxy!
    if let Some(wal) = read_proxy_wal(state_dir) {
        let app_alive_and_healthy =
            wal.pid != 0 && is_pid_alive(wal.pid) && probe_local_proxy_health(wal.proxy_port).is_ok();
        if !app_alive_and_healthy {
            match restore_proxy_from_wal_with_reason(
                state_dir,
                "RESTORE_BOOT_LOGIN_CHECK",
                &format!(
                    "boot-check restored stranded WAL (old_pid={}, port={}) automatically on login",
                    wal.pid, wal.proxy_port
                ),
            ) {
                Ok(restored) => {
                    println!("BOOT_CHECK_DONE restored={restored} source=wal");
                    return 0;
                }
                Err(e) => {
                    eprintln!("BOOT_CHECK_ERROR: {e}");
                    return 1;
                }
            }
        }
        println!("BOOT_CHECK_DONE restored=false reason=live_healthy_proxy");
        return 0;
    }

    // Fallback: if WinINET still points to 127.0.0.1:49217 with ProxyEnable=1 and nothing listens there, clean it!
    if let Ok(cur) = read_current_wininet_proxy() {
        let target = format!("127.0.0.1:{DEFAULT_LOCAL_PROXY_PORT}");
        if cur.proxy_enable == 1
            && cur.proxy_server.as_deref() == Some(target.as_str())
            && probe_local_proxy_health(DEFAULT_LOCAL_PROXY_PORT).is_err()
        {
            match restore_proxy_from_wal_with_reason(
                state_dir,
                "RESTORE_BOOT_LOGIN_FALLBACK",
                "boot-check cleared stranded ProxyEnable=1 on 127.0.0.1:49217 without WAL",
            ) {
                Ok(restored) => {
                    println!("BOOT_CHECK_DONE restored={restored} source=fallback_registry");
                    return 0;
                }
                Err(e) => {
                    eprintln!("BOOT_CHECK_ERROR: {e}");
                    return 1;
                }
            }
        }
    }

    println!("BOOT_CHECK_DONE restored=false reason=clean");
    0
}

fn run_daemon(cli: &CliArgs) -> i32 {
    let self_pid = std::process::id();
    let parent_pid = get_parent_pid(self_pid).unwrap_or(0);
    let started_at = utc_now_rfc3339();
    let mut monitored_app_pid = cli.app_pid;
    let mut monitored_port = cli.proxy_port;

    let mut wd_state = WatchdogState {
        schema_version: 1,
        watchdog_pid: self_pid,
        parent_pid,
        monitored_app_pid,
        proxy_port: monitored_port,
        started_at,
        last_tick_epoch_ms: now_epoch_ms(),
        active: true,
    };
    let _ = write_watchdog_state(&cli.state_dir, &wd_state);
    eprintln!(
        "WATCHDOG_DAEMON_ONLINE PID={self_pid} PARENT_PID={parent_pid} APP_PID={monitored_app_pid} PORT={monitored_port}"
    );

    let daemon_start = Instant::now();
    let mut last_state_write = Instant::now();
    let mut last_health_probe = Instant::now();
    let mut consecutive_health_fails: u32 = 0;
    let mut wal_seen_at: Option<Instant> = None;

    loop {
        std::thread::sleep(Duration::from_secs(1));

        // Sprint 3 (v4.4): Always guard Deep-Freeze WAL on every tick too!
        let thawed = drive_core::deep_freeze::check_and_thaw_if_owner_dead_at(&cli.freeze_wal);
        if thawed > 0 {
            eprintln!("WATCHDOG_DEEP_FREEZE_AUTO_THAWED={thawed}");
        }

        // Keep watchdog_state.json fresh every 2 seconds (L33 / L44)
        if last_state_write.elapsed() >= STATE_REFRESH_INTERVAL {
            wd_state.monitored_app_pid = monitored_app_pid;
            wd_state.proxy_port = monitored_port;
            wd_state.last_tick_epoch_ms = now_epoch_ms();
            let _ = write_watchdog_state(&cli.state_dir, &wd_state);
            last_state_write = Instant::now();
        }

        if let Some(wal) = read_proxy_wal(&cli.state_dir) {
            if wal.active {
                if wal.pid != 0 {
                    monitored_app_pid = wal.pid;
                }
                if wal.proxy_port != 0 {
                    monitored_port = wal.proxy_port;
                }
                let first_seen = *wal_seen_at.get_or_insert_with(Instant::now);

                // Check 1 (G1 <= 10s): Monitored app process died (crash / taskkill /F)!
                if monitored_app_pid != 0 && !is_pid_alive(monitored_app_pid) {
                    let _ = restore_proxy_from_wal_with_reason(
                        &cli.state_dir,
                        "RESTORE_APP_CRASH_OR_KILL",
                        &format!(
                            "watchdog PID={self_pid} detected dead app PID={monitored_app_pid} -> immediate WinINET restore"
                        ),
                    );
                    break;
                }

                // Check 2 (L37 / G2 <= 30s): App heartbeat missing for > 15s (hang / Not Responding / hibernate)!
                let hb_expired = match read_app_heartbeat(&cli.state_dir) {
                    Some(hb) if hb.pid == monitored_app_pid || monitored_app_pid == 0 => {
                        let age_ms = now_epoch_ms().saturating_sub(hb.ts_epoch_ms);
                        if age_ms > APP_HEARTBEAT_TIMEOUT_MS {
                            Some(format!("heartbeat stale {age_ms}ms > {APP_HEARTBEAT_TIMEOUT_MS}ms"))
                        } else {
                            None
                        }
                    }
                    _ => {
                        if first_seen.elapsed().as_millis() as u64 > APP_HEARTBEAT_TIMEOUT_MS {
                            Some(format!(
                                "heartbeat file missing for {}ms > {APP_HEARTBEAT_TIMEOUT_MS}ms",
                                first_seen.elapsed().as_millis()
                            ))
                        } else {
                            None
                        }
                    }
                };

                if let Some(reason) = hb_expired {
                    let _ = restore_proxy_from_wal_with_reason(
                        &cli.state_dir,
                        "RESTORE_HEARTBEAT_TIMEOUT_15S",
                        &format!("watchdog PID={self_pid} app PID={monitored_app_pid}: {reason}"),
                    );
                    consecutive_health_fails = 0;
                    wal_seen_at = None;
                    // Continue watching in case app unfreezes or exits
                    continue;
                }

                // Check 3 (L36 / G2): Dead-man switch — every 5s probe CONNECT health, 3 consecutive fails -> restore!
                if last_health_probe.elapsed() >= HEALTH_PROBE_INTERVAL {
                    last_health_probe = Instant::now();
                    match probe_local_proxy_health(monitored_port) {
                        Ok(()) => {
                            consecutive_health_fails = 0;
                        }
                        Err(err) => {
                            consecutive_health_fails += 1;
                            eprintln!(
                                "WATCHDOG_HEALTH_FAIL count={consecutive_health_fails}/{HEALTH_CONSECUTIVE_FAIL_LIMIT} port={monitored_port}: {err}"
                            );
                            if consecutive_health_fails >= HEALTH_CONSECUTIVE_FAIL_LIMIT {
                                let _ = restore_proxy_from_wal_with_reason(
                                    &cli.state_dir,
                                    "RESTORE_DEADMAN_3X_HEALTH_FAIL",
                                    &format!(
                                        "watchdog PID={self_pid} 3x 5s CONNECT health failures on 127.0.0.1:{monitored_port}: {err}"
                                    ),
                                );
                                consecutive_health_fails = 0;
                                wal_seen_at = None;
                            }
                        }
                    }
                }
                continue;
            }
        }

        // No active WAL right now
        wal_seen_at = None;
        consecutive_health_fails = 0;

        // If monitored app exited cleanly (after initial 5s startup grace) and no WAL remains, exit watchdog cleanly!
        if daemon_start.elapsed() >= Duration::from_secs(5)
            && (monitored_app_pid == 0 || !is_pid_alive(monitored_app_pid))
        {
            break;
        }
    }

    wd_state.active = false;
    wd_state.last_tick_epoch_ms = now_epoch_ms();
    let _ = write_watchdog_state(&cli.state_dir, &wd_state);
    let _ = std::fs::remove_file(watchdog_state_path(&cli.state_dir));
    0
}

/// Ultra-lightweight detached Freeze-Guard loop (`--freeze-guard --app-pid <pid> --wal-path <path>`).
/// Watches the WAL every 400ms; exits immediately when all apps are thawed; if the owner app dies
/// (`taskkill /F` / crash), auto-thaws EVERY frozen PID within <= 1s and deletes the WAL!
fn run_freeze_guard(cli: &CliArgs) -> i32 {
    let grace = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let wal = drive_core::deep_freeze::read_deep_freeze_wal_at(&cli.freeze_wal);
        let Some(wal) = wal else {
            // Allow brief startup grace (2s) in case WAL is still flushing; otherwise exit cleanly (0 MB RAM!)
            if grace.elapsed() >= Duration::from_secs(2) {
                return 0;
            }
            continue;
        };
        if wal.records.is_empty() {
            return 0;
        }
        let owner_pid = if wal.owner_pid != 0 {
            wal.owner_pid
        } else {
            cli.app_pid
        };
        if owner_pid == 0
            || !drive_core::deep_freeze::is_process_alive_with_creation_time(
                owner_pid,
                wal.owner_creation_time,
            )
        {
            let thawed = drive_core::deep_freeze::thaw_all_frozen_apps_at(&cli.freeze_wal);
            eprintln!(
                "FREEZE_GUARD_AUTO_THAWED count={thawed} dead_owner_pid={owner_pid}"
            );
            return 0;
        }
    }
}

fn main() {
    let cli = parse_args();
    let code = match cli.mode {
        Mode::SpawnDetached => spawn_detached_daemon(&cli),
        Mode::Daemon => run_daemon(&cli),
        Mode::BootCheck => run_boot_check(&cli.state_dir),
        Mode::FreezeGuard => run_freeze_guard(&cli),
    };
    std::process::exit(code);
}
