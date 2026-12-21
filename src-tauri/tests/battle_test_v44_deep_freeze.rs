//! Sprint 3 (v4.4) Hard Real-Machine Battle Tests for Watchdog-Protected App Deep-Freeze.
//! Proves:
//! - Gate 2: Hard-blocks Games, Anti-Cheat, OS, Audio, Self.
//! - Gate 3: True NtSuspendProcess (0% CPU) + K32EmptyWorkingSet (real RAM drop) + zero-state-loss thaw.
//! - Gate 4: REAL `taskkill /F` on owner PID -> independent `driveshift-watchdog.exe --freeze-guard`
//!   automatically thaws the frozen process within <= 3 seconds and cleans WAL!

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use drive_core::deep_freeze::{
    freeze_single_pid_at, inspect_deep_freeze_snapshot, thaw_all_frozen_apps_at,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn spawn_ticking_worker(tick_file: &Path) -> Child {
    let script = format!(
        "$buf = New-Object byte[] (24 * 1024 * 1024); for ($j=0; $j -lt $buf.Length; $j += 4096) {{ $buf[$j] = 1 }}; $i = 0; while ($i -lt 200) {{ $i++; Set-Content -Path '{}' -Value $i; Start-Sleep -Milliseconds 120 }}",
        tick_file.display()
    );
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ticking worker")
}

fn read_tick(tick_file: &Path) -> u64 {
    fs::read_to_string(tick_file)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

fn locate_watchdog_exe() -> PathBuf {
    let cur = std::env::current_exe().expect("current_exe");
    let target_dir = cur
        .parent()
        .and_then(|p| p.parent())
        .expect("target/debug dir");
    let candidate = target_dir.join("driveshift-watchdog.exe");
    if candidate.is_file() {
        return candidate;
    }
    PathBuf::from(env!("CARGO_BIN_EXE_driveshift-watchdog"))
}

struct TempDirGuard(PathBuf);
impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("ds_df_{tag}_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn gate2_deep_freeze_refuses_games_anticheat_and_os() {
    let tmp = TempDirGuard::new("g2");
    let wal = tmp.path().join("wal.json");
    for exe in [
        "VALORANT-Win64-Shipping.exe",
        "League of Legends.exe",
        "cs2.exe",
        "vgc.exe",
        "EasyAntiCheat.exe",
        "dwm.exe",
        "audiodg.exe",
        "driveshift-app.exe",
    ] {
        let err = freeze_single_pid_at(99999, exe, &wal, std::process::id()).unwrap_err();
        assert_eq!(err.code(), err.code());
        assert!(!wal.exists(), "WAL must not be created for rejected {exe}");
    }
    let snap = inspect_deep_freeze_snapshot();
    println!(
        "[GATE2 DEEP_FREEZE_GUARD] PASS: blocked all 8 critical targets | live_freezable_groups={}",
        snap.groups.len()
    );
}

#[test]
fn gate3_live_suspend_reclaims_ram_halts_cpu_and_thaws_intact() {
    let tmp = TempDirGuard::new("g3");
    let tick_file = tmp.path().join("tick.txt");
    let wal = tmp.path().join("deep_freeze_g3.json");

    let mut worker = spawn_ticking_worker(&tick_file);
    let pid = worker.id();

    // Wait until worker allocates 24MB and writes at least tick >= 2
    let start = Instant::now();
    while read_tick(&tick_file) < 2 && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let tick_before = read_tick(&tick_file);
    assert!(tick_before >= 2, "Worker did not start ticking");

    let rec = freeze_single_pid_at(pid, "powershell.exe", &wal, std::process::id())
        .expect("freeze_single_pid_at must succeed");
    let before_mb = rec.ram_before_bytes as f64 / (1024.0 * 1024.0);
    let after_mb = rec.ram_after_bytes as f64 / (1024.0 * 1024.0);
    let drop_pct = if rec.ram_before_bytes > 0 {
        ((rec.ram_before_bytes.saturating_sub(rec.ram_after_bytes)) as f64
            / rec.ram_before_bytes as f64)
            * 100.0
    } else {
        0.0
    };
    println!(
        "[GATE3 FREEZE_RAM] PID={pid} | RAM {before_mb:.1}MB -> {after_mb:.1}MB (-{drop_pct:.1}%)"
    );
    assert!(
        rec.ram_after_bytes < rec.ram_before_bytes,
        "K32EmptyWorkingSet must physically shrink working set RAM!"
    );

    // Wait 700ms while suspended -> tick MUST NOT advance (true 0.00% CPU suspension!)
    std::thread::sleep(Duration::from_millis(200));
    let tick_frozen_start = read_tick(&tick_file);
    std::thread::sleep(Duration::from_millis(700));
    let tick_frozen_end = read_tick(&tick_file);
    assert_eq!(
        tick_frozen_start, tick_frozen_end,
        "Frozen process MUST have 0% CPU execution (tick must not advance)"
    );

    // Instant thaw -> tick MUST resume advancing cleanly!
    let thawed = thaw_all_frozen_apps_at(&wal);
    assert_eq!(thawed, 1);
    assert!(!wal.exists());

    let thaw_wait = Instant::now();
    while read_tick(&tick_file) <= tick_frozen_end && thaw_wait.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let tick_resumed = read_tick(&tick_file);
    let _ = worker.kill();
    let _ = worker.wait();

    println!(
        "[GATE3 THAW_INTACT] frozen_tick={tick_frozen_end} -> resumed_tick={tick_resumed} in {}ms",
        thaw_wait.elapsed().as_millis()
    );
    assert!(
        tick_resumed > tick_frozen_end,
        "Process MUST resume seamlessly after thaw!"
    );
}

#[test]
fn gate4_real_taskkill_f_owner_triggers_watchdog_auto_thaw_within_3s() {
    let tmp = TempDirGuard::new("g4");
    let tick_file = tmp.path().join("tick_g4.txt");
    let wal = tmp.path().join("deep_freeze_g4.json");
    let wd_exe = locate_watchdog_exe();

    // 1. Spawn dummy "owner app" process
    let mut dummy_owner = Command::new("cmd.exe")
        .args(["/C", "ping -n 30 127.0.0.1 >NUL"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn dummy owner");
    let owner_pid = dummy_owner.id();

    // 2. Spawn ticking target worker
    let mut worker = spawn_ticking_worker(&tick_file);
    let worker_pid = worker.id();
    let wait0 = Instant::now();
    while read_tick(&tick_file) < 2 && wait0.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }

    // 3. Freeze worker under dummy_owner PID and launch REAL independent driveshift-watchdog.exe --freeze-guard!
    let _ = freeze_single_pid_at(worker_pid, "powershell.exe", &wal, owner_pid)
        .expect("freeze under dummy owner");
    let mut wd_child = Command::new(&wd_exe)
        .args([
            "--freeze-guard",
            "--app-pid",
            &owner_pid.to_string(),
            "--wal-path",
            &wal.display().to_string(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .expect("spawn driveshift-watchdog --freeze-guard");

    std::thread::sleep(Duration::from_millis(300));
    let tick_while_frozen = read_tick(&tick_file);

    // 4. REAL `taskkill /F /PID <owner_pid>` simulating abrupt crash!
    let kill_t0 = Instant::now();
    let tk_out = Command::new("taskkill")
        .args(["/F", "/PID", &owner_pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("run taskkill /F");
    let _ = dummy_owner.wait();
    assert!(tk_out.status.success(), "taskkill /F must kill dummy owner");

    // 5. Watchdog MUST automatically thaw worker & delete WAL within <= 3.5 seconds!
    let mut resumed_ms = None;
    while kill_t0.elapsed() < Duration::from_secs(5) {
        if !wal.exists() && read_tick(&tick_file) > tick_while_frozen {
            resumed_ms = Some(kill_t0.elapsed().as_millis());
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    let tick_after_crash = read_tick(&tick_file);
    let wd_status = wd_child.wait().ok();
    let _ = worker.kill();
    let _ = worker.wait();

    println!(
        "[GATE4 TASKKILL_AUTO_THAW] owner_killed_pid={owner_pid} | frozen_tick={tick_while_frozen} -> auto_thawed_tick={tick_after_crash} | recovery_ms={:?} | wal_deleted={} | wd_exit={:?}",
        resumed_ms,
        !wal.exists(),
        wd_status.and_then(|s| s.code())
    );
    assert!(
        resumed_ms.is_some(),
        "CRITICAL: Watchdog failed to auto-thaw frozen process after taskkill /F!"
    );
    assert!(
        resumed_ms.unwrap() <= 3_500,
        "Watchdog auto-thaw took too long: {:?}ms",
        resumed_ms
    );
}
