//! Phase 5.4 Hard Gate Verification Suite (18 Adversarial & Functional Tests):
//! - Safe Vault Mode 2: Streaming ChaCha20-Poly1305 + Argon2id multi-chunk Vietnamese roundtrip,
//!   wrong password AEAD_AUTH_FAILED without corrupting vault file, Recovery Key password reset
//!   & key rotation, ciphertext tampering & truncation detection, mid-encryption I/O abort
//!   preserving original file 100%, 0-byte edge case.
//! - Safe Vault Mode 1: Real NTFS DACL Quick Folder Lock/Unlock in TempDir (verified Access
//!   Denied while locked and 100% readable after unlock) + Red-Block/BiDi/UNC/Junction blocks.
//! - Secure File Shredder: CSPRNG overwrite + random filename scrub observer, NTFS Junction
//!   non-traversal protection, Red-Block/BiDi/UNC/Device/DOS-name shields, honest SSD notice.
//! - DNS Guard: Native `dnsapi.dll!DnsFlushResolverCache` under `asInvoker`, `inspect_dns_status`,
//!   trust classification, and adapter-name command injection rejection.
//! - Smart Drive Optimize & Hardware/Sys Monitor: SSD-never-defrag invariant, pure-Rust `$I*`
//!   v1 & v2 Recycle Bin binary parser, live CPU/RAM/process sampler, and EcoQoS critical-process shield.

use std::fs;
use std::path::{Path, PathBuf};

use drive_core::db::Database;
use drive_core::disk_driver::{
    inspect_drive_dirty_and_health, inspect_hardware_health, plan_drive_optimize,
    DriveOptimizeAction,
};
use drive_core::error::DriveShiftError;
use drive_core::models::DriveKind;
use drive_core::network_dns::{
    classify_dns_ip, flush_dns_cache, inspect_dns_status, validate_adapter_name, DnsTrustLevel,
};
use drive_core::safe_vault::{
    assess_password_strength, decrypt_file_from_vault, delete_vault_entry_record,
    encrypt_file_to_vault, encrypt_file_to_vault_internal, generate_recovery_key,
    get_safe_vault_status, init_safe_vault_master_password, quick_lock_folder, quick_unlock_folder,
    reset_vault_password_with_recovery_key, validate_vault_target_path,
};
use drive_core::shredder::{
    inspect_shred_targets, shred_files_secure, shred_single_file, validate_shred_path,
    ShredObserver,
};
use drive_core::sys_monitor::{
    is_ecoqos_protected_process, parse_recycle_i_bytes, sample_live_system_metrics,
    throttle_process_ecoqos,
};
use tempfile::TempDir;

fn blake3_of_file(path: &Path) -> String {
    let bytes = fs::read(path).expect("read file for blake3");
    blake3::hash(&bytes).to_hex().to_string()
}

fn blocked_code(err: &DriveShiftError) -> &str {
    match err {
        DriveShiftError::Blocked { code, .. } => code.as_str(),
        other => panic!("Expected DriveShiftError::Blocked, got {other:?}"),
    }
}

fn build_deterministic_payload(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        out.push(((i.wrapping_mul(31).wrapping_add(17)) & 0xFF) as u8);
    }
    out
}

#[test]
fn test_password_strength_scoring_and_minimum_policy() {
    let empty = assess_password_strength("");
    assert_eq!(empty.score, 0);
    assert!(!empty.meets_minimum);

    let weak = assess_password_strength("123456");
    assert_eq!(weak.score, 1);
    assert!(!weak.meets_minimum);

    let single_class = assess_password_strength("onlylowercaseletters");
    assert!(!single_class.meets_minimum);

    let fair = assess_password_strength("Drive2026");
    assert!(fair.meets_minimum);
    assert!(fair.score >= 2);

    let very_strong = assess_password_strength("DriveShift#Vault2026!Safe");
    assert!(very_strong.meets_minimum);
    assert_eq!(very_strong.score, 4);
}

#[test]
fn test_recovery_key_format_entropy_and_uniqueness() {
    let k1 = generate_recovery_key().expect("rk1");
    let k2 = generate_recovery_key().expect("rk2");
    assert_ne!(k1, k2);
    assert_eq!(k1.len(), 29); // 24 chars + 5 dashes
    let parts: Vec<&str> = k1.split('-').collect();
    assert_eq!(parts.len(), 6);
    assert!(parts.iter().all(|p| p.len() == 4));
    // Must never contain ambiguous characters 0, O, 1, I
    for ch in k1.chars().filter(|&c| c != '-') {
        assert!(!matches!(ch, '0' | 'O' | '1' | 'I'));
    }
}

#[test]
fn test_vault_encrypt_decrypt_large_multichunk_vietnamese_filename_blake3_match() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open_in_memory().expect("db");
    let init = init_safe_vault_master_password(&db, "MatKhau@2026!").expect("init vault");
    assert_eq!(init.recovery_key.len(), 29);

    let src_dir = tmp.path().join("src");
    let vault_dir = tmp.path().join("vault_store");
    fs::create_dir_all(&src_dir).expect("mkdir src");

    let src_file = src_dir.join("Tài liệu mật — Kế hoạch 2026.docx");
    let payload = build_deterministic_payload(350_123); // > 5 streaming 64 KiB chunks
    fs::write(&src_file, &payload).expect("write src");
    let orig_hash = blake3_of_file(&src_file);

    let enc = encrypt_file_to_vault(
        &db,
        &src_file,
        Some(&vault_dir),
        "MatKhau@2026!",
        true,
        None,
    )
    .expect("encrypt file");

    assert!(enc.chunks_encrypted >= 6);
    assert_eq!(enc.blake3_hex, orig_hash);
    assert!(enc.original_deleted);
    assert!(!src_file.exists(), "Original plaintext must be removed after verified encrypt");
    assert!(Path::new(&enc.entry.vault_path).is_file());

    let status = get_safe_vault_status(&db).expect("vault status");
    assert!(status.initialized);
    assert_eq!(status.encrypted_count, 1);

    let dec = decrypt_file_from_vault(&db, &enc.entry.id, "MatKhau@2026!", None, true)
        .expect("decrypt file");

    assert_eq!(dec.bytes_restored, payload.len() as u64);
    assert_eq!(dec.blake3_hex, orig_hash);
    assert!(dec.vault_file_removed);
    assert!(src_file.is_file());
    assert_eq!(blake3_of_file(&src_file), orig_hash);
    assert_eq!(fs::read(&src_file).expect("read restored"), payload);
}

#[test]
fn test_vault_wrong_password_returns_aead_auth_failed_without_corrupting_file() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open_in_memory().expect("db");
    init_safe_vault_master_password(&db, "CorrectPass#99").expect("init");

    let src = tmp.path().join("secret.bin");
    fs::write(&src, b"DriveShift confidential payload 2026").expect("write");
    let orig_hash = blake3_of_file(&src);

    let enc = encrypt_file_to_vault(
        &db,
        &src,
        Some(&tmp.path().join("vault")),
        "CorrectPass#99",
        true,
        None,
    )
    .expect("encrypt");
    let vault_hash_before = blake3_of_file(Path::new(&enc.entry.vault_path));

    let err = decrypt_file_from_vault(&db, &enc.entry.id, "WrongPassword!00", None, false)
        .expect_err("wrong password must fail");
    match err {
        DriveShiftError::Blocked { code, .. } => assert_eq!(code, "AEAD_AUTH_FAILED"),
        other => panic!("Expected AEAD_AUTH_FAILED, got {other:?}"),
    }

    // Vault file must remain untouched and decrypt cleanly with right password
    assert_eq!(blake3_of_file(Path::new(&enc.entry.vault_path)), vault_hash_before);
    let dec = decrypt_file_from_vault(&db, &enc.entry.id, "CorrectPass#99", None, false)
        .expect("correct password must still succeed");
    assert_eq!(dec.blake3_hex, orig_hash);
}

#[test]
fn test_vault_recovery_key_resets_password_and_decrypts_existing_files() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open_in_memory().expect("db");
    let init = init_safe_vault_master_password(&db, "OldPassword#11").expect("init");

    let src = tmp.path().join("tax_return.pdf");
    let payload = build_deterministic_payload(140_000);
    fs::write(&src, &payload).expect("write");
    let orig_hash = blake3_of_file(&src);

    let enc = encrypt_file_to_vault(
        &db,
        &src,
        Some(&tmp.path().join("v")),
        "OldPassword#11",
        true,
        None,
    )
    .expect("encrypt");

    // Wrong recovery key must fail with AEAD_AUTH_FAILED
    let bad_rk = reset_vault_password_with_recovery_key(&db, "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF", "NewPassword#22")
        .expect_err("invalid rk must fail");
    assert_eq!(blocked_code(&bad_rk), "AEAD_AUTH_FAILED");

    // Valid recovery key resets password and rotates recovery key
    let rotated = reset_vault_password_with_recovery_key(&db, &init.recovery_key, "NewPassword#22")
        .expect("reset password with recovery key");
    assert_ne!(rotated.recovery_key, init.recovery_key);

    // Old recovery key can no longer be reused
    assert!(
        reset_vault_password_with_recovery_key(&db, &init.recovery_key, "AnotherPass#33").is_err()
    );

    // Old password must now fail
    assert_eq!(
        blocked_code(
            &decrypt_file_from_vault(&db, &enc.entry.id, "OldPassword#11", None, false)
                .expect_err("old pw must fail")
        ),
        "AEAD_AUTH_FAILED"
    );

    // New password decrypts the ALREADY-ENCRYPTED file 100% cleanly (same MVK!)
    let dec = decrypt_file_from_vault(&db, &enc.entry.id, "NewPassword#22", None, true)
        .expect("new password must decrypt existing vault file");
    assert_eq!(dec.blake3_hex, orig_hash);
    assert_eq!(fs::read(&src).expect("read"), payload);
}

#[test]
fn test_vault_tampered_ciphertext_or_truncation_detected_by_poly1305() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open_in_memory().expect("db");
    init_safe_vault_master_password(&db, "TamperTest#2026").expect("init");

    let src = tmp.path().join("important.dat");
    fs::write(&src, build_deterministic_payload(150_000)).expect("write");

    let enc = encrypt_file_to_vault(
        &db,
        &src,
        Some(&tmp.path().join("vault")),
        "TamperTest#2026",
        false,
        None,
    )
    .expect("encrypt");

    // 1. Flip a single bit near the end of the encrypted container
    let vpath = PathBuf::from(&enc.entry.vault_path);
    let orig_ct = fs::read(&vpath).expect("read vault");
    let mut tampered = orig_ct.clone();
    let idx = tampered.len() - 10;
    tampered[idx] ^= 0x01;
    fs::write(&vpath, &tampered).expect("write tampered");

    let dest_out = tmp.path().join("restored_bad.dat");
    let err = decrypt_file_from_vault(&db, &enc.entry.id, "TamperTest#2026", Some(&dest_out), false)
        .expect_err("tampered ciphertext must fail");
    assert_eq!(blocked_code(&err), "AEAD_AUTH_FAILED");
    assert!(!dest_out.exists(), "Corrupt output must never be committed");

    // 2. Truncate the container to drop the final chunk
    fs::write(&vpath, &orig_ct[..orig_ct.len() / 2]).expect("write truncated");
    let err2 = decrypt_file_from_vault(&db, &enc.entry.id, "TamperTest#2026", Some(&dest_out), false)
        .expect_err("truncated container must fail");
    assert_eq!(blocked_code(&err2), "AEAD_AUTH_FAILED");
    assert!(!dest_out.exists());
}

#[test]
fn test_vault_mid_encryption_io_failure_preserves_original_file_intact() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open_in_memory().expect("db");
    init_safe_vault_master_password(&db, "PowerLoss#2026").expect("init");

    let src = tmp.path().join("precious_video.mp4");
    let payload = build_deterministic_payload(260_000); // 4+ chunks
    fs::write(&src, &payload).expect("write");
    let orig_hash = blake3_of_file(&src);
    let vault_dir = tmp.path().join("vault");

    // Simulate power loss / mid-write abort after chunk 2 even with delete_original = true!
    let res = encrypt_file_to_vault_internal(
        &db,
        &src,
        Some(&vault_dir),
        "PowerLoss#2026",
        true,
        None,
        Some(2),
    );
    assert!(res.is_err(), "Simulated mid-write abort must return Err");

    // Original file MUST remain 100% untouched, zero .tmp leftovers, zero DB entries!
    assert!(src.is_file());
    assert_eq!(blake3_of_file(&src), orig_hash);
    assert_eq!(get_safe_vault_status(&db).expect("status").entries.len(), 0);
    let leftover_tmps: Vec<_> = fs::read_dir(&vault_dir)
        .expect("read vault dir")
        .flatten()
        .collect();
    assert!(leftover_tmps.is_empty(), "Temp vault files must be cleaned up on abort");
}

#[test]
fn test_vault_empty_zero_byte_file_roundtrip() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open_in_memory().expect("db");
    init_safe_vault_master_password(&db, "ZeroByte#2026").expect("init");

    let src = tmp.path().join("empty.txt");
    fs::write(&src, b"").expect("write empty");
    let orig_hash = blake3_of_file(&src);

    let enc = encrypt_file_to_vault(
        &db,
        &src,
        Some(&tmp.path().join("v")),
        "ZeroByte#2026",
        true,
        None,
    )
    .expect("encrypt empty");
    assert!(!src.exists());

    let dec = decrypt_file_from_vault(&db, &enc.entry.id, "ZeroByte#2026", None, true)
        .expect("decrypt empty");
    assert_eq!(dec.bytes_restored, 0);
    assert_eq!(dec.blake3_hex, orig_hash);
    assert!(src.is_file());
    assert_eq!(fs::metadata(&src).expect("meta").len(), 0);
}

#[test]
fn test_quick_folder_lock_ntfs_dacl_blocks_access_and_unlocks_cleanly() {
    let tmp = TempDir::new().expect("tempdir");
    let db = Database::open_in_memory().expect("db");
    init_safe_vault_master_password(&db, "DaclLock#2026").expect("init");

    let secret_dir = tmp.path().join("PrivatePhotos");
    fs::create_dir_all(&secret_dir).expect("mkdir");
    let secret_file = secret_dir.join("note.txt");
    fs::write(&secret_file, "Dữ liệu bí mật nội bộ").expect("write");

    let locked = quick_lock_folder(&db, &secret_dir, "DaclLock#2026").expect("quick lock");
    assert_eq!(locked.status, "LOCKED");

    // While locked: reading directory & creating new files inside must be DENIED by Windows NTFS!
    let drop_locked_err = delete_vault_entry_record(&db, &locked.id, false);
    let read_res = fs::read_dir(&secret_dir);
    let write_res = fs::File::create(secret_dir.join("intruder.txt"));

    // Always attempt unlock before asserting so TempDir cleanup never leaves a locked directory
    let wrong_pw = quick_unlock_folder(&db, &locked.id, "WrongPass#00");
    let unlocked = quick_unlock_folder(&db, &locked.id, "DaclLock#2026").expect("unlock");

    assert_eq!(
        blocked_code(&drop_locked_err.expect_err("cannot drop locked entry")),
        "VAULT_ENTRY_STILL_LOCKED"
    );
    assert!(read_res.is_err(), "Locked NTFS folder must block read_dir");
    assert!(write_res.is_err(), "Locked NTFS folder must block file creation");
    assert_eq!(
        blocked_code(&wrong_pw.expect_err("wrong pw must fail")),
        "AEAD_AUTH_FAILED"
    );
    assert_eq!(unlocked.status, "UNLOCKED");

    // After unlock: 100% data intact & writable again
    let restored_text = fs::read_to_string(&secret_file).expect("read unlocked file");
    assert_eq!(restored_text, "Dữ liệu bí mật nội bộ");
    delete_vault_entry_record(&db, &locked.id, false).expect("delete unlocked record");
}

#[test]
fn test_vault_blocks_system_and_adversarial_paths() {
    assert!(validate_vault_target_path(Path::new(r"C:\"), true).is_err());
    assert!(validate_vault_target_path(Path::new(r"C:\Windows"), true).is_err());
    assert!(validate_vault_target_path(Path::new(r"\\evil-host\share\doc.txt"), false).is_err());
    assert!(validate_vault_target_path(Path::new("C:\\Temp\\doc\u{202E}fdp.exe"), false).is_err());
}

#[test]
fn test_shredder_overwrites_csprng_renames_and_deletes_file() {
    let tmp = TempDir::new().expect("tempdir");
    let target = tmp.path().join("confidential_keys.txt");
    let original_bytes = b"TOP_SECRET_CREDENTIAL_BLOCK_0123456789_".repeat(512);
    fs::write(&target, &original_bytes).expect("write target");

    let mut saw_overwrite_diff = false;
    let mut saw_random_rename = false;
    let mut renamed_path_seen = PathBuf::new();

    let mut on_overwrite = |p: &Path| {
        let after = fs::read(p).expect("read after overwrite");
        assert_eq!(after.len(), original_bytes.len());
        assert_ne!(after, original_bytes, "CSPRNG pass must overwrite original bytes");
        assert!(
            !after.windows(16).any(|w| w == b"TOP_SECRET_CREDE"),
            "Zero original plaintext signature may remain after CSPRNG pass"
        );
        saw_overwrite_diff = true;
    };

    let mut on_rename = |p: &Path| {
        let fname = p.file_name().unwrap().to_string_lossy();
        assert!(fname.starts_with("ds_shred_"));
        assert_ne!(p, target.as_path());
        assert!(p.exists());
        renamed_path_seen = p.to_path_buf();
        saw_random_rename = true;
    };

    let shredded = shred_single_file(
        &target,
        2,
        Some(ShredObserver {
            on_after_overwrite: &mut on_overwrite,
            on_after_rename: &mut on_rename,
        }),
    )
    .expect("shred file");

    assert_eq!(shredded, original_bytes.len() as u64);
    assert!(saw_overwrite_diff);
    assert!(saw_random_rename);
    assert!(!target.exists(), "Original path must be deleted");
    assert!(!renamed_path_seen.exists(), "Renamed path must be deleted");
}

#[test]
fn test_shredder_directory_does_not_follow_junction_or_destroy_target() {
    let tmp = TempDir::new().expect("tempdir");
    let precious_dir = tmp.path().join("PreciousExternal");
    fs::create_dir_all(&precious_dir).expect("mkdir precious");
    let precious_file = precious_dir.join("keep_me.txt");
    fs::write(&precious_file, "NEVER DESTROY THIS").expect("write precious");

    // 1. Direct shred of an NTFS Junction must be hard-blocked
    let direct_junc = tmp.path().join("DirectJunction");
    junction::create(&precious_dir, &direct_junc).expect("create junction");
    let err = validate_shred_path(&direct_junc).expect_err("junction must be blocked");
    assert_eq!(blocked_code(&err), "SHRED_REPARSE_BLOCKED");

    // 2. Shredding a parent folder containing a child junction must shred regular files
    //    inside the folder without ever touching precious_dir/keep_me.txt!
    let victim_dir = tmp.path().join("VictimDir");
    fs::create_dir_all(&victim_dir).expect("mkdir victim");
    let victim_file = victim_dir.join("trash.log");
    fs::write(&victim_file, "dispose me").expect("write victim");
    let nested_junc = victim_dir.join("ChildJunction");
    junction::create(&precious_dir, &nested_junc).expect("create nested junction");

    let res = shred_files_secure(&[victim_dir.to_string_lossy().to_string()], 1, None)
        .expect("shred dir");
    assert_eq!(res.shredded_files, 1);
    assert!(!victim_file.exists());
    assert!(
        precious_file.is_file(),
        "External junction target file MUST remain 100% untouched!"
    );
    assert_eq!(fs::read_to_string(&precious_file).expect("read"), "NEVER DESTROY THIS");

    // Cleanup junctions before TempDir drops
    let _ = junction::delete(&direct_junc);
    let _ = junction::delete(&nested_junc);
}

#[test]
fn test_shredder_red_block_shield_blocks_system_bidi_unc_and_device_paths() {
    let adversarial = vec![
        r"C:\".to_string(),
        r"C:\Windows\System32".to_string(),
        r"\\attacker\share\secret.txt".to_string(),
        "C:\\Temp\\invoice\u{202E}fdp.exe".to_string(),
        r"\\.\PhysicalDrive0".to_string(),
        r"C:\Temp\CON.txt".to_string(),
    ];
    let report = inspect_shred_targets(&adversarial).expect("inspect");
    assert_eq!(report.targets.len(), adversarial.len());
    assert!(
        report.allowed_paths.is_empty(),
        "ZERO adversarial/system paths may ever enter shred allowlist"
    );
    assert!(report.targets.iter().all(|t| t.blocked));
}

#[test]
fn test_shredder_inspect_reports_honest_ssd_warning_when_on_ssd() {
    let tmp = TempDir::new().expect("tempdir");
    let f = tmp.path().join("sample.tmp");
    fs::write(&f, b"hello shredder").expect("write");

    let report = inspect_shred_targets(&[f.to_string_lossy().to_string()]).expect("inspect");
    assert_eq!(report.allowed_paths.len(), 1);
    assert_eq!(report.total_files, 1);
    if report.any_on_ssd {
        assert!(report.ssd_warning_vi.is_some());
        assert!(report.ssd_warning_en.is_some());
        assert_eq!(report.recommended_passes, 1);
    } else {
        assert_eq!(report.recommended_passes, 3);
    }
}

#[test]
fn test_dns_flush_and_inspect_under_as_invoker() {
    let flush = flush_dns_cache().expect("flush_dns_cache must work under asInvoker");
    assert!(flush.flushed);

    let report = inspect_dns_status().expect("inspect_dns_status");
    assert_eq!(report.providers.len(), 3);

    assert_eq!(classify_dns_ip("1.1.1.1").trust_level, DnsTrustLevel::TrustedPublic);
    assert_eq!(classify_dns_ip("192.168.1.1").trust_level, DnsTrustLevel::LocalRouter);
    assert_eq!(classify_dns_ip("45.33.32.156").trust_level, DnsTrustLevel::UnknownExternal);

    // Command injection red-team check on adapter name
    assert!(validate_adapter_name("Wi-Fi").is_ok());
    assert!(validate_adapter_name("Wi-Fi & calc.exe").is_err());
    assert!(validate_adapter_name("Ethernet; whoami").is_err());
    assert!(validate_adapter_name("Wi-Fi | powershell").is_err());
}

#[test]
fn test_smart_drive_optimize_never_defrags_ssd() {
    let ssd = plan_drive_optimize('c', DriveKind::Ssd).expect("ssd plan");
    assert_eq!(ssd.action, DriveOptimizeAction::TrimSsd);
    assert!(ssd.will_trim);
    assert!(!ssd.will_defrag, "SSD must NEVER be defragmented!");
    assert!(ssd.args.iter().any(|a| a == "/L"));
    assert!(!ssd.args.iter().any(|a| a.eq_ignore_ascii_case("/D")));

    let hdd = plan_drive_optimize('d', DriveKind::Hdd).expect("hdd plan");
    assert_eq!(hdd.action, DriveOptimizeAction::DefragHdd);
    assert!(hdd.will_defrag);
    assert!(!hdd.will_trim);

    let usb = plan_drive_optimize('e', DriveKind::Removable).expect("usb plan");
    assert_eq!(usb.action, DriveOptimizeAction::SkipUnsupported);

    assert!(plan_drive_optimize(';', DriveKind::Ssd).is_err());
}

#[test]
fn test_recycle_bin_i_file_binary_parser_v1_and_v2_vietnamese() {
    let orig_path = r"D:\Tài liệu\Báo cáo cuối năm 2026.xlsx";
    let utf16: Vec<u16> = orig_path.encode_utf16().chain(std::iter::once(0)).collect();
    // FILETIME for 2026-01-01T00:00:00Z: (1767225600 + 11644473600) * 10_000_000
    let ft: u64 = (1_767_225_600u64 + 11_644_473_600u64) * 10_000_000u64;

    // 1. Windows 10/11 Format v2
    let mut v2 = Vec::new();
    v2.extend_from_slice(&2u64.to_le_bytes());
    v2.extend_from_slice(&4096u64.to_le_bytes());
    v2.extend_from_slice(&ft.to_le_bytes());
    v2.extend_from_slice(&(utf16.len() as u32).to_le_bytes());
    for u in &utf16 {
        v2.extend_from_slice(&u.to_le_bytes());
    }

    let parsed_v2 = parse_recycle_i_bytes(&v2).expect("parse v2");
    assert_eq!(parsed_v2.format_version, 2);
    assert_eq!(parsed_v2.original_size, 4096);
    assert_eq!(parsed_v2.original_path, orig_path);
    assert!(parsed_v2.deleted_at_rfc3339.starts_with("2026-01-01T00:00:00"));

    // 2. Vista/Win7/Win8 Format v1 (fixed 520-byte path field)
    let mut v1 = Vec::new();
    v1.extend_from_slice(&1u64.to_le_bytes());
    v1.extend_from_slice(&9999u64.to_le_bytes());
    v1.extend_from_slice(&ft.to_le_bytes());
    let mut path_slot = vec![0u8; 520];
    for (idx, u) in utf16.iter().enumerate() {
        let bytes = u.to_le_bytes();
        path_slot[idx * 2] = bytes[0];
        path_slot[idx * 2 + 1] = bytes[1];
    }
    v1.extend_from_slice(&path_slot);

    let parsed_v1 = parse_recycle_i_bytes(&v1).expect("parse v1");
    assert_eq!(parsed_v1.format_version, 1);
    assert_eq!(parsed_v1.original_size, 9999);
    assert_eq!(parsed_v1.original_path, orig_path);

    // 3. Corrupt / truncated buffer must fail cleanly
    assert!(parse_recycle_i_bytes(&[0u8; 10]).is_err());
}

#[test]
fn test_live_system_metrics_hardware_audit_and_ecoqos_shield() {
    let snap = sample_live_system_metrics().expect("sample live metrics");
    assert!(snap.ram_total_bytes > 0);
    assert!(snap.process_count > 0);
    assert!((0.0..=100.0).contains(&snap.cpu_percent));
    assert!(!snap.drives.is_empty());

    let hw = inspect_hardware_health().expect("hardware health");
    assert!(hw.total_present_devices > 0);

    let disk_sec = inspect_drive_dirty_and_health().expect("disk & security health");
    assert!(!disk_sec.drives.is_empty());

    // Critical OS & self processes must be strictly protected from EcoQoS throttling
    assert!(is_ecoqos_protected_process(4, "System"));
    assert!(is_ecoqos_protected_process(std::process::id(), "cargo.exe"));
    assert!(is_ecoqos_protected_process(1234, "explorer.exe"));
    assert!(is_ecoqos_protected_process(1234, "csrss.exe"));
    assert!(is_ecoqos_protected_process(1234, "lsass.exe"));

    let err = throttle_process_ecoqos(4, true).expect_err("PID 4 must be blocked");
    assert_eq!(blocked_code(&err), "ECOQOS_PROTECTED_PROCESS");
    let err_self = throttle_process_ecoqos(std::process::id(), true)
        .expect_err("self PID must be blocked");
    assert_eq!(blocked_code(&err_self), "ECOQOS_PROTECTED_PROCESS");
}
