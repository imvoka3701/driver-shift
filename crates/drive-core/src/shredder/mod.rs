//! Phase 5.4: Secure File Shredder (`drive-core::shredder`).
//!
//! Honest, pure-Rust replacement for *IObit File Shredder*:
//! - Detects underlying storage media (`SSD` vs `HDD` vs `Removable`) via Win32
//!   `IOCTL_STORAGE_QUERY_PROPERTY` and surfaces an honest **SSD Wear-Leveling warning**
//!   whenever any target resides on an SSD/NVMe drive.
//! - Overwrites file contents in 64 KiB chunks using Windows CNG CSPRNG (`BCryptGenRandom`),
//!   calls `sync_all()` (`FlushFileBuffers`), truncates to 0 bytes, renames the file to a
//!   random hex name (scrubbing the NTFS filename entry), and deletes it.
//! - Hard-blocks System Red-Block paths, Drive Roots, AppData/Profile roots, Anti-Cheat,
//!   BiDi/UNC/Device paths, Reparse Points / NTFS Junctions, and Cloud Placeholders
//!   with handle-level Anti-TOCTOU verification.

use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::models::DriveKind;
use crate::safe_vault::fill_csprng;
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::drives::get_drive_info_for_path;
use crate::win_api::extended_path::{
    extract_drive_letter, is_same_or_subpath, normalize_for_compare, strip_extended_prefix,
};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

const SHRED_CHUNK_SIZE: usize = 64 * 1024;
const MAX_DIR_SHRED_FILES: usize = 25_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredTargetInfo {
    pub path: String,
    pub display_name: String,
    pub is_dir: bool,
    pub file_count: u64,
    pub size_bytes: u64,
    pub drive_letter: String,
    pub drive_kind: DriveKind,
    pub is_ssd: bool,
    pub blocked: bool,
    pub block_code: Option<String>,
    pub block_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredInspection {
    pub targets: Vec<ShredTargetInfo>,
    pub allowed_paths: Vec<String>,
    pub total_files: u64,
    pub total_bytes: u64,
    pub any_on_ssd: bool,
    pub recommended_passes: u8,
    pub ssd_warning_vi: Option<String>,
    pub ssd_warning_en: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShredResult {
    pub shredded_files: u64,
    pub shredded_dirs: u64,
    pub shredded_bytes: u64,
    pub passes_used: u8,
    pub failed_items: Vec<String>,
    pub cancelled: bool,
}

/// Validates that `path` is safe to permanently shred. Rejects system trees, drive roots,
/// AppData/Profile roots, DriveShift own folder, Anti-Cheat, BiDi/UNC/Device paths, and
/// Reparse Points / Junctions / Cloud Placeholders.
pub fn validate_shred_path(path: &Path) -> Result<PathBuf> {
    if let Err(v) = validate_path_security(path) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }

    let clean = strip_extended_prefix(path);
    let norm = normalize_for_compare(&clean);

    // Block drive roots (e.g., C:\, D:\)
    if norm.len() <= 3 && norm.ends_with(":\\") {
        return Err(DriveShiftError::Blocked {
            code: "SHRED_SYSTEM_BLOCKED".into(),
            reason: "Tuyệt đối cấm hủy toàn bộ ổ đĩa gốc.".into(),
        });
    }

    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_ascii_lowercase();
    let sys_root = std::env::var("SystemRoot")
        .unwrap_or_else(|_| format!(r"{sys_drive}\windows"))
        .to_ascii_lowercase();

    let deep_blocked = [
        sys_root,
        format!(r"{sys_drive}\boot"),
        format!(r"{sys_drive}\recovery"),
        format!(r"{sys_drive}\programdata"),
        format!(r"{sys_drive}\program files"),
        format!(r"{sys_drive}\program files (x86)"),
        format!(r"{sys_drive}\$windows.~bt"),
        format!(r"{sys_drive}\$windows.~ws"),
    ];
    for b in &deep_blocked {
        if is_same_or_subpath(Path::new(b), &clean) {
            return Err(DriveShiftError::Blocked {
                code: "SHRED_SYSTEM_BLOCKED".into(),
                reason: "Đường dẫn thuộc vùng hệ thống cốt lõi Windows hoặc Program Files — bị chặn cứng bởi Red-Block Shield."
                    .into(),
            });
        }
    }

    if let Some(letter) = extract_drive_letter(&clean) {
        let l = letter.to_ascii_lowercase();
        for vol_b in [
            format!(r"{l}:\system volume information"),
            format!(r"{l}:\$recycle.bin"),
            format!(r"{l}:\pagefile.sys"),
            format!(r"{l}:\hiberfil.sys"),
            format!(r"{l}:\swapfile.sys"),
        ] {
            if is_same_or_subpath(Path::new(&vol_b), &clean) {
                return Err(DriveShiftError::Blocked {
                    code: "SHRED_SYSTEM_BLOCKED".into(),
                    reason: "Tệp/thư mục hệ thống đặc biệt của phân vùng Windows không thể bị hủy."
                        .into(),
                });
            }
        }
    }

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = normalize_for_compare(Path::new(&profile));
        let exact_blocked = [
            format!(r"{sys_drive}\users"),
            p.clone(),
            format!(r"{p}\desktop"),
            format!(r"{p}\documents"),
            format!(r"{p}\downloads"),
            format!(r"{p}\pictures"),
            format!(r"{p}\videos"),
            format!(r"{p}\music"),
            format!(r"{p}\appdata"),
            format!(r"{p}\appdata\local"),
            format!(r"{p}\appdata\roaming"),
            format!(r"{p}\appdata\locallow"),
        ];
        if exact_blocked.iter().any(|b| b == &norm) {
            return Err(DriveShiftError::Blocked {
                code: "SHRED_PROFILE_ROOT_BLOCKED".into(),
                reason: "Cấm hủy nguyên thư mục cá nhân gốc (Profile/Desktop/Documents/AppData). Hãy chọn từng tệp hoặc thư mục con cụ thể."
                    .into(),
            });
        }
        let own_dir = format!(r"{p}\appdata\local\driveshift");
        if is_same_or_subpath(Path::new(&own_dir), &clean) {
            return Err(DriveShiftError::Blocked {
                code: "SHRED_SELF_BLOCKED".into(),
                reason: "Không thể hủy cơ sở dữ liệu bảo vệ của chính DriveShift.".into(),
            });
        }
    }

    // Kernel Anti-Cheat protection
    for marker in [
        r"\riot vanguard",
        r"\easyanticheat",
        r"\battleye",
        r"\faceit ac",
    ] {
        if norm.ends_with(marker) || norm.contains(&format!("{marker}\\")) {
            return Err(DriveShiftError::Blocked {
                code: "SHRED_ANTICHEAT_BLOCKED".into(),
                reason: "Không thể hủy driver Anti-Cheat mức nhân Windows.".into(),
            });
        }
    }

    let _meta = std::fs::symlink_metadata(&clean).map_err(|e| DriveShiftError::io(&clean, e))?;

    let rep = inspect_reparse_point(&clean);
    if !matches!(rep, Ok(ReparseKind::None)) {
        return Err(DriveShiftError::Blocked {
            code: "SHRED_REPARSE_BLOCKED".into(),
            reason: "Từ chối hủy NTFS Junction, Symlink hoặc tệp Cloud OneDrive để tránh phá hủy dữ liệu ở đích liên kết."
                .into(),
        });
    }

    verify_handle_path_unchanged(&clean, &clean, false)?;
    Ok(clean)
}

/// Inspects candidate files/folders for shredding, classifies SSD vs HDD media,
/// surfaces an honest SSD Wear-Leveling warning, and returns the exact allowlist for signing.
pub fn inspect_shred_targets(paths: &[String]) -> Result<ShredInspection> {
    let mut targets = Vec::with_capacity(paths.len());
    let mut allowed_paths = Vec::new();
    let mut total_files = 0u64;
    let mut total_bytes = 0u64;
    let mut any_on_ssd = false;

    for raw in paths {
        let p = Path::new(raw);
        let display_name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| raw.clone());

        match validate_shred_path(p) {
            Ok(clean) => {
                let meta = std::fs::symlink_metadata(&clean)
                    .map_err(|e| DriveShiftError::io(&clean, e))?;
                let is_dir = meta.is_dir();
                let (file_count, size_bytes) = if is_dir {
                    count_non_reparse_tree(&clean)
                } else {
                    (1, meta.len())
                };
                let (drive_letter, drive_kind) = match get_drive_info_for_path(&clean) {
                    Ok(d) => (format!("{}:", d.letter), d.drive_kind),
                    Err(_) => ("?".into(), DriveKind::Unknown),
                };
                let is_ssd = drive_kind == DriveKind::Ssd;
                if is_ssd {
                    any_on_ssd = true;
                }
                let clean_str = clean.to_string_lossy().to_string();
                total_files = total_files.saturating_add(file_count);
                total_bytes = total_bytes.saturating_add(size_bytes);
                allowed_paths.push(clean_str.clone());

                targets.push(ShredTargetInfo {
                    path: clean_str,
                    display_name,
                    is_dir,
                    file_count,
                    size_bytes,
                    drive_letter,
                    drive_kind,
                    is_ssd,
                    blocked: false,
                    block_code: None,
                    block_reason: None,
                });
            }
            Err(err) => {
                let (code, reason) = match err {
                    DriveShiftError::Blocked { code, reason } => (code, reason),
                    other => ("SHRED_UNAVAILABLE".into(), other.to_string()),
                };
                targets.push(ShredTargetInfo {
                    path: raw.clone(),
                    display_name,
                    is_dir: false,
                    file_count: 0,
                    size_bytes: 0,
                    drive_letter: extract_drive_letter(p)
                        .map(|c| format!("{c}:"))
                        .unwrap_or_else(|| "?".into()),
                    drive_kind: DriveKind::Unknown,
                    is_ssd: false,
                    blocked: true,
                    block_code: Some(code),
                    block_reason: Some(reason),
                });
            }
        }
    }

    let (ssd_warning_vi, ssd_warning_en) = if any_on_ssd {
        (
            Some(
                "Cảnh báo trung thực về SSD/NVMe: Ổ SSD sử dụng cơ chế Wear-Leveling nên bộ điều khiển có thể giữ bản sao khối flash cũ cho tới khi lệnh TRIM chạy. DriveShift khuyến nghị chỉ dùng 1 lượt ghi đè CSPRNG + đổi tên để bảo vệ tuổi thọ SSD, và mã hóa bằng Két bảo vệ hoặc BitLocker cho dữ liệu tối mật."
                    .into(),
            ),
            Some(
                "Honest SSD/NVMe notice: Due to SSD Wear-Leveling, the flash controller may retain remapped blocks until TRIM/GC runs. Use 1-pass CSPRNG + Rename to avoid unnecessary SSD wear, and encrypt sensitive data with Safe Vault or BitLocker."
                    .into(),
            ),
        )
    } else {
        (None, None)
    };

    Ok(ShredInspection {
        targets,
        allowed_paths,
        total_files,
        total_bytes,
        any_on_ssd,
        recommended_passes: if any_on_ssd { 1 } else { 3 },
        ssd_warning_vi,
        ssd_warning_en,
    })
}

/// Securely overwrites, flushes, truncates, randomly renames, and deletes all validated targets.
pub fn shred_files_secure(
    paths: &[String],
    passes: u8,
    cancel_flag: Option<&AtomicBool>,
) -> Result<ShredResult> {
    let passes = passes.clamp(1, 3);
    let mut shredded_files = 0u64;
    let mut shredded_dirs = 0u64;
    let mut shredded_bytes = 0u64;
    let mut failed_items = Vec::new();
    let mut cancelled = false;

    for raw in paths {
        if cancel_flag.is_some_and(|c| c.load(Ordering::Relaxed)) {
            cancelled = true;
            break;
        }
        let clean = validate_shred_path(Path::new(raw))?;
        let meta = std::fs::symlink_metadata(&clean).map_err(|e| DriveShiftError::io(&clean, e))?;

        if meta.is_file() {
            match shred_single_file(&clean, passes, None) {
                Ok(bytes) => {
                    shredded_files = shredded_files.saturating_add(1);
                    shredded_bytes = shredded_bytes.saturating_add(bytes);
                }
                Err(e) => failed_items.push(format!("{}: {e}", clean.display())),
            }
        } else if meta.is_dir() {
            let (files, dirs) = collect_non_reparse_entries(&clean)?;
            for f in files {
                if cancel_flag.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    cancelled = true;
                    break;
                }
                match shred_single_file(&f, passes, None) {
                    Ok(bytes) => {
                        shredded_files = shredded_files.saturating_add(1);
                        shredded_bytes = shredded_bytes.saturating_add(bytes);
                    }
                    Err(e) => failed_items.push(format!("{}: {e}", f.display())),
                }
            }
            if cancelled {
                break;
            }
            // Remove subdirectories bottom-up after random rename
            for d in dirs.into_iter().rev() {
                if remove_dir_after_random_rename(&d).is_ok() {
                    shredded_dirs = shredded_dirs.saturating_add(1);
                } else {
                    failed_items.push(format!("{}: Không thể xóa thư mục rỗng.", d.display()));
                }
            }
            if remove_dir_after_random_rename(&clean).is_ok() {
                shredded_dirs = shredded_dirs.saturating_add(1);
            } else {
                failed_items.push(format!("{}: Không thể xóa thư mục gốc đích.", clean.display()));
            }
        }
    }

    Ok(ShredResult {
        shredded_files,
        shredded_dirs,
        shredded_bytes,
        passes_used: passes,
        failed_items,
        cancelled,
    })
}

/// Optional observer hook (used by verification tests to assert overwrite contents and
/// randomized pre-delete filename before final unlink).
pub struct ShredObserver<'a> {
    pub on_after_overwrite: &'a mut dyn FnMut(&Path),
    pub on_after_rename: &'a mut dyn FnMut(&Path),
}

/// Shreds a single verified regular file:
/// 1. Clears readonly flag if set
/// 2. Overwrites full length `passes` times with Windows CNG CSPRNG (`BCryptGenRandom`)
/// 3. `sync_all()` (`FlushFileBuffers`)
/// 4. Truncates to 0 bytes + `sync_all()`
/// 5. Renames to a CSPRNG random filename in the same folder
/// 6. Deletes the renamed file
pub fn shred_single_file(
    path: &Path,
    passes: u8,
    mut observer: Option<ShredObserver<'_>>,
) -> Result<u64> {
    let clean = validate_shred_path(path)?;
    let meta = std::fs::symlink_metadata(&clean).map_err(|e| DriveShiftError::io(&clean, e))?;
    if !meta.is_file() {
        return Err(DriveShiftError::Blocked {
            code: "SHRED_NOT_A_FILE".into(),
            reason: "Đích hủy tệp không phải tệp thường.".into(),
        });
    }
    let file_len = meta.len();

    // Clear read-only attribute so overwrite can proceed
    let mut perms = meta.permissions();
    if perms.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = std::fs::set_permissions(&clean, perms);
    }

    let passes = passes.clamp(1, 3);
    {
        let mut file = OpenOptions::new()
            .write(true)
            .open(&clean)
            .map_err(|e| DriveShiftError::io(&clean, e))?;

        let mut buf = vec![0u8; SHRED_CHUNK_SIZE];
        for _ in 0..passes {
            file.seek(SeekFrom::Start(0))
                .map_err(|e| DriveShiftError::io(&clean, e))?;
            let mut remaining = file_len;
            while remaining > 0 {
                let to_write = (remaining as usize).min(SHRED_CHUNK_SIZE);
                fill_csprng(&mut buf[..to_write])?;
                file.write_all(&buf[..to_write])
                    .map_err(|e| DriveShiftError::io(&clean, e))?;
                remaining = remaining.saturating_sub(to_write as u64);
            }
            file.sync_all().map_err(|e| DriveShiftError::io(&clean, e))?;
        }

        if let Some(ref mut obs) = observer {
            (obs.on_after_overwrite)(&clean);
        }

        file.set_len(0).map_err(|e| DriveShiftError::io(&clean, e))?;
        file.sync_all().map_err(|e| DriveShiftError::io(&clean, e))?;
    }

    // Rename to random CSPRNG hex name before unlink to scrub NTFS filename metadata
    let renamed = rename_to_random_sibling(&clean).unwrap_or_else(|_| clean.clone());
    if let Some(ref mut obs) = observer {
        (obs.on_after_rename)(&renamed);
    }
    std::fs::remove_file(&renamed).map_err(|e| DriveShiftError::io(&renamed, e))?;

    Ok(file_len)
}

fn rename_to_random_sibling(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut rnd = [0u8; 8];
    fill_csprng(&mut rnd)?;
    let hex: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let dst = parent.join(format!("ds_shred_{hex}.tmp"));
    std::fs::rename(path, &dst).map_err(|e| DriveShiftError::io(path, e))?;
    Ok(dst)
}

fn remove_dir_after_random_rename(dir: &Path) -> Result<()> {
    let target = rename_to_random_sibling(dir).unwrap_or_else(|_| dir.to_path_buf());
    std::fs::remove_dir(&target).map_err(|e| DriveShiftError::io(&target, e))
}

fn count_non_reparse_tree(root: &Path) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if !matches!(inspect_reparse_point(&p), Ok(ReparseKind::None)) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.is_dir() {
                stack.push(p);
            } else if meta.is_file() {
                files = files.saturating_add(1);
                bytes = bytes.saturating_add(meta.len());
                if files >= MAX_DIR_SHRED_FILES as u64 {
                    return (files, bytes);
                }
            }
        }
    }
    (files, bytes)
}

fn collect_non_reparse_entries(root: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = std::fs::read_dir(&dir).map_err(|e| DriveShiftError::io(&dir, e))?;
        for entry in rd.flatten() {
            let p = entry.path();
            // Never descend into child junctions/symlinks!
            if !matches!(inspect_reparse_point(&p), Ok(ReparseKind::None)) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.is_dir() {
                dirs.push(p.clone());
                stack.push(p);
            } else if meta.is_file() {
                files.push(p);
                if files.len() >= MAX_DIR_SHRED_FILES {
                    return Ok((files, dirs));
                }
            }
        }
    }
    Ok((files, dirs))
}
