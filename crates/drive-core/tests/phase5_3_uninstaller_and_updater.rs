//! Phase 5.3 Adversarial & Red-Team Verification Suite:
//! - Install Monitor Pre/Post Snapshot Diff (exact dir/shortcut/HKCU capture, 0 false positives)
//! - Targeted leftover discovery from Install Monitor manifest + safe Recycle Bin cleanup
//! - UWP / System App hard protection shield (`WindowsStore`, `DesktopAppInstaller`, `SecHealthUI`)
//! - Appx PackageFullName PowerShell injection shield
//! - Junction / System path defense on leftover recycling
//! - `winget` multi-locale / Unicode / truncated (`…`) / spinner (`\r`) table parser
//! - `winget` Command Injection Red-Team defense (`&`, `|`, `;`, `"`, `--override`, `..`, etc.)
//! - Zero-Trust signed catalog token anti-forgery & anti-replay

use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use drive_core::db::Database;
use drive_core::security::ExecutionTokenManager;
use drive_core::uninstaller::{
    capture_install_snapshot_in, delete_install_manifest, diff_install_snapshots,
    discover_leftovers_for_app, is_protected_system_app, is_valid_appx_package_full_name,
    launch_monitored_installer, list_install_manifests, list_installed_apps,
    persist_install_manifest, recycle_uninstall_leftovers, run_monitored_uninstall,
    split_windows_command_line, InstalledAppInfo, InstalledAppSource,
};
use drive_core::updater::{
    parse_winget_upgrade_output, run_winget_upgrades, validate_winget_package_id,
};
use drive_core::win_api::registry::{delete_hkcu_tree, write_hkcu_string};
use tempfile::TempDir;

struct HkcuCleanupGuard(String);

impl Drop for HkcuCleanupGuard {
    fn drop(&mut self) {
        let _ = delete_hkcu_tree(&self.0);
    }
}

// =============================================================================
// 1. Install Monitor Pre/Post Snapshot Diff & Manifest-Guided Cleanup Tests
// =============================================================================

#[test]
fn test_install_monitor_pre_post_snapshot_diff_exact_capture_and_sqlite_persist() {
    let db = Database::open_in_memory().expect("in-memory db");
    let tmp = TempDir::new().expect("temp sandbox");
    let appdata_local = tmp.path().join("LocalAppData");
    let desktop = tmp.path().join("Desktop");
    fs::create_dir_all(appdata_local.join("PreExistingApp")).unwrap();
    fs::create_dir_all(&desktop).unwrap();
    fs::write(desktop.join("ExistingShortcut.lnk"), b"old").unwrap();

    let reg_root = format!(
        r"Software\DriveShiftTest_Mon_{}",
        uuid::Uuid::new_v4().simple()
    );
    let _cleanup = HkcuCleanupGuard(reg_root.clone());
    let reg_uninstall = format!(r"{reg_root}\Uninstall");
    let reg_run = format!(r"{reg_root}\Run");
    write_hkcu_string(&format!(r"{reg_uninstall}\PreApp"), Some("DisplayName"), "PreApp").unwrap();
    write_hkcu_string(&reg_run, Some("PreAutorun"), "C:\\pre.exe").unwrap();

    // Capture PRE-install snapshot
    let pre = capture_install_snapshot_in(
        std::slice::from_ref(&appdata_local),
        std::slice::from_ref(&desktop),
        &[&reg_uninstall],
        &[&reg_run],
    );

    // Simulate installer creating 2 new dirs (1 with nested child), 1 shortcut, 1 Uninstall key, 1 Run value
    let new_dir_a = appdata_local.join("NewStudioApp");
    let new_dir_a_child = new_dir_a.join("Plugins");
    let new_dir_b = appdata_local.join("NewStudioCache");
    fs::create_dir_all(&new_dir_a_child).unwrap();
    fs::create_dir_all(&new_dir_b).unwrap();
    fs::write(new_dir_a.join("app.dat"), vec![7u8; 4096]).unwrap();
    let new_lnk = desktop.join("NewStudioApp.lnk");
    fs::write(&new_lnk, b"lnk-bytes").unwrap();
    write_hkcu_string(
        &format!(r"{reg_uninstall}\NewStudioApp"),
        Some("DisplayName"),
        "NewStudioApp",
    )
    .unwrap();
    write_hkcu_string(&reg_run, Some("NewStudioHelper"), r"C:\NewStudio\helper.exe").unwrap();

    // Capture POST-install snapshot & diff
    let post = capture_install_snapshot_in(
        std::slice::from_ref(&appdata_local),
        std::slice::from_ref(&desktop),
        &[&reg_uninstall],
        &[&reg_run],
    );
    let diff = diff_install_snapshots(&pre, &post);

    // Must collapse child dir into parent, capture ONLY new items, NEVER touch PreExistingApp!
    assert_eq!(diff.created_dirs.len(), 2, "expected 2 top-level new dirs: {:?}", diff.created_dirs);
    assert!(diff.created_dirs.iter().any(|d| d.ends_with("NewStudioApp")));
    assert!(diff.created_dirs.iter().any(|d| d.ends_with("NewStudioCache")));
    assert!(!diff.created_dirs.iter().any(|d| d.contains("PreExistingApp")));

    assert_eq!(diff.created_shortcuts.len(), 1);
    assert!(diff.created_shortcuts[0].ends_with("NewStudioApp.lnk"));

    assert_eq!(diff.created_reg_keys.len(), 2);
    assert!(diff.created_reg_keys.iter().any(|k| k.ends_with("NewStudioApp")));
    assert!(diff.created_reg_keys.iter().any(|k| k.ends_with("NewStudioHelper")));

    // Persist in SQLite WAL & verify manifest-guided leftover discovery + Recycle Bin cleanup
    let rec = persist_install_manifest(
        &db,
        "NewStudioApp",
        &tmp.path().join("NewStudioSetup.exe"),
        &diff,
    )
    .expect("persist manifest");

    let manifests = list_install_manifests(&db).expect("list manifests");
    assert_eq!(manifests.len(), 1);
    assert_eq!(manifests[0].id, rec.id);

    let fake_app = InstalledAppInfo {
        id: "HKCU::test".into(),
        name: "NewStudioApp".into(),
        publisher: "Demo".into(),
        version: "1.0".into(),
        install_date: String::new(),
        estimated_bytes: 0,
        source: InstalledAppSource::ClassicUser,
        install_location: None,
        uninstall_command: None,
        package_full_name: None,
        is_protected_system: false,
        protection_reason: None,
        monitored_manifest_id: Some(rec.id.clone()),
    };

    let leftovers = discover_leftovers_for_app(&db, &fake_app);
    assert_eq!(leftovers.len(), 3, "2 created dirs + 1 created shortcut");
    assert!(leftovers.iter().all(|l| l.from_install_monitor));

    let clean_paths: Vec<String> = leftovers.iter().map(|l| l.path.clone()).collect();
    let cleaned = recycle_uninstall_leftovers(&clean_paths).expect("recycle leftovers");
    assert_eq!(cleaned.recycled_count, 3);
    assert_eq!(cleaned.blocked_count, 0);
    assert!(!new_dir_a.exists());
    assert!(!new_dir_b.exists());
    assert!(!new_lnk.exists());
    assert!(
        appdata_local.join("PreExistingApp").exists(),
        "Pre-existing app directory MUST stay untouched!"
    );

    delete_install_manifest(&db, &rec.id).expect("delete manifest");
    assert!(list_install_manifests(&db).unwrap().is_empty());
}

// =============================================================================
// 2. UWP System Lock & Injection Shield Tests
// =============================================================================

#[test]
fn test_uwp_system_lock_protects_core_windows_store_packages() {
    for core_pkg in [
        "Microsoft.WindowsStore",
        "Microsoft.WindowsStore_22401.1401.0.0_x64__8wekyb3d8bbwe",
        "Microsoft.DesktopAppInstaller",
        "Microsoft.Windows.SecHealthUI",
        "Microsoft.Windows.ShellExperienceHost",
        "Microsoft.VCLibs.140.00",
        "Microsoft.EdgeWebView2.Runtime",
        "DriveShift",
    ] {
        assert!(
            is_protected_system_app(core_pkg, false),
            "Critical package {core_pkg} MUST be hard-locked!"
        );
    }
    assert!(is_protected_system_app("AnyNonRemovableApp", true));
    assert!(!is_protected_system_app("SpotifyAB.SpotifyMusic", false));
}

#[test]
fn test_run_monitored_uninstall_hard_blocks_protected_system_apps() {
    let db = Database::open_in_memory().unwrap();
    let store_app = InstalledAppInfo {
        id: "APPX::Microsoft.WindowsStore_1.0".into(),
        name: "Microsoft.WindowsStore".into(),
        publisher: "Microsoft".into(),
        version: "1.0".into(),
        install_date: String::new(),
        estimated_bytes: 0,
        source: InstalledAppSource::StoreUwp,
        install_location: None,
        uninstall_command: None,
        package_full_name: Some("Microsoft.WindowsStore_1.0_x64__8wekyb3d8bbwe".into()),
        is_protected_system: false, // Even if a forged IPC payload flips this flag to false!
        protection_reason: None,
        monitored_manifest_id: None,
    };

    let err = run_monitored_uninstall(&db, &store_app)
        .expect_err("Forged IPC attempting to uninstall WindowsStore MUST be blocked");
    assert!(err.to_string().contains("bảo vệ"));
}

#[test]
fn test_appx_package_name_validator_blocks_powershell_injection() {
    assert!(is_valid_appx_package_full_name(
        "SpotifyAB.SpotifyMusic_1.2.3.0_x64__zpdnekdrzrea0"
    ));
    for payload in [
        "App'; calc.exe; '",
        "App && whoami",
        "App | powershell",
        "App$(whoami)",
        "",
        "App name with space",
    ] {
        assert!(
            !is_valid_appx_package_full_name(payload),
            "Malicious Appx name {payload:?} must be rejected"
        );
    }
}

#[test]
fn test_recycle_uninstall_leftovers_blocks_junction_and_windows_system_dir() {
    let tmp = TempDir::new().unwrap();
    let real_target = tmp.path().join("ImportantTarget");
    fs::create_dir_all(&real_target).unwrap();
    fs::write(real_target.join("keep.txt"), b"important").unwrap();

    let junc = tmp.path().join("FakeLeftoverJunction");
    junction::create(&real_target, &junc).expect("create junction");

    let res = recycle_uninstall_leftovers(&[
        junc.to_string_lossy().into_owned(),
        r"C:\Windows\System32".to_string(),
    ])
    .expect("recycle returns structured result");
    assert_eq!(res.recycled_count, 0);
    assert_eq!(res.blocked_count, 2);
    assert!(real_target.join("keep.txt").exists());
}

#[test]
fn test_split_windows_command_line_handles_quoted_and_msiexec() {
    let (exe1, args1) =
        split_windows_command_line(r#""C:\Program Files\My App\unins000.exe" /SILENT /NORESTART"#)
            .expect("split quoted");
    assert_eq!(exe1, r"C:\Program Files\My App\unins000.exe");
    assert_eq!(args1, vec!["/SILENT", "/NORESTART"]);

    let (exe2, args2) =
        split_windows_command_line(r"MsiExec.exe /X{1234-5678} /qn").expect("split msiexec");
    assert_eq!(exe2, "MsiExec.exe");
    assert_eq!(args2, vec!["/X{1234-5678}", "/qn"]);
}

#[test]
fn test_launch_monitored_installer_rejects_bad_extensions_and_missing_file() {
    let db = Database::open_in_memory().unwrap();
    let tmp = TempDir::new().unwrap();
    let txt = tmp.path().join("script.ps1");
    fs::write(&txt, b"Write-Host hi").unwrap();

    assert!(launch_monitored_installer(&db, &txt, None).is_err());
    assert!(launch_monitored_installer(&db, &tmp.path().join("missing.exe"), None).is_err());
}

#[test]
fn test_list_installed_apps_runs_cleanly_under_as_invoker() {
    let db = Database::open_in_memory().unwrap();
    let rep = list_installed_apps(&db).expect("list installed apps");
    assert!(
        rep.classic_count > 0 || rep.store_count > 0,
        "Windows host should report at least one installed app"
    );
}

// =============================================================================
// 3. winget Table Parser & Command Injection Red-Team Tests
// =============================================================================

#[test]
fn test_winget_parser_handles_english_table_and_spinner_cr_artifacts() {
    let sample = "\r   - \r   \\ \rName                             Id                          Version          Available        Source\r\n-----------------------------------------------------------------------------------------------------\r\nVisual Studio Code               Microsoft.VisualStudioCode  1.95.0           1.96.2           winget\r\nVivaldi                          Vivaldi.Vivaldi             7.0.3495.20      7.1.3570.42      winget\r\nGit                              Git.Git                     2.47.0           2.47.1           winget\r\n3 upgrades available.\r\n";

    let pkgs = parse_winget_upgrade_output(sample);
    assert_eq!(pkgs.len(), 3);
    assert_eq!(pkgs[0].name, "Visual Studio Code");
    assert_eq!(pkgs[0].id, "Microsoft.VisualStudioCode");
    assert_eq!(pkgs[0].current_version, "1.95.0");
    assert_eq!(pkgs[0].available_version, "1.96.2");
    assert_eq!(pkgs[1].id, "Vivaldi.Vivaldi");
    assert_eq!(pkgs[2].id, "Git.Git");
}

#[test]
fn test_winget_parser_handles_unicode_names_and_skips_truncated_ellipsis_ids() {
    let sample = "Name                             Id                              Version    Available  Source\n----------------------------------------------------------------------------------------------\nỨng dụng Gõ Tiếng Việt           EVKey.EVKey                     5.0.0      5.0.1      winget\nVery Long Truncated App          SomeVendor.SuperLongPackageNa…  1.0.0      2.0.0      winget\n7-Zip                            7zip.7zip                       < 24.08    24.09      winget\nCó 3 bản nâng cấp khả dụng.\n";

    let pkgs = parse_winget_upgrade_output(sample);
    assert_eq!(pkgs.len(), 2, "Truncated ID with ellipsis must be skipped safely");
    assert_eq!(pkgs[0].id, "EVKey.EVKey");
    assert_eq!(pkgs[1].id, "7zip.7zip");
    assert_eq!(pkgs[1].current_version, "< 24.08");
    assert_eq!(pkgs[1].available_version, "24.09");
}

#[test]
fn test_winget_command_injection_red_team_blocks_all_payloads() {
    for good in [
        "Microsoft.VisualStudioCode",
        "7zip.7zip",
        "Vivaldi.Vivaldi",
        "Python.Python.3.12",
        "OpenJS.NodeJS_LTS",
        "Valve.Steam-Beta",
    ] {
        assert!(
            validate_winget_package_id(good).is_ok(),
            "Valid winget ID {good} must pass"
        );
    }

    for malicious in [
        "Git.Git & calc.exe",
        "Git.Git | whoami",
        "Git.Git; rm -rf /",
        "Git.Git\" --override \"evil",
        "--override=evil.exe",
        "-e",
        "Git.Git --source evil",
        "../evil",
        "Git.Git`whoami`",
        "Git.Git$(calc)",
        "Git.Git\ncalc",
        "",
    ] {
        assert!(
            validate_winget_package_id(malicious).is_err(),
            "Command-injection payload {malicious:?} MUST be blocked!"
        );
    }
}

#[test]
fn test_run_winget_upgrades_rejects_injected_id_before_spawning_process() {
    let cancel = Arc::new(AtomicBool::new(false));
    let err = run_winget_upgrades(&["Git.Git & calc.exe".into()], &cancel)
        .expect_err("Injected winget package ID must be rejected immediately");
    assert!(err.to_string().contains("tiêm") || err.to_string().contains("cấm"));
}

#[test]
fn test_winget_signed_catalog_token_blocks_forgery_and_replay() {
    let tm = ExecutionTokenManager::default();
    let allowed = vec!["Git.Git".to_string(), "7zip.7zip".to_string()];
    let issued = tm.issue_catalog_token("WINGET_UPGRADE", &allowed);

    // Forged package ID outside scan catalog must fail
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "WINGET_UPGRADE", &["Evil.Malware".into()])
            .is_err()
    );

    // Valid subset passes once
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "WINGET_UPGRADE", &["Git.Git".into()])
            .is_ok()
    );

    // Replay must fail
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "WINGET_UPGRADE", &["Git.Git".into()])
            .is_err()
    );
}

#[test]
fn test_winget_parser_handles_empty_and_no_updates_gracefully() {
    assert!(parse_winget_upgrade_output("").is_empty());
    assert!(parse_winget_upgrade_output("No installed package found matching input criteria.\r\n")
        .is_empty());
    assert!(parse_winget_upgrade_output("Name  Id  Version  Available\n------------------------\n")
        .is_empty());
}

#[test]
fn test_uninstall_leftover_token_blocks_forged_path_and_replay() {
    let tm = ExecutionTokenManager::default();
    let allowed = vec![r"C:\Users\Demo\AppData\Local\OldApp".to_string()];
    let issued = tm.issue_catalog_token("UNINSTALL_LEFTOVER_RECYCLE", &allowed);

    // Forged arbitrary path outside followup catalog MUST be blocked
    assert!(
        tm.verify_catalog_subset_token(
            &issued.token,
            "UNINSTALL_LEFTOVER_RECYCLE",
            &[r"C:\Users\Demo\Documents".to_string()]
        )
        .is_err()
    );

    // Legitimate path works once, replay blocked
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "UNINSTALL_LEFTOVER_RECYCLE", &allowed)
            .is_ok()
    );
    assert!(
        tm.verify_catalog_subset_token(&issued.token, "UNINSTALL_LEFTOVER_RECYCLE", &allowed)
            .is_err()
    );
}
