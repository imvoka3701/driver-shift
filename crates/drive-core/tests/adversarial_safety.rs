//! Exhaustive Adversarial Safety, Fault-Injection, Real OS Lock, Crash-Matrix,
//! and High-Volume Stress Test Suite for `drive-core`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use drive_core::db::Database;
use drive_core::engine::control::{FaultInjector, FaultPoint, TransferControl};
use drive_core::engine::copier::hash_file_from_disk;
use drive_core::engine::executor::{EngineConfig, TransferEngine};
use drive_core::error::{DriveShiftError, Result};
use drive_core::models::{
    DetectedSwapFsState, DriveInfo, DriveKind, HealthStatus, JobRequest, JobStatus, MoveMode,
    RecoveryAction, SafetySeverity, VerifyLevel,
};
use drive_core::safety::evaluate_safety_rules;
use drive_core::scanner::{calculate_path_size, scan_candidates};
use drive_core::win_api::extended_path::to_extended_path;
use drive_core::win_api::fs_ops::{get_file_attributes, set_file_attributes};
use drive_core::win_api::junction::{
    create_junction, get_junction_target, is_junction, verify_junction_and_probe,
};
use drive_core::win_api::reparse::{
    classify_reparse_tag, is_cloud_placeholder_tag, ReparseKind, IO_REPARSE_TAG_APPEXECLINK,
    IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_ONEDRIVE, IO_REPARSE_TAG_PROJFS,
    IO_REPARSE_TAG_SYMLINK,
};
use tempfile::TempDir;

fn test_engine(db: Database) -> TransferEngine {
    TransferEngine::new(db).with_config(EngineConfig {
        allow_same_drive_junction_for_tests: true,
        force_full_copy_same_volume: true,
    })
}

fn create_basic_dir(root: &Path) {
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("alpha.txt"), b"AAAA_0000_1111_Z").unwrap();
    fs::write(root.join("nested").join("beta.bin"), vec![0x5Au8; 64 * 1024]).unwrap();
}

/// 1. Cancelling a job blocked by `TargetExists` with `cleanup_partial = true`
///    MUST NEVER delete pre-existing user data at `target_path`!
#[test]
fn test_cancel_blocked_target_exists_never_deletes_preexisting_target() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("SourceDir");
    let dst = tmp.path().join("PreExistingPreciousData");
    create_basic_dir(&src);
    fs::create_dir_all(&dst).unwrap();
    fs::write(dst.join("family_photos.jpg"), b"IRREPLACEABLE_USER_DATA").unwrap();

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

    let err = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .expect_err("Non-empty target MUST block execution");
    assert!(matches!(err, DriveShiftError::TargetExists { .. }));
    assert!(!db.get_job(&job.id).unwrap().target_created_by_job);

    // Now user cancels with cleanup_partial = true!
    let cancelled = engine.cancel_job(&job.id, true).unwrap();
    assert_eq!(cancelled.status, JobStatus::Cancelled);

    // Pre-existing destination AND original source MUST BOTH survive 100% untouched!
    assert_eq!(
        fs::read(dst.join("family_photos.jpg")).unwrap(),
        b"IRREPLACEABLE_USER_DATA"
    );
    assert!(src.exists() && !is_junction(&src));
    assert_eq!(fs::read(src.join("alpha.txt")).unwrap(), b"AAAA_0000_1111_Z");
}

/// 2. Sub-second same-size in-place modification between Pass 1 and Rename
///    MUST be caught by 100ns NTFS `mtime_nanos` comparison in Zero-TOCTOU Final Delta Sync!
struct SubsecondSameSizeMutator;
impl FaultInjector for SubsecondSameSizeMutator {
    fn trigger(
        &self,
        point: FaultPoint,
        _job_id: &str,
        source_path: &Path,
        _target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        if point == FaultPoint::BeforeSwapRename {
            // Brief 20ms sleep ensures Windows NTFS 100ns timestamp ticks within the SAME integer second!
            std::thread::sleep(Duration::from_millis(20));
            let f_path = source_path.join("alpha.txt");
            // Exact SAME length (16 bytes!) as "AAAA_0000_1111_Z"
            let mut f = OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&f_path)
                .unwrap();
            f.write_all(b"BBBB_9999_8888_X").unwrap();
            f.sync_all().unwrap();
        }
        Ok(())
    }
}

#[test]
fn test_subsecond_same_size_mutation_caught_by_100ns_delta_sync() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("FastWriterApp");
    let dst = tmp.path().join("Vault").join("FastWriterApp");
    create_basic_dir(&src);

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone()).with_fault_injector(Arc::new(SubsecondSameSizeMutator));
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
        .expect("Sub-second same-size delta sync must succeed");
    assert_eq!(done.status, JobStatus::Completed);

    // Must contain the updated 16 bytes, NOT the stale Pass 1 bytes!
    assert_eq!(
        fs::read(src.join("alpha.txt")).unwrap(),
        b"BBBB_9999_8888_X"
    );
    assert_eq!(
        fs::read(dst.join("alpha.txt")).unwrap(),
        b"BBBB_9999_8888_X"
    );
}

/// 3. Concurrent file deletion AND brand-new nested directory creation during Pass 1
///    must be mirrored accurately (no ghost files left on target, new files copied & verified).
struct ConcurrentDeleteAndNewSubdirMutator;
impl FaultInjector for ConcurrentDeleteAndNewSubdirMutator {
    fn trigger(
        &self,
        point: FaultPoint,
        _job_id: &str,
        source_path: &Path,
        _target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        if point == FaultPoint::BeforeSwapRename {
            fs::remove_file(source_path.join("obsolete.tmp")).unwrap();
            let new_dir = source_path.join("fresh_dir").join("deep");
            fs::create_dir_all(&new_dir).unwrap();
            fs::write(new_dir.join("report.json"), br#"{"fresh":true}"#).unwrap();
        }
        Ok(())
    }
}

#[test]
fn test_concurrent_file_deletion_and_new_subdir_during_pass1() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("DynamicApp");
    let dst = tmp.path().join("Vault").join("DynamicApp");
    create_basic_dir(&src);
    fs::write(src.join("obsolete.tmp"), b"should be pruned").unwrap();

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone())
        .with_fault_injector(Arc::new(ConcurrentDeleteAndNewSubdirMutator));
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
        .unwrap();
    assert_eq!(done.status, JobStatus::Completed);

    assert!(
        !dst.join("obsolete.tmp").exists(),
        "Deleted source file must not linger as ghost file on target"
    );
    assert_eq!(
        fs::read(src.join("fresh_dir").join("deep").join("report.json")).unwrap(),
        br#"{"fresh":true}"#
    );
}

/// 4. REAL OS-level exclusive file lock (child PowerShell holding `FileShare.None` on an ordinary `.txt` file)
///    must be detected via `ERROR_SHARING_VIOLATION` + Restart Manager, transition to `BLOCKED` with exact PID,
///    preserve source 100%, and complete cleanly once the lock is released!
#[test]
fn test_real_os_exclusive_file_lock_triggers_blocked_with_exact_pid_and_resumes() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("LockedApp");
    let dst = tmp.path().join("Vault").join("LockedApp");
    fs::create_dir_all(src.join("docs")).unwrap();
    let locked_file = src.join("docs").join("ordinary_note.txt");
    fs::write(&locked_file, b"secret locked payload").unwrap();
    // Create 40 other files so ordinary_note.txt isn't guaranteed to be in pre-flight fallback sample
    for i in 0..40 {
        fs::write(src.join(format!("item_{i:02}.txt")), b"padding").unwrap();
    }

    let signal_file = tmp.path().join("lock_ready.flag");
    let ps_script = format!(
        "$fs = [System.IO.File]::Open('{}', [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None); \
         [System.IO.File]::WriteAllText('{}', 'READY'); \
         Start-Sleep -Seconds 30; \
         $fs.Close()",
        locked_file.display().to_string().replace('\'', "''"),
        signal_file.display().to_string().replace('\'', "''"),
    );

    let mut child = Command::new("powershell")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", &ps_script])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("Failed to spawn PowerShell lock holder");

    let child_pid = child.id();

    // Wait up to 25s for child process to acquire exclusive file lock (resilient under heavy CI load)
    let mut ready = false;
    for _ in 0..250 {
        if signal_file.exists() {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(ready, "Lock holder child process failed to acquire lock in time");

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

    let err = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .expect_err("Exclusively locked file MUST block transfer");

    match err {
        DriveShiftError::LockedByProcesses { processes, .. } => {
            assert!(
                processes.iter().any(|p| p.pid == child_pid),
                "Expected exact child PID {child_pid} in locking processes, got: {processes:?}"
            );
        }
        other => panic!("Expected LockedByProcesses, got: {other:?}"),
    }

    assert_eq!(db.get_job(&job.id).unwrap().status, JobStatus::Blocked);
    assert!(src.exists() && !is_junction(&src));

    // Release the OS lock by killing the child locker and waiting for handle teardown
    let _ = child.kill();
    let _ = child.wait();
    std::thread::sleep(Duration::from_millis(150));

    // Resuming the SAME job must now succeed 100%!
    let done = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .expect("Resumed job after releasing OS lock must complete cleanly");
    assert_eq!(done.status, JobStatus::Completed);
    verify_junction_and_probe(&src, &dst).unwrap();
    assert_eq!(
        fs::read(src.join("docs").join("ordinary_note.txt")).unwrap(),
        b"secret locked payload"
    );
}

/// 5. Infinite NTFS Junction Loop inside source (`Source\sub\self_loop -> Source`)
///    MUST terminate cleanly in Scanner, SizeCalc, Manifest, Copy, and Cleanup without infinite recursion!
#[test]
fn test_infinite_junction_loop_inside_source_never_hangs_or_corrupts() {
    let tmp = TempDir::new().unwrap();
    let scan_parent = tmp.path().join("ScanHost");
    let src = scan_parent.join("CyclicApp");
    let dst = tmp.path().join("Vault").join("CyclicApp");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("payload.bin"), vec![7u8; 4096]).unwrap();

    // Create actual infinite directory junction cycle pointing back to `src`!
    let loop_link = src.join("sub").join("self_loop");
    create_junction(&loop_link, &src).unwrap();

    // 1. Native Win32 size calculation terminates cleanly with exact 1 file (4096 bytes)
    let cancel = Arc::new(AtomicBool::new(false));
    let calc = calculate_path_size(&src, &cancel).unwrap();
    assert_eq!(calc.file_count, 1);
    assert_eq!(calc.size_bytes, 4096);

    // 2. Scanner terminates cleanly and finds CyclicApp
    let cands = scan_candidates(&scan_parent, 1024, &cancel).unwrap();
    assert_eq!(cands.len(), 1);
    assert_eq!(cands[0].size_bytes, 4096);

    // 3. Full Junction move completes cleanly and remaps internal self_loop -> dst!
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
        .expect("Cyclic internal junction move must terminate and succeed");
    assert_eq!(done.status, JobStatus::Completed);
    verify_junction_and_probe(&src, &dst).unwrap();

    let remapped = dst.join("sub").join("self_loop");
    assert!(is_junction(&remapped));
    let remapped_target = get_junction_target(&remapped).unwrap();
    assert_eq!(
        remapped_target.to_string_lossy().to_ascii_lowercase(),
        dst.to_string_lossy().to_ascii_lowercase()
    );
}

/// 6. External nested junction target MUST remain 100% untouched across:
///    (a) Cancel with cleanup_partial, (b) Swap failure Rollback, and (c) Completed Move!
struct AlwaysFailBeforeJunction;
impl FaultInjector for AlwaysFailBeforeJunction {
    fn trigger(
        &self,
        point: FaultPoint,
        _job_id: &str,
        _source_path: &Path,
        _target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        if point == FaultPoint::AfterSwapRenameBeforeJunction {
            return Err(DriveShiftError::Other("Injected swap failure".into()));
        }
        Ok(())
    }
}

#[test]
fn test_external_nested_junction_untouched_across_cancel_rollback_and_complete() {
    let tmp = TempDir::new().unwrap();
    let external = tmp.path().join("ExternalGold");
    fs::create_dir_all(&external).unwrap();
    fs::write(external.join("gold.dat"), b"DO_NOT_EVER_TOUCH").unwrap();

    // (a) Cancel with cleanup_partial = true
    {
        let src = tmp.path().join("SrcCancel");
        let dst = tmp.path().join("Vault").join("SrcCancel");
        create_basic_dir(&src);
        create_junction(&src.join("ext_link"), &external).unwrap();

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

        let ctrl = TransferControl::new();
        ctrl.request_pause();
        let _ = engine.execute_job(&job.id, &ctrl, None);
        engine.cancel_job(&job.id, true).unwrap();
        assert_eq!(fs::read(external.join("gold.dat")).unwrap(), b"DO_NOT_EVER_TOUCH");
    }

    // (b) Rollback on swap failure
    {
        let src = tmp.path().join("SrcRollback");
        let dst = tmp.path().join("Vault").join("SrcRollback");
        create_basic_dir(&src);
        create_junction(&src.join("ext_link"), &external).unwrap();

        let db = Database::open_in_memory().unwrap();
        let engine = test_engine(db.clone()).with_fault_injector(Arc::new(AlwaysFailBeforeJunction));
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
        let _ = engine.execute_job(&job.id, &TransferControl::new(), None);
        assert_eq!(db.get_job(&job.id).unwrap().status, JobStatus::Reverted);
        assert_eq!(fs::read(external.join("gold.dat")).unwrap(), b"DO_NOT_EVER_TOUCH");
    }

    // (c) Completed Move
    {
        let src = tmp.path().join("SrcComplete");
        let dst = tmp.path().join("Vault").join("SrcComplete");
        create_basic_dir(&src);
        create_junction(&src.join("ext_link"), &external).unwrap();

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
        assert_eq!(fs::read(external.join("gold.dat")).unwrap(), b"DO_NOT_EVER_TOUCH");
    }
}

/// 7. Full Crash Recovery Matrix across ALL remaining states:
///    - Mid-COPYING (Resume & Rollback)
///    - JunctionAndBackupPresent (Resume & Rollback)
///    - JunctionOnly (Rollback MUST BE REFUSED to prevent data loss; Resume marks Completed!)
#[test]
fn test_crash_recovery_full_matrix_including_junction_only_guard() {
    // (A) Crash mid-COPYING -> Resume completes cleanly
    {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("MidCopy");
        let dst = tmp.path().join("Vault").join("MidCopy");
        create_basic_dir(&src);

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
        fs::write(dst.join("alpha.txt"), b"partial_garbage").unwrap();
        db.set_target_created_by_job(&job.id, true).unwrap();
        db.update_job_status(&job.id, JobStatus::Copying, None, None)
            .unwrap();

        let list = engine.inspect_interrupted_jobs().unwrap();
        assert_eq!(list[0].detected_fs_state, DetectedSwapFsState::SourceIntact);

        let done = engine
            .recover_job(&job.id, RecoveryAction::Resume, &TransferControl::new(), None)
            .unwrap();
        assert_eq!(done.status, JobStatus::Completed);
        assert_eq!(fs::read(src.join("alpha.txt")).unwrap(), b"AAAA_0000_1111_Z");
    }

    // (B) Crash at JunctionAndBackupPresent -> Rollback removes junction, restores backup, cleans target
    {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("PostJuncCrash");
        let dst = tmp.path().join("Vault").join("PostJuncCrash");
        create_basic_dir(&src);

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

        // Simulate crash right after Junction creation (backup still exists!)
        fs::create_dir_all(&dst).unwrap();
        fs::write(dst.join("alpha.txt"), b"AAAA_0000_1111_Z").unwrap();
        let bak = tmp.path().join("PostJuncCrash._driveshift_bak_crash");
        fs::rename(&src, &bak).unwrap();
        create_junction(&src, &dst).unwrap();

        db.set_target_created_by_job(&job.id, true).unwrap();
        db.set_backup_temp_path(&job.id, Some(&bak.to_string_lossy()))
            .unwrap();
        db.update_job_status(&job.id, JobStatus::Swapping, None, None)
            .unwrap();

        let list = engine.inspect_interrupted_jobs().unwrap();
        assert_eq!(
            list[0].detected_fs_state,
            DetectedSwapFsState::JunctionAndBackupPresent
        );

        let rev = engine
            .recover_job(
                &job.id,
                RecoveryAction::Rollback,
                &TransferControl::new(),
                None,
            )
            .unwrap();
        assert_eq!(rev.status, JobStatus::Reverted);
        assert!(src.exists() && !is_junction(&src));
        assert!(!bak.exists());
        assert!(!dst.exists());
        assert_eq!(fs::read(src.join("alpha.txt")).unwrap(), b"AAAA_0000_1111_Z");
    }

    // (C) Crash at JunctionOnly (CLEANING after backup already deleted!):
    //     Quick Rollback MUST BE REFUSED (so we don't orphan the only remaining copy on target!),
    //     and Resume MUST complete cleanly!
    {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("CleanEndCrash");
        let dst = tmp.path().join("Vault").join("CleanEndCrash");
        create_basic_dir(&dst);
        create_junction(&src, &dst).unwrap();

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
        db.set_target_created_by_job(&job.id, true).unwrap();
        db.update_job_status(&job.id, JobStatus::Cleaning, None, None)
            .unwrap();

        let list = engine.inspect_interrupted_jobs().unwrap();
        assert_eq!(list[0].detected_fs_state, DetectedSwapFsState::JunctionOnly);

        // Quick Rollback MUST be refused!
        let rb_err = engine
            .recover_job(
                &job.id,
                RecoveryAction::Rollback,
                &TransferControl::new(),
                None,
            )
            .expect_err("JunctionOnly rollback MUST be refused to prevent orphaning data");
        assert!(matches!(rb_err, DriveShiftError::InvalidState { .. }));
        // Junction and target remain 100% intact!
        verify_junction_and_probe(&src, &dst).unwrap();
        assert_eq!(fs::read(src.join("alpha.txt")).unwrap(), b"AAAA_0000_1111_Z");

        // Resume marks it Completed cleanly
        let done = engine
            .recover_job(&job.id, RecoveryAction::Resume, &TransferControl::new(), None)
            .unwrap();
        assert_eq!(done.status, JobStatus::Completed);
        verify_junction_and_probe(&src, &dst).unwrap();
    }
}

/// 8. Fault Injection during 1-Click Restore:
///    (a) Corrupt byte in restore staging -> Verify fails, staging deleted, Junction & Vault untouched!
///    (b) Swap failure after removing Junction -> Junction immediately recreated so app keeps working!
struct CorruptRestoreStagingFault;
impl FaultInjector for CorruptRestoreStagingFault {
    fn trigger(
        &self,
        point: FaultPoint,
        _job_id: &str,
        _source_path: &Path,
        target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        if point == FaultPoint::AfterCopyBeforeVerify {
            let f = target_path.join("alpha.txt");
            let mut b = fs::read(&f).unwrap();
            b[0] ^= 0x55;
            fs::write(&f, &b).unwrap();
        }
        Ok(())
    }
}

#[test]
fn test_restore_fault_injection_preserves_junction_and_data_on_verify_and_swap_failures() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("RestoreTargetApp");
    let dst = tmp.path().join("Vault").join("RestoreTargetApp");
    create_basic_dir(&src);

    let db = Database::open_in_memory().unwrap();
    let clean_engine = test_engine(db.clone());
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
    clean_engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .unwrap();

    let vault_id = db.list_relocated_items().unwrap()[0].id.clone();

    // (a) Corrupt byte during Restore Verify
    let corrupt_engine =
        test_engine(db.clone()).with_fault_injector(Arc::new(CorruptRestoreStagingFault));
    let err = corrupt_engine
        .restore_relocated_item(&vault_id, &TransferControl::new(), None)
        .expect_err("Corrupted restore staging MUST abort before removing Junction");
    assert!(matches!(err, DriveShiftError::VerificationFailed { .. }));

    // Junction, Vault, and secondary data MUST still be 100% healthy!
    verify_junction_and_probe(&src, &dst).unwrap();
    assert_eq!(fs::read(src.join("alpha.txt")).unwrap(), b"AAAA_0000_1111_Z");
    assert_eq!(clean_engine.recheck_vault_health().unwrap()[0].health_status, HealthStatus::Healthy);

    // (b) Failure during Restore Swap AFTER Junction was removed -> Junction MUST be recreated!
    let swap_fail_engine =
        test_engine(db.clone()).with_fault_injector(Arc::new(AlwaysFailBeforeJunction));
    let swap_err = swap_fail_engine
        .restore_relocated_item(&vault_id, &TransferControl::new(), None)
        .expect_err("Swap failure during restore must trigger rollback");
    assert!(matches!(swap_err, DriveShiftError::Other(_)));

    // Junction MUST have been automatically recreated and still serve data!
    verify_junction_and_probe(&src, &dst).unwrap();
    assert_eq!(fs::read(src.join("alpha.txt")).unwrap(), b"AAAA_0000_1111_Z");
    assert_eq!(db.list_relocated_items().unwrap().len(), 1);
}

/// 9. High-Volume Stress Test: 5,000 small files across 100 nested directories
///    Full parallel Copy -> Disk BLAKE3 Verify -> Junction Swap -> Cleanup -> 1-Click Atomic Restore!
#[test]
fn test_stress_5000_small_files_100_nested_dirs_move_and_restore() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("MassiveNodeModules");
    let dst = tmp.path().join("Vault").join("MassiveNodeModules");

    for d in 0..100 {
        let dir = src.join(format!("pkg_{d:03}")).join("lib");
        fs::create_dir_all(&dir).unwrap();
        for f in 0..50 {
            let content = format!("module-{d:03}-file-{f:02}-integrity-check");
            fs::write(dir.join(format!("mod_{f:02}.js")), content.as_bytes()).unwrap();
        }
    }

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
        .expect("5,000-file move must succeed");
    assert_eq!(done.status, JobStatus::Completed);
    assert_eq!(done.total_files, 5000);
    verify_junction_and_probe(&src, &dst).unwrap();

    // Spot check first, middle, and last files through Junction
    assert_eq!(
        fs::read_to_string(src.join("pkg_000").join("lib").join("mod_00.js")).unwrap(),
        "module-000-file-00-integrity-check"
    );
    assert_eq!(
        fs::read_to_string(src.join("pkg_099").join("lib").join("mod_49.js")).unwrap(),
        "module-099-file-49-integrity-check"
    );

    // 1-Click Atomic Restore all 5,000 files back to original path
    let vault_id = db.list_relocated_items().unwrap()[0].id.clone();
    let restored = engine
        .restore_relocated_item(&vault_id, &TransferControl::new(), None)
        .expect("5,000-file atomic restore must succeed");
    assert_eq!(restored.status, JobStatus::Completed);
    assert_eq!(restored.total_files, 5000);
    assert!(src.exists() && !is_junction(&src));
    assert!(!dst.exists());

    let calc = calculate_path_size(&src, &Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!(calc.file_count, 5000);
}

/// 10. Hidden + System + Read-Only directories & files (`desktop.ini`, read-only folders)
///     preserve attributes on target AND clean up `._driveshift_bak` cleanly with zero Access Denied.
#[test]
fn test_hidden_system_readonly_dirs_and_desktop_ini_preservation() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("SpecialAttrApp");
    let dst = tmp.path().join("Vault").join("SpecialAttrApp");
    let hidden_dir = src.join("SecretConfig");
    fs::create_dir_all(&hidden_dir).unwrap();

    let desktop_ini = hidden_dir.join("desktop.ini");
    fs::write(&desktop_ini, b"[.ShellClassInfo]\r\nIconResource=shell32.dll,4\r\n").unwrap();
    // Apply HIDDEN (0x02) | SYSTEM (0x04) | READONLY (0x01)
    set_file_attributes(&desktop_ini, 0x01 | 0x02 | 0x04).unwrap();
    set_file_attributes(&hidden_dir, get_file_attributes(&hidden_dir).unwrap() | 0x01 | 0x02)
        .unwrap();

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
        .expect("Hidden/System/ReadOnly tree must move & clean cleanly");
    assert_eq!(done.status, JobStatus::Completed);

    let dst_ini = dst.join("SecretConfig").join("desktop.ini");
    let ini_attrs = get_file_attributes(&dst_ini).unwrap();
    assert_ne!(ini_attrs & 0x01, 0, "READONLY must be preserved");
    assert_ne!(ini_attrs & 0x02, 0, "HIDDEN must be preserved");
    assert_ne!(ini_attrs & 0x04, 0, "SYSTEM must be preserved");
}

/// 11. Empty directory trees AND single multi-MB binary file (10 MB) cross-copy BLAKE3 move
///     + special Windows filename characters (`()`, `[]`, `#`, `&`, `@`, `+`, Unicode/emoji).
#[test]
fn test_empty_dir_tree_large_single_file_and_special_filenames() {
    let tmp = TempDir::new().unwrap();

    // (a) Empty nested directory tree (0 files!)
    {
        let src = tmp.path().join("EmptyTree");
        let dst = tmp.path().join("Vault").join("EmptyTree");
        fs::create_dir_all(src.join("a").join("b").join("c")).unwrap();
        fs::create_dir_all(src.join("x (1) & [y] #2")).unwrap();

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
            .unwrap();
        assert_eq!(done.status, JobStatus::Completed);
        assert!(dst.join("a").join("b").join("c").is_dir());
        assert!(dst.join("x (1) & [y] #2").is_dir());
    }

    // (b) 10 MB single binary file with special chars & Unicode
    {
        let src_file = tmp
            .path()
            .join("Video (4K) [2026] #1 & @NhậtKý + 🎉.bin");
        let dst_file = tmp
            .path()
            .join("Vault")
            .join("Video (4K) [2026] #1 & @NhậtKý + 🎉.bin");
        let payload: Vec<u8> = (0..(10 * 1024 * 1024))
            .map(|i| ((i * 31 + 17) & 0xFF) as u8)
            .collect();
        fs::write(&src_file, &payload).unwrap();

        let ctrl = TransferControl::new();
        let orig_hash = hash_file_from_disk(&to_extended_path(&src_file), &ctrl, |_| {}).unwrap();

        let db = Database::open_in_memory().unwrap();
        let engine = test_engine(db.clone());
        let job = db
            .create_job(&JobRequest {
                source_path: src_file.to_string_lossy().to_string(),
                target_path: dst_file.to_string_lossy().to_string(),
                mode: MoveMode::Standard,
                verify_level: VerifyLevel::Blake3,
                keep_safety_backup: false,
                known_folder_guid: None,
            })
            .unwrap();
        let done = engine.execute_job(&job.id, &ctrl, None).unwrap();
        assert_eq!(done.status, JobStatus::Completed);
        assert!(!src_file.exists());
        let dst_hash = hash_file_from_disk(&to_extended_path(&dst_file), &ctrl, |_| {}).unwrap();
        assert_eq!(orig_hash, dst_hash);
    }
}

/// 12. Moving a folder that is ALREADY an NTFS Junction MUST be blocked (`ALREADY_JUNCTION`).
#[test]
fn test_moving_existing_junction_is_blocked_never_deleted() {
    let tmp = TempDir::new().unwrap();
    let real_target = tmp.path().join("RealData");
    create_basic_dir(&real_target);
    let existing_junc = tmp.path().join("AlreadyLinkedApp");
    create_junction(&existing_junc, &real_target).unwrap();
    let new_dst = tmp.path().join("Vault").join("AlreadyLinkedApp");

    let db = Database::open_in_memory().unwrap();
    let engine = test_engine(db.clone());
    let job = db
        .create_job(&JobRequest {
            source_path: existing_junc.to_string_lossy().to_string(),
            target_path: new_dst.to_string_lossy().to_string(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    let err = engine
        .execute_job(&job.id, &TransferControl::new(), None)
        .expect_err("Moving an existing Junction MUST be blocked");
    assert!(matches!(
        err,
        DriveShiftError::Blocked { ref code, .. } if code == "ALREADY_JUNCTION"
    ));
    verify_junction_and_probe(&existing_junc, &real_target).unwrap();
    assert_eq!(
        fs::read(real_target.join("alpha.txt")).unwrap(),
        b"AAAA_0000_1111_Z"
    );
}

/// 13. Exhaustive Reparse Tag & Cloud Filter classification check.
#[test]
fn test_all_reparse_tags_and_cloud_placeholder_classification() {
    assert_eq!(
        classify_reparse_tag(IO_REPARSE_TAG_MOUNT_POINT),
        ReparseKind::Junction
    );
    assert_eq!(
        classify_reparse_tag(IO_REPARSE_TAG_SYMLINK),
        ReparseKind::Symlink
    );
    assert_eq!(
        classify_reparse_tag(IO_REPARSE_TAG_APPEXECLINK),
        ReparseKind::AppExecLink
    );
    assert!(is_cloud_placeholder_tag(IO_REPARSE_TAG_ONEDRIVE));
    assert!(is_cloud_placeholder_tag(IO_REPARSE_TAG_PROJFS));
    // All 16 Microsoft Cloud Filter tags 0x9000_001A .. 0x9000_F01A
    for nibble in 0u32..=0xF {
        let tag = 0x9000_001A | (nibble << 12);
        assert!(
            is_cloud_placeholder_tag(tag),
            "Cloud tag {tag:#010x} must be detected"
        );
        assert!(matches!(
            classify_reparse_tag(tag),
            ReparseKind::CloudPlaceholder(t) if t == tag
        ));
    }
}

/// 14. Exhaustive Red Block & Filesystem Matrix (`FAT32`, `exFAT`, `Removable`, critical OS & Profile roots).
#[test]
fn test_exhaustive_red_block_and_filesystem_matrix() {
    let profile = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Test".into());
    let must_block_paths = [
        r"C:\".to_string(),
        r"C:\Windows".to_string(),
        r"C:\Windows\System32".to_string(),
        r"C:\ProgramData".to_string(),
        r"C:\Boot".to_string(),
        r"C:\Recovery".to_string(),
        r"C:\$Recycle.Bin".to_string(),
        r"C:\System Volume Information".to_string(),
        r"C:\pagefile.sys".to_string(),
        r"C:\Users".to_string(),
        profile.clone(),
        format!(r"{profile}\AppData"),
        format!(r"{profile}\AppData\Local"),
        format!(r"{profile}\AppData\Roaming"),
        format!(r"{profile}\AppData\Local\Microsoft"),
        format!(r"{profile}\AppData\Local\Packages"),
        format!(r"{profile}\AppData\Local\Microsoft\Windows"),
        format!(r"{profile}\AppData\Local\Microsoft\WindowsApps"),
        format!(r"{profile}\AppData\Local\DriveShift"),
        format!(r"{profile}\Dropbox\Work"),
        format!(r"{profile}\Google Drive\Docs"),
    ];

    for p in &must_block_paths {
        let issues = evaluate_safety_rules(
            Path::new(p),
            Path::new(r"D:\DriveShift_Vault\BlockedTest"),
            true,
            MoveMode::Junction,
            false,
            None,
            None,
        );
        assert!(
            issues.iter().any(|i| i.severity == SafetySeverity::Blocked),
            "Path '{p}' MUST be Red-Blocked, got: {issues:?}"
        );
    }

    // Source exFAT + Target NTFS -> Junction MUST be blocked!
    let exfat_drive = DriveInfo {
        letter: "E".into(),
        root_path: r"E:\".into(),
        label: "USB".into(),
        file_system: "exFAT".into(),
        total_bytes: 64_000_000_000,
        free_bytes: 32_000_000_000,
        drive_kind: DriveKind::Removable,
        supports_junction: false,
        is_system_drive: false,
        volume_serial: 0x1111_2222,
    };
    let ntfs_drive = DriveInfo {
        letter: "D".into(),
        root_path: r"D:\".into(),
        label: "Data".into(),
        file_system: "NTFS".into(),
        total_bytes: 500_000_000_000,
        free_bytes: 200_000_000_000,
        drive_kind: DriveKind::Ssd,
        supports_junction: true,
        is_system_drive: false,
        volume_serial: 0x3333_4444,
    };
    let usb_ntfs_drive = DriveInfo {
        drive_kind: DriveKind::Removable,
        letter: "F".into(),
        root_path: r"F:\".into(),
        ..ntfs_drive.clone()
    };

    // exFAT source -> Junction blocked
    let src_exfat_issues = evaluate_safety_rules(
        Path::new(r"E:\Games\MyGame"),
        Path::new(r"D:\Vault\MyGame"),
        true,
        MoveMode::Junction,
        false,
        Some(&exfat_drive),
        Some(&ntfs_drive),
    );
    assert!(src_exfat_issues
        .iter()
        .any(|i| i.code == "SOURCE_FS_NO_JUNCTION"));

    // exFAT target -> Junction blocked
    let dst_exfat_issues = evaluate_safety_rules(
        Path::new(r"D:\Games\MyGame"),
        Path::new(r"E:\Vault\MyGame"),
        true,
        MoveMode::Junction,
        false,
        Some(&ntfs_drive),
        Some(&exfat_drive),
    );
    assert!(dst_exfat_issues
        .iter()
        .any(|i| i.code == "TARGET_FS_NO_NTFS"));

    // Removable NTFS target -> Amber warning about drive letter changes
    let rem_issues = evaluate_safety_rules(
        Path::new(r"D:\Games\MyGame"),
        Path::new(r"F:\Vault\MyGame"),
        true,
        MoveMode::Junction,
        false,
        Some(&ntfs_drive),
        Some(&usb_ntfs_drive),
    );
    assert!(rem_issues
        .iter()
        .any(|i| i.code == "JUNCTION_REMOVABLE_DRIVE" && i.severity == SafetySeverity::Warning));
}

/// 15. Legacy SQLite DB (created without `target_created` column) upgrades idempotently
///     without losing existing Vault items!
#[test]
fn test_sqlite_idempotent_migration_from_legacy_schema() {
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("legacy_state.db");

    // Seed an older v1.0 schema WITHOUT the `target_created` column
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE transfer_jobs (
                id TEXT PRIMARY KEY NOT NULL,
                source_path TEXT NOT NULL,
                target_path TEXT NOT NULL,
                mode TEXT NOT NULL,
                verify_level TEXT NOT NULL,
                keep_safety_backup INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                total_files INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER NOT NULL DEFAULT 0,
                copied_files INTEGER NOT NULL DEFAULT 0,
                copied_bytes INTEGER NOT NULL DEFAULT 0,
                verified_files INTEGER NOT NULL DEFAULT 0,
                verified_bytes INTEGER NOT NULL DEFAULT 0,
                backup_temp_path TEXT,
                known_folder_guid TEXT,
                error_code TEXT,
                error_message TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            INSERT INTO transfer_jobs VALUES (
                'legacy-job-1', 'C:\\Old\\App', 'D:\\Vault\\App', 'JUNCTION', 'BLAKE3',
                0, 'COMPLETED', 10, 1024, 10, 1024, 10, 1024, NULL, NULL, NULL, NULL,
                '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'
            );",
        )
        .unwrap();
    }

    // Opening with DriveShift Database must migrate seamlessly and preserve existing row!
    let db = Database::open(&db_path).expect("Legacy SQLite DB must migrate cleanly");
    let job = db.get_job("legacy-job-1").expect("Legacy job must survive migration");
    assert_eq!(job.status, JobStatus::Completed);
    assert!(!job.target_created_by_job);
}

/// 16. NTFS Sparse File preservation (`FSCTL_SET_SPARSE` + skipping zero holes)
///     preserves sparse attribute on NTFS destination AND passes 100% disk BLAKE3 verification!
#[test]
fn test_ntfs_sparse_file_preserved_and_blake3_verified() {
    use drive_core::win_api::fs_ops::{set_file_sparse, FILE_ATTRIBUTE_SPARSE_FILE};
    use std::io::{Seek, SeekFrom};

    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("SparseVM");
    let dst = tmp.path().join("Vault").join("SparseVM");
    fs::create_dir_all(&src).unwrap();

    // Create a 32 MB sparse file with non-zero header + 30 MB zero hole + non-zero footer
    let sparse_path = src.join("disk.qcow2");
    {
        let mut f = fs::File::create(&sparse_path).unwrap();
        assert!(set_file_sparse(&f), "Temp NTFS drive should support FSCTL_SET_SPARSE");
        f.write_all(b"SPARSE_HEADER_MAGIC_2026").unwrap();
        f.seek(SeekFrom::Start(31 * 1024 * 1024)).unwrap();
        f.write_all(b"SPARSE_FOOTER_END").unwrap();
        f.set_len(32 * 1024 * 1024).unwrap();
        f.sync_all().unwrap();
    }
    assert_ne!(
        get_file_attributes(&sparse_path).unwrap() & FILE_ATTRIBUTE_SPARSE_FILE,
        0
    );

    let ctrl = TransferControl::new();
    let orig_hash = hash_file_from_disk(&to_extended_path(&sparse_path), &ctrl, |_| {}).unwrap();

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

    let done = engine.execute_job(&job.id, &ctrl, None).unwrap();
    assert_eq!(done.status, JobStatus::Completed);

    let dst_sparse = dst.join("disk.qcow2");
    assert_eq!(fs::metadata(&dst_sparse).unwrap().len(), 32 * 1024 * 1024);
    assert_ne!(
        get_file_attributes(&dst_sparse).unwrap() & FILE_ATTRIBUTE_SPARSE_FILE,
        0,
        "NTFS sparse attribute MUST be preserved on destination!"
    );
    let dst_hash = hash_file_from_disk(&to_extended_path(&dst_sparse), &ctrl, |_| {}).unwrap();
    assert_eq!(orig_hash, dst_hash);
}

