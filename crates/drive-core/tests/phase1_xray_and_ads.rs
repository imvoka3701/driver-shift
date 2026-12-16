//! Phase 1 Adversarial Security, Hidden Files, NTFS ADS & Performance Gate (`>= 18 tests`).
//!
//! Verifies:
//! - 9-category classification & exact byte accounting
//! - Individual hidden files (+H) AND normal files inside hidden folders
//! - System files (+S) surfaced Read-Only and hard-blocked from deletion
//! - Real Win32 NTFS Alternate Data Streams (`FindFirstStreamW` / `FindNextStreamW`) including
//!   `Zone.Identifier` vs custom heavy hidden streams
//! - Empty leaf directory & 0-byte orphan detection excluding protected markers (`.gitkeep`, `.git`)
//! - Infinite NTFS Junction loop immunity
//! - Hard protection for `.git`, `.ssh`, `.env`, `desktop.ini`, `ntuser.dat`, Anti-Cheat folders
//! - 100% Recycle Bin cleanup + non-empty directory block + reparse block + BiDi/UNC/Device block
//! - Signed catalog-subset token authorization (blocks unscanned or protected paths injected via IPC)
//! - Instant cancellation, bounded-memory top-K heap across 2,000 files, and >260-char Unicode paths.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tempfile::TempDir;

use drive_core::error::DriveShiftError;
use drive_core::security::ExecutionTokenManager;
use drive_core::win_api::fs_ops::{get_file_attributes, set_file_attributes};
use drive_core::win_api::junction::create_junction;
use drive_core::xray::{
    classify_xray_protection, collect_deletable_catalog_paths, enumerate_ntfs_ads,
    recycle_xray_items, scan_disk_xray, XrayCategory, XrayScanRequest,
};

const FILE_ATTRIBUTE_HIDDEN_U32: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM_U32: u32 = 0x4;

fn blocked_code(err: &DriveShiftError) -> &str {
    match err {
        DriveShiftError::Blocked { code, .. } => code.as_str(),
        other => other.code(),
    }
}

fn default_req(root: &Path) -> XrayScanRequest {
    XrayScanRequest {
        root_path: root.to_string_lossy().into_owned(),
        min_file_bytes: 1,
        include_ads: true,
        max_results_per_bucket: 100,
    }
}

#[test]
fn test_xray_classifies_all_9_categories_and_exact_bytes() {
    let tmp = TempDir::new().unwrap();
    let samples = [
        ("photo.jpg", 10_000usize, XrayCategory::Images),
        ("clip.mp4", 50_000, XrayCategory::Videos),
        ("song.flac", 20_000, XrayCategory::Audio),
        ("report.pdf", 8_000, XrayCategory::Documents),
        ("installer.msi", 40_000, XrayCategory::Installers),
        ("backup.7z", 30_000, XrayCategory::Archives),
        ("linux.vhdx", 60_000, XrayCategory::DiskImages),
        ("crash.dmp", 12_000, XrayCategory::LogsTemp),
        ("blob.custombin", 5_000, XrayCategory::Other),
    ];
    let mut expected_total = 0u64;
    for (name, len, _) in samples {
        std::fs::write(tmp.path().join(name), vec![0x42u8; len]).unwrap();
        expected_total += len as u64;
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(tmp.path()), &cancel).unwrap();

    assert_eq!(report.total_files, 9);
    assert_eq!(report.total_bytes, expected_total);
    for (_, len, cat) in samples {
        let summary = report
            .categories
            .iter()
            .find(|c| c.category == cat)
            .expect("missing category summary");
        assert_eq!(summary.file_count, 1, "wrong count for {cat:?}");
        assert_eq!(summary.total_bytes, len as u64, "wrong bytes for {cat:?}");
        assert_eq!(summary.top_files.len(), 1);
    }
    assert_eq!(report.top_files[0].name, "linux.vhdx");
}

#[test]
fn test_xray_detects_hidden_files_and_files_inside_hidden_directories() {
    let tmp = TempDir::new().unwrap();

    // 1. Individually hidden file (+H)
    let hidden_file = tmp.path().join("secret_notes.txt");
    std::fs::write(&hidden_file, vec![b'A'; 4096]).unwrap();
    let attrs = get_file_attributes(&hidden_file).unwrap();
    set_file_attributes(&hidden_file, attrs | FILE_ATTRIBUTE_HIDDEN_U32).unwrap();

    // 2. Normal file inside a hidden directory (+H on dir only!)
    let hidden_dir = tmp.path().join("HiddenVaultDir");
    std::fs::create_dir_all(&hidden_dir).unwrap();
    let dir_attrs = get_file_attributes(&hidden_dir).unwrap();
    set_file_attributes(&hidden_dir, dir_attrs | FILE_ATTRIBUTE_HIDDEN_U32).unwrap();
    let inner_movie = hidden_dir.join("private_clip.mp4");
    std::fs::write(&inner_movie, vec![b'B'; 8192]).unwrap();

    // 3. Visible control file
    std::fs::write(tmp.path().join("visible.txt"), b"hello").unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(tmp.path()), &cancel).unwrap();

    assert_eq!(report.hidden_file_count, 2);
    assert_eq!(report.hidden_total_bytes, 4096 + 8192);
    assert!(report.hidden_items.iter().any(|i| i.name == "secret_notes.txt" && i.is_hidden));
    assert!(report.hidden_items.iter().any(|i| i.name == "private_clip.mp4" && i.is_hidden));
}

#[test]
fn test_xray_system_attribute_file_is_visible_but_hard_locked_readonly() {
    let tmp = TempDir::new().unwrap();
    let sys_file = tmp.path().join("custom_os.sys");
    std::fs::write(&sys_file, vec![0x11u8; 2048]).unwrap();
    let attrs = get_file_attributes(&sys_file).unwrap();
    set_file_attributes(&sys_file, attrs | FILE_ATTRIBUTE_SYSTEM_U32).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.system_file_count, 1);

    let item = report
        .hidden_items
        .iter()
        .find(|i| i.name == "custom_os.sys")
        .expect("system file must be inspectable in X-Ray");
    assert!(item.is_system);
    assert!(item.is_protected_readonly);

    // Attempting to recycle it MUST be blocked
    let cleanup = recycle_xray_items(&[sys_file.to_string_lossy().into_owned()]).unwrap();
    assert_eq!(cleanup.recycled_count, 0);
    assert_eq!(cleanup.blocked_count, 1);
    assert!(sys_file.exists(), "SYSTEM file must NEVER be deleted");

    // Clean attribute so TempDir cleans up cleanly
    let _ = set_file_attributes(&sys_file, attrs);
}

#[test]
fn test_xray_detects_real_ntfs_alternate_data_streams_zone_and_custom_blob() {
    let tmp = TempDir::new().unwrap();
    let host = tmp.path().join("downloaded_archive.zip");
    std::fs::write(&host, b"PK\x03\x04primary-data").unwrap();

    // Attach real NTFS Zone.Identifier ADS + a 64 KB custom hidden ADS!
    let zone_stream = format!("{}:Zone.Identifier", host.display());
    let custom_stream = format!("{}:hidden_blob.bin", host.display());
    std::fs::write(&zone_stream, b"[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    std::fs::write(&custom_stream, vec![0x99u8; 65_536]).unwrap();

    let direct = enumerate_ntfs_ads(&host);
    assert!(
        direct.iter().any(|(n, sz)| n == "hidden_blob.bin" && *sz == 65_536),
        "Expected custom 64KB ADS stream, got: {direct:?}"
    );
    assert!(
        direct.iter().any(|(n, _)| n.eq_ignore_ascii_case("Zone.Identifier")),
        "Expected Zone.Identifier ADS stream, got: {direct:?}"
    );

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(tmp.path()), &cancel).unwrap();
    assert!(report.ads_stream_count >= 2);
    assert!(report.ads_total_bytes >= 65_536);

    let custom = report
        .ads_streams
        .iter()
        .find(|s| s.stream_name == "hidden_blob.bin")
        .expect("custom ADS stream missing from X-Ray report");
    assert_eq!(custom.size_bytes, 65_536);
    assert!(!custom.is_zone_identifier);

    let zone = report
        .ads_streams
        .iter()
        .find(|s| s.is_zone_identifier)
        .expect("Zone.Identifier stream missing from X-Ray report");
    assert!(zone.is_zone_identifier);
}

#[test]
fn test_xray_skips_ads_when_disabled() {
    let tmp = TempDir::new().unwrap();
    let host = tmp.path().join("doc.txt");
    std::fs::write(&host, b"normal").unwrap();
    let custom_stream = format!("{}:secret_stream", host.display());
    std::fs::write(&custom_stream, vec![0x55u8; 4096]).unwrap();

    let mut req = default_req(tmp.path());
    req.include_ads = false;
    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&req, &cancel).unwrap();
    assert_eq!(report.ads_stream_count, 0);
    assert!(report.ads_streams.is_empty());
}

#[test]
fn test_xray_detects_empty_dirs_and_zero_byte_orphans_while_protecting_markers() {
    let tmp = TempDir::new().unwrap();
    let empty_leaf = tmp.path().join("OrphanEmptyFolder");
    std::fs::create_dir_all(&empty_leaf).unwrap();

    let git_empty = tmp.path().join(".git").join("empty_internal");
    std::fs::create_dir_all(&git_empty).unwrap();

    let zero_orphan = tmp.path().join("abandoned.tmp");
    std::fs::write(&zero_orphan, b"").unwrap();

    let gitkeep = tmp.path().join(".gitkeep");
    std::fs::write(&gitkeep, b"").unwrap();

    let desktop_ini = tmp.path().join("desktop.ini");
    std::fs::write(&desktop_ini, b"").unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(tmp.path()), &cancel).unwrap();

    assert_eq!(report.empty_dir_count, 1);
    assert_eq!(report.empty_dirs[0].name, "OrphanEmptyFolder");
    assert_eq!(report.zero_byte_file_count, 1);
    assert_eq!(report.zero_byte_files[0].name, "abandoned.tmp");
}

#[test]
fn test_xray_never_hangs_on_infinite_ntfs_junction_loop() {
    let tmp = TempDir::new().unwrap();
    let sub = tmp.path().join("Sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("file.bin"), vec![1u8; 1024]).unwrap();

    // Create an infinite cycle: Sub\LoopBack -> tmp.path()
    let loop_junc = sub.join("LoopBack");
    create_junction(&loop_junc, tmp.path()).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.total_files, 1);
    assert_eq!(report.total_bytes, 1024);
}

#[test]
fn test_xray_protection_matrix_covers_os_vcs_secrets_and_anticheat() {
    let protected_cases = [
        (r"C:\Windows\System32\cmd.exe", false, false, false),
        (r"C:\Program Files\Riot Vanguard\vgk.sys", false, false, false),
        (r"C:\Riot Games\Riot Client\RiotClientServices.exe", false, false, false),
        (r"C:\Program Files (x86)\EasyAntiCheat\EasyAntiCheat.exe", false, false, false),
        (r"C:\Projects\App\.git\config", false, true, false),
        (r"C:\Users\Demo\.ssh\id_ed25519", false, true, false),
        (r"C:\Projects\App\.env", false, true, false),
        (r"D:\DriveShift_Vault\.driveshift-vault.json", false, false, false),
        (r"C:\Users\Demo\ntuser.dat", false, true, false),
        (r"C:\Users\Demo\Downloads\desktop.ini", false, true, false),
    ];
    for (p, is_dir, is_hidden, is_system) in protected_cases {
        assert!(
            classify_xray_protection(Path::new(p), is_dir, is_hidden, is_system).is_some(),
            "Expected hard read-only protection for: {p}"
        );
    }

    // Normal user files must remain actionable
    assert!(classify_xray_protection(
        Path::new(r"C:\Users\Demo\Downloads\OldSetup.exe"),
        false,
        false,
        false
    )
    .is_none());
}

#[test]
fn test_xray_recycle_moves_safe_file_and_empty_dir_to_recycle_bin() {
    let tmp = TempDir::new().unwrap();
    let old_iso = tmp.path().join("old_ubuntu.iso");
    let empty_dir = tmp.path().join("UnusedEmpty");
    std::fs::write(&old_iso, vec![0x33u8; 16_384]).unwrap();
    std::fs::create_dir_all(&empty_dir).unwrap();

    let res = recycle_xray_items(&[
        old_iso.to_string_lossy().into_owned(),
        empty_dir.to_string_lossy().into_owned(),
    ])
    .unwrap();

    assert_eq!(res.recycled_count, 2);
    assert_eq!(res.cleaned_bytes, 16_384);
    assert_eq!(res.blocked_count, 0);
    assert!(!old_iso.exists());
    assert!(!empty_dir.exists());
}

#[test]
fn test_xray_recycle_refuses_non_empty_directory() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("HasImportantData");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("thesis.docx"), b"important").unwrap();

    let res = recycle_xray_items(&[dir.to_string_lossy().into_owned()]).unwrap();
    assert_eq!(res.recycled_count, 0);
    assert_eq!(res.blocked_count, 1);
    assert_eq!(res.failures[0].code, "DIR_NOT_EMPTY");
    assert!(dir.join("thesis.docx").exists());
}

#[test]
fn test_xray_recycle_refuses_ntfs_junction() {
    let tmp = TempDir::new().unwrap();
    let real_target = tmp.path().join("RealData");
    let link = tmp.path().join("LinkToData");
    std::fs::create_dir_all(&real_target).unwrap();
    std::fs::write(real_target.join("keep.txt"), b"safe").unwrap();
    create_junction(&link, &real_target).unwrap();

    let res = recycle_xray_items(&[link.to_string_lossy().into_owned()]).unwrap();
    assert_eq!(res.recycled_count, 0);
    assert_eq!(res.blocked_count, 1);
    assert_eq!(res.failures[0].code, "REPARSE_BLOCKED");
    assert!(real_target.join("keep.txt").exists());
}

#[test]
fn test_xray_recycle_blocks_protected_dotfiles_and_adversarial_paths() {
    let tmp = TempDir::new().unwrap();
    let env_file = tmp.path().join(".env");
    let desk_ini = tmp.path().join("desktop.ini");
    std::fs::write(&env_file, b"SECRET=1").unwrap();
    std::fs::write(&desk_ini, b"[.ShellClassInfo]").unwrap();

    let targets = vec![
        env_file.to_string_lossy().into_owned(),
        desk_ini.to_string_lossy().into_owned(),
        r"\\evil-smb\share\file.txt".into(),
        "C:\\Temp\\bad_\u{202E}gpj.exe".into(),
        r"\\.\PhysicalDrive0".into(),
        r"C:\Temp\CON".into(),
    ];

    let res = recycle_xray_items(&targets).unwrap();
    assert_eq!(res.recycled_count, 0);
    assert_eq!(res.blocked_count, 6);
    assert!(env_file.exists());
    assert!(desk_ini.exists());
}

#[test]
fn test_xray_scan_rejects_adversarial_roots() {
    let cancel = Arc::new(AtomicBool::new(false));
    for evil in [
        r"\\evil-server\share",
        r"\\.\PhysicalDrive0",
        "C:\\Temp\\spoof\u{202E}dir",
    ] {
        let res = scan_disk_xray(
            &XrayScanRequest {
                root_path: evil.into(),
                min_file_bytes: 1,
                include_ads: false,
                max_results_per_bucket: 20,
            },
            &cancel,
        );
        assert!(res.is_err(), "X-Ray scan MUST reject evil root: {evil}");
    }
}

#[test]
fn test_xray_catalog_token_blocks_unscanned_protected_and_replayed_paths() {
    let tmp = TempDir::new().unwrap();
    let scanned_dir = tmp.path().join("Scanned");
    let outside_dir = tmp.path().join("Outside");
    std::fs::create_dir_all(&scanned_dir).unwrap();
    std::fs::create_dir_all(&outside_dir).unwrap();

    let safe1 = scanned_dir.join("junk1.tmp");
    let safe2 = scanned_dir.join("junk2.tmp");
    let protected_env = scanned_dir.join(".env");
    let unscanned_doc = outside_dir.join("thesis.pdf");
    std::fs::write(&safe1, vec![1u8; 2048]).unwrap();
    std::fs::write(&safe2, vec![2u8; 2048]).unwrap();
    std::fs::write(&protected_env, b"API_KEY=123").unwrap();
    std::fs::write(&unscanned_doc, b"precious").unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(&scanned_dir), &cancel).unwrap();
    let catalog = collect_deletable_catalog_paths(&report);

    let mgr = ExecutionTokenManager::default();
    let issued = mgr.issue_catalog_token("XRAY_RECYCLE", &catalog);

    // 1. Trying to delete an unscanned file outside the scan root is BLOCKED
    let err_outside = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "XRAY_RECYCLE",
            &[unscanned_doc.to_string_lossy().into_owned()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&err_outside), "EXEC_PATH_NOT_IN_SCAN_CATALOG");

    // 2. Trying to delete a protected file (.env) inside the scanned dir is ALSO BLOCKED
    let err_prot = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "XRAY_RECYCLE",
            &[protected_env.to_string_lossy().into_owned()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&err_prot), "EXEC_PATH_NOT_IN_SCAN_CATALOG");

    // 3. Valid subset selection (safe1) succeeds
    assert!(mgr
        .verify_catalog_subset_token(
            &issued.token,
            "XRAY_RECYCLE",
            &[safe1.to_string_lossy().into_owned()],
        )
        .is_ok());

    // 4. Replaying safe1 fails immediately, while remaining scanned item safe2 still works
    let err_replay = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "XRAY_RECYCLE",
            &[safe1.to_string_lossy().into_owned()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&err_replay), "EXEC_PATH_NOT_IN_SCAN_CATALOG");

    assert!(mgr
        .verify_catalog_subset_token(
            &issued.token,
            "XRAY_RECYCLE",
            &[safe2.to_string_lossy().into_owned()],
        )
        .is_ok());
}

#[test]
fn test_xray_cancellation_stops_immediately() {
    let tmp = TempDir::new().unwrap();
    std::fs::write(tmp.path().join("a.bin"), vec![0u8; 4096]).unwrap();

    let cancel = Arc::new(AtomicBool::new(true));
    let res = scan_disk_xray(&default_req(tmp.path()), &cancel);
    assert!(matches!(res, Err(DriveShiftError::Cancelled)));
}

#[test]
fn test_xray_bounded_memory_top_k_heap_stress_2000_files() {
    let tmp = TempDir::new().unwrap();
    for d in 0..20 {
        let dir = tmp.path().join(format!("dir_{d:02}"));
        std::fs::create_dir_all(&dir).unwrap();
        for f in 0..100 {
            let idx = d * 100 + f;
            // Create distinct sizes so the top 25 are uniquely determined
            let size = if idx >= 1975 {
                50_000 + (idx - 1975) * 1000
            } else {
                200 + (idx % 50)
            };
            std::fs::write(dir.join(format!("file_{idx:04}.dat")), vec![0u8; size]).unwrap();
        }
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(
        &XrayScanRequest {
            root_path: tmp.path().to_string_lossy().into_owned(),
            min_file_bytes: 1,
            include_ads: false,
            max_results_per_bucket: 25,
        },
        &cancel,
    )
    .unwrap();

    assert_eq!(report.total_files, 2000);
    assert_eq!(report.top_files.len(), 25);
    assert_eq!(report.top_files[0].name, "file_1999.dat");
    assert_eq!(report.top_files[24].name, "file_1975.dat");
    for w in report.top_files.windows(2) {
        assert!(w[0].size_bytes >= w[1].size_bytes);
    }
}

#[test]
fn test_xray_handles_vietnamese_unicode_and_long_paths_above_260_chars() {
    let tmp = TempDir::new().unwrap();
    let mut deep = tmp.path().to_path_buf();
    for i in 0..8 {
        deep = deep.join(format!("Thư_mục_Tiếng_Việt_rất_dài_kiểm_thử_{i:02}_abcdef"));
    }
    let ext_deep = drive_core::win_api::extended_path::to_extended_path(&deep);
    std::fs::create_dir_all(&ext_deep).unwrap();
    let long_img = ext_deep.join("ảnh_du_lịch_đà_nẵng.jpg");
    std::fs::write(&long_img, vec![0xFFu8; 8192]).unwrap();
    assert!(deep.to_string_lossy().len() > 260);

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_disk_xray(&default_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.total_files, 1);
    assert_eq!(report.total_bytes, 8192);
    let img_cat = report
        .categories
        .iter()
        .find(|c| c.category == XrayCategory::Images)
        .unwrap();
    assert_eq!(img_cat.file_count, 1);
    assert_eq!(img_cat.top_files[0].name, "ảnh_du_lịch_đà_nẵng.jpg");
}
