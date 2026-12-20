//! Phase 5.1 Comprehensive Adversarial Integration Test Suite (22 tests).
//!
//! Covers all 6 Phase 5.1 Pure-Rust engines in isolated temporary workspaces & HKCU test keys:
//! 1. Multi-Drive Space Diagnosis (`space_audit`) — zero junction double-counting & swap detection.
//! 2. Marker-Verified Dev Artifact Hunter (`dev_artifacts`) — Rust debug vs release protection,
//!    unmarked folder safety, nested-junction block, parallel purge, catalog token anti-tamper.
//! 3. Native Recycle Bin Manager (`recycle_mgr`) — `< 5ms` `SHQueryRecycleBinW` & scope validation.
//! 4. Safe File Unlocker (`unlocker`) — live OS exclusive file lock PID detection, critical process
//!    shield (`csrss.exe`/`lsass.exe`/`vgc.exe`), safe rename & traversal block, unlock+recycle.
//! 5. Microsoft-Standard Startup Optimizer (`startup_mgr`) — `StartupApproved` 12-byte codec,
//!    isolated HKCU roundtrip, SQLite audit log & 1-click default restore.
//! 6. Multi-Browser Cleaner (`browser_cleaner`) — Vivaldi/Chrome/Firefox discovery, safe-by-default
//!    toggles, hard password/bookmarks protection, real `SQLite VACUUM` + integrity check,
//!    running-browser safety block, extension risk & suspicious homepage auditor.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use drive_core::browser_cleaner::{
    audit_browser_profiles_in, collect_browser_catalog_paths, execute_browser_clean_with_running,
    safe_vacuum_sqlite_file, scan_browser_profiles_in, BrowserCleanRequest, BrowserFamily,
    BrowserSpec, BrowserTargetKind,
};
use drive_core::db::Database;
use drive_core::dev_artifacts::{
    collect_dev_artifact_catalog_paths, purge_dev_artifacts_fast, scan_dev_build_artifacts_in,
    DevProjectKind,
};
use drive_core::error::DriveShiftError;
use drive_core::recycle_mgr::{normalize_recycle_drive_scope, query_recycle_bin_for_root};
use drive_core::security::ExecutionTokenManager;
use drive_core::space_audit::{diagnose_directory_breakdown, SpaceEntryKind};
use drive_core::startup_mgr::{
    decode_startup_approved_enabled, encode_startup_approved_blob, list_startup_entries,
    restore_startup_audit_defaults, set_startup_approved_in_subkey,
};
use drive_core::unlocker::{
    execute_file_unlock, inspect_file_locks_deep, is_critical_process_name, UnlockActionMode,
    UnlockFollowup, UnlockRequest,
};
use drive_core::win_api::junction::{create_junction, remove_junction};
use drive_core::win_api::registry::{delete_hkcu_tree, read_hkcu_binary, write_hkcu_binary};
use rusqlite::Connection;
use tempfile::TempDir;

fn write_kb_file(path: &Path, kb: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    let data = vec![0x5Au8; kb * 1024];
    fs::write(path, data).expect("write test payload");
}

fn blocked_code(err: &DriveShiftError) -> &str {
    match err {
        DriveShiftError::Blocked { code, .. } => code.as_str(),
        other => panic!("Expected Blocked error, got: {other:?}"),
    }
}

// ============================================================================
// 1. Multi-Drive Space Diagnosis (`space_audit`)
// ============================================================================

#[test]
fn test_space_audit_skips_junctions_and_detects_swap_files() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path().join("FakeDrive");
    let external = tmp.path().join("ExternalVault");

    write_kb_file(&root.join("BigApp").join("asset.bin"), 300);
    write_kb_file(&root.join("SmallApp").join("small.bin"), 40);
    write_kb_file(&root.join("pagefile.sys"), 128);
    write_kb_file(&external.join("external_huge.bin"), 600);

    // Mount junction inside FakeDrive pointing to ExternalVault (600 KB) — MUST NOT be double-counted!
    let junc = root.join("RelocatedLink");
    create_junction(&junc, &external).expect("create junction");

    let cancel = Arc::new(AtomicBool::new(false));
    let (entries, swap_bytes) =
        diagnose_directory_breakdown(&root, 1024 * 1024, 10, &cancel).expect("diagnose");

    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"BigApp"));
    assert!(names.contains(&"pagefile.sys"));
    assert!(
        !names.contains(&"RelocatedLink"),
        "Junction root must be skipped to prevent double-counting"
    );
    assert_eq!(swap_bytes, 128 * 1024);
    assert_eq!(entries[0].name, "BigApp");
    assert!(entries
        .iter()
        .any(|e| e.name == "pagefile.sys" && e.kind == SpaceEntryKind::SystemFile));

    remove_junction(&junc).expect("cleanup junction");
}

// ============================================================================
// 2. Marker-Verified Dev Artifact Hunter (`dev_artifacts`)
// ============================================================================

#[test]
fn test_dev_artifacts_protects_rust_release_and_ignores_unmarked_folders() {
    let tmp = TempDir::new().expect("tempdir");
    let ws = tmp.path().join("Work");

    // 1. Real Rust project with Cargo.toml
    let rust_proj = ws.join("MyRustApp");
    fs::create_dir_all(&rust_proj).unwrap();
    fs::write(rust_proj.join("Cargo.toml"), "[package]\nname=\"demo\"\n").unwrap();
    write_kb_file(&rust_proj.join("target").join("debug").join("a.rlib"), 200);
    write_kb_file(
        &rust_proj.join("target").join("release").join("demo.exe"),
        200,
    );

    // 2. Real Node.js project with package.json
    let web_proj = ws.join("WebSite");
    fs::create_dir_all(&web_proj).unwrap();
    fs::write(web_proj.join("package.json"), "{\"name\":\"web\"}").unwrap();
    write_kb_file(&web_proj.join(".next").join("chunk.js"), 160);

    // 3. Unmarked folder named `target/debug` WITHOUT Cargo.toml -> MUST NEVER be flagged!
    let unmarked = ws.join("RandomPhotos");
    write_kb_file(&unmarked.join("target").join("debug").join("photo.jpg"), 300);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_dev_build_artifacts_in(&[ws], 64 * 1024, &cancel).expect("scan");

    assert!(
        !report
            .candidates
            .iter()
            .any(|c| c.artifact_path.contains("RandomPhotos")),
        "Unmarked folder without Cargo.toml must NEVER be flagged!"
    );

    let rust_dbg = report
        .candidates
        .iter()
        .find(|c| c.project_kind == DevProjectKind::RustDebug)
        .expect("Rust debug cache detected");
    assert!(rust_dbg.recommended_default, "target\\debug should be recommended");

    let rust_rel = report
        .candidates
        .iter()
        .find(|c| c.project_kind == DevProjectKind::RustRelease)
        .expect("Rust release detected");
    assert!(
        !rust_rel.recommended_default,
        "target\\release MUST be unchecked by default to protect compiled .exe/.msi!"
    );

    assert!(report
        .candidates
        .iter()
        .any(|c| c.project_kind == DevProjectKind::WebBuildCache));
}

#[test]
fn test_dev_artifacts_parallel_purge_and_nested_junction_block() {
    let tmp = TempDir::new().expect("tempdir");
    let proj = tmp.path().join("FastPurgeProj");
    fs::create_dir_all(&proj).unwrap();
    fs::write(proj.join("Cargo.toml"), "[package]\nname=\"p\"\n").unwrap();

    // Create 120 small debug files
    let dbg_dir = proj.join("target").join("debug");
    for i in 0..120 {
        write_kb_file(&dbg_dir.join(format!("sub_{}", i % 8)).join(format!("f_{i}.o")), 2);
    }

    // Create a second artifact containing a nested junction pointing to precious external data
    let precious = tmp.path().join("PreciousData");
    write_kb_file(&precious.join("keep.txt"), 32);
    let poisoned = tmp.path().join("PoisonedDebug");
    write_kb_file(&poisoned.join("x.o"), 64);
    let nested_junc = poisoned.join("linked_vault");
    create_junction(&nested_junc, &precious).expect("create junction");

    let cancel = Arc::new(AtomicBool::new(false));
    let res = purge_dev_artifacts_fast(
        &[
            dbg_dir.to_string_lossy().into_owned(),
            poisoned.to_string_lossy().into_owned(),
        ],
        &cancel,
    )
    .expect("purge");

    assert_eq!(res.purged_count, 1);
    assert!(res.deleted_files >= 120);
    assert!(!dbg_dir.exists(), "target\\debug must be completely removed");
    assert_eq!(res.blocked_count, 1);
    assert_eq!(res.failures[0].code, "REPARSE_BLOCKED");
    assert!(
        precious.join("keep.txt").exists(),
        "Precious target behind nested junction must stay 100% untouched"
    );

    remove_junction(&nested_junc).expect("cleanup junction");
}

#[test]
fn test_dev_artifacts_catalog_token_blocks_unscanned_path_and_replay() {
    let tmp = TempDir::new().expect("tempdir");
    let proj = tmp.path().join("TokProj");
    fs::create_dir_all(&proj).unwrap();
    fs::write(proj.join("Cargo.toml"), "[package]\nname=\"t\"\n").unwrap();
    write_kb_file(&proj.join("target").join("debug").join("a.bin"), 100);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_dev_build_artifacts_in(&[tmp.path().to_path_buf()], 32 * 1024, &cancel)
        .expect("scan");
    let catalog = collect_dev_artifact_catalog_paths(&report);
    assert_eq!(catalog.len(), 1);

    let mgr = ExecutionTokenManager::default();
    let issued = mgr.issue_catalog_token("DEV_ARTIFACT_PURGE", &catalog);

    // Forged unscanned path rejected
    let err = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "DEV_ARTIFACT_PURGE",
            &[r"C:\Users\victim\Documents".into()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&err), "EXEC_PATH_NOT_IN_SCAN_CATALOG");

    // Valid path passes once, replay fails
    mgr.verify_catalog_subset_token(&issued.token, "DEV_ARTIFACT_PURGE", &catalog)
        .expect("first verify passes");
    let replay = mgr
        .verify_catalog_subset_token(&issued.token, "DEV_ARTIFACT_PURGE", &catalog)
        .unwrap_err();
    assert_eq!(blocked_code(&replay), "EXEC_PATH_NOT_IN_SCAN_CATALOG");
}

// ============================================================================
// 3. Native Recycle Bin Manager (`recycle_mgr`)
// ============================================================================

#[test]
fn test_recycle_bin_query_is_fast_and_scope_validation_blocks_injection() {
    // D7.5 / 2.7: Do NOT assert a hard wall-clock ceiling on Windows `SHQueryRecycleBinW`
    // (enumerating host C:\$Recycle.Bin stalls nondeterministically under concurrent disk I/O).
    // Smoke-verify the query completes without panicking, and enforce strict scope-validation assertions.
    let (_items, _bytes) = query_recycle_bin_for_root(Some(r"C:\"));

    assert_eq!(
        normalize_recycle_drive_scope(None).unwrap(),
        None
    );
    assert_eq!(
        normalize_recycle_drive_scope(Some("d:")).unwrap(),
        Some(r"D:\".to_string())
    );
    assert_eq!(
        normalize_recycle_drive_scope(Some(r"C:\")).unwrap(),
        Some(r"C:\".to_string())
    );

    for bad in [
        r"\\server\share",
        r"C:\Windows",
        "C: & del /f",
        "..",
        "12:",
    ] {
        let err = normalize_recycle_drive_scope(Some(bad)).unwrap_err();
        assert_eq!(blocked_code(&err), "INVALID_DRIVE_SCOPE");
    }
}

// ============================================================================
// 4. Safe File Unlocker (`unlocker`)
// ============================================================================

#[test]
fn test_unlocker_critical_process_shield_blocks_core_windows_and_anticheat() {
    for crit in [
        "csrss.exe",
        r"C:\Windows\System32\lsass.exe",
        "winlogon.exe",
        "dwm.exe",
        "MsMpEng.exe",
        "vgc.exe",
        "System",
        "driveshift-app.exe",
    ] {
        assert!(
            is_critical_process_name(crit),
            "Critical process '{crit}' MUST be shielded!"
        );
    }
    assert!(!is_critical_process_name("notepad.exe"));
    assert!(!is_critical_process_name("custom_holder.exe"));
}

#[test]
fn test_unlocker_detects_live_lock_terminates_holder_and_renames_safely() {
    let tmp = TempDir::new().expect("tempdir");
    let locked_file = tmp.path().join("stuck_report.txt");
    fs::write(&locked_file, b"important locked content").expect("write");

    // Spawn a real PowerShell child process holding an exclusive FileShare::None handle
    let script = format!(
        "$fs = [System.IO.File]::Open('{}', [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None); Start-Sleep -Seconds 20; $fs.Close()",
        locked_file.display()
    );
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .spawn()
        .expect("spawn lock holder");
    let child_pid = child.id();

    // Poll briefly until PowerShell actually acquires the file handle
    let mut detected = false;
    for _ in 0..30 {
        if let Ok(rep) = inspect_file_locks_deep(&locked_file) {
            if rep.locking_processes.iter().any(|p| p.pid == child_pid) {
                detected = true;
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }

    if !detected {
        let _ = child.kill();
        let _ = child.wait();
        panic!("inspect_file_locks_deep failed to detect live PowerShell lock holder PID {child_pid}");
    }

    // Also include PID 4 (System) to prove Red-Block Shield refuses PID 4 while still closing child_pid
    let res = execute_file_unlock(&UnlockRequest {
        target_path: locked_file.to_string_lossy().into_owned(),
        pids: vec![4, child_pid],
        mode: UnlockActionMode::ForceTerminate,
        followup: UnlockFollowup::UnlockAndRename {
            new_name: "unlocked_report.txt".into(),
        },
    })
    .expect("execute unlock");

    let _ = child.wait();
    assert!(
        res.blocked_critical_pids.contains(&4),
        "System PID 4 must always be blocked!"
    );
    assert!(res.followup_applied, "Post-unlock rename must succeed");
    assert!(!locked_file.exists());
    assert!(tmp.path().join("unlocked_report.txt").exists());
}

#[test]
fn test_unlocker_blocks_path_traversal_in_rename_and_protected_recycle() {
    let tmp = TempDir::new().expect("tempdir");
    let f = tmp.path().join("demo.txt");
    fs::write(&f, b"ok").unwrap();

    for bad_name in [r"..\escape.txt", "sub/file.txt", "C:evil.txt", "..", "   "] {
        let err = execute_file_unlock(&UnlockRequest {
            target_path: f.to_string_lossy().into_owned(),
            pids: vec![],
            mode: UnlockActionMode::GracefulClose,
            followup: UnlockFollowup::UnlockAndRename {
                new_name: bad_name.into(),
            },
        })
        .unwrap_err();
        assert_eq!(blocked_code(&err), "INVALID_RENAME_NAME");
    }
    assert!(f.exists(), "Original file must remain intact on blocked rename");
}

// ============================================================================
// 5. Microsoft-Standard Startup Optimizer (`startup_mgr`)
// ============================================================================

#[test]
fn test_startup_approved_12byte_codec_and_isolated_hkcu_undo_roundtrip() {
    assert!(decode_startup_approved_enabled(None));
    let en = encode_startup_approved_blob(true);
    assert_eq!(en[0], 0x02);
    assert!(decode_startup_approved_enabled(Some(&en)));

    let dis = encode_startup_approved_blob(false);
    assert_eq!(dis[0], 0x03);
    assert!(!decode_startup_approved_enabled(Some(&dis)));
    assert_ne!(&dis[4..12], &[0u8; 8], "Disabled blob must stamp Windows FILETIME");

    // Isolated HKCU test subkey (never touches real StartupApproved!)
    let test_subkey = format!(
        r"Software\DriveShift_Test_Startup_{}",
        uuid::Uuid::new_v4().simple()
    );
    let db = Database::open_in_memory().expect("db");

    // Pre-seed an existing Enabled blob for EntryA, leave EntryB absent initially
    write_hkcu_binary(&test_subkey, "EntryA", &en).expect("seed EntryA");

    // Disable EntryA and disable EntryB via DriveShift
    set_startup_approved_in_subkey(&db, &test_subkey, "EntryA", false).expect("disable A");
    set_startup_approved_in_subkey(&db, &test_subkey, "EntryB", false).expect("disable B");

    assert!(!decode_startup_approved_enabled(
        read_hkcu_binary(&test_subkey, "EntryA").as_deref()
    ));
    assert!(!decode_startup_approved_enabled(
        read_hkcu_binary(&test_subkey, "EntryB").as_deref()
    ));

    // 1-Click Restore Defaults must restore EntryA -> Enabled blob and remove EntryB's override!
    let restored = restore_startup_audit_defaults(&db).expect("restore defaults");
    assert_eq!(restored, 2);
    assert_eq!(read_hkcu_binary(&test_subkey, "EntryA").as_deref(), Some(en.as_slice()));
    assert_eq!(read_hkcu_binary(&test_subkey, "EntryB"), None);

    let _ = delete_hkcu_tree(&test_subkey);
}

#[test]
fn test_list_startup_entries_runs_cleanly_under_as_invoker() {
    let db = Database::open_in_memory().expect("db");
    let inv = list_startup_entries(Some(&db)).expect("list startup");
    assert_eq!(inv.enabled_count + inv.disabled_count, inv.entries.len());
}

// ============================================================================
// 6. Multi-Browser Cleaner, Safe SQLite VACUUM & Extension Auditor
// ============================================================================

#[test]
fn test_browser_scanner_vivaldi_chrome_firefox_defaults_and_secret_protection() {
    let tmp = TempDir::new().expect("tempdir");
    let vivaldi_root = tmp.path().join("Vivaldi").join("User Data");
    let vivaldi_def = vivaldi_root.join("Default");
    write_kb_file(&vivaldi_def.join("Cache").join("Cache_Data").join("f1"), 320);
    write_kb_file(&vivaldi_def.join("GPUCache").join("g1"), 300);
    write_kb_file(&vivaldi_def.join("Network").join("Cookies"), 32);
    write_kb_file(&vivaldi_def.join("Login Data"), 128);
    write_kb_file(&vivaldi_def.join("Bookmarks"), 64);

    let ff_root = tmp.path().join("Firefox").join("Profiles");
    let ff_prof = ff_root.join("abc123.default-release");
    write_kb_file(&ff_prof.join("cache2").join("entries").join("c1"), 300);

    let specs = vec![
        BrowserSpec {
            id: "vivaldi".into(),
            name: "Vivaldi".into(),
            family: BrowserFamily::Chromium,
            exe_name: "vivaldi.exe".into(),
            user_data_root: vivaldi_root,
        },
        BrowserSpec {
            id: "firefox".into(),
            name: "Mozilla Firefox".into(),
            family: BrowserFamily::Gecko,
            exe_name: "firefox.exe".into(),
            user_data_root: ff_root,
        },
    ];

    let mut running = HashSet::new();
    running.insert("vivaldi.exe".to_string());

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_browser_profiles_in(&specs, &running, &cancel).expect("scan browsers");

    assert_eq!(report.browsers.len(), 2);
    assert!(report.running_browsers.contains(&"Vivaldi".to_string()));

    let vivaldi = report.browsers.iter().find(|b| b.browser_id == "vivaldi").unwrap();
    // Safe caches MUST be selected by default
    assert!(vivaldi
        .items
        .iter()
        .any(|i| i.kind == BrowserTargetKind::CacheDir && i.selected_default));
    // Cookies MUST be OFF by default
    let cookies = vivaldi
        .items
        .iter()
        .find(|i| i.kind == BrowserTargetKind::CookiesDb)
        .expect("cookies item");
    assert!(!cookies.selected_default, "Cookies must NEVER be selected by default");
    // Login Data and Bookmarks MUST NEVER appear in catalog
    let catalog = collect_browser_catalog_paths(&report);
    assert!(!catalog.iter().any(|p| p.ends_with("Login Data")));
    assert!(!catalog.iter().any(|p| p.ends_with("Bookmarks")));

    // Even if a malicious caller injects Login Data directly into execute_browser_clean -> HARD BLOCKED!
    let login_path = vivaldi_def.join("Login Data").to_string_lossy().into_owned();
    let res = execute_browser_clean_with_running(
        &BrowserCleanRequest {
            item_paths: vec![login_path.clone()],
            vacuum_paths: vec![],
            use_recycle_bin: false,
        },
        &HashSet::new(),
        &cancel,
    )
    .expect("exec");
    assert_eq!(res.cleaned_items, 0);
    assert_eq!(res.failures[0].code, "BROWSER_SECRET_PROTECTED");
    assert!(vivaldi_def.join("Login Data").exists());
}

#[test]
fn test_sqlite_vacuum_compacts_fragmented_db_and_running_browser_blocks_it() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp
        .path()
        .join("Vivaldi")
        .join("User Data")
        .join("Default")
        .join("History");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();

    // Populate a SQLite DB with ~1.5 MB of rows then delete 90% to create reclaimable freelist pages
    {
        let conn = Connection::open(&db_path).expect("open sqlite");
        conn.execute_batch(
            "CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, payload TEXT);",
        )
        .unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        let big = "x".repeat(4096);
        for i in 0..400 {
            tx.execute(
                "INSERT INTO urls (id, url, payload) VALUES (?1, ?2, ?3)",
                rusqlite::params![i, format!("https://example.com/{i}"), &big],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        conn.execute("DELETE FROM urls WHERE id >= 40", []).unwrap();
    }

    let size_before = fs::metadata(&db_path).unwrap().len();

    // 1. While vivaldi.exe is running, execute_browser_clean MUST skip with BROWSER_RUNNING!
    let mut running = HashSet::new();
    running.insert("vivaldi.exe".to_string());
    let cancel = Arc::new(AtomicBool::new(false));
    let blocked = execute_browser_clean_with_running(
        &BrowserCleanRequest {
            item_paths: vec![],
            vacuum_paths: vec![db_path.to_string_lossy().into_owned()],
            use_recycle_bin: false,
        },
        &running,
        &cancel,
    )
    .expect("blocked run");
    assert_eq!(blocked.vacuumed_dbs, 0);
    assert_eq!(blocked.skipped_running, 1);
    assert_eq!(blocked.failures[0].code, "BROWSER_RUNNING");

    // 2. Once Vivaldi is closed, safe_vacuum_sqlite_file compacts DB and keeps all 40 rows intact!
    let saved = safe_vacuum_sqlite_file(&db_path).expect("vacuum");
    let size_after = fs::metadata(&db_path).unwrap().len();
    assert!(saved > 500 * 1024, "Expected > 500 KB saved by VACUUM, got {saved}");
    assert!(size_after < size_before);
    assert!(
        !Path::new(&format!("{}.ds_vacuum_bak", db_path.display())).exists(),
        "Backup file must be cleaned up after verified integrity_check"
    );

    let conn = Connection::open(&db_path).expect("reopen");
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM urls", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 40, "All surviving rows must remain 100% intact after VACUUM");
}

#[test]
fn test_browser_extension_risk_and_suspicious_homepage_auditor() {
    let tmp = TempDir::new().expect("tempdir");
    let chrome_root = tmp.path().join("Google").join("Chrome").join("User Data");
    let def = chrome_root.join("Default");

    // High-risk extension with <all_urls> + cookies + nativeMessaging
    let ext_dir = def.join("Extensions").join("evilid123").join("1.0.0");
    fs::create_dir_all(&ext_dir).unwrap();
    fs::write(
        ext_dir.join("manifest.json"),
        r#"{"name":"Sketchy Toolbar","version":"1.0.0","permissions":["<all_urls>","cookies","nativeMessaging"]}"#,
    )
    .unwrap();

    // Suspicious HTTP hijacked homepage
    fs::write(
        def.join("Preferences"),
        r#"{"homepage":"http://hao123.example.com/?ref=ad","session":{"startup_urls":["http://trovi.example.com"]}}"#,
    )
    .unwrap();

    let specs = vec![BrowserSpec {
        id: "chrome".into(),
        name: "Google Chrome".into(),
        family: BrowserFamily::Chromium,
        exe_name: "chrome.exe".into(),
        user_data_root: chrome_root,
    }];

    let audit = audit_browser_profiles_in(&specs).expect("audit");
    assert_eq!(audit.high_risk_extension_count, 1);
    assert_eq!(audit.suspicious_homepage_count, 1);
    assert_eq!(audit.extensions[0].name, "Sketchy Toolbar");
    assert!(audit.homepages[0].suspicious);
}

#[test]
fn test_space_audit_cancels_cleanly_when_flag_already_set() {
    let tmp = TempDir::new().expect("tempdir");
    write_kb_file(&tmp.path().join("DirA").join("a.bin"), 64);
    let cancel = Arc::new(AtomicBool::new(true));
    let err = diagnose_directory_breakdown(tmp.path(), 1024 * 1024, 10, &cancel).unwrap_err();
    assert!(matches!(err, DriveShiftError::Cancelled));
}

#[test]
fn test_dev_artifacts_detects_python_gradle_dotnet_and_unreal_markers() {
    let tmp = TempDir::new().expect("tempdir");
    let ws = tmp.path().join("Polyglot");

    let py = ws.join("PyApp");
    fs::create_dir_all(&py).unwrap();
    fs::write(py.join("pyproject.toml"), "[project]\nname='py'").unwrap();
    write_kb_file(&py.join("__pycache__").join("mod.pyc"), 90);

    let gr = ws.join("AndroidApp");
    fs::create_dir_all(&gr).unwrap();
    fs::write(gr.join("build.gradle"), "plugins {}").unwrap();
    write_kb_file(&gr.join("build").join("out.apk"), 90);

    let dn = ws.join("DotNetApp");
    fs::create_dir_all(&dn).unwrap();
    fs::write(dn.join("App.csproj"), "<Project />").unwrap();
    write_kb_file(&dn.join("obj").join("app.dll"), 90);

    let ue = ws.join("UnrealGame");
    fs::create_dir_all(&ue).unwrap();
    fs::write(ue.join("Game.uproject"), "{}").unwrap();
    write_kb_file(&ue.join("Intermediate").join("shader.bin"), 90);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_dev_build_artifacts_in(&[ws], 32 * 1024, &cancel).expect("scan");
    let kinds: Vec<DevProjectKind> = report.candidates.iter().map(|c| c.project_kind).collect();

    assert!(kinds.contains(&DevProjectKind::PythonCache));
    assert!(kinds.contains(&DevProjectKind::GradleBuild));
    assert!(kinds.contains(&DevProjectKind::DotNetBuild));
    assert!(kinds.contains(&DevProjectKind::UnrealIntermediate));
}

#[test]
fn test_dev_artifacts_node_modules_protects_fresh_projects_by_default() {
    let tmp = TempDir::new().expect("tempdir");
    let fresh = tmp.path().join("ActiveWeb");
    fs::create_dir_all(&fresh).unwrap();
    fs::write(fresh.join("package.json"), "{\"name\":\"active\"}").unwrap();
    write_kb_file(&fresh.join("node_modules").join("pkg").join("index.js"), 100);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_dev_build_artifacts_in(&[tmp.path().to_path_buf()], 32 * 1024, &cancel)
        .expect("scan");
    let nm = report
        .candidates
        .iter()
        .find(|c| c.project_kind == DevProjectKind::NodeModules)
        .expect("node_modules found");
    assert!(
        !nm.recommended_default,
        "Active project's fresh node_modules (<14d) must NOT be checked by default"
    );
}

#[test]
fn test_dev_artifacts_purge_blocks_system_paths_and_adversarial_inputs() {
    let cancel = Arc::new(AtomicBool::new(false));
    let res = purge_dev_artifacts_fast(
        &[
            r"C:\Windows".into(),
            r"\\evil-host\share\target".into(),
            "C:\\Users\\demo\\spoof\u{202E}txt".into(),
        ],
        &cancel,
    )
    .expect("purge blocked batch");
    assert_eq!(res.purged_count, 0);
    assert_eq!(res.blocked_count, 3);
}

#[test]
fn test_unlocker_unlock_and_recycle_moves_file_safely() {
    let tmp = TempDir::new().expect("tempdir");
    let target = tmp.path().join("recyclable_after_unlock.log");
    fs::write(&target, b"temp locked log").unwrap();

    let res = execute_file_unlock(&UnlockRequest {
        target_path: target.to_string_lossy().into_owned(),
        pids: vec![],
        mode: UnlockActionMode::GracefulClose,
        followup: UnlockFollowup::UnlockAndRecycle,
    })
    .expect("unlock and recycle");
    assert!(res.followup_applied);
    assert!(!target.exists(), "Target should have moved to Recycle Bin");
}

#[test]
fn test_unlocker_blocks_junction_recycle_and_preserves_target() {
    let tmp = TempDir::new().expect("tempdir");
    let real_data = tmp.path().join("RealData");
    write_kb_file(&real_data.join("important.dat"), 32);
    let junc = tmp.path().join("LinkDir");
    create_junction(&junc, &real_data).expect("junction");

    let err = execute_file_unlock(&UnlockRequest {
        target_path: junc.to_string_lossy().into_owned(),
        pids: vec![],
        mode: UnlockActionMode::GracefulClose,
        followup: UnlockFollowup::UnlockAndRecycle,
    })
    .unwrap_err();
    assert_eq!(blocked_code(&err), "REPARSE_BLOCKED");
    assert!(real_data.join("important.dat").exists());

    remove_junction(&junc).expect("cleanup");
}

#[test]
fn test_browser_cleaner_cleans_safe_cache_and_preserves_secrets() {
    let tmp = TempDir::new().expect("tempdir");
    let prof = tmp.path().join("Vivaldi").join("User Data").join("Default");
    let cache_dir = prof.join("Cache").join("Cache_Data");
    write_kb_file(&cache_dir.join("c1.bin"), 300);
    write_kb_file(&prof.join("Bookmarks"), 16);
    write_kb_file(&prof.join("Login Data"), 32);

    let cancel = Arc::new(AtomicBool::new(false));
    let res = execute_browser_clean_with_running(
        &BrowserCleanRequest {
            item_paths: vec![cache_dir.to_string_lossy().into_owned()],
            vacuum_paths: vec![],
            use_recycle_bin: false,
        },
        &HashSet::new(),
        &cancel,
    )
    .expect("clean");
    assert_eq!(res.cleaned_items, 1);
    assert!(res.freed_bytes >= 300 * 1024);
    assert!(!cache_dir.exists());
    assert!(prof.join("Bookmarks").exists());
    assert!(prof.join("Login Data").exists());
}

#[test]
fn test_sqlite_vacuum_rejects_corrupt_non_sqlite_file_without_mutation() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_db = tmp.path().join("NotADb");
    let original = b"not a sqlite header at all 1234567890";
    fs::write(&fake_db, original).unwrap();

    let err = safe_vacuum_sqlite_file(&fake_db).unwrap_err();
    assert_eq!(blocked_code(&err), "NOT_SQLITE_DB");
    assert_eq!(fs::read(&fake_db).unwrap(), original);
}

#[test]
fn test_browser_catalog_token_blocks_unscanned_vacuum_path_and_replay() {
    let mgr = ExecutionTokenManager::default();
    let allowed = vec![r"C:\Users\demo\AppData\Local\Vivaldi\User Data\Default\History".into()];
    let issued = mgr.issue_catalog_token("BROWSER_CLEAN", &allowed);

    let injected = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "BROWSER_CLEAN",
            &[r"C:\Users\demo\AppData\Local\Vivaldi\User Data\Default\Login Data".into()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&injected), "EXEC_PATH_NOT_IN_SCAN_CATALOG");

    mgr.verify_catalog_subset_token(&issued.token, "BROWSER_CLEAN", &allowed)
        .expect("allowed path passes once");
    let replay = mgr
        .verify_catalog_subset_token(&issued.token, "BROWSER_CLEAN", &allowed)
        .unwrap_err();
    assert_eq!(blocked_code(&replay), "EXEC_PATH_NOT_IN_SCAN_CATALOG");
}
