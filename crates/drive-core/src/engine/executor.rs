use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;

use crate::db::Database;
use crate::engine::control::{
    FaultInjector, FaultPoint, NoopFaultInjector, NoopProgressCallback, ProgressCallback,
    TransferControl,
};
use crate::engine::copier::{
    copy_manifest, copy_single_file_with_hash, hash_file_from_disk, verify_manifest_on_disk,
};
use crate::engine::manifest::scan_source_manifest;
use crate::error::{DriveShiftError, Result};
use crate::models::{
    DetectedSwapFsState, FileEntryKind, HealthStatus, InterruptedJobInfo, JobFileRecord,
    JobFileStatus, JobRequest, JobStatus, LinkType, MoveMode, RecoveryAction, RelocatedItem,
    SafetySeverity, TransferJob, VerifyLevel,
};
use crate::safety::{
    aggregate_severity, evaluate_safety_rules, validate_target_space,
};
use crate::security::verify_handle_path_unchanged;
use crate::win_api::drives::{get_drive_info_for_path, recommended_worker_threads};
use crate::win_api::extended_path::{
    extract_drive_root, is_same_volume, normalize_for_compare, strip_extended_prefix,
    to_extended_path,
};
use crate::win_api::fs_ops::{
    apply_preserved_attributes, atomic_rename, clean_directory_contents_safe, remove_tree_safe,
};
use crate::win_api::junction::{
    create_junction, get_junction_target, is_junction, remove_junction, verify_junction_and_probe,
};
use crate::win_api::known_folder::{
    detect_known_folder, get_known_folder_path, guid_from_str, set_known_folder_path,
};
use crate::win_api::locks::find_locking_processes;

#[derive(Debug, Clone, Default)]
pub struct EngineConfig {
    /// Allows `MoveMode::Junction` when source and target share the same drive letter.
    /// MUST remain `false` in production; enabled only in unit/fault-injection tests.
    pub allow_same_drive_junction_for_tests: bool,
    /// Forces full Copy + Verify + Delete even on same-volume `Standard` moves (useful for tests).
    pub force_full_copy_same_volume: bool,
}

pub struct TransferEngine {
    db: Database,
    config: EngineConfig,
    fault_injector: Arc<dyn FaultInjector>,
}

impl TransferEngine {
    pub fn new(db: Database) -> Self {
        Self {
            db,
            config: EngineConfig::default(),
            fault_injector: Arc::new(NoopFaultInjector),
        }
    }

    pub fn with_config(mut self, config: EngineConfig) -> Self {
        self.config = config;
        self
    }

    pub fn with_fault_injector(mut self, injector: Arc<dyn FaultInjector>) -> Self {
        self.fault_injector = injector;
        self
    }

    pub fn db(&self) -> &Database {
        &self.db
    }

    /// Executes (or resumes) a transfer job end-to-end through the Atomic Transaction State Machine.
    pub fn execute_job(
        &self,
        job_id: &str,
        control: &TransferControl,
        callback: Option<&dyn ProgressCallback>,
    ) -> Result<TransferJob> {
        let noop = NoopProgressCallback;
        let cb = callback.unwrap_or(&noop);

        let mut job = self.db.get_job(job_id)?;
        let source = PathBuf::from(&job.source_path);
        let target = PathBuf::from(&job.target_path);

        // Resume shortcut if interrupted inside SWAPPING or CLEANING
        if job.status == JobStatus::Swapping {
            return self.execute_swap_and_cleanup(&job, control, cb);
        }
        if job.status == JobStatus::Cleaning {
            return self.execute_cleanup_only(&job, cb);
        }

        // --- STAGE 1: PREFLIGHT ---
        self.transition(&job, JobStatus::Preflight, "Bắt đầu kiểm tra an toàn Pre-Flight", cb)?;
        job = self.db.get_job(job_id)?;

        let existing_manifest = self.db.get_job_files(job_id)?;
        let is_resuming = !existing_manifest.is_empty() || job.target_created_by_job;

        let src_meta = std::fs::symlink_metadata(&source).map_err(|e| {
            let err = DriveShiftError::io(&source, e);
            let _ = self.fail_job(&job, JobStatus::Blocked, &err, cb);
            err
        })?;
        let is_dir = src_meta.is_dir();

        // Re-check safety guardrails
        let source_drive = get_drive_info_for_path(&source).ok();
        let target_drive = get_drive_info_for_path(&target).ok();
        let known_match = if is_dir {
            detect_known_folder(&source)
        } else {
            None
        };
        let mut issues = evaluate_safety_rules(
            &source,
            &target,
            is_dir,
            job.mode,
            known_match.is_some() || job.known_folder_guid.is_some(),
            source_drive.as_ref(),
            target_drive.as_ref(),
        );
        if self.config.allow_same_drive_junction_for_tests {
            issues.retain(|i| i.code != "JUNCTION_SAME_DRIVE");
        }
        if aggregate_severity(&issues) == SafetySeverity::Blocked {
            let (code, reason) = issues
                .iter()
                .find(|i| i.severity == SafetySeverity::Blocked)
                .map(|b| (b.code.clone(), b.message.clone()))
                .unwrap_or_else(|| {
                    (
                        "SAFETY_BLOCKED".into(),
                        "Thao tác bị chặn bởi lớp bảo vệ an toàn DriveShift.".into(),
                    )
                });
            let err = DriveShiftError::Blocked { code, reason };
            self.fail_job(&job, JobStatus::Blocked, &err, cb)?;
            return Err(err);
        }

        // Reject overwriting existing non-empty target unless resuming
        if !is_resuming && target.exists() {
            let non_empty = if target.is_dir() {
                std::fs::read_dir(&target)
                    .map(|mut rd| rd.next().is_some())
                    .unwrap_or(true)
            } else {
                true
            };
            if non_empty {
                let err = DriveShiftError::TargetExists {
                    path: target.clone(),
                };
                self.fail_job(&job, JobStatus::Blocked, &err, cb)?;
                return Err(err);
            }
        }

        // Process lock check before starting work
        let locks = find_locking_processes(&source).unwrap_or_default();
        if !locks.is_empty() {
            let err = DriveShiftError::LockedByProcesses {
                path: source.clone(),
                processes: locks,
            };
            self.fail_job(&job, JobStatus::Blocked, &err, cb)?;
            return Err(err);
        }

        // Same-volume instant atomic rename fast-path for Standard Move
        if job.mode == MoveMode::Standard
            && !is_resuming
            && !job.keep_safety_backup
            && !self.config.force_full_copy_same_volume
            && is_same_volume(&source, &target)
        {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
            }
            self.transition(&job, JobStatus::Swapping, "Di chuyển nhanh cùng ổ đĩa (atomic rename)", cb)?;
            atomic_rename(&source, &target).inspect_err(|err| {
                let _ = self.fail_job(&job, JobStatus::FailedCopy, err, cb);
            })?;
            self.transition(&job, JobStatus::Completed, "Hoàn tất di chuyển tức thời cùng ổ đĩa", cb)?;
            return self.db.get_job(job_id);
        }

        // Scan manifest or reuse persisted manifest when resuming
        let target_is_fat32 = target_drive
            .as_ref()
            .map(|d| d.file_system.eq_ignore_ascii_case("FAT32"))
            .unwrap_or(false);

        let (manifest, total_files, total_bytes) = if !existing_manifest.is_empty() {
            let tf = job.total_files;
            let tb = job.total_bytes;
            (existing_manifest, tf, tb)
        } else {
            let scan = scan_source_manifest(job_id, &source, target_is_fat32).inspect_err(|err| {
                let _ = self.fail_job(&job, JobStatus::Blocked, err, cb);
            })?;
            self.db.upsert_job_files_batch(&scan.files)?;
            self.db
                .set_job_totals(job_id, scan.total_regular_files, scan.total_bytes)?;
            (scan.files, scan.total_regular_files, scan.total_bytes)
        };

        // Space check on target volume (accounting for already copied bytes on resume)
        let remaining_bytes = total_bytes.saturating_sub(job.copied_bytes);
        if let Err(err) = validate_target_space(&target, remaining_bytes) {
            self.fail_job(&job, JobStatus::Blocked, &err, cb)?;
            return Err(err);
        }

        let worker_threads = target_drive
            .as_ref()
            .map(|d| recommended_worker_threads(d.drive_kind))
            .unwrap_or(4);

        // Mark target ownership BEFORE writing any bytes so cancel/rollback can ONLY clean targets we created!
        if !job.target_created_by_job {
            self.db.set_target_created_by_job(job_id, true)?;
        }

        // --- STAGE 2: COPYING ---
        self.transition(
            &job,
            JobStatus::Copying,
            &format!("Sao chép {total_files} tệp ({total_bytes} bytes) với {worker_threads} luồng"),
            cb,
        )?;
        job = self.db.get_job(job_id)?;

        match copy_manifest(
            &self.db,
            job_id,
            &source,
            &target,
            !is_dir,
            &manifest,
            total_files,
            total_bytes,
            worker_threads,
            control,
            cb,
        ) {
            Ok(()) => {}
            Err(DriveShiftError::Paused) => {
                self.transition(&job, JobStatus::Paused, "Đã tạm dừng và lưu checkpoint", cb)?;
                return Err(DriveShiftError::Paused);
            }
            Err(DriveShiftError::Cancelled) => {
                self.transition(&job, JobStatus::Cancelled, "Người dùng đã hủy tác vụ", cb)?;
                return Err(DriveShiftError::Cancelled);
            }
            Err(err @ DriveShiftError::LockedByProcesses { .. }) => {
                self.fail_job(&job, JobStatus::Blocked, &err, cb)?;
                return Err(err);
            }
            Err(err) => {
                self.fail_job(&job, JobStatus::FailedCopy, &err, cb)?;
                return Err(err);
            }
        }

        // Fault injection point: after copy, before disk verification
        self.fault_injector.trigger(
            FaultPoint::AfterCopyBeforeVerify,
            job_id,
            &source,
            &target,
            None,
        )?;

        // --- STAGE 3: VERIFYING (True Disk Re-Read BLAKE3) ---
        self.transition(
            &job,
            JobStatus::Verifying,
            &format!("Đọc lại dữ liệu từ đĩa đích và xác minh ({})", job.verify_level.as_str()),
            cb,
        )?;
        job = self.db.get_job(job_id)?;

        let copied_manifest = self.db.get_job_files(job_id)?;
        match verify_manifest_on_disk(
            &self.db,
            job_id,
            &target,
            !is_dir,
            &copied_manifest,
            job.verify_level,
            total_files,
            total_bytes,
            worker_threads,
            control,
            cb,
        ) {
            Ok(()) => {}
            Err(DriveShiftError::Paused) => {
                self.transition(&job, JobStatus::Paused, "Tạm dừng trong bước xác minh", cb)?;
                return Err(DriveShiftError::Paused);
            }
            Err(DriveShiftError::Cancelled) => {
                self.transition(&job, JobStatus::Cancelled, "Đã hủy trong bước xác minh", cb)?;
                return Err(DriveShiftError::Cancelled);
            }
            Err(err) => {
                // CRITICAL INVARIANT: Source remains 100% untouched on verify failure!
                self.fail_job(&job, JobStatus::FailedVerify, &err, cb)?;
                return Err(err);
            }
        }

        // --- STAGE 4 & 5: SWAPPING & CLEANING ---
        self.execute_swap_and_cleanup(&job, control, cb)
    }

    fn execute_swap_and_cleanup(
        &self,
        job: &TransferJob,
        control: &TransferControl,
        cb: &dyn ProgressCallback,
    ) -> Result<TransferJob> {
        let source = PathBuf::from(&job.source_path);
        let target = PathBuf::from(&job.target_path);

        if job.status != JobStatus::Swapping {
            self.transition(job, JobStatus::Swapping, "Bắt đầu chuyển đổi nguyên tử (Swapping)", cb)?;
        }

        match job.mode {
            MoveMode::Standard => {
                if job.keep_safety_backup {
                    let bak = self.ensure_backup_path(job)?;
                    if source.exists() && !bak.exists() {
                        atomic_rename(&source, &bak)?;
                    }
                    self.transition(
                        job,
                        JobStatus::SafetyHold,
                        "Đã chuyển xong; giữ bản gốc dự phòng theo yêu cầu",
                        cb,
                    )?;
                    return self.db.get_job(&job.id);
                }
                self.transition(job, JobStatus::Cleaning, "Đang dọn bản gốc sau khi xác minh 100%", cb)?;
                remove_tree_safe(&source)?;
                self.transition(job, JobStatus::Completed, "Hoàn tất di chuyển Standard", cb)?;
                self.db.get_job(&job.id)
            }

            MoveMode::Junction => self.execute_junction_swap(job, &source, &target, control, cb),

            MoveMode::KnownFolder => self.execute_known_folder_swap(job, &source, &target, cb),
        }
    }

    /// Zero-TOCTOU NTFS Junction Swap:
    /// 1. Persist `backup_temp_path` -> `atomic_rename(source, backup_temp_path)` (freezes source)
    /// 2. Final Delta Sync + true disk BLAKE3 verification on frozen `backup_temp_path`
    /// 3. Create NTFS Junction + probe read through junction
    /// 4. On ANY failure after rename -> atomic rollback (`remove_junction` + rename backup back!)
    fn execute_junction_swap(
        &self,
        job: &TransferJob,
        source: &Path,
        target: &Path,
        control: &TransferControl,
        cb: &dyn ProgressCallback,
    ) -> Result<TransferJob> {
        let bak_path = self.ensure_backup_path(job)?;

        // S1: Freeze original path by renaming to ._driveshift_bak_<short_id>
        if source.exists() && !is_junction(source) && !bak_path.exists() {
            self.fault_injector.trigger(
                FaultPoint::BeforeSwapRename,
                &job.id,
                source,
                target,
                Some(&bak_path),
            )?;

            // Handle-level Anti-TOCTOU check right before freezing source: guarantees no
            // external process swapped `source` into a reparse point during Copy/Verify.
            if let Err(toctou_err) = verify_handle_path_unchanged(source, source, false) {
                let _ = self.db.set_backup_temp_path(&job.id, None);
                self.fail_job(job, JobStatus::Blocked, &toctou_err, cb)?;
                return Err(toctou_err);
            }

            if let Err(rename_err) = atomic_rename(source, &bak_path) {
                // Zero changes made to source; surface locking processes if any
                let _ = self.db.set_backup_temp_path(&job.id, None);
                let locks = find_locking_processes(source).unwrap_or_default();
                let final_err = if !locks.is_empty() {
                    DriveShiftError::LockedByProcesses {
                        path: source.to_path_buf(),
                        processes: locks,
                    }
                } else {
                    rename_err
                };
                self.fail_job(job, JobStatus::Blocked, &final_err, cb)?;
                return Err(final_err);
            }
            self.db.record_event(
                &job.id,
                "INFO",
                "SWAPPING",
                &format!("Đã đóng băng thư mục gốc sang '{}'", bak_path.display()),
            )?;
        }

        // Fault point: after rename, before delta sync
        if let Err(err) = self.fault_injector.trigger(
            FaultPoint::AfterSwapRenameBeforeDeltaSync,
            &job.id,
            source,
            target,
            Some(&bak_path),
        ) {
            self.rollback_junction_swap(job, source, &bak_path, &err, cb)?;
            return Err(err);
        }

        // S2: Zero-TOCTOU Final Delta Sync on frozen backup_temp_path
        if bak_path.exists() && !is_junction(source) {
            if let Err(delta_err) =
                self.final_delta_sync_frozen(&job.id, &bak_path, target, job.verify_level, control)
            {
                self.rollback_junction_swap(job, source, &bak_path, &delta_err, cb)?;
                return Err(delta_err);
            }
        }

        // Fault point: after rename & delta sync, before creating junction
        if let Err(err) = self.fault_injector.trigger(
            FaultPoint::AfterSwapRenameBeforeJunction,
            &job.id,
            source,
            target,
            Some(&bak_path),
        ) {
            self.rollback_junction_swap(job, source, &bak_path, &err, cb)?;
            return Err(err);
        }

        // S3: Create NTFS Junction & probe read through it
        if !is_junction(source) {
            if let Err(j_err) = create_junction(source, target)
                .and_then(|_| verify_junction_and_probe(source, target))
            {
                self.rollback_junction_swap(job, source, &bak_path, &j_err, cb)?;
                return Err(j_err);
            }
        } else if let Err(v_err) = verify_junction_and_probe(source, target) {
            self.rollback_junction_swap(job, source, &bak_path, &v_err, cb)?;
            return Err(v_err);
        }

        // Fault point: after junction created, before cleanup (simulates crash right after swap!)
        self.fault_injector.trigger(
            FaultPoint::AfterJunctionBeforeCleanup,
            &job.id,
            source,
            target,
            Some(&bak_path),
        )?;

        // S4: Record Vault entry (idempotent by job_id)
        self.ensure_vault_entry(job, LinkType::Junction)?;

        // S5: Safety Net Hold vs Cleanup
        if job.keep_safety_backup {
            self.transition(
                job,
                JobStatus::SafetyHold,
                "Junction đã hoạt động; giữ bản gốc dự phòng để bạn kiểm tra ứng dụng",
                cb,
            )?;
            return self.db.get_job(&job.id);
        }

        self.execute_cleanup_only(&self.db.get_job(&job.id)?, cb)
    }

    /// Scans the frozen `backup_temp_path` against the persisted manifest to catch any files
    /// added, modified, or deleted between Copy Pass 1 and Rename, syncing & verifying them.
    fn final_delta_sync_frozen(
        &self,
        job_id: &str,
        frozen_source: &Path,
        target: &Path,
        verify_level: VerifyLevel,
        control: &TransferControl,
    ) -> Result<()> {
        let old_records = self.db.get_job_files(job_id)?;
        let old_map: HashMap<String, JobFileRecord> = old_records
            .into_iter()
            .map(|r| (r.relative_path.to_ascii_lowercase(), r))
            .collect();

        let fresh_scan = scan_source_manifest(job_id, frozen_source, false)?;
        let mut fresh_keys: HashSet<String> = HashSet::new();
        let ext_frozen = to_extended_path(frozen_source);
        let ext_target = to_extended_path(target);

        let mut synced_deltas = 0usize;

        for rec in &fresh_scan.files {
            control.check()?;
            let key = rec.relative_path.to_ascii_lowercase();
            fresh_keys.insert(key.clone());

            match rec.entry_kind {
                FileEntryKind::Dir => {
                    let dst_dir = ext_target.join(&rec.relative_path);
                    if !dst_dir.exists() {
                        std::fs::create_dir_all(&dst_dir)
                            .map_err(|e| DriveShiftError::io(&dst_dir, e))?;
                    }
                }
                FileEntryKind::File => {
                    let needs_sync = match old_map.get(&key) {
                        None => true,
                        Some(prev) => {
                            prev.status != JobFileStatus::Verified
                                || prev.size_bytes != rec.size_bytes
                                || prev.mtime_nanos != rec.mtime_nanos
                        }
                    };
                    if needs_sync {
                        let src_f = ext_frozen.join(&rec.relative_path);
                        let dst_f = ext_target.join(&rec.relative_path);
                        if let Some(parent) = dst_f.parent() {
                            std::fs::create_dir_all(parent)
                                .map_err(|e| DriveShiftError::io(parent, e))?;
                        }
                        let src_hash = copy_single_file_with_hash(
                            &src_f,
                            &dst_f,
                            rec.size_bytes,
                            rec.mtime_nanos,
                            control,
                            |_| {},
                        )?;
                        let target_hash = if verify_level == VerifyLevel::Blake3 {
                            let h = hash_file_from_disk(&dst_f, control, |_| {})?;
                            if h != src_hash {
                                return Err(DriveShiftError::VerificationFailed {
                                    path: strip_extended_prefix(&dst_f),
                                    reason: format!(
                                        "Final Delta Sync BLAKE3 mismatch ({src_hash} != {h})"
                                    ),
                                });
                            }
                            Some(h)
                        } else {
                            None
                        };
                        let _ = apply_preserved_attributes(&dst_f, rec.file_attributes);
                        let mut updated = rec.clone();
                        updated.source_blake3 = Some(src_hash);
                        updated.target_blake3 = target_hash;
                        updated.status = JobFileStatus::Verified;
                        self.db.upsert_job_files_batch(&[updated])?;
                        synced_deltas += 1;
                    }
                }
                _ => {}
            }
        }

        // Remove stale files from target that were deleted in source during Pass 1
        for (key, old_rec) in &old_map {
            if !fresh_keys.contains(key) && old_rec.entry_kind == FileEntryKind::File {
                let stale = ext_target.join(&old_rec.relative_path);
                if stale.exists() {
                    let _ = remove_tree_safe(&stale);
                }
                let _ = self.db.delete_job_file(job_id, &old_rec.relative_path);
            }
        }

        if synced_deltas > 0 {
            self.db.record_event(
                job_id,
                "INFO",
                "SWAPPING",
                &format!("Final Delta Sync đã đồng bộ & xác minh thêm {synced_deltas} tệp thay đổi trong lúc sao chép"),
            )?;
        }
        Ok(())
    }

    fn rollback_junction_swap(
        &self,
        job: &TransferJob,
        source: &Path,
        bak_path: &Path,
        cause: &DriveShiftError,
        cb: &dyn ProgressCallback,
    ) -> Result<()> {
        self.transition(
            job,
            JobStatus::RollingBack,
            &format!("Lỗi trong bước Swapping ({cause}); đang hoàn tác nguyên vẹn về bản gốc"),
            cb,
        )?;

        if is_junction(source) {
            let _ = remove_junction(source);
        }
        if bak_path.exists() && !source.exists() {
            atomic_rename(bak_path, source)?;
        }
        let _ = self.db.set_backup_temp_path(&job.id, None);
        self.db.update_job_status(
            &job.id,
            JobStatus::Reverted,
            Some(cause.code()),
            Some(&cause.to_string()),
        )?;
        self.db.record_event(
            &job.id,
            "WARN",
            "REVERTED",
            "Đã khôi phục hoàn toàn thư mục gốc về trạng thái ban đầu",
        )?;
        cb.on_stage_changed(&job.id, JobStatus::RollingBack, JobStatus::Reverted, "Đã hoàn tác nguyên vẹn");
        Ok(())
    }

    fn execute_known_folder_swap(
        &self,
        job: &TransferJob,
        source: &Path,
        target: &Path,
        cb: &dyn ProgressCallback,
    ) -> Result<TransferJob> {
        let guid_str = job
            .known_folder_guid
            .clone()
            .or_else(|| detect_known_folder(source).map(|k| k.guid_str.to_string()))
            .ok_or_else(|| {
                DriveShiftError::Blocked {
                    code: "MISSING_KNOWN_FOLDER_GUID".into(),
                    reason: "Không tìm thấy GUID của Known Folder".into(),
                }
            })?;

        // Ensure desktop.ini preserves HIDDEN|SYSTEM and folder has READONLY if desktop.ini exists
        let desktop_ini = target.join("desktop.ini");
        if desktop_ini.exists() {
            let _ = apply_preserved_attributes(&desktop_ini, 0x02 | 0x04); // HIDDEN | SYSTEM
            let _ = apply_preserved_attributes(target, 0x01); // READONLY for custom Explorer icon
        }

        set_known_folder_path(&guid_str, target)?;
        self.ensure_vault_entry(job, LinkType::KnownFolder)?;

        if job.keep_safety_backup {
            self.transition(
                job,
                JobStatus::SafetyHold,
                "Đã đổi vị trí Known Folder; giữ lại tệp cũ tại thư mục gốc để dự phòng",
                cb,
            )?;
            return self.db.get_job(&job.id);
        }

        self.execute_cleanup_only(&self.db.get_job(&job.id)?, cb)
    }

    fn execute_cleanup_only(
        &self,
        job: &TransferJob,
        cb: &dyn ProgressCallback,
    ) -> Result<TransferJob> {
        let mut current = job.clone();
        if current.status != JobStatus::Cleaning {
            self.transition(
                &current,
                JobStatus::Cleaning,
                "Đang dọn bản gốc tạm sau khi xác minh",
                cb,
            )?;
            current.status = JobStatus::Cleaning;
        }

        match current.mode {
            MoveMode::Junction => {
                if let Some(ref bak) = current.backup_temp_path {
                    remove_tree_safe(Path::new(bak))?;
                    self.db.set_backup_temp_path(&current.id, None)?;
                }
            }
            MoveMode::KnownFolder => {
                clean_directory_contents_safe(Path::new(&current.source_path))?;
            }
            MoveMode::Standard => {
                if let Some(ref bak) = current.backup_temp_path {
                    remove_tree_safe(Path::new(bak))?;
                    self.db.set_backup_temp_path(&current.id, None)?;
                } else {
                    remove_tree_safe(Path::new(&current.source_path))?;
                }
            }
        }

        self.transition(
            &current,
            JobStatus::Completed,
            "Hoàn tất di chuyển và giải phóng dung lượng",
            cb,
        )?;
        self.db.get_job(&current.id)
    }

    /// Deletes the held `._driveshift_bak` (or old Known Folder files) for a `SAFETY_HOLD` job
    /// and transitions it to `COMPLETED`. Returns freed bytes.
    pub fn purge_safety_backup(&self, job_id: &str) -> Result<u64> {
        let job = self.db.get_job(job_id)?;
        if job.status != JobStatus::SafetyHold {
            return Err(DriveShiftError::InvalidState {
                job_id: job_id.to_string(),
                expected: "SAFETY_HOLD".into(),
                actual: job.status.to_string(),
            });
        }

        let freed = job.total_bytes;
        let noop = NoopProgressCallback;
        self.execute_cleanup_only(&job, &noop)?;
        Ok(freed)
    }

    /// Inspects all interrupted jobs in SQLite and classifies their live filesystem state
    /// according to the Idempotent Crash Recovery Matrix (Spec v1.1 Section 4.2).
    pub fn inspect_interrupted_jobs(&self) -> Result<Vec<InterruptedJobInfo>> {
        let interrupted = self.db.list_interrupted_jobs()?;
        let mut results = Vec::with_capacity(interrupted.len());

        for job in interrupted {
            let source = Path::new(&job.source_path);
            let target = Path::new(&job.target_path);
            let bak = job.backup_temp_path.as_deref().map(Path::new);

            let src_exists = source.exists() || std::fs::symlink_metadata(source).is_ok();
            let src_is_junc = is_junction(source);
            let bak_exists = bak.map(|p| p.exists()).unwrap_or(false);
            let dst_exists = target.exists();

            let (state, recommended, explanation) = if src_is_junc && bak_exists {
                (
                    DetectedSwapFsState::JunctionAndBackupPresent,
                    RecoveryAction::Resume,
                    "Junction đã được tạo và bản gốc dự phòng vẫn còn nguyên. Nên Tiếp tục để hoàn tất dọn dẹp (hoặc Hoàn tác về ổ cũ).".into(),
                )
            } else if src_is_junc && !bak_exists {
                (
                    DetectedSwapFsState::JunctionOnly,
                    RecoveryAction::Resume,
                    "Junction đã trỏ sang ổ đích và bản tạm đã được dọn. Tiếp tục sẽ đánh dấu hoàn tất.".into(),
                )
            } else if !src_exists && bak_exists {
                (
                    DetectedSwapFsState::RenamedNoJunction,
                    RecoveryAction::Resume,
                    "Thư mục gốc đã đổi tên sang bản dự phòng tạm nhưng chưa kịp tạo Junction. Bạn có thể Tiếp tục tạo Junction hoặc Hoàn tác để trả lại tên cũ ngay lập tức.".into(),
                )
            } else if src_exists && !src_is_junc && !bak_exists {
                (
                    DetectedSwapFsState::SourceIntact,
                    RecoveryAction::Resume,
                    "Thư mục gốc vẫn còn nguyên vẹn 100%. Bạn có thể Tiếp tục sao chép từ checkpoint hoặc Hủy & dọn bản sao dở trên ổ đích.".into(),
                )
            } else if !src_exists && dst_exists {
                (
                    DetectedSwapFsState::PartialTargetOnly,
                    RecoveryAction::Resume,
                    "Dữ liệu đã nằm ở thư mục đích.".into(),
                )
            } else {
                (
                    DetectedSwapFsState::Inconsistent,
                    RecoveryAction::Rollback,
                    "Trạng thái đĩa không khớp kỳ vọng; khuyến nghị Hoàn tác an toàn và kiểm tra thư mục.".into(),
                )
            };

            results.push(InterruptedJobInfo {
                job,
                detected_fs_state: state,
                recommended_action: recommended,
                explanation,
            });
        }

        Ok(results)
    }

    /// Safely cancels a job. ONLY cleans up `target_path` if DriveShift itself created it
    /// (`target_created_by_job == true`) AND the original `source_path` is verified intact (not a junction).
    pub fn cancel_job(&self, job_id: &str, cleanup_partial: bool) -> Result<TransferJob> {
        let job = self.db.get_job(job_id)?;
        let src = Path::new(&job.source_path);
        let dst = Path::new(&job.target_path);

        self.db.update_job_status(
            job_id,
            JobStatus::Cancelled,
            Some("CANCELLED"),
            Some("Người dùng đã hủy tác vụ"),
        )?;
        self.db.record_event(
            job_id,
            "INFO",
            "CANCELLED",
            "Đã hủy an toàn, giữ nguyên dữ liệu gốc",
        )?;

        if cleanup_partial
            && job.target_created_by_job
            && job.error_code.as_deref() != Some("TARGET_EXISTS")
            && src.exists()
            && !is_junction(src)
            && dst.exists()
        {
            let _ = remove_tree_safe(dst);
        }

        self.db.get_job(job_id)
    }

    /// Executes user-chosen Crash Recovery (`Resume` or `Rollback`) idempotently.
    pub fn recover_job(
        &self,
        job_id: &str,
        action: RecoveryAction,
        control: &TransferControl,
        callback: Option<&dyn ProgressCallback>,
    ) -> Result<TransferJob> {
        let job = self.db.get_job(job_id)?;
        if !job.status.is_interrupted() {
            return Err(DriveShiftError::InvalidState {
                job_id: job_id.to_string(),
                expected: "interrupted state".into(),
                actual: job.status.to_string(),
            });
        }

        match action {
            RecoveryAction::Resume => self.execute_job(job_id, control, callback),
            RecoveryAction::Rollback => {
                let noop = NoopProgressCallback;
                let cb = callback.unwrap_or(&noop);
                let source = PathBuf::from(&job.source_path);
                let target = PathBuf::from(&job.target_path);
                let bak_exists = job
                    .backup_temp_path
                    .as_deref()
                    .map(|b| Path::new(b).exists())
                    .unwrap_or(false);

                // CRITICAL DATA-LOSS GUARD:
                // If source is ALREADY a valid Junction pointing to target and backup was already deleted
                // (e.g. crashed at the very end of CLEANING), target is the ONLY remaining copy of user data!
                // Refuse destructive quick-rollback; user must Resume into Vault then use 1-click Restore.
                if is_junction(&source) && !bak_exists {
                    return Err(DriveShiftError::InvalidState {
                        job_id: job.id.clone(),
                        expected: "backup_temp_path present for quick rollback".into(),
                        actual: "JunctionOnly (dữ liệu chỉ còn trên ổ đích — hãy chọn Tiếp tục rồi dùng Hoàn tác 1 chạm trong Vault)".into(),
                    });
                }

                self.transition(&job, JobStatus::RollingBack, "Bắt đầu hoàn tác tác vụ bị gián đoạn", cb)?;

                // 1. If a junction was created pointing to target (and backup exists!), remove ONLY the junction
                if is_junction(&source) {
                    if let Ok(j_target) = get_junction_target(&source) {
                        if normalize_for_compare(&j_target) == normalize_for_compare(&target) {
                            remove_junction(&source)?;
                        }
                    }
                }

                // 2. If source was renamed to backup_temp_path, rename it back!
                if let Some(ref bak_s) = job.backup_temp_path {
                    let bak = Path::new(bak_s);
                    if bak.exists() && !source.exists() {
                        atomic_rename(bak, &source)?;
                    }
                    self.db.set_backup_temp_path(&job.id, None)?;
                }

                // 3. ONLY delete partial target if DriveShift created it AND source is verified intact!
                if job.target_created_by_job
                    && source.exists()
                    && !is_junction(&source)
                    && target.exists()
                {
                    remove_tree_safe(&target)?;
                }

                // 4. Clean up any Vault record tied to this job
                if let Ok(items) = self.db.list_relocated_items() {
                    for item in items.into_iter().filter(|i| i.job_id == job.id) {
                        let _ = self.db.delete_relocated_item(&item.id);
                    }
                }

                self.transition(&job, JobStatus::Reverted, "Đã hoàn tác sạch sẽ và giữ nguyên bản gốc", cb)?;
                self.db.get_job(&job.id)
            }
        }
    }

    /// Checks live health (`HEALTHY` / `DRIVE_OFFLINE` / `BROKEN`) of every item in the Vault.
    pub fn recheck_vault_health(&self) -> Result<Vec<RelocatedItem>> {
        let mut items = self.db.list_relocated_items()?;
        for item in &mut items {
            let target = Path::new(&item.current_target_path);
            let orig = Path::new(&item.original_path);

            let target_drive_online = extract_drive_root(target)
                .map(|root| Path::new(&root).exists())
                .unwrap_or(true);

            let status = if !target_drive_online {
                HealthStatus::DriveOffline
            } else if !target.exists() {
                HealthStatus::Broken
            } else {
                match item.link_type {
                    LinkType::Junction => {
                        if verify_junction_and_probe(orig, target).is_ok() {
                            HealthStatus::Healthy
                        } else {
                            HealthStatus::Broken
                        }
                    }
                    LinkType::KnownFolder => {
                        let matches_guid = item
                            .known_folder_guid
                            .as_deref()
                            .and_then(guid_from_str)
                            .and_then(|g| get_known_folder_path(&g).ok())
                            .map(|cur| normalize_for_compare(&cur) == normalize_for_compare(target))
                            .unwrap_or(false);
                        if matches_guid {
                            HealthStatus::Healthy
                        } else {
                            HealthStatus::Broken
                        }
                    }
                }
            };

            item.health_status = status;
            let _ = self.db.update_relocated_health(&item.id, status);
        }
        Ok(items)
    }

    /// Updates a Vault item's Junction / Known Folder to point to a relocated target path
    /// (for example when a removable drive changed its drive letter from `D:` to `E:`).
    pub fn relink_relocated_item(
        &self,
        relocated_id: &str,
        new_target_path: &Path,
    ) -> Result<RelocatedItem> {
        let item = self.db.get_relocated_item(relocated_id)?;
        let clean_new = strip_extended_prefix(new_target_path);
        if !clean_new.exists() {
            return Err(DriveShiftError::NotFound(format!(
                "Thư mục đích mới '{}' không tồn tại",
                clean_new.display()
            )));
        }

        let orig = Path::new(&item.original_path);
        match item.link_type {
            LinkType::Junction => {
                if is_junction(orig) {
                    remove_junction(orig)?;
                }
                create_junction(orig, &clean_new)?;
                verify_junction_and_probe(orig, &clean_new)?;
            }
            LinkType::KnownFolder => {
                let guid = item.known_folder_guid.as_deref().ok_or_else(|| {
                    DriveShiftError::Other("Missing known_folder_guid on Vault item".into())
                })?;
                set_known_folder_path(guid, &clean_new)?;
            }
        }

        self.db
            .update_relocated_target(&item.id, &clean_new.to_string_lossy())?;
        self.db
            .update_relocated_health(&item.id, HealthStatus::Healthy)?;
        let _ = crate::vault_portable::sync_all_vault_manifests(&self.db);
        self.db.get_relocated_item(&item.id)
    }

    /// Atomically restores a Vault item back to its original drive/path with full BLAKE3 disk verification:
    /// copies into staging `<original>._driveshift_restore_<id>` -> verifies from disk -> swaps atomically -> cleans target.
    pub fn restore_relocated_item(
        &self,
        relocated_id: &str,
        control: &TransferControl,
        callback: Option<&dyn ProgressCallback>,
    ) -> Result<TransferJob> {
        let noop = NoopProgressCallback;
        let cb = callback.unwrap_or(&noop);

        let item = self.db.get_relocated_item(relocated_id)?;
        let orig = PathBuf::from(&item.original_path);
        let current_target = PathBuf::from(&item.current_target_path);

        if !current_target.exists() {
            return Err(DriveShiftError::NotFound(format!(
                "Không tìm thấy dữ liệu tại '{}' để hoàn tác",
                current_target.display()
            )));
        }

        // Check locks on current target or original junction before starting
        let locks = find_locking_processes(&current_target).unwrap_or_default();
        if !locks.is_empty() {
            return Err(DriveShiftError::LockedByProcesses {
                path: current_target,
                processes: locks,
            });
        }

        // Create a staging directory next to original_path so the existing Junction stays live during Copy+Verify!
        let short_id = &uuid::Uuid::new_v4().to_string()[..8];
        let staging_name = format!(
            "{}._driveshift_restore_{short_id}",
            orig.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "restored".into())
        );
        let staging_path = orig
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(staging_name);

        let restore_job = self.db.create_job(&JobRequest {
            source_path: current_target.to_string_lossy().to_string(),
            target_path: orig.to_string_lossy().to_string(),
            mode: MoveMode::Standard,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: item.known_folder_guid.clone(),
        })?;

        self.transition(&restore_job, JobStatus::Preflight, "Kiểm tra dung lượng ổ gốc trước khi hoàn tác", cb)?;
        let scan = scan_source_manifest(&restore_job.id, &current_target, false)?;
        validate_target_space(&orig, scan.total_bytes)?;
        self.db.upsert_job_files_batch(&scan.files)?;
        self.db
            .set_job_totals(&restore_job.id, scan.total_regular_files, scan.total_bytes)?;

        let orig_drive = get_drive_info_for_path(&orig).ok();
        let workers = orig_drive
            .as_ref()
            .map(|d| recommended_worker_threads(d.drive_kind))
            .unwrap_or(4);

        // Copy target -> staging
        self.transition(&restore_job, JobStatus::Copying, "Đang sao chép ngược dữ liệu về ổ gốc", cb)?;
        if let Err(err) = copy_manifest(
            &self.db,
            &restore_job.id,
            &current_target,
            &staging_path,
            false,
            &scan.files,
            scan.total_regular_files,
            scan.total_bytes,
            workers,
            control,
            cb,
        ) {
            let _ = remove_tree_safe(&staging_path);
            self.fail_job(&restore_job, JobStatus::FailedCopy, &err, cb)?;
            return Err(err);
        }

        // Fault injection hook during restore (after copy to staging, before BLAKE3 verify)
        if let Err(err) = self.fault_injector.trigger(
            FaultPoint::AfterCopyBeforeVerify,
            &restore_job.id,
            &current_target,
            &staging_path,
            None,
        ) {
            let _ = remove_tree_safe(&staging_path);
            self.fail_job(&restore_job, JobStatus::FailedCopy, &err, cb)?;
            return Err(err);
        }

        // True disk BLAKE3 verification on staging
        self.transition(&restore_job, JobStatus::Verifying, "Xác minh toàn vẹn BLAKE3 trên ổ gốc", cb)?;
        let copied_files = self.db.get_job_files(&restore_job.id)?;
        if let Err(err) = verify_manifest_on_disk(
            &self.db,
            &restore_job.id,
            &staging_path,
            false,
            &copied_files,
            VerifyLevel::Blake3,
            scan.total_regular_files,
            scan.total_bytes,
            workers,
            control,
            cb,
        ) {
            let _ = remove_tree_safe(&staging_path);
            self.fail_job(&restore_job, JobStatus::FailedVerify, &err, cb)?;
            return Err(err);
        }

        // Atomic swap: replace Junction/KnownFolder with verified staging directory
        self.transition(&restore_job, JobStatus::Swapping, "Khôi phục liên kết về vị trí gốc", cb)?;
        match item.link_type {
            LinkType::Junction => {
                if is_junction(&orig) {
                    remove_junction(&orig)?;
                }
                let fault_swap = self.fault_injector.trigger(
                    FaultPoint::AfterSwapRenameBeforeJunction,
                    &restore_job.id,
                    &current_target,
                    &orig,
                    Some(&staging_path),
                );
                let swap_res = fault_swap.and_then(|_| atomic_rename(&staging_path, &orig));
                if let Err(ren_err) = swap_res {
                    // Rollback: recreate junction immediately so app remains 100% functional!
                    let _ = create_junction(&orig, &current_target);
                    let _ = remove_tree_safe(&staging_path);
                    self.fail_job(&restore_job, JobStatus::Reverted, &ren_err, cb)?;
                    return Err(ren_err);
                }
            }
            LinkType::KnownFolder => {
                let guid = item.known_folder_guid.as_deref().ok_or_else(|| {
                    DriveShiftError::Other("Missing known_folder_guid".into())
                })?;
                if orig.exists() {
                    let _ = remove_tree_safe(&orig);
                }
                atomic_rename(&staging_path, &orig)?;
                set_known_folder_path(guid, &orig)?;
            }
        }

        // Clean up secondary drive copy and remove Vault entry
        self.transition(&restore_job, JobStatus::Cleaning, "Đang dọn bản sao trên ổ phụ", cb)?;
        remove_tree_safe(&current_target)?;
        self.db.delete_relocated_item(&item.id)?;
        if let Some(parent) = current_target.parent() {
            let _ = crate::vault_portable::sync_portable_vault_manifest(&self.db, parent);
        }
        self.transition(&restore_job, JobStatus::Completed, "Đã hoàn tác 100% về vị trí ban đầu", cb)?;
        self.db.get_job(&restore_job.id)
    }

    fn ensure_backup_path(&self, job: &TransferJob) -> Result<PathBuf> {
        if let Some(ref existing) = job.backup_temp_path {
            return Ok(PathBuf::from(existing));
        }
        let source = Path::new(&job.source_path);
        let short_id = &job.id[..8.min(job.id.len())];
        let base = source
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".into());
        let parent = source.parent().unwrap_or_else(|| Path::new("."));
        let bak = parent.join(format!("{base}._driveshift_bak_{short_id}"));
        self.db
            .set_backup_temp_path(&job.id, Some(&bak.to_string_lossy()))?;
        Ok(bak)
    }

    fn ensure_vault_entry(&self, job: &TransferJob, link_type: LinkType) -> Result<()> {
        let existing = self.db.list_relocated_items()?;
        if existing.iter().any(|i| i.job_id == job.id) {
            return Ok(());
        }
        let item = RelocatedItem {
            id: uuid::Uuid::new_v4().to_string(),
            job_id: job.id.clone(),
            original_path: job.source_path.clone(),
            current_target_path: job.target_path.clone(),
            link_type,
            known_folder_guid: job.known_folder_guid.clone(),
            size_bytes: job.total_bytes,
            health_status: HealthStatus::Healthy,
            moved_at: Utc::now(),
        };
        self.db.insert_relocated_item(&item)?;
        if let Some(parent) = Path::new(&item.current_target_path).parent() {
            let _ = crate::vault_portable::sync_portable_vault_manifest(&self.db, parent);
        }
        Ok(())
    }

    fn transition(
        &self,
        job: &TransferJob,
        to: JobStatus,
        message: &str,
        cb: &dyn ProgressCallback,
    ) -> Result<()> {
        let from = job.status;
        tracing::info!(job_id = %job.id, from = %from, to = %to, "{message}");
        self.db.update_job_status(&job.id, to, None, None)?;
        self.db.record_event(&job.id, "INFO", to.as_str(), message)?;
        cb.on_stage_changed(&job.id, from, to, message);
        Ok(())
    }

    fn fail_job(
        &self,
        job: &TransferJob,
        to: JobStatus,
        err: &DriveShiftError,
        cb: &dyn ProgressCallback,
    ) -> Result<()> {
        let from = job.status;
        let msg = err.to_string();
        tracing::warn!(job_id = %job.id, from = %from, to = %to, code = err.code(), "{msg}");
        self.db
            .update_job_status(&job.id, to, Some(err.code()), Some(&msg))?;
        self.db.record_event(&job.id, "ERROR", to.as_str(), &msg)?;
        cb.on_stage_changed(&job.id, from, to, &msg);
        Ok(())
    }
}
