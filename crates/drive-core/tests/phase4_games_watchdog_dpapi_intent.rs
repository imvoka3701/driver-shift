//! Phase 4 Gate Tests:
//! - Win32 Job-Object Process-Tree Crash Watchdog (catches crashing child after parent exits 0!)
//! - Win32 DPAPI Keyed-MAC Integrity Protection (`.driveshift-vault.json` & SQLite `relocated_items`)
//! - Game-Aware Native Relocator (Riot Games YAML, Steam ACF/VDF, Epic DAT/Item, HoYoverse INI)
//! - Anti-Cheat Red-Block Shield (`Riot Vanguard`, `Riot Client`, `EasyAntiCheat`, `BattlEye`)
//! - Guardian 24/7 (HKCU Windows Startup `--minimized` + Ephemeral Block + 6h Toast Cooldown)
//! - Multi-Constraint `Ctrl+K` Intent Parser v4 & Goal Solver Exclusion Filter

use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use chrono::Utc;
use drive_core::autopilot::{
    is_rule_cooldown_elapsed, mark_rule_notified, NOTIFICATION_COOLDOWN_SECS,
};
use drive_core::db::Database;
use drive_core::engine::TransferEngine;
use drive_core::error::DriveShiftError;
use drive_core::game_relocator::{
    discover_epic_games_from_dat, discover_hoyo_games_in, discover_riot_games_in,
    discover_steam_games_from_vdf, is_anticheat_protected_game_path, record_game_relocation_audit,
    relocate_game_native, sync_steam_library_vdf_for_move, GamePlatform, GameRelocateRequest,
};
use drive_core::intent::{fold_vietnamese_ascii, parse_command_intent, ParsedIntent};
use drive_core::models::{
    HealthStatus, JobRequest, JobStatus, LinkType, MoveMode, RelocatedItem, VerifyLevel,
};
use drive_core::security::{
    dpapi_seal, dpapi_unseal, DpapiIntegrityKey, ExecutionTokenManager,
};
use drive_core::solver::{solve_storage_goal, SolveGoalRequest, SolveStrategy};
use drive_core::vault_portable::{
    inspect_portable_vault_with_key, reattach_portable_vault_with_key,
    sync_portable_vault_manifest_with_key, ManifestIntegrityStatus, VAULT_MANIFEST_FILENAME,
};
use drive_core::watchdog::{launch_and_watch_command, WatchdogStatus};
use drive_core::win_api::registry::delete_hkcu_tree;
use drive_core::win_api::startup::{is_windows_startup_enabled_at, set_windows_startup_at};
use tempfile::TempDir;

fn blocked_code(err: &DriveShiftError) -> &str {
    match err {
        DriveShiftError::Blocked { code, .. } => code.as_str(),
        _ => err.code(),
    }
}

fn hash_file(path: &Path) -> String {
    let mut f = File::open(path).expect("open");
    let mut h = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).expect("read");
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    h.finalize().to_hex().to_string()
}

fn create_sample_game_tree(root: &Path, name: &str) -> (std::path::PathBuf, String) {
    fs::create_dir_all(root.join("Content").join("Paks")).expect("mkdir");
    let pak = root.join("Content").join("Paks").join(format!("{name}.pak"));
    let payload = format!("DRIVESHIFT_GAME_ASSET_{name}_").repeat(4096);
    fs::write(&pak, payload.as_bytes()).expect("write pak");
    fs::write(root.join("manifest.txt"), format!("game={name}")).expect("write txt");
    let h = hash_file(&pak);
    (pak, h)
}

#[test]
fn test_job_object_watchdog_catches_crashing_child_after_parent_exits_zero() {
    let tmp = TempDir::new().expect("tempdir");
    let child_bat = tmp.path().join("child_crash.bat");
    let parent_bat = tmp.path().join("launcher_stub.bat");
    // Child lives ~1 second then crashes with exit code 42
    fs::write(&child_bat, "@ping -n 2 127.0.0.1 >nul\r\n@exit 42\r\n").unwrap();
    // Parent launcher spawns child asynchronously into the same Job Object, then exits 0 immediately!
    fs::write(
        &parent_bat,
        format!(
            "@start \"\" /b cmd.exe /c \"{}\"\r\n@exit 0\r\n",
            child_bat.display()
        ),
    )
    .unwrap();

    let cmd_exe = Path::new(r"C:\Windows\System32\cmd.exe");
    let parent_str = parent_bat.to_string_lossy().into_owned();
    // Watch window 15s (returns early the millisecond the child crashes — ~1.5s normally,
    // while giving headroom when sibling tests run heavy parallel disk scans concurrently).
    let report = launch_and_watch_command(cmd_exe, &["/c", &parent_str], 15).expect("watchdog run");

    assert_eq!(
        report.status,
        WatchdogStatus::CrashDetected,
        "Job Object Watchdog must catch crashing child process even when parent exited 0: {report:?}"
    );
    assert_eq!(report.exit_code, Some(42));
    assert!(
        report.tracked_process_count >= 2,
        "Expected Job Object to track >= 2 processes (parent + child), got {}",
        report.tracked_process_count
    );
    assert!(report.crashed_process_name.is_some());
}

#[test]
fn test_job_object_watchdog_reports_healthy_when_parent_and_child_exit_zero() {
    let tmp = TempDir::new().expect("tempdir");
    let child_bat = tmp.path().join("child_ok.bat");
    let parent_bat = tmp.path().join("launcher_ok.bat");
    fs::write(&child_bat, "@ping -n 2 127.0.0.1 >nul\r\n@exit 0\r\n").unwrap();
    fs::write(
        &parent_bat,
        format!(
            "@start \"\" /b cmd.exe /c \"{}\"\r\n@exit 0\r\n",
            child_bat.display()
        ),
    )
    .unwrap();

    let cmd_exe = Path::new(r"C:\Windows\System32\cmd.exe");
    let parent_str = parent_bat.to_string_lossy().into_owned();
    let report = launch_and_watch_command(cmd_exe, &["/c", &parent_str], 5).expect("watchdog run");

    assert_eq!(report.status, WatchdogStatus::Healthy, "{report:?}");
    assert_eq!(report.exit_code, Some(0));
}

#[test]
fn test_dpapi_seal_unseal_and_key_persistence_roundtrip() {
    let secret = b"driveshift-v4-dpapi-secret-payload";
    let mut sealed = dpapi_seal(secret).expect("dpapi_seal");
    assert_ne!(sealed.as_slice(), secret);

    let unsealed = dpapi_unseal(&sealed).expect("dpapi_unseal");
    assert_eq!(unsealed.as_slice(), secret);

    // Flip a byte in ciphertext -> DPAPI must reject tampered blob!
    let last = sealed.len() - 1;
    sealed[last] ^= 0xFF;
    assert!(dpapi_unseal(&sealed).is_err());

    // Key persistence across restarts
    let tmp = TempDir::new().expect("tempdir");
    let key_file = tmp.path().join(".integrity.dpapi");
    let k1 = DpapiIntegrityKey::load_or_create(&key_file).expect("create key");
    let mac1 = k1.sign_mac(b"TEST_DOMAIN", b"payload-123");
    assert!(k1.verify_mac(b"TEST_DOMAIN", b"payload-123", &mac1));
    assert!(!k1.verify_mac(b"TEST_DOMAIN", b"payload-TAMPERED", &mac1));

    let k2 = DpapiIntegrityKey::load_or_create(&key_file).expect("reload key");
    assert!(k2.verify_mac(b"TEST_DOMAIN", b"payload-123", &mac1));
}

#[test]
fn test_dpapi_mac_detects_tampered_portable_vault_manifest_and_blocks_reattach() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open(tmp.path().join("state.db")).expect("db");
    let key = DpapiIntegrityKey::load_or_create(&tmp.path().join(".integrity.dpapi")).expect("key");

    let vault_root = tmp.path().join("Vault");
    let moved_app = vault_root.join("MyApp");
    fs::create_dir_all(&moved_app).unwrap();
    fs::write(moved_app.join("data.bin"), b"ok").unwrap();

    let job = db
        .create_job(&JobRequest {
            source_path: tmp.path().join("OrigMyApp").to_string_lossy().into_owned(),
            target_path: moved_app.to_string_lossy().into_owned(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();
    db.insert_relocated_item(&RelocatedItem {
        id: "rel-dpapi-1".into(),
        job_id: job.id,
        original_path: tmp.path().join("OrigMyApp").to_string_lossy().into_owned(),
        current_target_path: moved_app.to_string_lossy().into_owned(),
        link_type: LinkType::Junction,
        known_folder_guid: None,
        size_bytes: 2,
        health_status: HealthStatus::Healthy,
        moved_at: Utc::now(),
    })
    .unwrap();

    // Sync signed manifest -> Verified!
    sync_portable_vault_manifest_with_key(&db, &vault_root, Some(&key)).expect("sync");
    let insp_ok = inspect_portable_vault_with_key(&vault_root, Some(&key)).expect("inspect");
    assert_eq!(insp_ok.integrity_status, ManifestIntegrityStatus::Verified);

    // Externally tamper with originalSourcePath inside .driveshift-vault.json!
    let manifest_path = vault_root.join(VAULT_MANIFEST_FILENAME);
    let raw = fs::read_to_string(&manifest_path).unwrap();
    let tampered = raw.replace("OrigMyApp", "HijackedSystemFolder");
    assert_ne!(raw, tampered);
    fs::write(&manifest_path, tampered).unwrap();

    // Inspection must flag Tampered AND reattach must hard-block!
    let insp_bad = inspect_portable_vault_with_key(&vault_root, Some(&key)).expect("inspect bad");
    assert_eq!(insp_bad.integrity_status, ManifestIntegrityStatus::Tampered);

    let err = reattach_portable_vault_with_key(&vault_root, &[], &db, Some(&key)).unwrap_err();
    assert_eq!(blocked_code(&err), "VAULT_MANIFEST_TAMPERED");
}

#[test]
fn test_dpapi_mac_detects_external_sqlite_relocated_item_tampering() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("state.db");
    let db = Database::open(&db_path).expect("db");
    let key = DpapiIntegrityKey::load_or_create(&tmp.path().join(".integrity.dpapi")).expect("key");

    let job = db
        .create_job(&JobRequest {
            source_path: r"C:\Users\demo\AppA".into(),
            target_path: r"D:\Vault\AppA".into(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();
    db.insert_relocated_item(&RelocatedItem {
        id: "rel-sql-1".into(),
        job_id: job.id,
        original_path: r"C:\Users\demo\AppA".into(),
        current_target_path: r"D:\Vault\AppA".into(),
        link_type: LinkType::Junction,
        known_folder_guid: None,
        size_bytes: 1024,
        health_status: HealthStatus::Healthy,
        moved_at: Utc::now(),
    })
    .unwrap();
    db.sign_relocated_item_with_key("rel-sql-1", &key)
        .expect("sign row");

    assert!(
        db.verify_relocated_items_integrity_with_key(&key)
            .unwrap()
            .is_empty(),
        "Untampered SQLite row must verify cleanly"
    );

    // Simulate external attacker editing state.db directly via SQLite!
    let raw_conn = rusqlite::Connection::open(&db_path).expect("raw sqlite");
    raw_conn
        .execute(
            "UPDATE relocated_items SET current_target_path = 'C:\\Evil\\Hijack' WHERE id = 'rel-sql-1'",
            [],
        )
        .expect("tamper sqlite");
    drop(raw_conn);

    let tampered_ids = db.verify_relocated_items_integrity_with_key(&key).unwrap();
    assert_eq!(tampered_ids, vec!["rel-sql-1".to_string()]);
}

#[test]
fn test_riot_games_discovery_and_native_relocation_updates_yaml_and_preserves_blake3() {
    let tmp = TempDir::new().expect("tempdir");
    let src_game = tmp.path().join("SrcRiot").join("VALORANT").join("live");
    let (_pak, expected_hash) = create_sample_game_tree(&src_game, "valorant");

    let meta_dir = tmp.path().join("Metadata").join("valorant.live");
    fs::create_dir_all(&meta_dir).unwrap();
    let yaml_path = meta_dir.join("valorant.live.product_settings.yaml");
    let src_fwd = src_game.to_string_lossy().replace('\\', "/");
    let root_fwd = tmp.path().join("SrcRiot").to_string_lossy().replace('\\', "/");
    fs::write(
        &yaml_path,
        format!(
            "locale_data:\n  default_locale: \"en_US\"\nproduct_install_full_path: \"{src_fwd}\"\nproduct_install_root: \"{root_fwd}\"\n"
        ),
    )
    .unwrap();

    // 1. Discover
    let found = discover_riot_games_in(&tmp.path().join("Metadata"));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].platform, GamePlatform::RiotGames);
    assert!(found[0].title.contains("VALORANT"));
    assert!(found[0]
        .anticheat_name
        .as_deref()
        .unwrap_or("")
        .contains("Riot Vanguard"));

    // 2. Relocate natively
    let target_root = tmp.path().join("DstRiotGames");
    let cancel = Arc::new(AtomicBool::new(false));
    let res = relocate_game_native(
        &GameRelocateRequest {
            game_id: found[0].id.clone(),
            platform: GamePlatform::RiotGames,
            install_path: src_game.to_string_lossy().into_owned(),
            manifest_path: Some(yaml_path.to_string_lossy().into_owned()),
            app_id: found[0].app_id.clone(),
            target_root: target_root.to_string_lossy().into_owned(),
            launcher_registry_path: None,
            keep_source_backup: false,
        },
        &cancel,
    )
    .expect("relocate riot game");

    assert_eq!(res.files_verified_blake3, 2);
    assert!(!src_game.exists(), "Old game folder must be cleaned after BLAKE3 verify");
    let new_pak = Path::new(&res.new_path)
        .join("Content")
        .join("Paks")
        .join("valorant.pak");
    assert_eq!(hash_file(&new_pak), expected_hash);

    // 3. Verify YAML updated atomically & backup exists & preserves other YAML fields
    let updated_yaml = fs::read_to_string(&yaml_path).unwrap();
    let expected_new_fwd = target_root
        .join("VALORANT")
        .join("live")
        .to_string_lossy()
        .replace('\\', "/");
    assert!(updated_yaml.contains(&expected_new_fwd));
    assert!(updated_yaml.contains("default_locale: \"en_US\""));
    assert!(Path::new(res.manifest_backup_path.as_deref().unwrap()).is_file());
}

#[test]
fn test_riot_vanguard_and_riot_client_hard_blocked_by_anticheat_shield() {
    let tmp = TempDir::new().expect("tempdir");
    let cancel = Arc::new(AtomicBool::new(false));
    for name in ["Riot Vanguard", "Riot Client", "EasyAntiCheat", "BattlEye"] {
        let dir = tmp.path().join(name);
        fs::create_dir_all(&dir).unwrap();
        assert!(is_anticheat_protected_game_path(&dir));
        let err = relocate_game_native(
            &GameRelocateRequest {
                game_id: name.into(),
                platform: GamePlatform::RiotGames,
                install_path: dir.to_string_lossy().into_owned(),
                manifest_path: None,
                app_id: name.into(),
                target_root: tmp.path().join("Target").to_string_lossy().into_owned(),
                launcher_registry_path: None,
                keep_source_backup: false,
            },
            &cancel,
        )
        .unwrap_err();
        assert_eq!(blocked_code(&err), "KERNEL_ANTICHEAT_BLOCKED");
    }
}

#[test]
fn test_steam_discovery_and_native_relocation_migrates_acf_and_registers_vdf() {
    let tmp = TempDir::new().expect("tempdir");
    let old_lib = tmp.path().join("OldSteam");
    let old_sa = old_lib.join("steamapps");
    let src_game = old_sa.join("common").join("Counter-Strike 2");
    let (_pak, expected_hash) = create_sample_game_tree(&src_game, "cs2");

    let vdf_path = old_sa.join("libraryfolders.vdf");
    let old_lib_esc = old_lib.to_string_lossy().replace('\\', "\\\\");
    fs::write(
        &vdf_path,
        format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{old_lib_esc}\"\n\t}}\n}}\n"),
    )
    .unwrap();

    let acf_path = old_sa.join("appmanifest_730.acf");
    fs::write(
        &acf_path,
        "\"AppState\"\n{\n\t\"appid\"\t\t\"730\"\n\t\"name\"\t\t\"Counter-Strike 2\"\n\t\"installdir\"\t\t\"Counter-Strike 2\"\n}\n",
    )
    .unwrap();
    // Redistributable 228980 must be skipped
    fs::write(
        old_sa.join("appmanifest_228980.acf"),
        "\"AppState\"\n{\n\t\"appid\"\t\t\"228980\"\n\t\"name\"\t\t\"Steamworks Common Redistributables\"\n\t\"installdir\"\t\t\"Steamworks Shared\"\n}\n",
    )
    .unwrap();

    let found = discover_steam_games_from_vdf(&vdf_path);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].app_id, "730");

    let new_lib = tmp.path().join("NewSteamLibrary");
    let cancel = Arc::new(AtomicBool::new(false));
    let res = relocate_game_native(
        &GameRelocateRequest {
            game_id: found[0].id.clone(),
            platform: GamePlatform::Steam,
            install_path: src_game.to_string_lossy().into_owned(),
            manifest_path: Some(acf_path.to_string_lossy().into_owned()),
            app_id: "730".into(),
            target_root: new_lib.to_string_lossy().into_owned(),
            launcher_registry_path: Some(vdf_path.to_string_lossy().into_owned()),
            keep_source_backup: false,
        },
        &cancel,
    )
    .expect("relocate steam game");

    assert_eq!(res.files_verified_blake3, 2);
    assert!(!acf_path.exists(), "Old .acf must be removed from old library");
    assert!(new_lib.join("steamapps").join("appmanifest_730.acf").is_file());
    let new_pak = new_lib
        .join("steamapps")
        .join("common")
        .join("Counter-Strike 2")
        .join("Content")
        .join("Paks")
        .join("cs2.pak");
    assert_eq!(hash_file(&new_pak), expected_hash);

    // Verify new_lib auto-registered inside libraryfolders.vdf
    let vdf_after = fs::read_to_string(&vdf_path).unwrap();
    assert!(vdf_after.contains("NewSteamLibrary"));
}

#[test]
fn test_epic_games_discovery_and_native_relocation_updates_dat_and_item_manifest() {
    let tmp = TempDir::new().expect("tempdir");
    let src_game = tmp.path().join("SrcEpic").join("Fortnite");
    let (_pak, expected_hash) = create_sample_game_tree(&src_game, "fortnite");

    let dat_path = tmp.path().join("LauncherInstalled.dat");
    let manifests_dir = tmp.path().join("Manifests");
    fs::create_dir_all(&manifests_dir).unwrap();
    let item_path = manifests_dir.join("fn.item");

    let dat_json = serde_json::json!({
        "InstallationList": [{
            "InstallLocation": src_game.to_string_lossy(),
            "AppName": "Fortnite"
        }]
    });
    fs::write(&dat_path, serde_json::to_string_pretty(&dat_json).unwrap()).unwrap();
    let item_json = serde_json::json!({
        "AppName": "Fortnite",
        "InstallLocation": src_game.to_string_lossy()
    });
    fs::write(&item_path, serde_json::to_string_pretty(&item_json).unwrap()).unwrap();

    let found = discover_epic_games_from_dat(&dat_path);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].platform, GamePlatform::EpicGames);

    let dst_root = tmp.path().join("DstEpic");
    let cancel = Arc::new(AtomicBool::new(false));
    let res = relocate_game_native(
        &GameRelocateRequest {
            game_id: found[0].id.clone(),
            platform: GamePlatform::EpicGames,
            install_path: src_game.to_string_lossy().into_owned(),
            manifest_path: Some(dat_path.to_string_lossy().into_owned()),
            app_id: "Fortnite".into(),
            target_root: dst_root.to_string_lossy().into_owned(),
            launcher_registry_path: Some(manifests_dir.to_string_lossy().into_owned()),
            keep_source_backup: false,
        },
        &cancel,
    )
    .expect("relocate epic game");

    let expected_new = dst_root.join("Fortnite");
    assert_eq!(
        hash_file(&expected_new.join("Content").join("Paks").join("fortnite.pak")),
        expected_hash
    );
    let dat_after: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&dat_path).unwrap()).unwrap();
    assert_eq!(
        dat_after["InstallationList"][0]["InstallLocation"]
            .as_str()
            .unwrap(),
        expected_new.to_string_lossy()
    );
    let item_after: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&item_path).unwrap()).unwrap();
    assert_eq!(
        item_after["InstallLocation"].as_str().unwrap(),
        expected_new.to_string_lossy()
    );
    assert!(Path::new(res.manifest_backup_path.as_deref().unwrap()).is_file());
}

#[test]
fn test_hoyoverse_discovery_and_native_relocation_updates_config_ini() {
    let tmp = TempDir::new().expect("tempdir");
    let launcher_dir = tmp.path().join("HoYoLauncher");
    let src_game = tmp.path().join("SrcHoYo").join("Genshin Impact game");
    let (_pak, expected_hash) = create_sample_game_tree(&src_game, "genshin");
    fs::create_dir_all(&launcher_dir).unwrap();

    let ini_path = launcher_dir.join("config.ini");
    fs::write(
        &ini_path,
        format!(
            "[launcher]\r\ngame_install_path={}\r\nlanguage=vi-vn\r\n",
            src_game.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();

    let found = discover_hoyo_games_in(&launcher_dir);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].platform, GamePlatform::Hoyoverse);

    let dst_root = tmp.path().join("DstHoYo");
    let cancel = Arc::new(AtomicBool::new(false));
    let res = relocate_game_native(
        &GameRelocateRequest {
            game_id: found[0].id.clone(),
            platform: GamePlatform::Hoyoverse,
            install_path: src_game.to_string_lossy().into_owned(),
            manifest_path: Some(ini_path.to_string_lossy().into_owned()),
            app_id: found[0].app_id.clone(),
            target_root: dst_root.to_string_lossy().into_owned(),
            launcher_registry_path: None,
            keep_source_backup: false,
        },
        &cancel,
    )
    .expect("relocate hoyo game");

    let expected_new = dst_root.join("Genshin Impact game");
    assert_eq!(
        hash_file(&expected_new.join("Content").join("Paks").join("genshin.pak")),
        expected_hash
    );
    let ini_after = fs::read_to_string(&ini_path).unwrap();
    assert!(ini_after.contains(&expected_new.to_string_lossy().replace('\\', "/")));
    assert!(ini_after.contains("language=vi-vn"));
    assert!(Path::new(res.manifest_backup_path.as_deref().unwrap()).is_file());
}

#[test]
fn test_game_relocator_keep_source_backup_and_locked_file_safety() {
    let tmp = TempDir::new().expect("tempdir");
    let src_game = tmp.path().join("SrcGame").join("CyberGame");
    let (pak, _) = create_sample_game_tree(&src_game, "cyber");
    let cancel = Arc::new(AtomicBool::new(false));

    // Case 1: Holding an exclusive lock on a game file must abort cleanly before moving!
    {
        let _lock = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&pak)
            .unwrap();
        let err = relocate_game_native(
            &GameRelocateRequest {
                game_id: "cyber".into(),
                platform: GamePlatform::EpicGames,
                install_path: src_game.to_string_lossy().into_owned(),
                manifest_path: None,
                app_id: "cyber".into(),
                target_root: tmp.path().join("DstLocked").to_string_lossy().into_owned(),
                launcher_registry_path: None,
                keep_source_backup: false,
            },
            &cancel,
        )
        .unwrap_err();
        // Either LockedByProcesses (Restart Manager) or I/O sharing violation — source MUST stay intact!
        assert!(
            matches!(err, DriveShiftError::LockedByProcesses { .. } | DriveShiftError::Io { .. }),
            "Unexpected error on locked game: {err:?}"
        );
        assert!(pak.is_file(), "Source game must stay 100% untouched on lock");
    }

    // Case 2: Once unlocked, keep_source_backup preserves `._driveshift_game_bak`
    let res = relocate_game_native(
        &GameRelocateRequest {
            game_id: "cyber".into(),
            platform: GamePlatform::EpicGames,
            install_path: src_game.to_string_lossy().into_owned(),
            manifest_path: None,
            app_id: "cyber".into(),
            target_root: tmp.path().join("DstClean").to_string_lossy().into_owned(),
            launcher_registry_path: None,
            keep_source_backup: true,
        },
        &cancel,
    )
    .expect("relocate with backup");
    let bak = res.kept_backup_path.expect("backup path");
    assert!(Path::new(&bak).is_dir());
}

#[test]
fn test_game_relocator_blocks_adversarial_bidi_unc_and_signed_catalog_token() {
    let cancel = Arc::new(AtomicBool::new(false));
    let err = relocate_game_native(
        &GameRelocateRequest {
            game_id: "evil".into(),
            platform: GamePlatform::Steam,
            install_path: "C:\\Games\\spoof\u{202E}exe".into(),
            manifest_path: None,
            app_id: "1".into(),
            target_root: r"D:\Games".into(),
            launcher_registry_path: None,
            keep_source_backup: false,
        },
        &cancel,
    )
    .unwrap_err();
    assert_eq!(blocked_code(&err), "PATH_BIDI_SPOOF");

    let err_unc = relocate_game_native(
        &GameRelocateRequest {
            game_id: "unc".into(),
            platform: GamePlatform::Steam,
            install_path: r"\\evil-smb\share\game".into(),
            manifest_path: None,
            app_id: "2".into(),
            target_root: r"D:\Games".into(),
            launcher_registry_path: None,
            keep_source_backup: false,
        },
        &cancel,
    )
    .unwrap_err();
    assert_eq!(blocked_code(&err_unc), "PATH_UNC_BLOCKED");

    // Signed GAME_NATIVE_RELOCATE catalog token rejects unscanned victim paths
    let mgr = ExecutionTokenManager::default();
    let issued = mgr.issue_catalog_token(
        "GAME_NATIVE_RELOCATE",
        &[r"C:\Riot Games\VALORANT\live".into()],
    );
    let err_tok = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "GAME_NATIVE_RELOCATE",
            &[r"C:\Users\victim\Documents".into()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&err_tok), "EXEC_PATH_NOT_IN_SCAN_CATALOG");
}

#[test]
fn test_windows_startup_hkcu_roundtrip_and_ephemeral_exe_block() {
    let test_key = r"Software\DriveShift_Test_Phase4_Startup";
    let _ = delete_hkcu_tree(test_key);

    // Ephemeral Downloads / Temp paths must be blocked!
    let err = set_windows_startup_at(
        test_key,
        "DriveShiftTest",
        true,
        Path::new(r"C:\Users\demo\Downloads\DriveShift.exe"),
    )
    .unwrap_err();
    assert_eq!(blocked_code(&err), "STARTUP_EPHEMERAL_EXE");

    // Installed permanent path succeeds cleanly
    assert!(!is_windows_startup_enabled_at(test_key, "DriveShiftTest"));
    set_windows_startup_at(
        test_key,
        "DriveShiftTest",
        true,
        Path::new(r"C:\Program Files\DriveShift\DriveShift.exe"),
    )
    .expect("enable startup");
    assert!(is_windows_startup_enabled_at(test_key, "DriveShiftTest"));

    set_windows_startup_at(
        test_key,
        "DriveShiftTest",
        false,
        Path::new(r"C:\Program Files\DriveShift\DriveShift.exe"),
    )
    .expect("disable startup");
    assert!(!is_windows_startup_enabled_at(test_key, "DriveShiftTest"));

    let _ = delete_hkcu_tree(test_key);
}

#[test]
fn test_guardian_notification_6h_cooldown_prevents_spam() {
    let db = Database::open_in_memory().expect("mem db");
    assert!(is_rule_cooldown_elapsed(
        &db,
        "rule-low-c-space",
        NOTIFICATION_COOLDOWN_SECS
    ));
    mark_rule_notified(&db, "rule-low-c-space").expect("mark notified");
    assert!(
        !is_rule_cooldown_elapsed(&db, "rule-low-c-space", NOTIFICATION_COOLDOWN_SECS),
        "6-hour anti-spam cooldown must suppress immediate duplicate toast"
    );
    assert!(
        is_rule_cooldown_elapsed(&db, "rule-low-c-space", 0),
        "0-second cooldown window must immediately elapse"
    );
}

#[test]
fn test_intent_v4_multi_constraint_exclusions_vi_and_en() {
    match parse_command_intent("trống 40gb ổ C trừ Steam, Adobe") {
        ParsedIntent::SolveGoal {
            target_bytes,
            source_drive,
            exclude_terms,
            ..
        } => {
            assert_eq!(target_bytes, 40 * 1024 * 1024 * 1024);
            assert_eq!(source_drive, "C:");
            assert_eq!(exclude_terms, vec!["steam", "adobe"]);
        }
        other => panic!("Expected SolveGoal with exclusions, got {other:?}"),
    }

    match parse_command_intent("free 30gb on D: maximum exclude riot and discord") {
        ParsedIntent::SolveGoal {
            target_bytes,
            source_drive,
            strategy,
            exclude_terms,
            ..
        } => {
            assert_eq!(target_bytes, 30 * 1024 * 1024 * 1024);
            assert_eq!(source_drive, "D:");
            assert_eq!(strategy, SolveStrategy::Maximum);
            assert_eq!(exclude_terms, vec!["riot", "discord"]);
        }
        other => panic!("Expected EN SolveGoal with exclusions, got {other:?}"),
    }
}

#[test]
fn test_intent_v4_routes_xray_photos_leftovers_compress_and_games() {
    match parse_command_intent("quét file ẩn ổ C") {
        ParsedIntent::ScanXray {
            root_path,
            focus_hidden,
            ..
        } => {
            assert_eq!(root_path, r"C:\");
            assert!(focus_hidden);
        }
        other => panic!("Expected ScanXray, got {other:?}"),
    }

    match parse_command_intent("tìm ảnh trùng trong Pictures") {
        ParsedIntent::ScanSimilarPhotos { root_path, .. } => {
            assert_eq!(root_path.as_deref(), Some("Pictures"));
        }
        other => panic!("Expected ScanSimilarPhotos, got {other:?}"),
    }

    assert!(matches!(
        parse_command_intent("dọn tàn dư app đã gỡ"),
        ParsedIntent::ScanLeftovers { .. }
    ));

    match parse_command_intent("nén thư mục Genshin") {
        ParsedIntent::CompressFolder { target_query, .. } => {
            assert_eq!(target_query.as_deref(), Some("Genshin"));
        }
        other => panic!("Expected CompressFolder, got {other:?}"),
    }

    match parse_command_intent("chuyển game Valorant sang ổ D") {
        ParsedIntent::OpenGameRelocator {
            game_query,
            target_drive,
            ..
        } => {
            assert_eq!(game_query.as_deref(), Some("VALORANT"));
            assert_eq!(target_drive.as_deref(), Some("D:"));
        }
        other => panic!("Expected OpenGameRelocator, got {other:?}"),
    }
}

#[test]
fn test_solver_honors_exclude_terms_filter() {
    let cancel = Arc::new(AtomicBool::new(false));
    let plan = solve_storage_goal(
        None,
        &SolveGoalRequest {
            source_drive: "C:".into(),
            target_vault_root: String::new(),
            target_free_bytes: 10 * 1024 * 1024 * 1024,
            strategy: SolveStrategy::Balanced,
            include_dedup_root: None,
            exclude_terms: vec!["temp".into(), "shader".into(), "crash".into()],
        },
        &cancel,
    )
    .expect("solve with exclusions");

    for step in &plan.steps {
        let hay = fold_vietnamese_ascii(&format!(
            "{} {} {} {}",
            step.id, step.title_vi, step.title_en, step.path
        ));
        assert!(!hay.contains("temp"), "Excluded term 'temp' leaked in {hay}");
        assert!(
            !hay.contains("shader"),
            "Excluded term 'shader' leaked in {hay}"
        );
        assert!(
            !hay.contains("crash"),
            "Excluded term 'crash' leaked in {hay}"
        );
    }
}

#[test]
fn test_intent_v4_unknown_suggests_new_v4_commands() {
    match parse_command_intent("blabla unrelated nonsense 999") {
        ParsedIntent::Unknown {
            suggestions_vi,
            suggestions_en,
            ..
        } => {
            assert!(suggestions_vi.iter().any(|s| s.contains("trừ")));
            assert!(suggestions_en.iter().any(|s| s.contains("exclude")));
        }
        other => panic!("Expected Unknown, got {other:?}"),
    }
}

#[test]
fn test_steam_vdf_apps_migration_and_sqlite_audit_history_with_purge() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open(tmp.path().join("state.db")).expect("db");

    let old_lib = tmp.path().join("OldSteam");
    let old_sa = old_lib.join("steamapps");
    let src_game = old_sa.join("common").join("Texas Hold'em Poker Pokerist");
    let (_pak, expected_hash) = create_sample_game_tree(&src_game, "poker");

    let existing_dst_lib = tmp.path().join("ExistingGamesLib");
    let vdf_path = old_sa.join("libraryfolders.vdf");
    let old_lib_esc = old_lib.to_string_lossy().replace('\\', "\\\\");
    let dst_lib_esc = existing_dst_lib.to_string_lossy().replace('\\', "\\\\");
    fs::write(
        &vdf_path,
        format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{old_lib_esc}\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"228980\"\t\t\"25674515\"\n\t\t\t\"3174070\"\t\t\"481770390\"\n\t\t}}\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{dst_lib_esc}\"\n\t\t\"label\"\t\t\"DriveShift\"\n\t}}\n}}\n"
        ),
    )
    .unwrap();

    let acf_path = old_sa.join("appmanifest_3174070.acf");
    fs::write(
        &acf_path,
        "\"AppState\"\n{\n\t\"appid\"\t\t\"3174070\"\n\t\"name\"\t\t\"Texas Hold'em Poker: Pokerist\"\n\t\"installdir\"\t\t\"Texas Hold'em Poker Pokerist\"\n}\n",
    )
    .unwrap();

    // 1. Relocate with keep_source_backup = true (matches default GameRelocatorPage UI!)
    let cancel = Arc::new(AtomicBool::new(false));
    let req = GameRelocateRequest {
        game_id: "steam-3174070".into(),
        platform: GamePlatform::Steam,
        install_path: src_game.to_string_lossy().into_owned(),
        manifest_path: Some(acf_path.to_string_lossy().into_owned()),
        app_id: "3174070".into(),
        target_root: existing_dst_lib.to_string_lossy().into_owned(),
        launcher_registry_path: Some(vdf_path.to_string_lossy().into_owned()),
        keep_source_backup: true,
    };
    let outcome = relocate_game_native(&req, &cancel);
    let job_id = record_game_relocation_audit(&db, &req, &outcome).expect("record audit");
    let res = outcome.expect("relocate steam game");

    // 2. Verify BLAKE3 target integrity & backup folder created
    let moved_pak = Path::new(&res.new_path)
        .join("Content")
        .join("Paks")
        .join("poker.pak");
    assert_eq!(hash_file(&moved_pak), expected_hash);
    let bak_dir = Path::new(res.kept_backup_path.as_deref().expect("backup path"));
    assert!(bak_dir.is_dir(), "Backup folder must exist when keep_source_backup=true");

    // 3. Verify libraryfolders.vdf removed 3174070 from library "0" and added it under library "1"!
    let vdf_after = fs::read_to_string(&vdf_path).unwrap();
    assert_eq!(
        vdf_after.matches("\"3174070\"").count(),
        1,
        "AppID 3174070 must appear exactly once (only in destination library): {vdf_after}"
    );
    let pos_dst = vdf_after.find("ExistingGamesLib").expect("dst lib present");
    let pos_app = vdf_after.find("\"3174070\"").expect("appid present");
    assert!(
        pos_app > pos_dst,
        "AppID 3174070 must now live inside ExistingGamesLib block: {vdf_after}"
    );
    assert!(
        vdf_after.contains("\"228980\""),
        "Unrelated apps in old library must be preserved"
    );

    // Idempotency check: re-running VDF sync makes zero duplicate changes
    assert!(
        sync_steam_library_vdf_for_move(&vdf_path, &existing_dst_lib, "3174070", res.bytes_moved)
            .expect("idempotent sync")
            .is_none()
    );

    // 4. Verify SQLite history recorded SAFETY_HOLD with backup_temp_path, and 1-click purge cleans it!
    let job = db.get_job(&job_id).expect("job exists");
    assert_eq!(job.status, JobStatus::SafetyHold);
    assert_eq!(job.verify_level, VerifyLevel::Blake3);
    assert_eq!(job.total_files, 2);
    assert_eq!(job.total_bytes, res.bytes_moved);
    assert_eq!(job.backup_temp_path.as_deref(), res.kept_backup_path.as_deref());

    let engine = TransferEngine::new(db.clone());
    let freed = engine
        .purge_safety_backup(&job_id)
        .expect("purge game backup");
    assert_eq!(freed, res.bytes_moved);
    assert!(!bak_dir.exists(), "Purge must cleanly remove ._driveshift_game_bak");
    assert_eq!(db.get_job(&job_id).unwrap().status, JobStatus::Completed);

    // 5. Attempting overlapping move onto itself must be blocked AND logged as BLOCKED in history
    let overlap_req = GameRelocateRequest {
        install_path: res.new_path.clone(),
        manifest_path: res.manifest_updated_path.clone(),
        ..req
    };
    let overlap_outcome = relocate_game_native(&overlap_req, &cancel);
    assert!(overlap_outcome.is_err());
    let blocked_job_id =
        record_game_relocation_audit(&db, &overlap_req, &overlap_outcome).expect("audit blocked");
    let blocked_job = db.get_job(&blocked_job_id).unwrap();
    assert_eq!(blocked_job.status, JobStatus::Blocked);
    assert!(blocked_job.error_message.is_some());
}
