//! Phase 5.2 Adversarial & Real-OS Verification Suite:
//! - Windows 11 EcoQoS + Priority Focus/Game Boost apply & 100% lossless restore on real child process
//! - Crash/Power-Loss orphaned `ACTIVE` Boost session recovery on startup
//! - Auto Shutdown cancellable timer & `AfterTransferQueue` state machine (dry-run safe)
//! - Context Menu Manager `LegacyDisable` toggle preserving original `command` key byte-for-byte
//! - Broken `.lnk` Shortcuts detection via real COM `IShellLinkW` + offline drive skip guard
//! - HKCU Ghost Uninstall & Dead App Paths detection + lossless UTF-16LE `.reg` backup & 1-click Undo
//! - Signed Catalog Token zero-trust replay/forgery defense for Surgical Repairs

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

use drive_core::boost::{
    apply_boost_profile, format_guid_string, get_active_power_scheme_guid,
    is_boost_shielded_process, parse_guid_string, preview_boost_profile,
    recover_orphaned_boost_sessions_on_startup, restore_boost_session, AutoShutdownAction,
    AutoShutdownController, AutoShutdownRequest, AutoShutdownTrigger, BoostApplyRequest, BoostMode,
    GUID_POWER_BALANCED,
};
use drive_core::db::Database;
use drive_core::security::ExecutionTokenManager;
use drive_core::system_repair::{
    apply_safe_system_tweak, apply_surgical_repairs, list_registry_undo_snapshots,
    read_safe_system_tweaks, restore_registry_snapshot, scan_broken_shortcuts_in,
    scan_dead_app_paths_under, scan_ghost_uninstall_under, set_context_menu_enabled,
    set_legacy_disable_on_hkcu_subkey, SurgicalRepairKind,
};
use drive_core::win_api::registry::{
    delete_hkcu_tree, hkcu_key_exists, hkcu_value_exists, read_hkcu_binary, read_hkcu_dword,
    read_hkcu_string, write_hkcu_binary, write_hkcu_dword, write_hkcu_expand_string,
    write_hkcu_string,
};
use drive_core::win_api::to_wide_null;
use tempfile::TempDir;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{
    GetPriorityClass, OpenProcess, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct ChildKillGuard(Child);

impl Drop for ChildKillGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct HkcuCleanupGuard(String);

impl Drop for HkcuCleanupGuard {
    fn drop(&mut self) {
        let _ = delete_hkcu_tree(&self.0);
    }
}

fn spawn_sleeper_child() -> ChildKillGuard {
    let child = Command::new("cmd.exe")
        .args(["/C", "ping -n 15 127.0.0.1 >nul"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .expect("spawn sleeper cmd.exe");
    std::thread::sleep(Duration::from_millis(120));
    ChildKillGuard(child)
}

fn read_process_priority(pid: u32) -> u32 {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .expect("open child process for priority query");
        let prio = GetPriorityClass(handle);
        let _ = CloseHandle(handle);
        prio
    }
}

fn create_real_lnk(lnk_path: &Path, target_str: &str) {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .expect("create ShellLink COM instance");
        let wide_target = to_wide_null(target_str);
        link.SetPath(PCWSTR::from_raw(wide_target.as_ptr()))
            .expect("SetPath on IShellLinkW");
        let persist: IPersistFile = link.cast().expect("cast IShellLinkW to IPersistFile");
        let wide_lnk = to_wide_null(lnk_path.as_os_str());
        persist
            .Save(PCWSTR::from_raw(wide_lnk.as_ptr()), true)
            .expect("Save .lnk file");
        if com_ok {
            CoUninitialize();
        }
    }
}

fn find_unmounted_drive_letter() -> char {
    for c in ('G'..='Z').rev() {
        if !Path::new(&format!("{c}:\\")).exists() {
            return c;
        }
    }
    'Z'
}

// =============================================================================
// 1. Boost (EcoQoS + Priority + Power Scheme + Crash Recovery) Tests
// =============================================================================

#[test]
fn test_boost_shield_blocks_os_audio_anticheat_and_self() {
    for shielded in [
        "csrss.exe",
        "lsass.exe",
        "MsMpEng.exe",
        "vgc.exe",
        "explorer.exe",
        "audiodg.exe",
        "dwm.exe",
        "driveshift-app.exe",
    ] {
        assert!(
            is_boost_shielded_process(shielded),
            "Critical/shielded process {shielded} must NEVER be throttled"
        );
    }
    assert!(!is_boost_shielded_process("notepad.exe"));
    assert!(!is_boost_shielded_process("discord.exe"));
}

#[test]
fn test_boost_guid_roundtrip_and_live_power_scheme_read() {
    let s = format_guid_string(&GUID_POWER_BALANCED);
    assert_eq!(s, "381b4222-f694-41f0-9685-ff5bb260df2e");
    let parsed = parse_guid_string(&s).expect("parse balanced guid");
    assert_eq!(parsed, GUID_POWER_BALANCED);
    assert!(parse_guid_string("not-a-guid").is_none());

    // Live OS PowerGetActiveScheme must succeed cleanly under asInvoker
    let live = get_active_power_scheme_guid();
    assert!(live.is_some(), "PowerGetActiveScheme should return active GUID");
}

#[test]
fn test_boost_apply_eco_qos_and_priority_on_real_child_then_restore() {
    let db = Database::open_in_memory().expect("in-memory db");
    let child = spawn_sleeper_child();
    let pid = child.0.id();

    assert_eq!(
        read_process_priority(pid),
        NORMAL_PRIORITY_CLASS.0,
        "fresh child starts at NORMAL_PRIORITY_CLASS"
    );

    let session = apply_boost_profile(
        &db,
        &BoostApplyRequest {
            mode: BoostMode::Work,
            pids: vec![pid, std::process::id(), 4],
            trim_ram_once: false,
        },
    )
    .expect("apply boost profile");

    // Self PID and System PID 4 must be ignored; child PID must be throttled
    assert_eq!(session.throttled_processes.len(), 1);
    assert_eq!(session.throttled_processes[0].pid, pid);
    assert_eq!(
        read_process_priority(pid),
        BELOW_NORMAL_PRIORITY_CLASS.0,
        "child process priority must lower to BELOW_NORMAL_PRIORITY_CLASS"
    );

    let restored = restore_boost_session(&db, &session.id).expect("restore boost session");
    assert_eq!(restored.restored_process_count, 1);
    assert_eq!(
        read_process_priority(pid),
        NORMAL_PRIORITY_CLASS.0,
        "restore_boost_session must bring priority back to NORMAL_PRIORITY_CLASS"
    );

    // Confirm SQLite session is no longer ACTIVE
    assert!(db.list_active_boost_sessions().unwrap().is_empty());
}

#[test]
fn test_boost_crash_recovery_restores_orphaned_active_session_on_startup() {
    let db = Database::open_in_memory().expect("in-memory db");
    let child = spawn_sleeper_child();
    let pid = child.0.id();

    let session = apply_boost_profile(
        &db,
        &BoostApplyRequest {
            mode: BoostMode::Work,
            pids: vec![pid],
            trim_ram_once: false,
        },
    )
    .expect("apply boost");

    assert_eq!(read_process_priority(pid), BELOW_NORMAL_PRIORITY_CLASS.0);
    assert_eq!(db.list_active_boost_sessions().unwrap().len(), 1);

    // Simulate next DriveShift startup after abrupt crash / power cut
    let reports = recover_orphaned_boost_sessions_on_startup(&db).expect("crash recovery");
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].session_id, session.id);
    assert_eq!(reports[0].restored_process_count, 1);
    assert_eq!(
        read_process_priority(pid),
        NORMAL_PRIORITY_CLASS.0,
        "startup crash recovery must restore original child priority"
    );
    assert!(db.list_active_boost_sessions().unwrap().is_empty());
}

#[test]
fn test_boost_preview_runs_cleanly_and_excludes_self() {
    let db = Database::open_in_memory().expect("in-memory db");
    let plan = preview_boost_profile(&db, BoostMode::Game).expect("preview boost");
    assert_eq!(plan.mode, BoostMode::Game);
    assert!(
        plan.candidates.iter().all(|c| c.pid != std::process::id()),
        "Boost preview must NEVER include DriveShift's own PID"
    );
    assert!(
        plan.candidates
            .iter()
            .all(|c| !is_boost_shielded_process(&c.name)),
        "Boost preview must NEVER expose shielded OS processes"
    );
}

// =============================================================================
// 2. Auto Shutdown Controller (Dry-Run Safe) Tests
// =============================================================================

#[test]
fn test_auto_shutdown_dry_run_countdown_and_cancel_prevents_execution() {
    let ctrl = AutoShutdownController::new_dry_run();
    let status = ctrl
        .schedule(AutoShutdownRequest {
            action: AutoShutdownAction::Sleep,
            trigger: AutoShutdownTrigger::Countdown { delay_seconds: 3 },
        })
        .expect("schedule dry-run timer");
    assert!(status.active);
    assert!(status.in_final_warning);
    assert!(ctrl.cancel());
    assert!(!ctrl.status().active);
    std::thread::sleep(Duration::from_millis(350));
    assert_eq!(ctrl.dry_run_executed_count(), 0);
}

#[test]
fn test_auto_shutdown_dry_run_executes_when_not_cancelled() {
    let ctrl = AutoShutdownController::new_dry_run();
    ctrl.schedule(AutoShutdownRequest {
        action: AutoShutdownAction::Shutdown,
        trigger: AutoShutdownTrigger::Countdown { delay_seconds: 1 },
    })
    .expect("schedule 1s dry-run");
    std::thread::sleep(Duration::from_millis(1350));
    assert_eq!(ctrl.dry_run_executed_count(), 1);
    assert!(!ctrl.status().active);
}

#[test]
fn test_auto_shutdown_after_transfer_queue_triggers_on_queue_finished() {
    let ctrl = AutoShutdownController::new_dry_run();
    let status = ctrl
        .schedule(AutoShutdownRequest {
            action: AutoShutdownAction::Sleep,
            trigger: AutoShutdownTrigger::AfterTransferQueue,
        })
        .expect("arm after queue");
    assert!(status.active);
    assert!(status.remaining_seconds.is_none());

    ctrl.notify_queue_finished();
    let after = ctrl.status();
    assert!(after.active);
    assert!(after.remaining_seconds.is_some());
    assert!(after.in_final_warning);
    assert!(ctrl.cancel());
}

// =============================================================================
// 3. Context Menu Manager (`LegacyDisable`) Tests
// =============================================================================

#[test]
fn test_context_menu_legacy_disable_preserves_original_command_key() {
    let root = format!(
        r"Software\DriveShiftTest_Ctx_{}",
        uuid::Uuid::new_v4().simple()
    );
    let _cleanup = HkcuCleanupGuard(root.clone());
    let cmd_key = format!(r"{root}\command");
    let orig_cmd = r#""C:\Tools\MyEditor.exe" "%1""#;
    write_hkcu_string(&root, None, "Open with MyEditor").expect("write display");
    write_hkcu_string(&cmd_key, None, orig_cmd).expect("write command");

    // Disable via LegacyDisable
    set_legacy_disable_on_hkcu_subkey(&root, false).expect("disable via LegacyDisable");
    assert!(hkcu_value_exists(&root, "LegacyDisable"));
    assert_eq!(
        read_hkcu_string(&cmd_key, None).as_deref(),
        Some(orig_cmd),
        "Original command subkey must NEVER be deleted or altered!"
    );

    // Re-enable cleanly
    set_legacy_disable_on_hkcu_subkey(&root, true).expect("re-enable");
    assert!(!hkcu_value_exists(&root, "LegacyDisable"));
    assert_eq!(read_hkcu_string(&cmd_key, None).as_deref(), Some(orig_cmd));
}

#[test]
fn test_context_menu_hklm_and_out_of_scope_keys_are_blocked() {
    let err_hklm = set_context_menu_enabled(r"HKLM::SOFTWARE\Classes\*\shell\WinRAR", false)
        .expect_err("HKLM context menu must be read-only under asInvoker");
    assert!(err_hklm.to_string().contains("HKLM") || err_hklm.to_string().contains("Quản trị"));

    let err_scope = set_context_menu_enabled(
        r"HKCU::Software\Microsoft\Windows\CurrentVersion\Run",
        false,
    )
    .expect_err("Out-of-scope HKCU key must be rejected");
    assert!(err_scope.to_string().contains("phạm vi"));
}

// =============================================================================
// 4. Surgical Orphan Repair (Shortcuts, Ghost Uninstall, App Paths, .reg Undo)
// =============================================================================

#[test]
fn test_broken_shortcuts_detects_missing_local_and_skips_offline_drive() {
    let tmp = TempDir::new().expect("temp dir");
    let live_file = tmp.path().join("still_here.txt");
    fs::write(&live_file, b"ok").expect("write live file");

    let missing_file = tmp.path().join("deleted_app.exe");
    // Ensure missing_file truly does not exist
    assert!(!missing_file.exists());

    let offline_drive = find_unmounted_drive_letter();
    let offline_target = format!(r"{offline_drive}:\PortableGames\StarApp.exe");

    let lnk_valid = tmp.path().join("valid.lnk");
    let lnk_broken = tmp.path().join("broken_local.lnk");
    let lnk_offline = tmp.path().join("usb_unplugged.lnk");

    create_real_lnk(&lnk_valid, &live_file.to_string_lossy());
    create_real_lnk(&lnk_broken, &missing_file.to_string_lossy());
    create_real_lnk(&lnk_offline, &offline_target);

    let (items, skipped_offline) = scan_broken_shortcuts_in(&[tmp.path().to_path_buf()]);
    assert_eq!(
        skipped_offline, 1,
        "Shortcut pointing to unmounted drive {offline_drive}:\\ MUST be skipped!"
    );
    assert_eq!(items.len(), 1, "Only the genuinely broken local shortcut should be reported");
    assert_eq!(items[0].kind, SurgicalRepairKind::BrokenShortcut);
    assert!(items[0].target_path.ends_with("broken_local.lnk"));
}

#[test]
fn test_ghost_uninstall_detects_deleted_app_and_preserves_live_app() {
    let tmp = TempDir::new().expect("temp dir");
    let live_dir = tmp.path().join("LiveApp");
    fs::create_dir_all(&live_dir).expect("create live app dir");

    let base = format!(
        r"Software\DriveShiftTest_Uninstall_{}",
        uuid::Uuid::new_v4().simple()
    );
    let _cleanup = HkcuCleanupGuard(base.clone());

    let live_key = format!(r"{base}\LiveApp");
    write_hkcu_string(&live_key, Some("DisplayName"), "Live App").unwrap();
    write_hkcu_string(
        &live_key,
        Some("InstallLocation"),
        &live_dir.to_string_lossy(),
    )
    .unwrap();

    let ghost_key = format!(r"{base}\GhostApp");
    let ghost_dir = tmp.path().join("DeletedApp_NeverExisted");
    write_hkcu_string(&ghost_key, Some("DisplayName"), "Ghost App").unwrap();
    write_hkcu_string(
        &ghost_key,
        Some("InstallLocation"),
        &ghost_dir.to_string_lossy(),
    )
    .unwrap();
    write_hkcu_string(
        &ghost_key,
        Some("UninstallString"),
        &format!(r#""{}\unins000.exe""#, ghost_dir.display()),
    )
    .unwrap();

    let (items, _) = scan_ghost_uninstall_under(&base);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, SurgicalRepairKind::GhostUninstall);
    assert_eq!(items[0].title, "Ghost App");
}

#[test]
fn test_dead_app_paths_detects_missing_exe_and_preserves_live_exe() {
    let tmp = TempDir::new().expect("temp dir");
    let live_exe = tmp.path().join("real_tool.exe");
    fs::write(&live_exe, b"MZ").unwrap();

    let base = format!(
        r"Software\DriveShiftTest_AppPaths_{}",
        uuid::Uuid::new_v4().simple()
    );
    let _cleanup = HkcuCleanupGuard(base.clone());

    write_hkcu_string(
        &format!(r"{base}\real_tool.exe"),
        None,
        &live_exe.to_string_lossy(),
    )
    .unwrap();
    write_hkcu_string(
        &format!(r"{base}\gone_tool.exe"),
        None,
        &tmp.path().join("gone_tool.exe").to_string_lossy(),
    )
    .unwrap();

    let (items, _) = scan_dead_app_paths_under(&base);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, SurgicalRepairKind::DeadAppPath);
    assert_eq!(items[0].title, "gone_tool.exe");
}

#[test]
fn test_surgical_repair_writes_utf16le_reg_backup_and_1click_restore_recovers_all_types() {
    let db = Database::open_in_memory().expect("in-memory db");
    let tmp = TempDir::new().expect("temp backup dir");

    let test_key = format!(
        r"Software\DriveShiftTest_Backup_{}",
        uuid::Uuid::new_v4().simple()
    );
    let _cleanup = HkcuCleanupGuard(test_key.clone());
    let child_key = format!(r"{test_key}\SubConfig");

    write_hkcu_string(&test_key, None, "Default Val").unwrap();
    write_hkcu_string(&test_key, Some("DisplayName"), r#"Demo "Quoted" \ App"#).unwrap();
    write_hkcu_dword(&test_key, "VersionDword", 0x0005_0200).unwrap();
    write_hkcu_expand_string(&test_key, Some("ExpandDir"), r"%LOCALAPPDATA%\DemoApp").unwrap();
    write_hkcu_binary(&test_key, "RawBytes", &[0x02, 0x00, 0xDE, 0xAD, 0xBE, 0xEF]).unwrap();
    write_hkcu_string(&child_key, Some("NestedKey"), "KeepMe").unwrap();

    let selected = vec![format!("REG_UNINSTALL::{test_key}")];
    let res = apply_surgical_repairs(&db, &selected, tmp.path()).expect("apply surgical repair");
    assert_eq!(res.repaired_registry_keys, 1);
    assert!(!hkcu_key_exists(&test_key), "Target HKCU key should be deleted after backup");

    let snap = res.backup_snapshot.expect("must return backup snapshot");
    let raw_bytes = fs::read(&snap.reg_backup_path).expect("read .reg backup file");
    assert!(
        raw_bytes.len() > 4 && raw_bytes[0] == 0xFF && raw_bytes[1] == 0xFE,
        ".reg backup MUST be encoded as standard UTF-16LE with BOM (0xFF 0xFE)"
    );

    let snapshots = list_registry_undo_snapshots(&db).expect("list snapshots");
    assert_eq!(snapshots.len(), 1);
    assert!(snapshots[0].restored_at.is_none());

    // 1-click Pure-Rust Restore from the UTF-16LE .reg snapshot!
    let restored_count = restore_registry_snapshot(&db, &snap.id).expect("restore .reg snapshot");
    assert!(restored_count >= 2, "must restore parent + child subkey");
    assert!(hkcu_key_exists(&test_key));
    assert_eq!(read_hkcu_string(&test_key, None).as_deref(), Some("Default Val"));
    assert_eq!(
        read_hkcu_string(&test_key, Some("DisplayName")).as_deref(),
        Some(r#"Demo "Quoted" \ App"#)
    );
    assert_eq!(read_hkcu_dword(&test_key, "VersionDword"), Some(0x0005_0200));
    assert_eq!(
        read_hkcu_string(&test_key, Some("ExpandDir")).as_deref(),
        Some(r"%LOCALAPPDATA%\DemoApp")
    );
    assert_eq!(
        read_hkcu_binary(&test_key, "RawBytes").as_deref(),
        Some(&[0x02u8, 0x00, 0xDE, 0xAD, 0xBE, 0xEF][..])
    );
    assert_eq!(
        read_hkcu_string(&child_key, Some("NestedKey")).as_deref(),
        Some("KeepMe")
    );

    let snapshots_after = list_registry_undo_snapshots(&db).expect("list snapshots after restore");
    assert!(snapshots_after[0].restored_at.is_some());
}

#[test]
fn test_safe_system_tweaks_read_and_unknown_id_rejection() {
    let tweaks = read_safe_system_tweaks().expect("read safe system tweaks");
    assert_eq!(tweaks.len(), 4);
    assert!(apply_safe_system_tweak("forged_admin_tweak", true).is_err());
}

#[test]
fn test_surgical_repair_signed_token_blocks_forgery_and_replay() {
    let tm = ExecutionTokenManager::default();
    let allowed = vec!["REG_UNINSTALL::Software\\Demo\\AppA".to_string()];
    let issued = tm.issue_catalog_token("SURGICAL_REPAIR", &allowed);

    // Reject forged key outside catalog
    let forged = vec!["REG_UNINSTALL::Software\\Microsoft\\Windows\\CurrentVersion\\Run".to_string()];
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "SURGICAL_REPAIR", &forged)
            .is_err()
    );

    // Valid subset succeeds once
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "SURGICAL_REPAIR", &allowed)
            .is_ok()
    );

    // Replay with the same token MUST fail
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "SURGICAL_REPAIR", &allowed)
            .is_err()
    );
}
