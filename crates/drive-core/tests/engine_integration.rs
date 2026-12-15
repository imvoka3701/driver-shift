use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use drive_core::db::Database;
use drive_core::engine::control::{FaultInjector, FaultPoint, TransferControl};
use drive_core::engine::executor::{EngineConfig, TransferEngine};
use drive_core::error::{DriveShiftError, Result};
use drive_core::models::{
    DetectedSwapFsState, HealthStatus, JobRequest, JobStatus, MoveMode, RecoveryAction,
    SafetySeverity, VerifyLevel,
};
use drive_core::safety::{
    evaluate_safety_rules, resolve_unique_target, validate_queue_consistency,
};
use drive_core::win_api::drives::list_drives;
use drive_core::win_api::extended_path::to_extended_path;
use drive_core::win_api::fs_ops::{get_file_attributes, set_file_attributes};
use drive_core::win_api::junction::{create_junction, is_junction, verify_junction_and_probe};
use tempfile::TempDir;

fn test_engine(db: Database) -> TransferEngine {
    TransferEngine::new(db).with_config(EngineConfig {
        allow_same_drive_junction_for_tests: true,
        force_full_copy_same_volume: true,
    })
}

fn create_sample_tree(root: &Path) {
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("hello.txt"), b"Hello DriveShift zero-data-loss!").unwrap();
    fs::write(root.join("sub").join("data.bin"), vec![42u8; 128 * 1024]).unwrap();
    fs::write(root.join("empty.txt"), b"").unwrap();
}

#[test]
fn test_sqlite_wal_and_synchronous_full() {
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("state.db");
    let db = Database::open(&db_path).unwrap();

    let journal = db.get_pragma_string("journal_mode").unwrap();
    let sync = db.get_pragma_string("synchronous").unwrap();
    let fk = db.get_pragma_string("foreign_keys").unwrap();

    assert_eq!(journal.to_ascii_lowercase(), "wal");
    assert_eq!(sync, "2"); // 2 == FULL in SQLite
    assert_eq!(fk, "1");

    db.set_setting("default_target_root", r"D:\DriveShift_Vault")
        .unwrap();
    assert_eq!(
        db.get_setting("default_target_root").unwrap().as_deref(),
        Some(r"D:\DriveShift_Vault")
    );
}

#[test]
fn test_windows_drives_detection_under_as_invoker() {
    let drives = list_drives().expect("list_drives should succeed without admin");
    assert!(!drives.is_empty(), "Expected at least one Windows drive");
    let sys = drives.iter().find(|d| d.is_system_drive);
    assert!(sys.is_some(), "Expected a system drive (usually C:)");
    let sys = sys.unwrap();
    assert!(sys.supports_junction, "System drive should be NTFS");
    assert!(sys.total_bytes > 0);
}

#[test]
fn test_safety_guardrails_red_blocks_and_collisions() {
    // 1. C:\Windows -> Blocked
    let issues = evaluate_safety_rules(
        Path::new(r"C:\Windows"),
        Path::new(r"D:\Vault\Windows"),
        true,
        MoveMode::Junction,
        false,
        None,
        None,
    );
    assert!(issues.iter().any(|i| i.severity == SafetySeverity::Blocked));

    // 2. Drive root -> Blocked
    let issues = evaluate_safety_rules(
        Path::new(r"C:\"),
        Path::new(r"D:\Vault\Root"),
        true,
        MoveMode::Standard,
        false,
        None,
        None,
    );
    assert!(issues.iter().any(|i| i.code == "DRIVE_ROOT"));

    // 3. OneDrive folder -> Blocked
    let issues = evaluate_safety_rules(
        Path::new(r"C:\Users\Alice\OneDrive\Documents"),
        Path::new(r"D:\Vault\Documents"),
        true,
        MoveMode::KnownFolder,
        true,
        None,
        None,
    );
    assert!(issues.iter().any(|i| i.code == "ONEDRIVE_MANAGED"));

    // 4. Target inside Source -> Blocked
    let issues = evaluate_safety_rules(
        Path::new(r"C:\Projects\MyApp"),
        Path::new(r"C:\Projects\MyApp\Sub\Moved"),
        true,
        MoveMode::Standard,
        false,
        None,
        None,
    );
    assert!(issues.iter().any(|i| i.code == "TARGET_INSIDE_SOURCE"));

    // 5. Single file with Junction -> Blocked
    let issues = evaluate_safety_rules(
        Path::new(r"C:\Videos\clip.mp4"),
        Path::new(r"D:\Vault\clip.mp4"),
        false,
        MoveMode::Junction,
        false,
        None,
        None,
    );
    assert!(issues.iter().any(|i| i.code == "JUNCTION_FILE_UNSUPPORTED"));

    // 6. Queue overlap detection
    let overlap_jobs = vec![
        JobRequest {
            source_path: r"C:\Work\Repo".into(),
            target_path: r"D:\Vault\Repo".into(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        },
        JobRequest {
            source_path: r"C:\Work\Repo\node_modules".into(),
            target_path: r"D:\Vault\node_modules".into(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        },
    ];
    assert!(validate_queue_consistency(&overlap_jobs).is_err());

    // 7. Target collision disambiguation
    let tmp = TempDir::new().unwrap();
    let vault = tmp.path().join("Vault");
    fs::create_dir_all(&vault).unwrap();
    let mut taken = HashSet::new();
    let t1 = resolve_unique_target(Path::new(r"C:\ProjA\node_modules"), &vault, &taken);
    taken.insert(t1.to_string_lossy().to_ascii_lowercase());
    let t2 = resolve_unique_target(Path::new(r"C:\ProjB\node_modules"), &vault, &taken);
    assert_ne!(t1, t2);
    assert!(t2.to_string_lossy().contains("ProjB_node_modules"));
}

#[test]
fn test_difficult_data_vietnamese_long_path_zero_byte_readonly_nested_junction() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("DuAn_Tiếng_Việt");
    let dst = tmp.path().join("Vault").join("DuAn_Tiếng_Việt");
    let external = tmp.path().join("ExternalTarget");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&external).unwrap();
    fs::write(external.join("do_not_delete.txt"), b"external data must survive").unwrap();

    // 1. Vietnamese + Emoji filename
    fs::write(src.join("Báo cáo quý 4 🚀.txt"), "Xin chào Việt Nam!".as_bytes()).unwrap();

    // 2. Zero-byte file
    fs::write(src.join("zero.bin"), b"").unwrap();

    // 3. Read-only file (simulating .git/objects)
    let git_obj_dir = src.join(".git").join("objects").join("ab");
    fs::create_dir_all(&git_obj_dir).unwrap();
    let ro_file = git_obj_dir.join("cdef0123456789");
    fs::write(&ro_file, b"immutable git object").unwrap();
    let orig_attrs = get_file_attributes(&ro_file).unwrap();
    set_file_attributes(&ro_file, orig_attrs | 0x01).unwrap(); // FILE_ATTRIBUTE_READONLY

    // 4. Deep path > 300 characters (exceeds MAX_PATH = 260!)
    let mut deep = to_extended_path(&src);
    for i in 0..10 {
        deep = deep.join(format!("very_long_directory_segment_number_{i:02}_padding_xyz"));
    }
    fs::create_dir_all(&deep).unwrap();
    let deep_file = deep.join("deep_payload.txt");
    assert!(deep_file.to_string_lossy().len() > 300);
    fs::write(&deep_file, b"deep path survived!").unwrap();

    // 5. Nested NTFS Junction inside source pointing to external dir
    let nested_junc = src.join("linked_ext");
    create_junction(&nested_junc, &external).unwrap();

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone());
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    let done = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .expect("Difficult data junction move must succeed");
    assert_eq!(done.status, JobStatus::Completed);

    // Junction at original path works seamlessly
    verify_junction_and_probe(&src, &dst).unwrap();
    assert_eq!(
        fs::read_to_string(src.join("Báo cáo quý 4 🚀.txt")).unwrap(),
        "Xin chào Việt Nam!"
    );
    assert_eq!(fs::metadata(src.join("zero.bin")).unwrap().len(), 0);

    // Read-only attribute preserved on destination & old source cleaned cleanly
    let dst_ro = dst.join(".git").join("objects").join("ab").join("cdef0123456789");
    assert_eq!(fs::read(&dst_ro).unwrap(), b"immutable git object");
    assert_ne!(get_file_attributes(&dst_ro).unwrap() & 0x01, 0);

    // Deep >300 char file intact on destination
    let mut dst_deep = to_extended_path(&dst);
    for i in 0..10 {
        dst_deep = dst_deep.join(format!("very_long_directory_segment_number_{i:02}_padding_xyz"));
    }
    assert_eq!(
        fs::read(dst_deep.join("deep_payload.txt")).unwrap(),
        b"deep path survived!"
    );

    // External target of nested junction was NEVER deleted, and nested junction was recreated!
    assert_eq!(
        fs::read(external.join("do_not_delete.txt")).unwrap(),
        b"external data must survive"
    );
    assert!(is_junction(&dst.join("linked_ext")));
}

struct CorruptTargetByteFault;
impl FaultInjector for CorruptTargetByteFault {
    fn trigger(
        &self,
        point: FaultPoint,
        _job_id: &str,
        _source_path: &Path,
        target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        if point == FaultPoint::AfterCopyBeforeVerify {
            let f = target_path.join("hello.txt");
            let mut bytes = fs::read(&f).unwrap();
            bytes[0] ^= 0xFF; // Flip 1 single byte on destination disk!
            fs::write(&f, &bytes).unwrap();
        }
        Ok(())
    }
}

#[test]
fn test_fault_injection_corrupted_byte_halts_verify_and_preserves_source() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("OrigApp");
    let dst = tmp.path().join("Vault").join("OrigApp");
    create_sample_tree(&src);

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone()).with_fault_injector(Arc::new(CorruptTargetByteFault));
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    let err = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .expect_err("Corrupted target byte MUST fail BLAKE3 disk verification");
    assert!(matches!(err, DriveShiftError::VerificationFailed { .. }));

    let updated = db.get_job(&job.id).unwrap();
    assert_eq!(updated.status, JobStatus::FailedVerify);

    // Core Invariant #1: Original source is 100% intact and NOT a junction!
    assert!(!is_junction(&src));
    assert_eq!(
        fs::read(src.join("hello.txt")).unwrap(),
        b"Hello DriveShift zero-data-loss!"
    );
}

struct FailBeforeJunctionFault;
impl FaultInjector for FailBeforeJunctionFault {
    fn trigger(
        &self,
        point: FaultPoint,
        _job_id: &str,
        _source_path: &Path,
        _target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        if point == FaultPoint::AfterSwapRenameBeforeJunction {
            return Err(DriveShiftError::Other(
                "Simulated failure during junction creation".into(),
            ));
        }
        Ok(())
    }
}

#[test]
fn test_fault_injection_swap_failure_rolls_back_cleanly() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("SwapFailApp");
    let dst = tmp.path().join("Vault").join("SwapFailApp");
    create_sample_tree(&src);

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone()).with_fault_injector(Arc::new(FailBeforeJunctionFault));
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    let res = engine.execute_job(&job.id, &TransferControl::new(), None);
    assert!(res.is_err());

    let updated = db.get_job(&job.id).unwrap();
    assert_eq!(updated.status, JobStatus::Reverted);
    assert!(updated.backup_temp_path.is_none());

    // Source must be restored back to real directory, no broken junction, no leftover backup!
    assert!(src.exists() && !is_junction(&src));
    assert_eq!(
        fs::read(src.join("hello.txt")).unwrap(),
        b"Hello DriveShift zero-data-loss!"
    );
}

struct MidCopyWriterFault;
impl FaultInjector for MidCopyWriterFault {
    fn trigger(
        &self,
        point: FaultPoint,
        _job_id: &str,
        source_path: &Path,
        _target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        if point == FaultPoint::BeforeSwapRename {
            // Simulate an app modifying an existing file + creating a brand new file
            // AFTER Pass 1 & Verify finished, right before atomic Rename freeze!
            let mut f = OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(source_path.join("hello.txt"))
                .unwrap();
            f.write_all(b"UPDATED AFTER PASS 1 - MUST NOT BE LOST!").unwrap();
            fs::write(source_path.join("late_arrival.txt"), b"brand new file").unwrap();
        }
        Ok(())
    }
}

#[test]
fn test_zero_toctou_final_delta_sync_catches_mid_copy_modification() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("ActiveApp");
    let dst = tmp.path().join("Vault").join("ActiveApp");
    create_sample_tree(&src);

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone()).with_fault_injector(Arc::new(MidCopyWriterFault));
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    let done = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .expect("Zero-TOCTOU final delta sync must capture late writes");
    assert_eq!(done.status, JobStatus::Completed);

    // Reading through the Junction must yield the LATE modified bytes AND the brand new file!
    assert_eq!(
        fs::read(src.join("hello.txt")).unwrap(),
        b"UPDATED AFTER PASS 1 - MUST NOT BE LOST!"
    );
    assert_eq!(
        fs::read(src.join("late_arrival.txt")).unwrap(),
        b"brand new file"
    );
}

#[test]
fn test_safety_net_24h_hold_and_purge() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("HoldApp");
    let dst = tmp.path().join("Vault").join("HoldApp");
    create_sample_tree(&src);

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone());
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: true,
            known_folder_guid: None,
        })
        .unwrap();

    let held = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .unwrap();
    assert_eq!(held.status, JobStatus::SafetyHold);
    let bak = Path::new(held.backup_temp_path.as_ref().unwrap()).to_path_buf();
    assert!(bak.exists(), "Safety backup folder must still exist during SAFETY_HOLD");
    verify_junction_and_probe(&src, &dst).unwrap();

    // User verifies app runs well and clicks Purge
    let freed = engine.purge_safety_backup(&job.id).unwrap();
    assert!(freed > 0);
    assert!(!bak.exists(), "Safety backup folder must be removed after purge");
    assert_eq!(db.get_job(&job.id).unwrap().status, JobStatus::Completed);
    verify_junction_and_probe(&src, &dst).unwrap();
}

#[test]
fn test_crash_recovery_resume_and_rollback_after_rename() {
    // Subcase A: Crash after Rename (before Junction created) -> Resume completes cleanly
    {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("CrashResume");
        let dst = tmp.path().join("Vault").join("CrashResume");
        create_sample_tree(&src);

        let db = Database::open_in_memory().unwrap();
        let engine = test_engine(db.clone());
        let job = db
            .create_job(&JobRequest {
                source_path: src.to_string_lossy().to_string(),
                target_path: dst.to_string_lossy().to_string(),
                mode: MoveMode::Junction,
                verify_level: VerifyLevel::Blake3,
                keep_safety_backup: false,
                known_folder_guid: None,
            })
            .unwrap();

        // Simulate power loss right after Copy+Verify+Rename:
        fs::create_dir_all(&dst).unwrap();
        fs::write(dst.join("hello.txt"), b"Hello DriveShift zero-data-loss!").unwrap();
        fs::create_dir_all(dst.join("sub")).unwrap();
        fs::write(dst.join("sub").join("data.bin"), vec![42u8; 128 * 1024]).unwrap();
        fs::write(dst.join("empty.txt"), b"").unwrap();

        let bak = tmp.path().join("CrashResume._driveshift_bak_sim");
        fs::rename(&src, &bak).unwrap();
        db.set_backup_temp_path(&job.id, Some(&bak.to_string_lossy()))
            .unwrap();
        db.update_job_status(&job.id, JobStatus::Swapping, None, None)
            .unwrap();

        let interrupted = engine.inspect_interrupted_jobs().unwrap();
        assert_eq!(interrupted.len(), 1);
        assert_eq!(
            interrupted[0].detected_fs_state,
            DetectedSwapFsState::RenamedNoJunction
        );

        let recovered = engine
            .recover_job(&job.id, RecoveryAction::Resume, &TransferControl::new(), None)
            .unwrap();
        assert_eq!(recovered.status, JobStatus::Completed);
        verify_junction_and_probe(&src, &dst).unwrap();
        assert!(!bak.exists());
    }

    // Subcase B: Crash after Rename -> Rollback restores original folder and deletes partial target
    {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("CrashRollback");
        let dst = tmp.path().join("Vault").join("CrashRollback");
        create_sample_tree(&src);

        let db = Database::open_in_memory().unwrap();
        let engine = test_engine(db.clone());
        let job = db
            .create_job(&JobRequest {
                source_path: src.to_string_lossy().to_string(),
                target_path: dst.to_string_lossy().to_string(),
                mode: MoveMode::Junction,
                verify_level: VerifyLevel::Blake3,
                keep_safety_backup: false,
                known_folder_guid: None,
            })
            .unwrap();

        fs::create_dir_all(&dst).unwrap();
        fs::write(dst.join("partial.tmp"), b"incomplete").unwrap();
        let bak = tmp.path().join("CrashRollback._driveshift_bak_sim");
        fs::rename(&src, &bak).unwrap();
        db.set_target_created_by_job(&job.id, true).unwrap();
        db.set_backup_temp_path(&job.id, Some(&bak.to_string_lossy()))
            .unwrap();
        db.update_job_status(&job.id, JobStatus::Swapping, None, None)
            .unwrap();

        let reverted = engine
            .recover_job(
                &job.id,
                RecoveryAction::Rollback,
                &TransferControl::new(),
                None,
            )
            .unwrap();
        assert_eq!(reverted.status, JobStatus::Reverted);
        assert!(src.exists() && !is_junction(&src));
        assert!(!bak.exists());
        assert!(!dst.exists());
        assert_eq!(
            fs::read(src.join("hello.txt")).unwrap(),
            b"Hello DriveShift zero-data-loss!"
        );
    }
}

#[test]
fn test_vault_health_check_relink_and_atomic_1_click_restore() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("MyIDE");
    let dst = tmp.path().join("Vault").join("MyIDE");
    let dst_moved = tmp.path().join("Vault2").join("MyIDE");
    create_sample_tree(&src);

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone());
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .unwrap();

    // 1. Health check reports HEALTHY
    let vault = engine.recheck_vault_health().unwrap();
    assert_eq!(vault.len(), 1);
    assert_eq!(vault[0].health_status, HealthStatus::Healthy);
    let item_id = vault[0].id.clone();

    // 2. Simulate user manually moving target folder -> Health check detects BROKEN -> Relink fixes it!
    fs::create_dir_all(dst_moved.parent().unwrap()).unwrap();
    fs::rename(&dst, &dst_moved).unwrap();
    let vault_broken = engine.recheck_vault_health().unwrap();
    assert_eq!(vault_broken[0].health_status, HealthStatus::Broken);

    let relinked = engine.relink_relocated_item(&item_id, &dst_moved).unwrap();
    assert_eq!(relinked.health_status, HealthStatus::Healthy);
    verify_junction_and_probe(&src, &dst_moved).unwrap();

    // 3. Atomic 1-click Restore brings real files back to original path and removes secondary copy!
    let restore_job = engine
        .restore_relocated_item(&item_id, &TransferControl::new(), None)
        .unwrap();
    assert_eq!(restore_job.status, JobStatus::Completed);
    assert!(src.exists() && !is_junction(&src));
    assert!(!dst_moved.exists());
    assert!(db.list_relocated_items().unwrap().is_empty());
    assert_eq!(
        fs::read(src.join("hello.txt")).unwrap(),
        b"Hello DriveShift zero-data-loss!"
    );
}

#[test]
fn test_pause_and_resume_with_checkpoint() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("PauseApp");
    let dst = tmp.path().join("Vault").join("PauseApp");
    create_sample_tree(&src);

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone());
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Standard,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    // Pause before copying begins
    let ctrl = TransferControl::new();
    ctrl.request_pause();
    let paused_res = engine.execute_job(&job.id, &ctrl, None);
    assert!(matches!(paused_res, Err(DriveShiftError::Paused)));
    assert_eq!(db.get_job(&job.id).unwrap().status, JobStatus::Paused);
    assert!(src.exists(), "Source must remain intact while paused");

    // Resume from checkpoint -> completes & removes source cleanly
    ctrl.clear_pause();
    let done = engine.execute_job(&job.id, &ctrl, None).unwrap();
    assert_eq!(done.status, JobStatus::Completed);
    assert!(!src.exists());
    assert_eq!(
        fs::read(dst.join("hello.txt")).unwrap(),
        b"Hello DriveShift zero-data-loss!"
    );
}

#[test]
fn test_standard_move_same_volume_fast_path() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("QuickMovie.mp4");
    let dst = tmp.path().join("Vault").join("QuickMovie.mp4");
    fs::write(&src, b"fake 4k movie bytes").unwrap();

    let db = Database::open_in_memory().unwrap();
    // Production config: same-volume Standard move uses instant atomic rename!
    let engine = TransferEngine::new(db.clone());
    let job = db
        .create_job(&JobRequest {
            source_path: src.to_string_lossy().to_string(),
            target_path: dst.to_string_lossy().to_string(),
            mode: MoveMode::Standard,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    let done = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .unwrap();
    assert_eq!(done.status, JobStatus::Completed);
    assert!(!src.exists());
    assert_eq!(fs::read(&dst).unwrap(), b"fake 4k movie bytes");
}

#[test]
fn test_smart_disk_scanner_categorization_and_reparse_skip() {
    use drive_core::scanner::{scan_candidates, ScanCategory};
    use std::sync::atomic::AtomicBool;

    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("ScanRoot");
    fs::create_dir_all(&root).unwrap();

    // 1. Dev project folder
    let proj = root.join("my-rust-app");
    fs::create_dir_all(&proj).unwrap();
    fs::write(proj.join("Cargo.toml"), b"[package]\nname = \"demo\"\n").unwrap();
    fs::write(proj.join("blob.bin"), vec![1u8; 4096]).unwrap();

    // 2. Standalone large file
    fs::write(root.join("big_video.mkv"), vec![2u8; 8192]).unwrap();

    // 3. Top-level junction pointing to an external large folder -> MUST be skipped!
    let ext = tmp.path().join("ExternalBig");
    fs::create_dir_all(&ext).unwrap();
    fs::write(ext.join("huge.bin"), vec![3u8; 32768]).unwrap();
    create_junction(&root.join("AlreadyLinked"), &ext).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let candidates = scan_candidates(&root, 1024, &cancel).unwrap();

    assert_eq!(candidates.len(), 2, "Junction candidate should be skipped");
    assert_eq!(candidates[0].name, "big_video.mkv");
    assert_eq!(candidates[0].category, ScanCategory::LargeStandaloneFile);
    assert_eq!(candidates[0].recommended_mode, MoveMode::Standard);

    assert_eq!(candidates[1].name, "my-rust-app");
    assert_eq!(candidates[1].category, ScanCategory::DevProjectOrTool);
    assert_eq!(candidates[1].recommended_mode, MoveMode::Junction);
}

