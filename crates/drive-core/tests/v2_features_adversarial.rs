use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use drive_core::cleaner::clean_directory_contents_safely;
use drive_core::db::Database;
use drive_core::dedup::{resolve_duplicates, scan_duplicates, DedupAction, DedupResolutionRequest};
use drive_core::engine::executor::EngineConfig;
use drive_core::engine::{TransferControl, TransferEngine};
use drive_core::growth::{capture_storage_snapshot, compute_growth_diff};
use drive_core::models::{JobRequest, JobStatus, LinkType, MoveMode, VerifyLevel};
use drive_core::presets::{
    discover_presets, parse_epic_launcher_installed_json, parse_steam_appmanifest_acf,
    parse_steam_library_folders_vdf,
};
use drive_core::vault_portable::{
    inspect_portable_vault, reattach_portable_vault, PortableVaultEntry, PortableVaultManifest,
    ReattachStatus, VAULT_MANIFEST_FILENAME,
};
use drive_core::win_api::context_menu::{
    is_context_menu_enabled_at, is_ephemeral_exe_path, set_context_menu_at,
};
use drive_core::win_api::file_identity::{create_hard_link, get_file_identity};
use drive_core::win_api::junction::{create_junction, is_junction, remove_junction};
use drive_core::win_api::registry::read_hkcu_string;
use drive_core::win_api::single_instance::{
    acquire_single_instance_at, wake_pipe_for_shutdown, InstanceAcquisition,
};
use tempfile::tempdir;

fn make_deterministic_bytes(size: usize, seed: u8) -> Vec<u8> {
    let mut data = vec![0u8; size];
    for (i, b) in data.iter_mut().enumerate() {
        *b = seed.wrapping_add((i.wrapping_mul(31) ^ (i >> 5)) as u8);
    }
    data
}

#[test]
fn dedup_detects_exact_duplicates_and_rejects_same_head_tail_middle_diff() {
    let tmp = tempdir().unwrap();
    let base = make_deterministic_bytes(64 * 1024, 0x42);

    // 2 byte-identical files
    fs::create_dir_all(tmp.path().join("a")).unwrap();
    fs::create_dir_all(tmp.path().join("b")).unwrap();
    fs::write(tmp.path().join("a").join("same1.bin"), &base).unwrap();
    fs::write(tmp.path().join("b").join("same2.bin"), &base).unwrap();

    // 1 adversarial decoy: EXACT same size, EXACT same first 8KB and last 8KB,
    // but 1 single byte flipped right in the middle!
    let mut decoy = base.clone();
    decoy[32 * 1024] ^= 0xFF;
    fs::write(tmp.path().join("b").join("decoy.bin"), &decoy).unwrap();

    // 1 completely different file
    fs::write(
        tmp.path().join("a").join("unique.bin"),
        make_deterministic_bytes(50 * 1024, 0x99),
    )
    .unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_duplicates(tmp.path(), 1024, 50, &cancel).unwrap();

    assert_eq!(report.groups.len(), 1, "Must detect exactly 1 true duplicate group");
    let group = &report.groups[0];
    assert_eq!(group.files.len(), 2, "Middle-byte decoy must NOT be included");
    assert_eq!(group.reclaimable_bytes, 64 * 1024);
    assert!(group.can_hardlink_all);
    assert!(!group.files.iter().any(|f| f.path.ends_with("decoy.bin")));
}

#[test]
fn dedup_hardlink_replaces_atomically_and_rescan_ignores_already_linked() {
    let tmp = tempdir().unwrap();
    let payload = make_deterministic_bytes(128 * 1024, 0x77);
    let f1 = tmp.path().join("keep.dat");
    let f2 = tmp.path().join("dup_a.dat");
    let f3 = tmp.path().join("dup_b.dat");
    fs::write(&f1, &payload).unwrap();
    fs::write(&f2, &payload).unwrap();
    fs::write(&f3, &payload).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let before = scan_duplicates(tmp.path(), 1024, 50, &cancel).unwrap();
    assert_eq!(before.groups.len(), 1);
    assert_eq!(before.groups[0].files.len(), 3);
    assert_eq!(before.total_reclaimable_bytes, 2 * 128 * 1024);

    let res = resolve_duplicates(&DedupResolutionRequest {
        keep_path: f1.to_string_lossy().into_owned(),
        duplicate_paths: vec![
            f2.to_string_lossy().into_owned(),
            f3.to_string_lossy().into_owned(),
        ],
        action: DedupAction::Hardlink,
    })
    .unwrap();

    assert_eq!(res.processed_count, 2);
    assert!(res.failures.is_empty());
    assert_eq!(res.reclaimed_bytes, 2 * 128 * 1024);

    // All 3 paths must still exist, read identically, and share the exact same NTFS FileIndex!
    assert_eq!(fs::read(&f1).unwrap(), payload);
    assert_eq!(fs::read(&f2).unwrap(), payload);
    assert_eq!(fs::read(&f3).unwrap(), payload);
    let id1 = get_file_identity(&f1).unwrap();
    let id2 = get_file_identity(&f2).unwrap();
    let id3 = get_file_identity(&f3).unwrap();
    assert_eq!(id1.volume_serial, id2.volume_serial);
    assert_eq!(id1.file_index, id2.file_index);
    assert_eq!(id1.file_index, id3.file_index);
    assert!(id1.link_count >= 3);

    // Critical invariant: re-scanning MUST report 0 duplicates (already hardlinked)!
    let after = scan_duplicates(tmp.path(), 1024, 50, &cancel).unwrap();
    assert_eq!(after.groups.len(), 0);
    assert_eq!(after.total_reclaimable_bytes, 0);

    // Re-running resolve must skip cleanly with skipped_already_linked == 2.
    let rerun = resolve_duplicates(&DedupResolutionRequest {
        keep_path: f1.to_string_lossy().into_owned(),
        duplicate_paths: vec![
            f2.to_string_lossy().into_owned(),
            f3.to_string_lossy().into_owned(),
        ],
        action: DedupAction::Hardlink,
    })
    .unwrap();
    assert_eq!(rerun.skipped_already_linked, 2);
    assert_eq!(rerun.processed_count, 0);
}

#[test]
fn dedup_refuses_to_destroy_keeper_even_with_different_casing() {
    let tmp = tempdir().unwrap();
    let payload = make_deterministic_bytes(32 * 1024, 0x11);
    let keeper = tmp.path().join("OriginalFile.bin");
    fs::write(&keeper, &payload).unwrap();

    let keeper_upper = keeper.to_string_lossy().to_uppercase();
    let res = resolve_duplicates(&DedupResolutionRequest {
        keep_path: keeper.to_string_lossy().into_owned(),
        duplicate_paths: vec![keeper_upper],
        action: DedupAction::RecycleBin,
    })
    .unwrap();

    assert_eq!(res.processed_count, 0);
    assert_eq!(res.failures.len(), 1);
    assert!(keeper.exists(), "Keeper file MUST survive intact");
    assert_eq!(fs::read(&keeper).unwrap(), payload);
}

#[test]
fn dedup_zero_toctou_aborts_if_duplicate_mutated_before_resolution() {
    let tmp = tempdir().unwrap();
    let payload = make_deterministic_bytes(48 * 1024, 0x55);
    let keep = tmp.path().join("keep.bin");
    let dup = tmp.path().join("dup.bin");
    fs::write(&keep, &payload).unwrap();
    fs::write(&dup, &payload).unwrap();

    // Mutate 1 byte in dup right after scanning!
    let mut mutated = payload.clone();
    mutated[1234] ^= 0x01;
    fs::write(&dup, &mutated).unwrap();

    let res = resolve_duplicates(&DedupResolutionRequest {
        keep_path: keep.to_string_lossy().into_owned(),
        duplicate_paths: vec![dup.to_string_lossy().into_owned()],
        action: DedupAction::Hardlink,
    })
    .unwrap();

    assert_eq!(res.processed_count, 0);
    assert_eq!(res.failures.len(), 1);
    assert!(res.failures[0].reason.contains("BLAKE3"));
    // Mutated file must NOT be overwritten!
    assert_eq!(fs::read(&dup).unwrap(), mutated);
}

#[test]
fn dedup_recycle_bin_removes_duplicate_while_preserving_keeper() {
    let tmp = tempdir().unwrap();
    let payload = make_deterministic_bytes(40 * 1024, 0xAB);
    let keep = tmp.path().join("keep_media.mp4");
    let dup = tmp.path().join("dup_media.mp4");
    fs::write(&keep, &payload).unwrap();
    fs::write(&dup, &payload).unwrap();

    let res = resolve_duplicates(&DedupResolutionRequest {
        keep_path: keep.to_string_lossy().into_owned(),
        duplicate_paths: vec![dup.to_string_lossy().into_owned()],
        action: DedupAction::RecycleBin,
    })
    .unwrap();

    assert_eq!(res.processed_count, 1);
    assert!(res.failures.is_empty());
    assert!(keep.exists());
    assert!(!dup.exists());
    assert_eq!(fs::read(&keep).unwrap(), payload);
}

#[test]
fn portable_vault_auto_sync_and_full_reinstall_reattach_lifecycle() {
    let tmp = tempdir().unwrap();
    let src_parent = tmp.path().join("simulated_c");
    let src_app = src_parent.join("MyAppData");
    let vault_root = tmp.path().join("simulated_d_vault");
    let target_app = vault_root.join("MyAppData");

    fs::create_dir_all(src_app.join("sub")).unwrap();
    fs::write(src_app.join("config.json"), b"{\"theme\":\"dark\"}").unwrap();
    fs::write(src_app.join("sub").join("save.dat"), b"game-save-999").unwrap();

    let db1 = Database::open_in_memory().unwrap();
    let engine = TransferEngine::new(db1.clone()).with_config(EngineConfig {
        allow_same_drive_junction_for_tests: true,
        force_full_copy_same_volume: true,
    });
    let req = JobRequest {
        source_path: src_app.to_string_lossy().into_owned(),
        target_path: target_app.to_string_lossy().into_owned(),
        mode: MoveMode::Junction,
        verify_level: VerifyLevel::Blake3,
        keep_safety_backup: false,
        known_folder_guid: None,
    };
    let job = db1.create_job(&req).unwrap();
    let done = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .unwrap();
    assert_eq!(done.status, JobStatus::Completed);
    assert!(is_junction(&src_app));

    // Verify .driveshift-vault.json was automatically created atomically inside vault_root!
    let manifest_file = vault_root.join(VAULT_MANIFEST_FILENAME);
    assert!(manifest_file.is_file(), "Portable vault manifest must be auto-synced");

    // Simulate clean Windows reinstall on C: remove junction & parent dir, open fresh DB!
    remove_junction(&src_app).unwrap();
    fs::remove_dir_all(&src_parent).unwrap();
    assert!(!src_app.exists());

    let fresh_db = Database::open_in_memory().unwrap();
    let inspected = inspect_portable_vault(&vault_root).unwrap();
    assert!(inspected.manifest_found);
    assert_eq!(inspected.items.len(), 1);
    assert_eq!(inspected.items[0].status, ReattachStatus::ReadyToReattach);

    let summary = reattach_portable_vault(&vault_root, &[], &fresh_db).unwrap();
    assert_eq!(summary.reattached_count, 1);
    assert!(summary.failures.is_empty());
    assert!(is_junction(&src_app));
    assert_eq!(
        fs::read_to_string(src_app.join("config.json")).unwrap(),
        "{\"theme\":\"dark\"}"
    );
    assert_eq!(
        fs::read_to_string(src_app.join("sub").join("save.dat")).unwrap(),
        "game-save-999"
    );

    // Fresh DB now tracks the re-attached Healthy item!
    let tracked = fresh_db.list_relocated_items().unwrap();
    assert_eq!(tracked.len(), 1);

    // Re-inspecting must now report AlreadyHealthy!
    let post = inspect_portable_vault(&vault_root).unwrap();
    assert_eq!(post.items[0].status, ReattachStatus::AlreadyHealthy);

    // Clean up junction before tempdir drops
    let _ = remove_junction(&src_app);
}

#[test]
fn portable_vault_refuses_to_overwrite_existing_source_conflict() {
    let tmp = tempdir().unwrap();
    let src_app = tmp.path().join("orig_app");
    let vault_root = tmp.path().join("vault");
    let vault_app = vault_root.join("orig_app");

    fs::create_dir_all(&src_app).unwrap();
    fs::write(src_app.join("new_user_file.txt"), b"DO NOT OVERWRITE").unwrap();
    fs::create_dir_all(&vault_app).unwrap();
    fs::write(vault_app.join("old_vault_file.txt"), b"from vault").unwrap();

    let manifest = PortableVaultManifest {
        schema_version: 1,
        app_version: "2.0.0".into(),
        vault_root: vault_root.to_string_lossy().into_owned(),
        updated_at: chrono::Utc::now(),
        entries: vec![PortableVaultEntry {
            id: "entry-1".into(),
            label: "orig_app".into(),
            relative_vault_path: "orig_app".into(),
            original_source_path: src_app.to_string_lossy().into_owned(),
            link_type: LinkType::Junction,
            known_folder_guid: None,
            size_bytes: 100,
            moved_at: chrono::Utc::now(),
        }],
        integrity_mac: None,
    };
    fs::write(
        vault_root.join(VAULT_MANIFEST_FILENAME),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let inspected = inspect_portable_vault(&vault_root).unwrap();
    assert_eq!(inspected.items[0].status, ReattachStatus::ConflictSourceExists);

    let db = Database::open_in_memory().unwrap();
    let summary = reattach_portable_vault(&vault_root, &[], &db).unwrap();
    assert_eq!(summary.reattached_count, 0);
    assert_eq!(summary.failures.len(), 1);
    assert_eq!(
        fs::read_to_string(src_app.join("new_user_file.txt")).unwrap(),
        "DO NOT OVERWRITE"
    );
}

#[test]
fn portable_vault_blocks_path_traversal_attack_in_manifest() {
    let tmp = tempdir().unwrap();
    let vault_root = tmp.path().join("vault");
    fs::create_dir_all(&vault_root).unwrap();

    let malicious = PortableVaultManifest {
        schema_version: 1,
        app_version: "2.0.0".into(),
        vault_root: vault_root.to_string_lossy().into_owned(),
        updated_at: chrono::Utc::now(),
        entries: vec![PortableVaultEntry {
            id: "evil-1".into(),
            label: "evil".into(),
            relative_vault_path: r"..\..\Windows\System32".into(),
            original_source_path: tmp.path().join("target_link").to_string_lossy().into_owned(),
            link_type: LinkType::Junction,
            known_folder_guid: None,
            size_bytes: 100,
            moved_at: chrono::Utc::now(),
        }],
        integrity_mac: None,
    };
    fs::write(
        vault_root.join(VAULT_MANIFEST_FILENAME),
        serde_json::to_vec_pretty(&malicious).unwrap(),
    )
    .unwrap();

    let inspected = inspect_portable_vault(&vault_root).unwrap();
    assert_eq!(inspected.items[0].status, ReattachStatus::BlockedBySafety);
    let db = Database::open_in_memory().unwrap();
    let summary = reattach_portable_vault(&vault_root, &[], &db).unwrap();
    assert_eq!(summary.reattached_count, 0);
    assert_eq!(summary.failures.len(), 1);
}

#[test]
fn growth_timeline_tracks_new_grown_and_shrunk_folders_accurately() {
    let tmp = tempdir().unwrap();
    let grow_dir = tmp.path().join("GrowingApp");
    let shrink_dir = tmp.path().join("ShrinkingApp");
    fs::create_dir_all(&grow_dir).unwrap();
    fs::create_dir_all(&shrink_dir).unwrap();
    fs::write(grow_dir.join("a.bin"), vec![1u8; 200 * 1024]).unwrap();
    fs::write(shrink_dir.join("big.bin"), vec![2u8; 400 * 1024]).unwrap();

    let db = Database::open_in_memory().unwrap();
    let cancel = Arc::new(AtomicBool::new(false));

    // Snapshot #1
    let snap1 = capture_storage_snapshot(&db, tmp.path(), 50 * 1024, &cancel).unwrap();
    assert!(snap1.folder_count >= 2);
    // Ensure strictly later timestamp for snapshot #2 ordering
    std::thread::sleep(std::time::Duration::from_millis(25));

    // Mutate storage: grow GrowingApp (+300 KB), shrink ShrinkingApp (-300 KB), add BrandNewApp (+500 KB)
    fs::write(grow_dir.join("b.bin"), vec![3u8; 300 * 1024]).unwrap();
    fs::write(shrink_dir.join("big.bin"), vec![2u8; 100 * 1024]).unwrap();
    let new_dir = tmp.path().join("BrandNewApp");
    fs::create_dir_all(&new_dir).unwrap();
    fs::write(new_dir.join("model.gguf"), vec![4u8; 500 * 1024]).unwrap();

    // Snapshot #2
    let _snap2 = capture_storage_snapshot(&db, tmp.path(), 50 * 1024, &cancel).unwrap();

    let diff = compute_growth_diff(&db, tmp.path()).unwrap();
    assert_eq!(diff.snapshot_count, 2);
    assert!(diff.top_growers.len() >= 2);
    assert_eq!(diff.top_growers[0].name, "BrandNewApp");
    assert!(diff.top_growers[0].is_new);
    assert_eq!(diff.top_growers[0].delta_bytes, 500 * 1024);

    let growing_entry = diff
        .top_growers
        .iter()
        .find(|g| g.name == "GrowingApp")
        .expect("GrowingApp in top_growers");
    assert_eq!(growing_entry.delta_bytes, 300 * 1024);
    assert!(!growing_entry.is_new);

    let shrunk_entry = diff
        .top_shrinkers
        .iter()
        .find(|s| s.name == "ShrinkingApp")
        .expect("ShrinkingApp in top_shrinkers");
    assert_eq!(shrunk_entry.delta_bytes, -(300 * 1024));
}

#[test]
fn explorer_context_menu_hkcu_register_verify_unregister_isolated() {
    let test_key = format!(
        r"Software\DriveShift_TestContextMenu_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let fake_exe = Path::new(r"D:\Tools\DriveShift\DriveShift.exe");

    assert!(!is_context_menu_enabled_at(&test_key));

    set_context_menu_at(&test_key, true, fake_exe, "Di chuyển với DriveShift").unwrap();
    assert!(is_context_menu_enabled_at(&test_key));
    let cmd_key = format!(r"{test_key}\command");
    let cmd_val = read_hkcu_string(&cmd_key, None).expect("command registered");
    assert!(cmd_val.contains("--shift \"%1\""));

    set_context_menu_at(&test_key, false, fake_exe, "Di chuyển với DriveShift").unwrap();
    assert!(!is_context_menu_enabled_at(&test_key));
}

#[test]
fn presets_parsers_handle_malformed_and_unicode_inputs_safely() {
    assert!(parse_steam_library_folders_vdf("broken { garbage").is_empty());
    assert!(parse_steam_appmanifest_acf("not valid").is_none());
    assert!(parse_epic_launcher_installed_json("{ invalid json").is_empty());

    let acf = r#"
    "AppState"
    {
        "appid" "999"
        "name" "Hành Trình — Tiếng Việt"
        "installdir" "HanhTrinh"
    }
    "#;
    let parsed = parse_steam_appmanifest_acf(acf).unwrap();
    assert_eq!(parsed.1, "Hành Trình — Tiếng Việt");
}

#[test]
fn presets_live_discovery_runs_cleanly_under_as_invoker() {
    let cancel = Arc::new(AtomicBool::new(false));
    let presets = discover_presets(None, 1024 * 1024, &cancel).unwrap();
    // Should run cleanly on any Windows host with unique paths & valid drive letters.
    let mut seen = std::collections::HashSet::new();
    for p in &presets {
        assert!(p.drive_letter.ends_with(':'));
        assert!(seen.insert(p.path.to_ascii_lowercase()));
    }
}

#[test]
fn file_identity_distinguishes_files_and_matches_hardlinks() {
    let tmp = tempdir().unwrap();
    let a = tmp.path().join("a.txt");
    let b = tmp.path().join("b.txt");
    let link = tmp.path().join("a_link.txt");
    fs::write(&a, b"hello ntfs").unwrap();
    fs::write(&b, b"hello ntfs").unwrap();

    let id_a = get_file_identity(&a).unwrap();
    let id_b = get_file_identity(&b).unwrap();
    assert_ne!(id_a.file_index, id_b.file_index);

    create_hard_link(&link, &a).unwrap();
    let id_link = get_file_identity(&link).unwrap();
    assert_eq!(id_a.volume_serial, id_link.volume_serial);
    assert_eq!(id_a.file_index, id_link.file_index);
    assert!(id_link.link_count >= 2);
}

#[test]
fn single_instance_named_pipe_forwards_shift_paths_and_blocks_duplicate_primary() {
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..10];
    let mutex_name = format!(r"Local\DriveShift_TestMutex_{tag}");
    let pipe_name = format!(r"\\.\pipe\DriveShift_TestPipe_{tag}");

    let primary = match acquire_single_instance_at(&mutex_name, &pipe_name, &[]).unwrap() {
        InstanceAcquisition::Primary(guard) => guard,
        InstanceAcquisition::ForwardedToExisting => panic!("First instance must be Primary"),
    };

    let (tx, rx) = std::sync::mpsc::channel::<Vec<String>>();
    let shutdown = Arc::new(AtomicBool::new(false));
    primary.start_listener(shutdown.clone(), move |paths| {
        let _ = tx.send(paths);
    });

    // Simulate a second process launched by Windows Explorer right-click with Unicode path!
    let expected = vec![
        r"C:\Games\Cyberpunk 2077".to_string(),
        r"C:\Users\Đức\Dự án tiếng Việt".to_string(),
    ];
    let second = acquire_single_instance_at(&mutex_name, &pipe_name, &expected).unwrap();
    assert!(
        matches!(second, InstanceAcquisition::ForwardedToExisting),
        "Second instance must detect mutex and forward to Primary"
    );

    let received = rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .expect("Primary listener must receive forwarded --shift paths");
    assert_eq!(received, expected);

    shutdown.store(true, std::sync::atomic::Ordering::Release);
    wake_pipe_for_shutdown(&pipe_name);
}

#[test]
fn cleaner_refuses_protected_system_and_personal_roots() {
    for bad in [Path::new(r"C:\"), Path::new(r"C:\Windows")] {
        let res = clean_directory_contents_safely(bad, None, None, true);
        assert!(res.is_err(), "Cleaner MUST refuse protected path {}", bad.display());
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let docs = Path::new(&profile).join("Documents");
        if docs.is_dir() {
            assert!(clean_directory_contents_safely(&docs, None, None, true).is_err());
        }
    }
}

#[test]
fn cleaner_never_deletes_through_junction_or_nested_reparse() {
    let tmp = tempdir().unwrap();
    let cache_dir = tmp.path().join("mock_cache");
    let valuable_direct = tmp.path().join("valuable_direct");
    let valuable_nested = tmp.path().join("valuable_nested");
    fs::create_dir_all(&cache_dir).unwrap();
    fs::create_dir_all(&valuable_direct).unwrap();
    fs::create_dir_all(&valuable_nested).unwrap();

    fs::write(valuable_direct.join("important.doc"), b"DO NOT TOUCH DIRECT").unwrap();
    fs::write(valuable_nested.join("secret.key"), b"DO NOT TOUCH NESTED").unwrap();
    fs::write(cache_dir.join("stale.tmp"), vec![0xAA; 16 * 1024]).unwrap();

    // Direct junction inside cache_dir
    let j1 = cache_dir.join("link_to_direct");
    create_junction(&j1, &valuable_direct).unwrap();

    // Nested subdirectory containing a junction
    let nested_parent = cache_dir.join("sub_folder");
    fs::create_dir_all(&nested_parent).unwrap();
    let j2 = nested_parent.join("link_to_nested");
    create_junction(&j2, &valuable_nested).unwrap();

    let res = clean_directory_contents_safely(&cache_dir, None, None, false).unwrap();
    assert_eq!(res.deleted_entries, 1, "Only stale.tmp should be removed");
    assert_eq!(res.skipped_reparse, 2, "Both direct & nested-junction folders must be skipped");
    assert!(!cache_dir.join("stale.tmp").exists());
    assert_eq!(
        fs::read(valuable_direct.join("important.doc")).unwrap(),
        b"DO NOT TOUCH DIRECT"
    );
    assert_eq!(
        fs::read(valuable_nested.join("secret.key")).unwrap(),
        b"DO NOT TOUCH NESTED"
    );

    // Clean up junctions before tempdir drop
    let _ = remove_junction(&j1);
    let _ = remove_junction(&j2);
}

#[test]
fn cleaner_respects_prefix_filter_age_filter_and_recycle_bin() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("explorer_cache");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("thumbcache_256.db"), vec![1u8; 8192]).unwrap();
    fs::write(dir.join("keep_settings.dat"), b"KEEP ME").unwrap();
    fs::write(dir.join("driveshift_active.log"), b"OWN LOG").unwrap();

    // 24h age filter must skip freshly created files completely!
    let age_res = clean_directory_contents_safely(&dir, Some(24), None, true).unwrap();
    assert_eq!(age_res.deleted_entries, 0);
    assert!(dir.join("thumbcache_256.db").exists());

    // Prefix filter + Recycle Bin must delete ONLY thumbcache_256.db
    let pref_res =
        clean_directory_contents_safely(&dir, None, Some("thumbcache_"), true).unwrap();
    assert_eq!(pref_res.deleted_entries, 1);
    assert!(pref_res.used_recycle_bin);
    assert!(!dir.join("thumbcache_256.db").exists());
    assert!(dir.join("keep_settings.dat").exists());
    assert!(dir.join("driveshift_active.log").exists());
}

#[test]
fn context_menu_ephemeral_exe_path_detection() {
    assert!(is_ephemeral_exe_path(Path::new(
        r"C:\Users\ductr\Downloads\DriveShift_2.0.0_x64-standalone.exe"
    )));
    assert!(is_ephemeral_exe_path(Path::new(
        r"C:\Users\ductr\AppData\Local\Temp\DriveShift.exe"
    )));
    assert!(!is_ephemeral_exe_path(Path::new(
        r"C:\Users\ductr\AppData\Local\Programs\DriveShift\DriveShift.exe"
    )));
}
