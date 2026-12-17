use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rayon::prelude::*;

use crate::db::Database;
use crate::engine::control::{ProgressCallback, TransferControl};
use crate::error::{DriveShiftError, Result};
use crate::models::{
    FileEntryKind, JobFileRecord, JobFileStatus, JobStatus, TransferProgress, VerifyLevel,
};
use crate::win_api::extended_path::{
    is_same_or_subpath, normalize_for_compare, strip_extended_prefix, to_extended_path,
};
use crate::win_api::fs_ops::{
    apply_preserved_attributes, clear_readonly, preallocate_file, preserve_mtime_nanos,
    retry_transient_io, set_file_sparse, FILE_ATTRIBUTE_SPARSE_FILE,
};
use crate::win_api::junction::{create_junction, is_junction, remove_junction};
use crate::win_api::locks::find_locks_for_single_file;

const SMALL_BUF_SIZE: usize = 256 * 1024; // 256 KiB
const LARGE_BUF_SIZE: usize = 4 * 1024 * 1024; // 4 MiB
const LARGE_FILE_THRESHOLD: u64 = 64 * 1024 * 1024; // 64 MiB
const DB_STATUS_BATCH_SIZE: usize = 256;

type StatusBatch = Vec<(String, JobFileStatus, Option<String>, Option<String>)>;

/// Copies all entries from `source_root` to `target_root` according to `manifest`:
/// - Computes `source_blake3` on the fly during read and flushes writes to disk.
/// - Preserves NTFS sparse allocation (`FSCTL_SET_SPARSE` + skipping zero-only blocks).
/// - Batches SQLite checkpoint commits every 256 files (250x fewer fsyncs on 50k+ file trees!).
/// - Detects live OS `ERROR_SHARING_VIOLATION` and surfaces exact locking PIDs via Restart Manager.
#[allow(clippy::too_many_arguments)]
pub fn copy_manifest(
    db: &Database,
    job_id: &str,
    source_root: &Path,
    target_root: &Path,
    source_is_single_file: bool,
    manifest: &[JobFileRecord],
    total_files: u64,
    total_bytes: u64,
    worker_threads: usize,
    control: &TransferControl,
    callback: &dyn ProgressCallback,
) -> Result<()> {
    let ext_source_root = to_extended_path(source_root);
    let ext_target_root = to_extended_path(target_root);

    if source_is_single_file {
        if let Some(parent) = ext_target_root.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
        }
    } else {
        std::fs::create_dir_all(&ext_target_root)
            .map_err(|e| DriveShiftError::io(target_root, e))?;
    }

    // 1. Create all directory entries sequentially (preserving parent order) & batch DB status
    let mut dir_updates: StatusBatch = Vec::new();
    for rec in manifest
        .iter()
        .filter(|r| r.entry_kind == FileEntryKind::Dir)
    {
        control.check()?;
        let dst_dir = ext_target_root.join(&rec.relative_path);
        std::fs::create_dir_all(&dst_dir).map_err(|e| DriveShiftError::io(&dst_dir, e))?;
        dir_updates.push((rec.relative_path.clone(), JobFileStatus::Copied, None, None));
        if dir_updates.len() >= DB_STATUS_BATCH_SIZE {
            db.update_job_files_status_batch(job_id, &dir_updates)?;
            dir_updates.clear();
        }
    }
    if !dir_updates.is_empty() {
        db.update_job_files_status_batch(job_id, &dir_updates)?;
    }

    // 2. Partition regular files into truly skippable (on resume) vs pending copy
    let mut pending_files: Vec<&JobFileRecord> = Vec::new();
    let mut pre_copied_bytes = 0u64;
    let mut pre_copied_files = 0u64;

    for rec in manifest
        .iter()
        .filter(|r| r.entry_kind == FileEntryKind::File)
    {
        let mut can_skip = false;
        if matches!(rec.status, JobFileStatus::Copied | JobFileStatus::Verified)
            && rec.source_blake3.is_some()
        {
            let (_, dst_file) = resolve_entry_paths(
                &ext_source_root,
                &ext_target_root,
                source_is_single_file,
                &rec.relative_path,
            );
            if let Ok(dst_meta) = std::fs::symlink_metadata(&dst_file) {
                if dst_meta.is_file() && dst_meta.len() == rec.size_bytes {
                    can_skip = true;
                }
            }
        }
        if can_skip {
            pre_copied_bytes += rec.size_bytes;
            pre_copied_files += 1;
        } else {
            pending_files.push(rec);
        }
    }

    let copied_bytes = Arc::new(AtomicU64::new(pre_copied_bytes));
    let copied_files = Arc::new(AtomicU64::new(pre_copied_files));
    let start_time = Instant::now();
    let last_emit = Arc::new(Mutex::new(Instant::now()));
    let pending_db_batch: Arc<Mutex<StatusBatch>> =
        Arc::new(Mutex::new(Vec::with_capacity(DB_STATUS_BATCH_SIZE)));

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(worker_threads.max(1))
        .build()
        .map_err(|e| DriveShiftError::Other(format!("Failed to build Rayon pool: {e}")))?;

    let copy_result: Result<()> = pool.install(|| {
        pending_files.par_iter().try_for_each(|rec| {
            control.check()?;

            let (src_file, dst_file) = resolve_entry_paths(
                &ext_source_root,
                &ext_target_root,
                source_is_single_file,
                &rec.relative_path,
            );

            if let Some(parent) = dst_file.parent() {
                std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
            }

            let is_sparse = (rec.file_attributes & FILE_ATTRIBUTE_SPARSE_FILE) != 0;
            let source_hash = copy_single_file_with_hash_opts(
                &src_file,
                &dst_file,
                rec.size_bytes,
                rec.mtime_nanos,
                is_sparse,
                control,
                |delta| {
                    let done_b = copied_bytes.fetch_add(delta, Ordering::Relaxed) + delta;
                    maybe_emit_progress(
                        callback,
                        &last_emit,
                        start_time,
                        job_id,
                        JobStatus::Copying,
                        done_b,
                        total_bytes,
                        copied_files.load(Ordering::Relaxed),
                        total_files,
                        0,
                        0,
                        Some(&rec.relative_path),
                    );
                },
            )?;

            let done_f = copied_files.fetch_add(1, Ordering::Relaxed) + 1;
            let done_b = copied_bytes.load(Ordering::Relaxed);

            let batch_to_flush: Option<StatusBatch> = {
                let mut guard = pending_db_batch.lock().unwrap_or_else(|e| e.into_inner());
                guard.push((
                    rec.relative_path.clone(),
                    JobFileStatus::Copied,
                    Some(source_hash),
                    None,
                ));
                if guard.len() >= DB_STATUS_BATCH_SIZE {
                    Some(std::mem::replace(
                        &mut *guard,
                        Vec::with_capacity(DB_STATUS_BATCH_SIZE),
                    ))
                } else {
                    None
                }
            };

            if let Some(batch) = batch_to_flush {
                db.update_job_files_status_batch(job_id, &batch)?;
                let _ = db.update_job_progress(job_id, done_f, done_b, 0, 0);
            }
            Ok(())
        })
    });

    // Always flush any remaining completed file checkpoints (even on Pause/Cancel/Error!)
    let leftover = {
        let mut guard = pending_db_batch.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    };
    if !leftover.is_empty() {
        let _ = db.update_job_files_status_batch(job_id, &leftover);
        let _ = db.update_job_progress(
            job_id,
            copied_files.load(Ordering::Relaxed),
            copied_bytes.load(Ordering::Relaxed),
            0,
            0,
        );
    }

    copy_result?;

    // 3. Recreate internal NTFS junctions & symlinks without following targets
    for rec in manifest.iter().filter(|r| {
        matches!(
            r.entry_kind,
            FileEntryKind::Junction | FileEntryKind::Symlink
        )
    }) {
        control.check()?;
        let dst_link = ext_target_root.join(&rec.relative_path);
        if let Some(parent) = dst_link.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
        }
        if let Some(ref raw_target) = rec.reparse_target {
            let remapped_target =
                remap_internal_reparse_target(Path::new(raw_target), source_root, target_root);
            match rec.entry_kind {
                FileEntryKind::Junction => {
                    if is_junction(&dst_link) {
                        let _ = remove_junction(&dst_link);
                    }
                    if remapped_target.exists() {
                        create_junction(&dst_link, &remapped_target)?;
                    }
                    db.update_job_file_status(
                        job_id,
                        &rec.relative_path,
                        JobFileStatus::Copied,
                        None,
                        None,
                    )?;
                }
                FileEntryKind::Symlink => {
                    if dst_link.exists() || std::fs::symlink_metadata(&dst_link).is_ok() {
                        let _ = std::fs::remove_file(&dst_link)
                            .or_else(|_| std::fs::remove_dir(&dst_link));
                    }
                    let is_dir_target = remapped_target.is_dir();
                    let link_res = if is_dir_target {
                        std::os::windows::fs::symlink_dir(&remapped_target, &dst_link)
                    } else {
                        std::os::windows::fs::symlink_file(&remapped_target, &dst_link)
                    };
                    if let Err(e) = link_res {
                        return Err(DriveShiftError::Io {
                            path: Some(strip_extended_prefix(&dst_link)),
                            source: e,
                        });
                    }
                    db.update_job_file_status(
                        job_id,
                        &rec.relative_path,
                        JobFileStatus::Copied,
                        None,
                        None,
                    )?;
                }
                _ => {}
            }
        }
    }

    db.update_job_progress(
        job_id,
        copied_files.load(Ordering::Relaxed),
        copied_bytes.load(Ordering::Relaxed),
        0,
        0,
    )?;

    Ok(())
}

/// Verifies every destination file by **re-reading actual bytes from the destination disk**
/// and comparing `target_blake3 == source_blake3` (or exact byte size in `Fast` mode).
///
/// Uses batched SQLite checkpoints (every 256 files) and bounded transient backoff on read
/// to survive brief Windows Defender scans of freshly copied executables.
#[allow(clippy::too_many_arguments)]
pub fn verify_manifest_on_disk(
    db: &Database,
    job_id: &str,
    target_root: &Path,
    source_is_single_file: bool,
    manifest: &[JobFileRecord],
    verify_level: VerifyLevel,
    total_files: u64,
    total_bytes: u64,
    worker_threads: usize,
    control: &TransferControl,
    callback: &dyn ProgressCallback,
) -> Result<()> {
    let ext_target_root = to_extended_path(target_root);
    let file_records: Vec<&JobFileRecord> = manifest
        .iter()
        .filter(|r| r.entry_kind == FileEntryKind::File)
        .collect();

    let verified_bytes = Arc::new(AtomicU64::new(0));
    let verified_files = Arc::new(AtomicU64::new(0));
    let start_time = Instant::now();
    let last_emit = Arc::new(Mutex::new(Instant::now()));
    let pending_db_batch: Arc<Mutex<StatusBatch>> =
        Arc::new(Mutex::new(Vec::with_capacity(DB_STATUS_BATCH_SIZE)));

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(worker_threads.max(1))
        .build()
        .map_err(|e| DriveShiftError::Other(format!("Failed to build Rayon pool: {e}")))?;

    let verify_res: Result<()> = pool.install(|| {
        file_records.par_iter().try_for_each(|rec| {
            control.check()?;

            let dst_file = if source_is_single_file {
                ext_target_root.clone()
            } else {
                ext_target_root.join(&rec.relative_path)
            };

            let dst_meta = std::fs::symlink_metadata(&dst_file).map_err(|_| {
                DriveShiftError::VerificationFailed {
                    path: strip_extended_prefix(&dst_file),
                    reason: "Tệp đích không tồn tại sau khi sao chép".into(),
                }
            })?;

            if dst_meta.len() != rec.size_bytes {
                let _ = db.update_job_file_status(
                    job_id,
                    &rec.relative_path,
                    JobFileStatus::Failed,
                    None,
                    None,
                );
                return Err(DriveShiftError::VerificationFailed {
                    path: strip_extended_prefix(&dst_file),
                    reason: format!(
                        "Sai lệch kích thước: nguồn {} bytes, đích {} bytes",
                        rec.size_bytes,
                        dst_meta.len()
                    ),
                });
            }

            let target_hash_opt = match verify_level {
                VerifyLevel::Fast => {
                    verified_bytes.fetch_add(rec.size_bytes, Ordering::Relaxed);
                    None
                }
                VerifyLevel::Blake3 => {
                    let expected_hash = rec.source_blake3.as_deref().ok_or_else(|| {
                        DriveShiftError::VerificationFailed {
                            path: strip_extended_prefix(&dst_file),
                            reason: "Thiếu mã băm BLAKE3 nguồn trong manifest".into(),
                        }
                    })?;

                    let actual_hash = hash_file_from_disk(&dst_file, control, |delta| {
                        let done_b = verified_bytes.fetch_add(delta, Ordering::Relaxed) + delta;
                        maybe_emit_progress(
                            callback,
                            &last_emit,
                            start_time,
                            job_id,
                            JobStatus::Verifying,
                            total_bytes,
                            total_bytes,
                            total_files,
                            total_files,
                            done_b,
                            verified_files.load(Ordering::Relaxed),
                            Some(&rec.relative_path),
                        );
                    })?;

                    if actual_hash != expected_hash {
                        let _ = db.update_job_file_status(
                            job_id,
                            &rec.relative_path,
                            JobFileStatus::Failed,
                            None,
                            Some(&actual_hash),
                        );
                        return Err(DriveShiftError::VerificationFailed {
                            path: strip_extended_prefix(&dst_file),
                            reason: format!(
                                "Sai lệch mã băm BLAKE3 (nguồn {expected_hash}, đích {actual_hash})"
                            ),
                        });
                    }
                    Some(actual_hash)
                }
            };

            // Apply preserved Windows attributes (HIDDEN/SYSTEM/READONLY) AFTER verify completes
            let _ = apply_preserved_attributes(&dst_file, rec.file_attributes);

            let done_f = verified_files.fetch_add(1, Ordering::Relaxed) + 1;
            let done_b = verified_bytes.load(Ordering::Relaxed);

            let batch_to_flush: Option<StatusBatch> = {
                let mut guard = pending_db_batch.lock().unwrap_or_else(|e| e.into_inner());
                guard.push((
                    rec.relative_path.clone(),
                    JobFileStatus::Verified,
                    None,
                    target_hash_opt,
                ));
                if guard.len() >= DB_STATUS_BATCH_SIZE {
                    Some(std::mem::replace(
                        &mut *guard,
                        Vec::with_capacity(DB_STATUS_BATCH_SIZE),
                    ))
                } else {
                    None
                }
            };

            if let Some(batch) = batch_to_flush {
                db.update_job_files_status_batch(job_id, &batch)?;
                let _ = db.update_job_progress(job_id, total_files, total_bytes, done_f, done_b);
            }
            Ok(())
        })
    });

    let leftover = {
        let mut guard = pending_db_batch.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    };
    if !leftover.is_empty() {
        let _ = db.update_job_files_status_batch(job_id, &leftover);
    }

    verify_res?;

    // Apply preserved attributes to directories (deepest first so READONLY doesn't block children)
    let mut dirs: Vec<&JobFileRecord> = manifest
        .iter()
        .filter(|r| r.entry_kind == FileEntryKind::Dir)
        .collect();
    dirs.sort_by_key(|a| std::cmp::Reverse(a.relative_path.len()));
    let mut dir_updates: StatusBatch = Vec::with_capacity(DB_STATUS_BATCH_SIZE);
    for d in dirs {
        let dst_dir = ext_target_root.join(&d.relative_path);
        let _ = apply_preserved_attributes(&dst_dir, d.file_attributes);
        dir_updates.push((d.relative_path.clone(), JobFileStatus::Verified, None, None));
        if dir_updates.len() >= DB_STATUS_BATCH_SIZE {
            let _ = db.update_job_files_status_batch(job_id, &dir_updates);
            dir_updates.clear();
        }
    }
    if !dir_updates.is_empty() {
        let _ = db.update_job_files_status_batch(job_id, &dir_updates);
    }

    db.update_job_progress(
        job_id,
        total_files,
        total_bytes,
        verified_files.load(Ordering::Relaxed),
        verified_bytes.load(Ordering::Relaxed),
    )?;
    Ok(())
}

/// Copies a single file with pre-allocation, computes its source BLAKE3 hash, flushes to disk,
/// and preserves sub-second NTFS modification timestamp.
pub fn copy_single_file_with_hash<F>(
    src_ext: &Path,
    dst_ext: &Path,
    expected_size: u64,
    mtime_nanos: i64,
    control: &TransferControl,
    on_chunk: F,
) -> Result<String>
where
    F: FnMut(u64),
{
    copy_single_file_with_hash_opts(
        src_ext,
        dst_ext,
        expected_size,
        mtime_nanos,
        false,
        control,
        on_chunk,
    )
}

fn copy_single_file_with_hash_opts<F>(
    src_ext: &Path,
    dst_ext: &Path,
    expected_size: u64,
    mtime_nanos: i64,
    preserve_sparse: bool,
    control: &TransferControl,
    mut on_chunk: F,
) -> Result<String>
where
    F: FnMut(u64),
{
    if dst_ext.exists() {
        let _ = clear_readonly(dst_ext);
    }

    let mut src = match retry_transient_io(|| File::open(src_ext)) {
        Ok(f) => f,
        Err(e) => {
            if matches!(e.raw_os_error(), Some(32) | Some(33)) {
                let clean_src = strip_extended_prefix(src_ext);
                let procs = find_locks_for_single_file(&clean_src).unwrap_or_default();
                return Err(DriveShiftError::LockedByProcesses {
                    path: clean_src,
                    processes: procs,
                });
            }
            return Err(DriveShiftError::io(src_ext, e));
        }
    };

    let mut dst = retry_transient_io(|| {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(dst_ext)
    })
    .map_err(|e| DriveShiftError::io(dst_ext, e))?;

    let sparse_active = preserve_sparse && set_file_sparse(&dst);
    if !sparse_active {
        preallocate_file(&dst, expected_size);
    }

    let buf_size = if sparse_active {
        SMALL_BUF_SIZE
    } else if expected_size >= LARGE_FILE_THRESHOLD {
        LARGE_BUF_SIZE
    } else {
        SMALL_BUF_SIZE
    };
    let mut buf = vec![0u8; buf_size];
    let mut hasher = blake3::Hasher::new();
    let mut total_written = 0u64;
    let mut ended_with_hole = false;

    loop {
        control.check()?;
        let n = src
            .read(&mut buf)
            .map_err(|e| DriveShiftError::io(src_ext, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        if sparse_active && buf[..n].iter().all(|&b| b == 0) {
            dst.seek(SeekFrom::Current(n as i64))
                .map_err(|e| DriveShiftError::io(dst_ext, e))?;
            ended_with_hole = true;
        } else {
            dst.write_all(&buf[..n])
                .map_err(|e| DriveShiftError::io(dst_ext, e))?;
            ended_with_hole = false;
        }
        total_written += n as u64;
        on_chunk(n as u64);
    }

    // Ensure exact logical EOF (handles both trailing sparse holes and files that shrank after preallocate)
    if ended_with_hole || total_written != expected_size {
        dst.set_len(total_written)
            .map_err(|e| DriveShiftError::io(dst_ext, e))?;
    }

    // Flush OS buffers down to storage before verification reads it back!
    dst.sync_data()
        .map_err(|e| DriveShiftError::io(dst_ext, e))?;
    drop(dst);

    preserve_mtime_nanos(dst_ext, mtime_nanos);
    Ok(hasher.finalize().to_hex().to_string())
}

/// Reads an existing file fresh from disk and returns its hex-encoded BLAKE3 hash.
pub fn hash_file_from_disk<F>(
    path_ext: &Path,
    control: &TransferControl,
    mut on_chunk: F,
) -> Result<String>
where
    F: FnMut(u64),
{
    let mut file = retry_transient_io(|| File::open(path_ext))
        .map_err(|e| DriveShiftError::io(path_ext, e))?;
    let meta_size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let buf_size = if meta_size >= LARGE_FILE_THRESHOLD {
        LARGE_BUF_SIZE
    } else {
        SMALL_BUF_SIZE
    };
    let mut buf = vec![0u8; buf_size];
    let mut hasher = blake3::Hasher::new();

    loop {
        control.check()?;
        let n = file
            .read(&mut buf)
            .map_err(|e| DriveShiftError::io(path_ext, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        on_chunk(n as u64);
    }

    Ok(hasher.finalize().to_hex().to_string())
}

fn resolve_entry_paths(
    ext_source_root: &Path,
    ext_target_root: &Path,
    source_is_single_file: bool,
    relative_path: &str,
) -> (PathBuf, PathBuf) {
    if source_is_single_file {
        (ext_source_root.to_path_buf(), ext_target_root.to_path_buf())
    } else {
        (
            ext_source_root.join(relative_path),
            ext_target_root.join(relative_path),
        )
    }
}

/// If a nested junction/symlink originally pointed inside `source_root`, rewrites its prefix
/// to point to the corresponding subpath inside `target_root`.
fn remap_internal_reparse_target(
    raw_target: &Path,
    source_root: &Path,
    target_root: &Path,
) -> PathBuf {
    let clean_raw = strip_extended_prefix(raw_target);
    let clean_src = strip_extended_prefix(source_root);
    let clean_dst = strip_extended_prefix(target_root);

    if is_same_or_subpath(&clean_src, &clean_raw) {
        let src_norm = normalize_for_compare(&clean_src);
        let raw_str = clean_raw.to_string_lossy();
        let suffix = raw_str
            .get(src_norm.len()..)
            .unwrap_or("")
            .trim_start_matches('\\');
        if suffix.is_empty() {
            clean_dst
        } else {
            clean_dst.join(suffix)
        }
    } else {
        clean_raw
    }
}

#[allow(clippy::too_many_arguments)]
fn maybe_emit_progress(
    callback: &dyn ProgressCallback,
    last_emit: &Arc<Mutex<Instant>>,
    start_time: Instant,
    job_id: &str,
    stage: JobStatus,
    copied_bytes: u64,
    total_bytes: u64,
    copied_files: u64,
    total_files: u64,
    verified_bytes: u64,
    verified_files: u64,
    current_file: Option<&str>,
) {
    let should_emit = {
        let mut guard = last_emit.lock().unwrap_or_else(|e| e.into_inner());
        if guard.elapsed().as_millis() >= 150 {
            *guard = Instant::now();
            true
        } else {
            false
        }
    };
    if !should_emit {
        return;
    }

    let elapsed = start_time.elapsed().as_secs_f64().max(0.001);
    let active_bytes = match stage {
        JobStatus::Verifying => verified_bytes,
        _ => copied_bytes,
    };
    let speed = active_bytes as f64 / elapsed;
    let remaining = total_bytes.saturating_sub(active_bytes);
    let eta = if speed > 1.0 {
        Some(remaining as f64 / speed)
    } else {
        None
    };

    callback.on_progress(&TransferProgress {
        job_id: job_id.to_string(),
        stage,
        copied_bytes,
        total_bytes,
        copied_files,
        total_files,
        verified_bytes,
        verified_files,
        speed_bytes_per_sec: speed,
        eta_seconds: eta,
        current_file: current_file.map(|s| s.to_string()),
    });
}
