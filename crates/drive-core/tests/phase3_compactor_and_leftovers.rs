//! Phase 3 Gate Tests:
//! - Real Win32 NTFS WOF Transparent Compression (`LZX` / `XPRESS8K` / `XPRESS16K`) + Decompression
//! - BLAKE3 bit-for-bit content invariance before/after compress & decompress
//! - Incompressible extension filtering, locked-file resilience, OS/Anti-Cheat/Junction/BiDi/UNC blocks
//! - Orphaned App Leftover Hunter (Registry/Process cross-ref, staleness window, vendor allowlist,
//!   nested junction guard, 100% Recycle Bin routing)
//! - Signed `LEFTOVER_RECYCLE` & `WOF_COMPRESS` IPC tokens + Autopilot Goal Solver v4 execution

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use drive_core::compactor::{
    compress_folder_in_place, decompress_folder_in_place, get_on_disk_file_size,
    inspect_compression_candidate, CompressionAlgorithm,
};
use drive_core::db::Database;
use drive_core::engine::TransferControl;
use drive_core::error::DriveShiftError;
use drive_core::leftovers::{
    build_installed_app_tokens, collect_leftover_catalog_paths, insert_tokens,
    is_allowlisted_vendor_or_os_folder, recycle_leftover_folders, scan_orphaned_leftovers_in,
    LeftoverConfidence,
};
use drive_core::security::ExecutionTokenManager;
use drive_core::solver::{
    execute_autopilot_plan_with_options, AutopilotPlan, AutopilotPlanStep, PlanExecutionOptions,
    PlanStepKind, SolveStrategy,
};
use drive_core::win_api::extended_path::normalize_for_compare;
use drive_core::win_api::junction::{create_junction, remove_junction};
use tempfile::TempDir;
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::SetFileTime;

fn blocked_code(err: &DriveShiftError) -> &str {
    match err {
        DriveShiftError::Blocked { code, .. } => code.as_str(),
        _ => err.code(),
    }
}

fn hash_file(path: &Path) -> String {
    let mut f = File::open(path).expect("open file for blake3");
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).expect("read file");
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    hasher.finalize().to_hex().to_string()
}

/// Generates a deterministic, highly compressible multi-KB text/asset buffer (simulating shaders/JSON/logs).
fn write_compressible_asset(path: &Path, size_kb: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    let mut f = File::create(path).expect("create asset");
    let line = b"{\"shader\":\"pbr_metal_rough\",\"lod\":0,\"mesh\":\"hero_armor_diffuse\",\"flags\":[\"CAST_SHADOW\",\"STATIC_BATCH\"]}\n";
    let target_bytes = size_kb * 1024;
    let mut written = 0usize;
    while written < target_bytes {
        f.write_all(line).expect("write asset");
        written += line.len();
    }
    f.flush().expect("flush asset");
}

/// Backdates a file or directory's LastWriteTime by `days_ago` using Win32 `SetFileTime`.
fn backdate_path(path: &Path, days_ago: u64) {
    let target_time = SystemTime::now()
        .checked_sub(Duration::from_secs(days_ago * 86_400))
        .unwrap_or(UNIX_EPOCH);
    let unix_secs = target_time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Windows FILETIME epoch starts at 1601-01-01 (11_644_473_600 seconds before 1970-01-01), in 100ns ticks.
    let ticks: u64 = (unix_secs + 11_644_473_600) * 10_000_000;
    let ft = FILETIME {
        dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };

    const FILE_FLAG_BACKUP_SEMANTICS_U32: u32 = 0x0200_0000;
    const FILE_WRITE_ATTRIBUTES_U32: u32 = 0x0100;

    let f = OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES_U32)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS_U32)
        .open(path)
        .expect("open path for SetFileTime");
    let handle = HANDLE(f.as_raw_handle() as *mut _);
    unsafe {
        SetFileTime(handle, None, None, Some(&ft)).expect("SetFileTime failed");
    }
}

/// Backdates every file & nested dir inside `dir` (bottom-up so dir mtime isn't bumped by children).
fn backdate_tree(dir: &Path, days_ago: u64) {
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                backdate_tree(&p, days_ago);
            } else {
                backdate_path(&p, days_ago);
            }
        }
    }
    backdate_path(dir, days_ago);
}

#[test]
fn test_wof_lzx_real_compress_and_decompress_roundtrip_blake3() {
    let tmp = TempDir::new().expect("tempdir");
    let f1 = tmp.path().join("shaders").join("world_pbr.json");
    let f2 = tmp.path().join("assets").join("dialogue_vi.xml");
    write_compressible_asset(&f1, 1024); // 1 MB
    write_compressible_asset(&f2, 1024); // 1 MB

    let h1_before = hash_file(&f1);
    let h2_before = hash_file(&f2);
    let cancel = Arc::new(AtomicBool::new(false));

    let insp = inspect_compression_candidate(tmp.path(), &cancel).expect("inspect");
    assert!(insp.supports_wof_ntfs, "Test workspace must be on NTFS");
    assert_eq!(insp.total_files, 2);
    assert_eq!(insp.eligible_files, 2);
    assert!(insp.logical_bytes >= 2 * 1024 * 1024);
    assert!(insp.estimated_additional_savings_bytes > 500 * 1024);

    let res = compress_folder_in_place(tmp.path(), CompressionAlgorithm::Lzx, true, &cancel)
        .expect("compress LZX");
    assert_eq!(res.compressed_files, 2);
    assert_eq!(res.blake3_verified_files, 2);
    assert_eq!(res.failed_files, 0);
    assert!(
        res.on_disk_bytes_after < res.on_disk_bytes_before,
        "LZX must physically shrink on-disk bytes ({} -> {})",
        res.on_disk_bytes_before,
        res.on_disk_bytes_after
    );
    assert!(
        res.bytes_saved > 1024 * 1024,
        "Expected > 1 MB real NTFS savings on 2 MB repetitive text, got {} bytes",
        res.bytes_saved
    );
    assert_eq!(hash_file(&f1), h1_before, "BLAKE3 must match 100% after LZX");
    assert_eq!(hash_file(&f2), h2_before, "BLAKE3 must match 100% after LZX");

    // Re-inspecting after compression must see both WOF files and report real already_saved_bytes!
    let insp_after = inspect_compression_candidate(tmp.path(), &cancel).expect("re-inspect");
    assert_eq!(insp_after.total_files, 2);
    assert!(
        insp_after.already_saved_bytes > 1024 * 1024,
        "Expected re-inspection to report > 1 MB already saved, got {}",
        insp_after.already_saved_bytes
    );

    // 1-click decompress back to raw NTFS storage
    let decomp = decompress_folder_in_place(tmp.path(), &cancel).expect("decompress");
    assert_eq!(decomp.decompressed_files, 2);
    assert_eq!(decomp.skipped_locked, 0);
    assert!(
        decomp.on_disk_bytes_after > decomp.on_disk_bytes_before,
        "Decompression must restore raw on-disk allocation"
    );
    assert_eq!(
        hash_file(&f1),
        h1_before,
        "BLAKE3 must match 100% after decompress"
    );
    assert_eq!(
        hash_file(&f2),
        h2_before,
        "BLAKE3 must match 100% after decompress"
    );
}

#[test]
fn test_wof_xpress8k_and_xpress16k_real_compression() {
    let cancel = Arc::new(AtomicBool::new(false));
    for algo in [CompressionAlgorithm::Xpress8k, CompressionAlgorithm::Xpress16k] {
        let tmp = TempDir::new().expect("tempdir");
        let asset = tmp.path().join("sdk_headers.hpp");
        write_compressible_asset(&asset, 768);
        let before_hash = hash_file(&asset);

        let res = compress_folder_in_place(tmp.path(), algo, true, &cancel).expect("compress");
        assert_eq!(res.compressed_files, 1, "Failed for {algo:?}");
        assert_eq!(res.blake3_verified_files, 1);
        assert!(res.bytes_saved > 256 * 1024, "Expected real savings for {algo:?}");
        assert_eq!(hash_file(&asset), before_hash);
    }
}

#[test]
fn test_wof_skips_incompressible_extensions_and_tiny_files() {
    let tmp = TempDir::new().expect("tempdir");
    // 1 eligible compressible file
    write_compressible_asset(&tmp.path().join("trace.log"), 512);
    // 6 files that must be skipped automatically (media/archive/active-db/tiny)
    for name in [
        "clip.mp4",
        "photo.jpg",
        "archive.zip",
        "state.sqlite",
        "disk.vhdx",
    ] {
        write_compressible_asset(&tmp.path().join(name), 128);
    }
    fs::write(tmp.path().join("tiny.txt"), b"hello world").expect("write tiny");

    let cancel = Arc::new(AtomicBool::new(false));
    let res = compress_folder_in_place(tmp.path(), CompressionAlgorithm::Xpress8k, true, &cancel)
        .expect("compress");

    assert_eq!(res.compressed_files, 1);
    assert_eq!(res.skipped_incompressible, 6);
    assert_eq!(res.failed_files, 0);
}

#[test]
fn test_wof_gracefully_skips_exclusively_locked_file() {
    let tmp = TempDir::new().expect("tempdir");
    let unlocked = tmp.path().join("unlocked.json");
    let locked = tmp.path().join("locked_active.json");
    write_compressible_asset(&unlocked, 512);
    write_compressible_asset(&locked, 512);

    // Hold an exclusive lock (share_mode = 0) on `locked`
    let _lock_guard = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&locked)
        .expect("open exclusive lock");

    let cancel = Arc::new(AtomicBool::new(false));
    let res = compress_folder_in_place(tmp.path(), CompressionAlgorithm::Xpress8k, false, &cancel)
        .expect("compress with locked file");

    assert_eq!(res.compressed_files, 1);
    assert_eq!(res.skipped_locked, 1);
    assert_eq!(res.failed_files, 0);
}

#[test]
fn test_wof_blocks_protected_os_anticheat_junction_bidi_unc() {
    let tmp = TempDir::new().expect("tempdir");
    let cancel = Arc::new(AtomicBool::new(false));

    // 1. Windows OS directory
    let err = inspect_compression_candidate(Path::new(r"C:\Windows"), &cancel).unwrap_err();
    assert_eq!(blocked_code(&err), "COMPACTOR_PROTECTED_PATH");

    // 2. Riot Vanguard Anti-Cheat directory
    let vanguard = tmp.path().join("Riot Vanguard");
    fs::create_dir_all(&vanguard).unwrap();
    let err = compress_folder_in_place(&vanguard, CompressionAlgorithm::Lzx, false, &cancel)
        .unwrap_err();
    assert_eq!(blocked_code(&err), "COMPACTOR_PROTECTED_PATH");

    // 3. .git directory
    let git_dir = tmp.path().join(".git");
    fs::create_dir_all(&git_dir).unwrap();
    let err = compress_folder_in_place(&git_dir, CompressionAlgorithm::Lzx, false, &cancel)
        .unwrap_err();
    assert_eq!(blocked_code(&err), "COMPACTOR_PROTECTED_PATH");

    // 4. NTFS Junction root
    let real_target = tmp.path().join("real_target");
    fs::create_dir_all(&real_target).unwrap();
    let junc = tmp.path().join("link_dir");
    create_junction(&junc, &real_target).expect("create junction");
    let err = compress_folder_in_place(&junc, CompressionAlgorithm::Lzx, false, &cancel)
        .unwrap_err();
    assert_eq!(blocked_code(&err), "COMPACTOR_REPARSE_BLOCKED");
    remove_junction(&junc).expect("cleanup junction");

    // 5. BiDi RLO spoofing path
    let bidi = Path::new("C:\\Users\\demo\\file\u{202E}gpj.exe");
    let err = inspect_compression_candidate(bidi, &cancel).unwrap_err();
    assert_eq!(blocked_code(&err), "PATH_BIDI_SPOOF");

    // 6. UNC network share
    let unc = Path::new(r"\\attacker-server\share\loot");
    let err = inspect_compression_candidate(unc, &cancel).unwrap_err();
    assert_eq!(blocked_code(&err), "PATH_UNC_BLOCKED");
}

#[test]
fn test_wof_decompress_on_uncompressed_folder_is_noop() {
    let tmp = TempDir::new().expect("tempdir");
    write_compressible_asset(&tmp.path().join("plain.txt"), 128);
    let cancel = Arc::new(AtomicBool::new(false));
    let res = decompress_folder_in_place(tmp.path(), &cancel).expect("decompress plain");
    assert_eq!(res.decompressed_files, 0);
    assert_eq!(res.skipped_locked, 0);
}

#[test]
fn test_wof_cancellation_flag_aborts_cleanly() {
    let tmp = TempDir::new().expect("tempdir");
    write_compressible_asset(&tmp.path().join("a.txt"), 128);
    let cancel = Arc::new(AtomicBool::new(true));
    assert!(matches!(
        inspect_compression_candidate(tmp.path(), &cancel),
        Err(DriveShiftError::Cancelled)
    ));
    assert!(matches!(
        compress_folder_in_place(tmp.path(), CompressionAlgorithm::Lzx, false, &cancel),
        Err(DriveShiftError::Cancelled)
    ));
}

#[test]
fn test_leftover_flags_stale_unmatched_high_and_medium_confidence() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_local = tmp.path().join("Local");
    let ancient = fake_local.join("AncientUninstalledApp");
    let medium = fake_local.join("OldTrialTool");
    write_compressible_asset(&ancient.join("cache.dat"), 200);
    write_compressible_asset(&medium.join("temp.dat"), 300);

    backdate_tree(&ancient, 45);
    backdate_tree(&medium, 20);

    let installed = HashSet::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_orphaned_leftovers_in(
        &[("AppData\\Local".into(), fake_local)],
        &installed,
        64 * 1024,
        14,
        &cancel,
    )
    .expect("scan leftovers");

    assert_eq!(report.candidates.len(), 2);
    // High confidence (>= 30 days) sorted before Medium (14..29 days)
    assert_eq!(report.candidates[0].name, "AncientUninstalledApp");
    assert_eq!(report.candidates[0].confidence, LeftoverConfidence::High);
    assert!(report.candidates[0].stale_days >= 44);

    assert_eq!(report.candidates[1].name, "OldTrialTool");
    assert_eq!(report.candidates[1].confidence, LeftoverConfidence::Medium);
    assert!((19..=21).contains(&report.candidates[1].stale_days));
}

#[test]
fn test_leftover_never_flags_installed_app_tokens() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_local = tmp.path().join("Local");
    let notion = fake_local.join("Notion");
    let obsidian = fake_local.join("ObsidianNotes");
    let orphan = fake_local.join("RemovedPhotoEditor2021");

    for dir in [&notion, &obsidian, &orphan] {
        write_compressible_asset(&dir.join("data.bin"), 128);
        backdate_tree(dir, 90);
    }

    let mut installed = HashSet::new();
    insert_tokens(&mut installed, "Notion Desktop");
    insert_tokens(&mut installed, "Obsidian");

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_orphaned_leftovers_in(
        &[("AppData\\Local".into(), fake_local)],
        &installed,
        64 * 1024,
        14,
        &cancel,
    )
    .expect("scan");

    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].name, "RemovedPhotoEditor2021");
}

#[test]
fn test_leftover_never_flags_recent_folders_or_recently_touched_child() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_local = tmp.path().join("Local");

    // Case 1: Freshly created portable app (0 days old)
    let fresh = fake_local.join("FreshPortableTool");
    write_compressible_asset(&fresh.join("app.dat"), 128);

    // Case 2: Old parent dir (60 days), but ONE child file was modified today
    let partially_active = fake_local.join("ActiveToolWithOldDir");
    write_compressible_asset(&partially_active.join("old.dat"), 128);
    backdate_tree(&partially_active, 60);
    write_compressible_asset(&partially_active.join("today_state.dat"), 16);

    let installed = HashSet::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_orphaned_leftovers_in(
        &[("AppData\\Local".into(), fake_local)],
        &installed,
        64 * 1024,
        14,
        &cancel,
    )
    .expect("scan");

    assert!(
        report.candidates.is_empty(),
        "Recently touched folders must never be flagged: {:?}",
        report.candidates
    );
}

#[test]
fn test_leftover_never_flags_or_recycles_allowlisted_vendors_and_os_folders() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_local = tmp.path().join("Local");
    let protected_names = [
        "Microsoft",
        "Google",
        "NVIDIA",
        "DriveShift",
        "Riot Vanguard",
        "Steam",
        "Discord",
        "Zalo",
        "CapCut",
        "Ollama",
        "Antigravity",
    ];
    let mut created_paths = Vec::new();
    for name in protected_names {
        assert!(
            is_allowlisted_vendor_or_os_folder(name),
            "'{name}' must be allowlisted"
        );
        let d = fake_local.join(name);
        write_compressible_asset(&d.join("data.bin"), 128);
        backdate_tree(&d, 120);
        created_paths.push(d.to_string_lossy().into_owned());
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_orphaned_leftovers_in(
        &[("AppData\\Local".into(), fake_local)],
        &HashSet::new(),
        64 * 1024,
        14,
        &cancel,
    )
    .expect("scan");
    assert!(report.candidates.is_empty());

    // Direct call to recycle_leftover_folders must also block every single allowlisted folder
    let cleanup = recycle_leftover_folders(&created_paths).expect("cleanup");
    assert_eq!(cleanup.recycled_count, 0);
    assert_eq!(cleanup.blocked_count, protected_names.len());
    for p in &created_paths {
        assert!(Path::new(p).exists(), "Protected folder {p} must remain intact");
    }
}

#[test]
fn test_leftover_never_flags_or_recycles_folder_with_nested_junction() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_local = tmp.path().join("Local");
    let precious = tmp.path().join("PreciousExternalVault");
    write_compressible_asset(&precious.join("secret.txt"), 64);

    let orphan_with_link = fake_local.join("LegacyAppWithJunction");
    write_compressible_asset(&orphan_with_link.join("blob.dat"), 128);
    let nested_link = orphan_with_link.join("data_link");
    create_junction(&nested_link, &precious).expect("create nested junction");
    backdate_tree(&orphan_with_link, 90);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_orphaned_leftovers_in(
        &[("AppData\\Local".into(), fake_local)],
        &HashSet::new(),
        64 * 1024,
        14,
        &cancel,
    )
    .expect("scan");
    assert!(
        report.candidates.is_empty(),
        "Folder with nested NTFS Junction must never be flagged"
    );

    let res = recycle_leftover_folders(&[orphan_with_link.to_string_lossy().into_owned()])
        .expect("recycle attempt");
    assert_eq!(res.recycled_count, 0);
    assert_eq!(res.blocked_count, 1);
    assert_eq!(res.failures[0].code, "REPARSE_BLOCKED");
    assert!(precious.join("secret.txt").exists());

    remove_junction(&nested_link).expect("cleanup junction");
}

#[test]
fn test_leftover_recycle_moves_orphan_safely_and_blocks_adversarial_paths() {
    let tmp = TempDir::new().expect("tempdir");
    let orphan = tmp.path().join("StaleLegacySuite99");
    write_compressible_asset(&orphan.join("payload.bin"), 128);
    let orphan_str = orphan.to_string_lossy().into_owned();

    let paths = vec![
        orphan_str,
        "C:\\Users\\demo\\spoof\u{202E}txt.exe".to_string(),
        r"\\evil-host\share\leftover".to_string(),
        r"C:\Windows".to_string(),
    ];
    let res = recycle_leftover_folders(&paths).expect("recycle batch");

    assert_eq!(res.recycled_count, 1);
    assert!(res.cleaned_bytes >= 128 * 1024);
    assert_eq!(res.blocked_count, 3);
    assert!(!orphan.exists(), "Orphan folder should be moved to Recycle Bin");
}

#[test]
fn test_build_installed_app_tokens_reads_real_windows_registry_and_processes() {
    let tokens = build_installed_app_tokens();
    assert!(
        tokens.len() >= 20,
        "Expected >= 20 real installed software/process signatures on Windows, got {}",
        tokens.len()
    );
}

#[test]
fn test_signed_leftover_catalog_token_blocks_unscanned_and_replay() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_local = tmp.path().join("Local");
    let a = fake_local.join("OrphanAlpha");
    let b = fake_local.join("OrphanBeta");
    write_compressible_asset(&a.join("a.bin"), 96);
    write_compressible_asset(&b.join("b.bin"), 96);
    backdate_tree(&a, 40);
    backdate_tree(&b, 40);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_orphaned_leftovers_in(
        &[("AppData\\Local".into(), fake_local)],
        &HashSet::new(),
        64 * 1024,
        14,
        &cancel,
    )
    .expect("scan");
    let catalog = collect_leftover_catalog_paths(&report);
    assert_eq!(catalog.len(), 2);

    let mgr = ExecutionTokenManager::default();
    let issued = mgr.issue_catalog_token("LEFTOVER_RECYCLE", &catalog);

    // Valid subset [a] passes
    let a_str = a.to_string_lossy().into_owned();
    mgr.verify_catalog_subset_token(
        &issued.token,
        "LEFTOVER_RECYCLE",
        std::slice::from_ref(&a_str),
    )
    .expect("valid subset must pass");

    // Replaying already-consumed [a] fails
    let err = mgr
        .verify_catalog_subset_token(&issued.token, "LEFTOVER_RECYCLE", &[a_str])
        .unwrap_err();
    assert_eq!(blocked_code(&err), "EXEC_PATH_NOT_IN_SCAN_CATALOG");

    // Injecting unscanned victim path fails
    let err = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "LEFTOVER_RECYCLE",
            &[r"C:\Users\victim\Documents".into()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&err), "EXEC_PATH_NOT_IN_SCAN_CATALOG");
}

#[test]
fn test_signed_wof_compress_action_token_blocks_tampered_path_and_replay() {
    let mgr = ExecutionTokenManager::default();
    let folder_a = normalize_for_compare(Path::new(r"D:\Temp\GameAssets"));
    let folder_b = normalize_for_compare(Path::new(r"C:\Windows\System32"));

    let issued = mgr.issue_action_token("WOF_COMPRESS", std::slice::from_ref(&folder_a));

    // Tampered path must fail and consume/reject token
    let err = mgr
        .verify_and_consume_action_token(&issued.token, "WOF_COMPRESS", &[folder_b])
        .unwrap_err();
    assert_eq!(blocked_code(&err), "EXEC_TOKEN_TAMPERED");

    // Re-issue and verify valid path once, then block immediate replay
    let issued2 = mgr.issue_action_token("WOF_COMPRESS", std::slice::from_ref(&folder_a));
    mgr.verify_and_consume_action_token(
        &issued2.token,
        "WOF_COMPRESS",
        std::slice::from_ref(&folder_a),
    )
    .expect("valid single-use token must pass");
    let err = mgr
        .verify_and_consume_action_token(&issued2.token, "WOF_COMPRESS", &[folder_a])
        .unwrap_err();
    assert_eq!(blocked_code(&err), "EXEC_TOKEN_REPLAY_OR_UNKNOWN");
}

#[test]
fn test_solver_executes_clean_leftover_and_compress_lzx_plan_end_to_end() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open(tmp.path().join("state.db")).expect("open temp db");

    let orphan_dir = tmp.path().join("ObsoleteAppLeftover");
    write_compressible_asset(&orphan_dir.join("old_cache.bin"), 128);

    let comp_dir = tmp.path().join("HeavySdkAssets");
    let asset_file = comp_dir.join("shader_bundle.json");
    write_compressible_asset(&asset_file, 1024);
    let asset_hash_before = hash_file(&asset_file);
    let logical_size = fs::metadata(&asset_file).unwrap().len();

    let plan = AutopilotPlan {
        id: "phase3-e2e-plan".into(),
        source_drive: "D:".into(),
        target_vault_root: String::new(),
        single_drive_mode: true,
        target_free_bytes: 512 * 1024,
        current_free_bytes: 10 * 1024 * 1024 * 1024,
        projected_free_bytes: 10 * 1024 * 1024 * 1024 + 512 * 1024,
        total_selected_bytes: 512 * 1024,
        total_available_bytes: 512 * 1024,
        goal_met: true,
        strategy: SolveStrategy::Balanced,
        steps: vec![
            AutopilotPlanStep {
                id: "step-leftover".into(),
                kind: PlanStepKind::CleanLeftoverFolder {
                    folder_path: orphan_dir.to_string_lossy().into_owned(),
                    use_recycle_bin: true,
                },
                title_vi: "Dọn tàn dư".into(),
                title_en: "Clean leftover".into(),
                reason_vi: "Test".into(),
                reason_en: "Test".into(),
                path: orphan_dir.to_string_lossy().into_owned(),
                reclaimable_bytes: 128 * 1024,
                safety_score: 86,
                reversible: true,
                requires_app_close: false,
                selected: true,
                estimated_seconds: 1,
            },
            AutopilotPlanStep {
                id: "step-compress".into(),
                kind: PlanStepKind::CompressFolderLzx {
                    folder_path: comp_dir.to_string_lossy().into_owned(),
                    algorithm: CompressionAlgorithm::Lzx,
                },
                title_vi: "Nén trong suốt".into(),
                title_en: "Compress in-place".into(),
                reason_vi: "Test".into(),
                reason_en: "Test".into(),
                path: comp_dir.to_string_lossy().into_owned(),
                reclaimable_bytes: 256 * 1024,
                safety_score: 90,
                reversible: true,
                requires_app_close: false,
                selected: true,
                estimated_seconds: 1,
            },
        ],
        duration_ms: 5,
    };

    let ctrl = TransferControl::new();
    let report = execute_autopilot_plan_with_options(
        &db,
        &plan,
        &["step-leftover".into(), "step-compress".into()],
        &ctrl,
        &PlanExecutionOptions::default(),
        None,
    )
    .expect("execute phase3 plan");

    assert_eq!(report.succeeded_count, 2);
    assert_eq!(report.failed_count, 0);
    assert!(!report.cancelled);
    assert!(report.total_reclaimed_bytes > 500 * 1024);
    assert!(!orphan_dir.exists(), "Orphan leftover must be recycled");

    let on_disk_after = get_on_disk_file_size(&asset_file).expect("on-disk size");
    assert!(
        on_disk_after < logical_size / 2,
        "Compressed asset must occupy < 50% of logical size on NTFS ({on_disk_after} vs {logical_size})"
    );
    assert_eq!(
        hash_file(&asset_file),
        asset_hash_before,
        "Asset BLAKE3 must remain 100% identical after Autopilot LZX step"
    );

    let sessions = db.list_plan_sessions(5).expect("list sessions");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].status, "COMPLETED");
}

#[test]
fn test_solver_signed_plan_token_protects_new_phase3_step_kinds() {
    let mgr = ExecutionTokenManager::default();
    let mut plan = AutopilotPlan {
        id: "signed-phase3-plan".into(),
        source_drive: "C:".into(),
        target_vault_root: String::new(),
        single_drive_mode: true,
        target_free_bytes: 1024,
        current_free_bytes: 1024,
        projected_free_bytes: 2048,
        total_selected_bytes: 1024,
        total_available_bytes: 1024,
        goal_met: true,
        strategy: SolveStrategy::Balanced,
        steps: vec![AutopilotPlanStep {
            id: "s1".into(),
            kind: PlanStepKind::CleanLeftoverFolder {
                folder_path: r"C:\Users\demo\AppData\Local\OldJunk".into(),
                use_recycle_bin: true,
            },
            title_vi: "Dọn".into(),
            title_en: "Clean".into(),
            reason_vi: "Test".into(),
            reason_en: "Test".into(),
            path: r"C:\Users\demo\AppData\Local\OldJunk".into(),
            reclaimable_bytes: 1024,
            safety_score: 86,
            reversible: true,
            requires_app_close: false,
            selected: true,
            estimated_seconds: 1,
        }],
        duration_ms: 1,
    };

    let issued = mgr.issue_plan_token(&plan);

    // Tamper the folder_path inside CleanLeftoverFolder after Dry-Run signing!
    plan.steps[0].kind = PlanStepKind::CleanLeftoverFolder {
        folder_path: r"C:\Users\demo\Documents".into(),
        use_recycle_bin: true,
    };
    let err = mgr
        .verify_and_consume_plan_token(&issued.token, &plan, &["s1".into()])
        .unwrap_err();
    assert_eq!(blocked_code(&err), "EXEC_TOKEN_TAMPERED");
}

#[test]
fn test_leftover_protects_game_savegames_portable_projects_and_suffixed_allowlist() {
    let tmp = TempDir::new().expect("tempdir");
    let fake_local = tmp.path().join("Local");

    // 1. Unreal Engine game save folder (like Palworld's AppData\Local\Pal\Saved\SaveGames)
    let pal = fake_local.join("Pal");
    write_compressible_asset(&pal.join("Saved").join("SaveGames").join("slot1.sav"), 128);
    backdate_tree(&pal, 120);

    // 2. Portable reverse-engineering workspace containing .gpr project file (no Registry Uninstall)
    let portable_work = fake_local.join("CustomReSuite");
    write_compressible_asset(&portable_work.join("analysis.gpr"), 128);
    backdate_tree(&portable_work, 180);

    // 3. Suffixed allowlisted app folder (like "ollama app.exe")
    let ollama_suffixed = fake_local.join("ollama app.exe");
    write_compressible_asset(&ollama_suffixed.join("cache.bin"), 128);
    backdate_tree(&ollama_suffixed, 130);

    // 4. Genuine uninstalled app leftover (no saves, no allowlist) — MUST still be detected
    let real_orphan = fake_local.join("LegacyAbandonedViewer88");
    write_compressible_asset(&real_orphan.join("junk.bin"), 128);
    backdate_tree(&real_orphan, 90);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_orphaned_leftovers_in(
        &[("AppData\\Local".into(), fake_local)],
        &HashSet::new(),
        64 * 1024,
        14,
        &cancel,
    )
    .expect("scan");

    let names: Vec<&str> = report.candidates.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["LegacyAbandonedViewer88"],
        "Game saves, portable projects, and suffixed allowlisted folders must NEVER be flagged; got {names:?}"
    );
}

#[test]
fn test_solver_target_drive_budget_never_overcommits_tight_d_drive() {
    use drive_core::models::MoveMode;
    use drive_core::solver::select_optimal_steps_with_budget;

    let gb = 1024u64 * 1024 * 1024;
    let steps = vec![
        AutopilotPlanStep {
            id: "cache-1".into(),
            kind: PlanStepKind::CleanSafeCache {
                cache_id: "gpu".into(),
                use_recycle_bin: true,
            },
            title_vi: "Cache".into(),
            title_en: "Cache".into(),
            reason_vi: "Safe".into(),
            reason_en: "Safe".into(),
            path: r"C:\Cache".into(),
            reclaimable_bytes: 2 * gb,
            safety_score: 98,
            reversible: true,
            requires_app_close: false,
            selected: false,
            estimated_seconds: 1,
        },
        AutopilotPlanStep {
            id: "reloc-huge".into(),
            kind: PlanStepKind::RelocateFolder {
                source_path: r"C:\AndroidSdk".into(),
                target_path: r"D:\Vault\AndroidSdk".into(),
                mode: MoveMode::Junction,
                known_folder_guid: None,
            },
            title_vi: "Android SDK".into(),
            title_en: "Android SDK".into(),
            reason_vi: "Move".into(),
            reason_en: "Move".into(),
            path: r"C:\AndroidSdk".into(),
            reclaimable_bytes: 15 * gb,
            safety_score: 88,
            reversible: true,
            requires_app_close: false,
            selected: false,
            estimated_seconds: 30,
        },
        AutopilotPlanStep {
            id: "reloc-small".into(),
            kind: PlanStepKind::RelocateFolder {
                source_path: r"C:\SmallDocs".into(),
                target_path: r"D:\Vault\SmallDocs".into(),
                mode: MoveMode::Junction,
                known_folder_guid: None,
            },
            title_vi: "Small".into(),
            title_en: "Small".into(),
            reason_vi: "Move".into(),
            reason_en: "Move".into(),
            path: r"C:\SmallDocs".into(),
            reclaimable_bytes: gb,
            safety_score: 88,
            reversible: true,
            requires_app_close: false,
            selected: false,
            estimated_seconds: 3,
        },
        AutopilotPlanStep {
            id: "wof-1".into(),
            kind: PlanStepKind::CompressFolderLzx {
                folder_path: r"C:\BigAssets".into(),
                algorithm: CompressionAlgorithm::Xpress8k,
            },
            title_vi: "WOF".into(),
            title_en: "WOF".into(),
            reason_vi: "Compress".into(),
            reason_en: "Compress".into(),
            path: r"C:\BigAssets".into(),
            reclaimable_bytes: 5 * gb,
            safety_score: 84,
            reversible: true,
            requires_app_close: false,
            selected: false,
            estimated_seconds: 15,
        },
    ];

    // Simulate tight D: with only 2 GB usable budget while requesting 20 GB free on C:
    let out = select_optimal_steps_with_budget(steps, 20 * gb, Some(2 * gb));
    let selected_ids: Vec<&str> = out
        .iter()
        .filter(|s| s.selected)
        .map(|s| s.id.as_str())
        .collect();

    assert!(selected_ids.contains(&"cache-1"), "Safe cache must be selected");
    assert!(
        !selected_ids.contains(&"reloc-huge"),
        "15 GB relocation MUST NOT be selected when D: only has 2 GB budget"
    );
    assert!(
        selected_ids.contains(&"reloc-small"),
        "1 GB relocation fits inside 2 GB budget and should be selected"
    );
    assert!(
        selected_ids.contains(&"wof-1"),
        "In-place WOF compression does not consume D: budget and should be selected"
    );
}
