use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileExW, FindNextFileW, FindExInfoBasic, FindExSearchNameMatch,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
    WIN32_FIND_DATAW,
};

use crate::error::{DriveShiftError, Result};
use crate::models::MoveMode;
use crate::win_api::extended_path::{
    is_same_or_subpath, normalize_for_compare, strip_extended_prefix, to_extended_path,
};
use crate::win_api::known_folder::{detect_known_folder, is_under_onedrive};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};
use crate::win_api::to_wide_null;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScanCategory {
    PersonalKnownFolder,
    SafeAppData,
    DevProjectOrTool,
    LargeStandaloneFile,
    OtherFolder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedCandidate {
    pub path: String,
    pub name: String,
    pub category: ScanCategory,
    pub recommended_mode: MoveMode,
    pub size_bytes: u64,
    pub file_count: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeCalculation {
    pub size_bytes: u64,
    pub file_count: u64,
}

/// Computes exact recursive size & file count of a single path using native Win32
/// `FindFirstFileExW(FindExInfoBasic, FIND_FIRST_EX_LARGE_FETCH)`.
///
/// Benefits over generic walkers:
/// - Reads file size directly from `WIN32_FIND_DATAW` (zero extra per-file metadata syscalls).
/// - Uses `\\?\` extended paths so directories > 260 chars never fail.
/// - Skips `FILE_ATTRIBUTE_REPARSE_POINT` directories deterministically (no double-counting or loops).
/// - 100% safe to run inside Rayon `par_iter()` with zero nested pool contention.
pub fn calculate_path_size(path: &Path, cancel: &Arc<AtomicBool>) -> Result<SizeCalculation> {
    let ext = to_extended_path(path);
    let meta = std::fs::symlink_metadata(&ext).map_err(|e| DriveShiftError::io(path, e))?;
    if meta.is_file() {
        return Ok(SizeCalculation {
            size_bytes: meta.len(),
            file_count: 1,
        });
    }

    let mut total_bytes = 0u64;
    let mut total_files = 0u64;
    let mut stack: Vec<PathBuf> = vec![ext];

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
            Err(_) => continue, // Skip access-denied / unreadable subdirectories gracefully
        };

        loop {
            let name_len = data
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cFileName.len());
            let name_slice = &data.cFileName[..name_len];

            // Skip "." and ".."
            let is_dot = (name_len == 1 && name_slice[0] == b'.' as u16)
                || (name_len == 2 && name_slice[0] == b'.' as u16 && name_slice[1] == b'.' as u16);

            if !is_dot {
                let attrs = data.dwFileAttributes;
                let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
                let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;

                if is_dir {
                    // Never descend into nested junctions / symlinks / cloud mount points!
                    if !is_reparse {
                        let child_name = String::from_utf16_lossy(name_slice);
                        stack.push(dir.join(child_name));
                    }
                } else if !is_reparse {
                    let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
                    total_bytes = total_bytes.saturating_add(size);
                    total_files += 1;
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

    Ok(SizeCalculation {
        size_bytes: total_bytes,
        file_count: total_files,
    })
}

/// Scans a root directory (e.g., user profile or `AppData\Local`) in parallel across CPU cores
/// and returns categorized large relocation candidates above `min_size_bytes`,
/// skipping system/Red-Block/OneDrive/reparse traps deterministically.
pub fn scan_candidates(
    scan_root: &Path,
    min_size_bytes: u64,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<ScannedCandidate>> {
    let entries: Vec<_> = std::fs::read_dir(scan_root)
        .map_err(|e| DriveShiftError::io(scan_root, e))?
        .flatten()
        .collect();

    let blocked_roots = build_scan_skip_roots();

    let mut candidates: Vec<ScannedCandidate> = entries
        .into_par_iter()
        .filter_map(|entry| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let path = entry.path();
            if should_skip_in_scan(&path, &blocked_roots) {
                return None;
            }
            if matches!(
                inspect_reparse_point(&path).unwrap_or(ReparseKind::None),
                ReparseKind::Junction
                    | ReparseKind::Symlink
                    | ReparseKind::CloudPlaceholder(_)
                    | ReparseKind::AppExecLink
            ) {
                return None;
            }
            if is_under_onedrive(&path) {
                return None;
            }

            let meta = std::fs::symlink_metadata(&path).ok()?;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();

            if meta.is_file() {
                let lower = name.to_ascii_lowercase();
                if lower.starts_with("ntuser.")
                    || lower == "pagefile.sys"
                    || lower == "hiberfil.sys"
                    || lower == "swapfile.sys"
                {
                    return None;
                }
                if meta.len() >= min_size_bytes {
                    return Some(ScannedCandidate {
                        path: strip_extended_prefix(&path).to_string_lossy().to_string(),
                        name,
                        category: ScanCategory::LargeStandaloneFile,
                        recommended_mode: MoveMode::Standard,
                        size_bytes: meta.len(),
                        file_count: 1,
                        is_dir: false,
                    });
                }
                return None;
            }

            if meta.is_dir() {
                if let Ok(calc) = calculate_path_size(&path, cancel) {
                    if calc.size_bytes >= min_size_bytes {
                        let (category, mode) = classify_directory(&path, &name);
                        return Some(ScannedCandidate {
                            path: strip_extended_prefix(&path).to_string_lossy().to_string(),
                            name,
                            category,
                            recommended_mode: mode,
                            size_bytes: calc.size_bytes,
                            file_count: calc.file_count,
                            is_dir: true,
                        });
                    }
                }
            }
            None
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    candidates.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    Ok(candidates)
}

fn build_scan_skip_roots() -> Vec<String> {
    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .to_ascii_lowercase();
    let mut skip = vec![
        format!(r"{sys_drive}\windows"),
        format!(r"{sys_drive}\boot"),
        format!(r"{sys_drive}\recovery"),
        format!(r"{sys_drive}\programdata"),
        format!(r"{sys_drive}\$recycle.bin"),
        format!(r"{sys_drive}\system volume information"),
        format!(r"{sys_drive}\$windows.~bt"),
        format!(r"{sys_drive}\$windows.~ws"),
    ];
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = normalize_for_compare(Path::new(&profile));
        // Skip AppData root when scanning user profile (users scan AppData\Local / Roaming via quick presets)
        skip.push(format!(r"{p}\appdata"));
        skip.push(format!(r"{p}\appdata\local\microsoft"));
        skip.push(format!(r"{p}\appdata\local\d3dscache"));
        skip.push(format!(r"{p}\appdata\local\packages"));
        skip.push(format!(r"{p}\appdata\local\temp"));
        skip.push(format!(r"{p}\appdata\local\microsoft\windows"));
        skip.push(format!(r"{p}\appdata\local\microsoft\windowsapps"));
        skip.push(format!(r"{p}\appdata\local\driveshift"));
    }
    skip
}

fn should_skip_in_scan(path: &Path, skip_roots: &[String]) -> bool {
    let norm = normalize_for_compare(path);
    if norm.ends_with(r"\$recycle.bin") || norm.ends_with(r"\system volume information") {
        return true;
    }
    for root in skip_roots {
        if root.ends_with(r"\appdata")
            || root.ends_with(r"\appdata\local\microsoft")
            || root.ends_with(r"\appdata\local\temp")
            || root.ends_with(r"\appdata\local\d3dscache")
        {
            if norm == *root {
                return true;
            }
        } else if is_same_or_subpath(Path::new(root), path) {
            return true;
        }
    }
    false
}

fn classify_directory(path: &Path, name: &str) -> (ScanCategory, MoveMode) {
    if detect_known_folder(path).is_some() {
        return (ScanCategory::PersonalKnownFolder, MoveMode::KnownFolder);
    }

    if name.starts_with('.')
        || path.join(".git").exists()
        || path.join("package.json").exists()
        || path.join("Cargo.toml").exists()
        || path.join("node_modules").exists()
    {
        return (ScanCategory::DevProjectOrTool, MoveMode::Junction);
    }

    let norm = normalize_for_compare(path);
    if (norm.contains(r"\appdata\roaming\") || norm.contains(r"\appdata\local\"))
        && !norm.contains(r"\appdata\local\temp\")
    {
        return (ScanCategory::SafeAppData, MoveMode::Junction);
    }

    (ScanCategory::OtherFolder, MoveMode::Standard)
}
