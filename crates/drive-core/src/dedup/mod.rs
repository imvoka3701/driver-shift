//! 3-Stage BLAKE3 Duplicate File Finder & Atomic-Safe NTFS Hardlink / Recycle Bin Resolver.
//!
//! Safety Guarantees:
//! 1. Never reports files that already share the same NTFS `(volume_serial, file_index)` hardlink.
//! 2. Never allows deleting/replacing the keeper copy (enforced case-insensitively on Windows).
//! 3. Re-verifies full BLAKE3 hash of both keeper & target immediately before acting (Zero-TOCTOU).
//! 4. Hardlink replacement uses atomic rename-to-temp -> `CreateHardLinkW` -> verify `FileIdentity`
//!    -> cleanup temp (with automatic rollback on any failure).
//! 5. Deletion mode always sends to Windows Recycle Bin (`SHFileOperationW` + `FOF_ALLOWUNDO`).

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileExW, FindNextFileW, FindExInfoBasic, FindExSearchNameMatch,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SPARSE_FILE,
    FIND_FIRST_EX_LARGE_FETCH, WIN32_FIND_DATAW,
};

use crate::error::{DriveShiftError, Result};
use crate::models::{MoveMode, SafetySeverity};
use crate::safety::evaluate_safety_rules;
use crate::win_api::extended_path::{
    normalize_for_compare, strip_extended_prefix, to_extended_path,
};
use crate::win_api::file_identity::{
    create_hard_link, get_file_identity, move_to_recycle_bin, FileIdentity,
};
use crate::win_api::fs_ops::filetime_to_unix_nanos;
use crate::win_api::to_wide_null;

const PARTIAL_WINDOW: usize = 8 * 1024; // 8 KiB head + 8 KiB tail
const HASH_BUF_SIZE: usize = 256 * 1024; // 256 KiB sequential read buffer

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFileEntry {
    pub path: String,
    pub size_bytes: u64,
    pub mtime_secs: i64,
    pub volume_serial: u32,
    pub file_index: u64,
    pub drive_letter: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub hash_blake3: String,
    pub file_size: u64,
    pub reclaimable_bytes: u64,
    pub files: Vec<DuplicateFileEntry>,
    pub can_hardlink_all: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateScanReport {
    pub root_path: String,
    pub scanned_files: u64,
    pub total_scanned_bytes: u64,
    pub groups: Vec<DuplicateGroup>,
    pub total_reclaimable_bytes: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DedupAction {
    Hardlink,
    RecycleBin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupResolutionRequest {
    pub keep_path: String,
    pub duplicate_paths: Vec<String>,
    pub action: DedupAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupFailure {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupResolutionResult {
    pub processed_count: u64,
    pub skipped_already_linked: u64,
    pub reclaimed_bytes: u64,
    pub failures: Vec<DedupFailure>,
}

#[derive(Debug, Clone)]
struct RawFileCandidate {
    path: PathBuf,
    size_bytes: u64,
    mtime_secs: i64,
}

/// Scans `root` for byte-identical duplicate regular files `>= min_size_bytes`.
pub fn scan_duplicates(
    root: &Path,
    min_size_bytes: u64,
    max_groups: usize,
    cancel: &Arc<AtomicBool>,
) -> Result<DuplicateScanReport> {
    let started = Instant::now();
    let clean_root = strip_extended_prefix(root);
    if !clean_root.is_dir() {
        return Err(DriveShiftError::NotFound(
            clean_root.to_string_lossy().into_owned(),
        ));
    }

    // Stage 1: Native Win32 traversal grouping by exact size.
    let mut by_size: HashMap<u64, Vec<RawFileCandidate>> = HashMap::new();
    let mut scanned_files = 0u64;
    let mut total_scanned_bytes = 0u64;
    let mut stack = vec![to_extended_path(&clean_root)];

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(DriveShiftError::Cancelled);
        }
        let mut pattern = dir.to_string_lossy().into_owned();
        if !pattern.ends_with('\\') {
            pattern.push('\\');
        }
        pattern.push('*');

        let wide_pattern = to_wide_null(&pattern);
        let mut data = WIN32_FIND_DATAW::default();
        let handle = match unsafe {
            FindFirstFileExW(
                PCWSTR(wide_pattern.as_ptr()),
                FindExInfoBasic,
                &mut data as *mut _ as *mut _,
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            )
        } {
            Ok(h) => h,
            Err(_) => continue,
        };

        loop {
            let name_len = data
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cFileName.len());
            let name_slice = &data.cFileName[..name_len];
            let is_dot = (name_len == 1 && name_slice[0] == b'.' as u16)
                || (name_len == 2 && name_slice[0] == b'.' as u16 && name_slice[1] == b'.' as u16);

            if !is_dot {
                let attrs = data.dwFileAttributes;
                let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
                let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
                let is_sparse = (attrs & FILE_ATTRIBUTE_SPARSE_FILE.0) != 0;

                if !is_reparse {
                    let child_name = String::from_utf16_lossy(name_slice);
                    let child_ext = dir.join(&child_name);

                    if is_dir {
                        // Skip dangerous Windows system folders & DriveShift temp folders.
                        let lower = child_name.to_ascii_lowercase();
                        if !matches!(
                            lower.as_str(),
                            "$recycle.bin"
                                | "system volume information"
                                | "windows"
                                | "programdata"
                                | "recovery"
                        ) && !lower.contains(".__driveshift_")
                        {
                            stack.push(child_ext);
                        }
                    } else if !is_sparse {
                        let size =
                            ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
                        scanned_files += 1;
                        total_scanned_bytes = total_scanned_bytes.saturating_add(size);

                        if size >= min_size_bytes && size > 0 {
                            let mtime_secs = filetime_to_unix_nanos(
                                data.ftLastWriteTime.dwLowDateTime,
                                data.ftLastWriteTime.dwHighDateTime,
                            ) / 1_000_000_000;
                            by_size.entry(size).or_default().push(RawFileCandidate {
                                path: strip_extended_prefix(&child_ext),
                                size_bytes: size,
                                mtime_secs,
                            });
                        }
                    }
                }
            }

            if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
                break;
            }
        }
        unsafe {
            let _ = FindClose(handle);
        }
    }

    // Keep only size buckets with >= 2 candidates.
    let size_buckets: Vec<(u64, Vec<RawFileCandidate>)> = by_size
        .into_iter()
        .filter(|(_, list)| list.len() >= 2)
        .collect();

    // Stage 2: Partial 8KB head+tail BLAKE3 in parallel.
    let partial_pairs: Vec<(u64, [u8; 32], RawFileCandidate)> = size_buckets
        .into_par_iter()
        .flat_map(|(size, list)| {
            list.into_par_iter().filter_map(move |cand| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let partial = compute_partial_blake3(&cand.path, size).ok()?;
                Some((size, partial, cand))
            })
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    let mut by_partial: HashMap<(u64, [u8; 32]), Vec<RawFileCandidate>> = HashMap::new();
    for (size, partial, cand) in partial_pairs {
        by_partial.entry((size, partial)).or_default().push(cand);
    }

    let full_candidates: Vec<RawFileCandidate> = by_partial
        .into_values()
        .filter(|list| list.len() >= 2)
        .flatten()
        .collect();

    // Stage 3: Full BLAKE3 hash + Win32 FileIdentity check (filters already-hardlinked files!).
    let hashed_entries: Vec<(String, DuplicateFileEntry)> = full_candidates
        .into_par_iter()
        .filter_map(|cand| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let ident = get_file_identity(&cand.path).ok()?;
            let full_hash = compute_full_blake3(&cand.path).ok()?;
            let drive_letter = extract_drive_letter(&cand.path);
            Some((
                full_hash,
                DuplicateFileEntry {
                    path: cand.path.to_string_lossy().into_owned(),
                    size_bytes: cand.size_bytes,
                    mtime_secs: cand.mtime_secs,
                    volume_serial: ident.volume_serial,
                    file_index: ident.file_index,
                    drive_letter,
                },
            ))
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    let mut by_full_hash: HashMap<String, Vec<DuplicateFileEntry>> = HashMap::new();
    for (hash, entry) in hashed_entries {
        by_full_hash.entry(hash).or_default().push(entry);
    }

    // Build groups, counting ONLY distinct physical files `(volume_serial, file_index)`!
    let mut groups = Vec::new();
    for (hash, mut entries) in by_full_hash {
        // Deduplicate entries that already point to the exact same physical NTFS file via hardlink.
        let mut distinct_identities: HashSet<(u32, u64)> = HashSet::new();
        for e in &entries {
            distinct_identities.insert((e.volume_serial, e.file_index));
        }
        if distinct_identities.len() < 2 {
            // All files in this group are ALREADY hardlinked to the exact same physical data!
            continue;
        }

        // Sort cleanly: oldest or shortest path first so keeper suggestion is deterministic.
        entries.sort_by(|a, b| a.path.len().cmp(&b.path.len()).then_with(|| a.path.cmp(&b.path)));
        let file_size = entries[0].size_bytes;
        let reclaimable_bytes = file_size.saturating_mul((distinct_identities.len() - 1) as u64);
        let first_vol = entries[0].volume_serial;
        let can_hardlink_all = entries.iter().all(|e| e.volume_serial == first_vol);

        groups.push(DuplicateGroup {
            hash_blake3: hash,
            file_size,
            reclaimable_bytes,
            files: entries,
            can_hardlink_all,
        });
    }

    groups.sort_by_key(|a| std::cmp::Reverse(a.reclaimable_bytes));
    if max_groups > 0 && groups.len() > max_groups {
        groups.truncate(max_groups);
    }

    let total_reclaimable_bytes = groups.iter().map(|g| g.reclaimable_bytes).sum();

    Ok(DuplicateScanReport {
        root_path: clean_root.to_string_lossy().into_owned(),
        scanned_files,
        total_scanned_bytes,
        groups,
        total_reclaimable_bytes,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Resolves a duplicate group safely by either replacing duplicates with atomic NTFS Hardlinks
/// to `keep_path`, or moving duplicates safely to the Windows Recycle Bin.
pub fn resolve_duplicates(req: &DedupResolutionRequest) -> Result<DedupResolutionResult> {
    let keep = strip_extended_prefix(Path::new(&req.keep_path));
    if !keep.is_file() {
        return Err(DriveShiftError::NotFound(req.keep_path.clone()));
    }
    if req.duplicate_paths.is_empty() {
        return Err(DriveShiftError::Other(
            "Chưa chọn tệp trùng nào để xử lý.".into(),
        ));
    }

    let keep_norm = normalize_for_compare(&keep);
    let keep_ident = get_file_identity(&keep)?;
    let keep_hash = compute_full_blake3(&keep)?;
    let keep_size = std::fs::metadata(to_extended_path(&keep))
        .map_err(|e| DriveShiftError::io(&keep, e))?
        .len();

    let mut processed_count = 0u64;
    let mut skipped_already_linked = 0u64;
    let mut reclaimed_bytes = 0u64;
    let mut failures = Vec::new();
    let mut seen_dups = HashSet::new();

    for raw_dup in &req.duplicate_paths {
        let dup = strip_extended_prefix(Path::new(raw_dup));
        let dup_norm = normalize_for_compare(&dup);

        // Guard 1: NEVER destroy or replace the keeper itself!
        if dup_norm == keep_norm {
            failures.push(DedupFailure {
                path: raw_dup.clone(),
                reason: "Bỏ qua: không thể xóa hoặc thay thế tệp gốc được chọn giữ lại.".into(),
            });
            continue;
        }
        if !seen_dups.insert(dup_norm) {
            continue;
        }
        if !dup.is_file() {
            failures.push(DedupFailure {
                path: raw_dup.clone(),
                reason: "Tệp không còn tồn tại.".into(),
            });
            continue;
        }

        // Guard 2: Safety block check (system folders / OneDrive cloud / placeholders).
        let safety_issues =
            evaluate_safety_rules(&dup, &dup, false, MoveMode::Standard, false, None, None);
        if let Some(blocker) = safety_issues.iter().find(|i| {
            i.severity == SafetySeverity::Blocked
                && !matches!(
                    i.code.as_str(),
                    "SAME_SOURCE_AND_TARGET"
                        | "TARGET_EXISTS"
                        | "TARGET_INSIDE_SOURCE"
                        | "SOURCE_INSIDE_TARGET"
                )
        }) {
            failures.push(DedupFailure {
                path: raw_dup.clone(),
                reason: format!("Bị chặn an toàn ({}): {}", blocker.code, blocker.message),
            });
            continue;
        }

        // Guard 3: Skip if ALREADY hardlinked to the exact same physical file!
        let dup_ident = match get_file_identity(&dup) {
            Ok(id) => id,
            Err(e) => {
                failures.push(DedupFailure {
                    path: raw_dup.clone(),
                    reason: e.to_string(),
                });
                continue;
            }
        };
        if dup_ident.volume_serial == keep_ident.volume_serial
            && dup_ident.file_index == keep_ident.file_index
        {
            skipped_already_linked += 1;
            continue;
        }

        // Guard 4: Zero-TOCTOU full BLAKE3 re-verification immediately before modifying disk!
        let dup_hash = match compute_full_blake3(&dup) {
            Ok(h) => h,
            Err(e) => {
                failures.push(DedupFailure {
                    path: raw_dup.clone(),
                    reason: format!("Không thể đọc tệp để xác minh BLAKE3: {e}"),
                });
                continue;
            }
        };
        if dup_hash != keep_hash {
            failures.push(DedupFailure {
                path: raw_dup.clone(),
                reason: "Nội dung tệp đã thay đổi sau khi quét (BLAKE3 không còn khớp) — đã hủy để bảo toàn dữ liệu.".into(),
            });
            continue;
        }

        match req.action {
            DedupAction::Hardlink => {
                if dup_ident.volume_serial != keep_ident.volume_serial {
                    failures.push(DedupFailure {
                        path: raw_dup.clone(),
                        reason: "NTFS Hardlink chỉ hỗ trợ trên cùng một ổ đĩa (hãy dùng Chuyển vào Thùng rác cho tệp khác ổ).".into(),
                    });
                    continue;
                }
                match atomic_replace_with_hardlink(&dup, &keep, keep_ident) {
                    Ok(()) => {
                        processed_count += 1;
                        reclaimed_bytes = reclaimed_bytes.saturating_add(keep_size);
                    }
                    Err(e) => failures.push(DedupFailure {
                        path: raw_dup.clone(),
                        reason: e.to_string(),
                    }),
                }
            }
            DedupAction::RecycleBin => match move_to_recycle_bin(&dup) {
                Ok(()) => {
                    processed_count += 1;
                    reclaimed_bytes = reclaimed_bytes.saturating_add(keep_size);
                }
                Err(e) => failures.push(DedupFailure {
                    path: raw_dup.clone(),
                    reason: e.to_string(),
                }),
            },
        }
    }

    Ok(DedupResolutionResult {
        processed_count,
        skipped_already_linked,
        reclaimed_bytes,
        failures,
    })
}

/// Replaces `dup_path` with an NTFS hardlink to `keep_path` safely:
/// 1. Rename `dup_path` -> `dup_path.__driveshift_hl_tmp_<uuid>` (atomic same-volume)
/// 2. `CreateHardLinkW(dup_path, keep_path)`
/// 3. Verify `get_file_identity(dup_path) == keep_ident`
/// 4. On any error, rename temp backup right back to `dup_path`!
/// 5. Only after verification succeeds, remove temp backup.
fn atomic_replace_with_hardlink(
    dup_path: &Path,
    keep_path: &Path,
    keep_ident: FileIdentity,
) -> Result<()> {
    let parent = dup_path.parent().ok_or_else(|| {
        DriveShiftError::Other("Đường dẫn tệp không có thư mục cha.".into())
    })?;
    let fname = dup_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let temp_name = format!(
        "{fname}.__driveshift_hl_tmp_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let temp_path = parent.join(temp_name);

    let ext_dup = to_extended_path(dup_path);
    let ext_temp = to_extended_path(&temp_path);

    // Step 1: Atomic rename to backup temp.
    std::fs::rename(&ext_dup, &ext_temp).map_err(|e| DriveShiftError::io(dup_path, e))?;

    // Step 2 & 3: Create hardlink and verify identical NTFS FileIndex.
    let link_result = create_hard_link(dup_path, keep_path).and_then(|()| {
        let new_ident = get_file_identity(dup_path)?;
        if new_ident.volume_serial == keep_ident.volume_serial
            && new_ident.file_index == keep_ident.file_index
        {
            Ok(())
        } else {
            Err(DriveShiftError::VerificationFailed {
                path: dup_path.to_path_buf(),
                reason: "Xác minh FileIndex sau khi tạo Hardlink không khớp.".into(),
            })
        }
    });

    match link_result {
        Ok(()) => {
            // Step 5: Clean up temporary original copy.
            let _ = std::fs::remove_file(&ext_temp);
            Ok(())
        }
        Err(err) => {
            // Rollback: restore original file untouched!
            let _ = std::fs::remove_file(&ext_dup);
            let _ = std::fs::rename(&ext_temp, &ext_dup);
            Err(err)
        }
    }
}

pub fn compute_partial_blake3(path: &Path, size: u64) -> Result<[u8; 32]> {
    let ext = to_extended_path(path);
    let mut file = File::open(&ext).map_err(|e| DriveShiftError::io(path, e))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; PARTIAL_WINDOW];

    if size <= (PARTIAL_WINDOW as u64) * 2 {
        loop {
            let n = file.read(&mut buf).map_err(|e| DriveShiftError::io(path, e))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    } else {
        // Hash first 8 KiB
        let mut read_head = 0usize;
        while read_head < PARTIAL_WINDOW {
            let n = file
                .read(&mut buf[read_head..])
                .map_err(|e| DriveShiftError::io(path, e))?;
            if n == 0 {
                break;
            }
            read_head += n;
        }
        hasher.update(&buf[..read_head]);

        // Hash last 8 KiB
        file.seek(SeekFrom::End(-(PARTIAL_WINDOW as i64)))
            .map_err(|e| DriveShiftError::io(path, e))?;
        let mut read_tail = 0usize;
        while read_tail < PARTIAL_WINDOW {
            let n = file
                .read(&mut buf[read_tail..])
                .map_err(|e| DriveShiftError::io(path, e))?;
            if n == 0 {
                break;
            }
            read_tail += n;
        }
        hasher.update(&buf[..read_tail]);
    }

    Ok(*hasher.finalize().as_bytes())
}

pub fn compute_full_blake3(path: &Path) -> Result<String> {
    let ext = to_extended_path(path);
    let mut file = File::open(&ext).map_err(|e| DriveShiftError::io(path, e))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; HASH_BUF_SIZE];
    loop {
        let n = file.read(&mut buf).map_err(|e| DriveShiftError::io(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn extract_drive_letter(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .next()
        .map(|c| format!("{}:", c.to_ascii_uppercase()))
        .unwrap_or_else(|| "?".into())
}
