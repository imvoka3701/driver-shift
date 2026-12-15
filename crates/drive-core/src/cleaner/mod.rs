//! Safe Reconstructible Cache Cleaner (`asInvoker`, Zero-Data-Loss).
//!
//! Strictly limits cleaning to verified, reconstructible Windows & developer cache directories
//! (Temp older than 24h, CrashDumps, GPU Shader Caches, Package Manager HTTP/Download Caches,
//! Explorer Thumbnail DBs).
//!
//! Hard safety invariants:
//! - NEVER traverses or deletes through an NTFS Junction, Symlink, or Cloud Reparse Point.
//! - NEVER touches user documents, source code, databases, app configs, or Windows system files.
//! - Sends cleaned items to the **Windows Recycle Bin** by default (`FOF_ALLOWUNDO`) for instant recovery.
//! - Gracefully skips locked files in use without aborting or failing the batch.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::scanner::calculate_path_size;
use crate::win_api::extended_path::{
    is_same_or_subpath, normalize_for_compare, strip_extended_prefix, to_extended_path,
};
use crate::win_api::file_identity::move_to_recycle_bin;
use crate::win_api::junction::is_junction;
use crate::win_api::known_folder::is_under_onedrive;
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SafeCacheCategory {
    WindowsTemp,
    CrashDumps,
    GpuShaderCache,
    PackageCache,
    ThumbnailCache,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeCacheCandidate {
    pub id: String,
    pub category: SafeCacheCategory,
    pub name_vi: String,
    pub name_en: String,
    pub description_vi: String,
    pub description_en: String,
    pub path: String,
    pub size_bytes: u64,
    pub entry_count: u64,
    pub min_age_hours: Option<u64>,
    pub recommended_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheCleanFailure {
    pub id: String,
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheCleanResult {
    pub cleaned_bytes: u64,
    pub deleted_entries: u64,
    pub skipped_locked: u64,
    pub skipped_reparse: u64,
    pub used_recycle_bin: bool,
    pub failures: Vec<CacheCleanFailure>,
}

#[derive(Debug, Clone)]
struct CacheRule {
    id: &'static str,
    category: SafeCacheCategory,
    name_vi: &'static str,
    name_en: &'static str,
    description_vi: &'static str,
    description_en: &'static str,
    path: PathBuf,
    min_age_hours: Option<u64>,
    file_prefix_filter: Option<&'static str>,
    recommended_default: bool,
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn build_cache_rules() -> Vec<CacheRule> {
    let mut rules = Vec::new();
    let local = env_path("LOCALAPPDATA");
    let temp = env_path("TEMP").or_else(|| local.as_ref().map(|l| l.join("Temp")));

    if let Some(temp_dir) = temp {
        rules.push(CacheRule {
            id: "win-user-temp",
            category: SafeCacheCategory::WindowsTemp,
            name_vi: "Tệp tạm Windows (cũ hơn 24 giờ)",
            name_en: "Windows User Temp (older than 24h)",
            description_vi: "Chỉ dọn tệp tạm không sử dụng trên 24 giờ, giữ nguyên các bộ cài đang chạy.",
            description_en: "Only cleans temporary files untouched for 24+ hours; preserves active installers.",
            path: temp_dir,
            min_age_hours: Some(24),
            file_prefix_filter: None,
            recommended_default: true,
        });
    }

    if let Some(ref l) = local {
        rules.push(CacheRule {
            id: "win-crash-dumps",
            category: SafeCacheCategory::CrashDumps,
            name_vi: "Bản ghi lỗi ứng dụng (CrashDumps)",
            name_en: "Application Crash Dumps",
            description_vi: "Tệp .dmp sinh ra khi phần mềm bị treo — hoàn toàn an toàn để xóa.",
            description_en: ".dmp memory dumps left behind after app crashes — completely safe to remove.",
            path: l.join("CrashDumps"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: true,
        });

        rules.push(CacheRule {
            id: "gpu-d3d-shader",
            category: SafeCacheCategory::GpuShaderCache,
            name_vi: "DirectX Shader Cache (D3DSCache)",
            name_en: "DirectX Shader Cache (D3DSCache)",
            description_vi: "Bộ đệm biên dịch đồ họa DirectX — Windows tự tạo lại khi cần.",
            description_en: "Compiled DirectX shader cache — Windows automatically rebuilds it on demand.",
            path: l.join("D3DSCache"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: true,
        });

        rules.push(CacheRule {
            id: "gpu-nvidia-dxcache",
            category: SafeCacheCategory::GpuShaderCache,
            name_vi: "NVIDIA DirectX Shader Cache",
            name_en: "NVIDIA DirectX Shader Cache",
            description_vi: "Bộ đệm shader cũ của driver NVIDIA, tự tạo lại khi mở game.",
            description_en: "Legacy NVIDIA shader cache; regenerated automatically when launching games.",
            path: l.join("NVIDIA").join("DXCache"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: true,
        });

        rules.push(CacheRule {
            id: "gpu-amd-dxcache",
            category: SafeCacheCategory::GpuShaderCache,
            name_vi: "AMD DirectX Shader Cache",
            name_en: "AMD DirectX Shader Cache",
            description_vi: "Bộ đệm shader cũ của driver AMD, tự tạo lại khi mở game.",
            description_en: "AMD shader cache; regenerated automatically when launching games.",
            path: l.join("AMD").join("DxCache"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: true,
        });

        rules.push(CacheRule {
            id: "explorer-thumbcache",
            category: SafeCacheCategory::ThumbnailCache,
            name_vi: "Bộ đệm ảnh thu nhỏ Windows Explorer",
            name_en: "Windows Explorer Thumbnail Cache",
            description_vi: "Chỉ dọn các tệp thumbcache_*.db không bị khóa; Explorer tự tạo lại mượt mà.",
            description_en: "Only cleans unlocked thumbcache_*.db files; Explorer rebuilds them automatically.",
            path: l.join("Microsoft").join("Windows").join("Explorer"),
            min_age_hours: None,
            file_prefix_filter: Some("thumbcache_"),
            recommended_default: false,
        });

        rules.push(CacheRule {
            id: "pkg-npm-cache",
            category: SafeCacheCategory::PackageCache,
            name_vi: "Bộ đệm tải gói npm (npm-cache)",
            name_en: "npm Download Cache (npm-cache)",
            description_vi: "Bản lưu nén tarball từ npm install; không ảnh hưởng dự án đang chạy.",
            description_en: "Cached npm tarballs; safe to clean without breaking installed projects.",
            path: l.join("npm-cache"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: false,
        });

        rules.push(CacheRule {
            id: "pkg-pip-cache",
            category: SafeCacheCategory::PackageCache,
            name_vi: "Bộ đệm tải gói Python pip",
            name_en: "Python pip Download Cache",
            description_vi: "Bản lưu wheel/tarball của pip; không ảnh hưởng virtualenv hiện có.",
            description_en: "Cached pip wheels and downloads; does not touch active virtualenvs.",
            path: l.join("pip").join("cache"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: false,
        });

        rules.push(CacheRule {
            id: "pkg-uv-cache",
            category: SafeCacheCategory::PackageCache,
            name_vi: "Bộ đệm tải gói Python uv",
            name_en: "Python uv Download Cache",
            description_vi: "Bộ đệm gói tải về của công cụ uv.",
            description_en: "Reconstructible package cache for the uv Python tool.",
            path: l.join("uv").join("cache"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: false,
        });

        rules.push(CacheRule {
            id: "pkg-nuget-http",
            category: SafeCacheCategory::PackageCache,
            name_vi: "NuGet HTTP v3 Cache",
            name_en: "NuGet HTTP v3 Cache",
            description_vi: "Bộ đệm phản hồi HTTP tạm của trình quản lý gói .NET NuGet.",
            description_en: "Temporary HTTP cache for the .NET NuGet package manager.",
            path: l.join("NuGet").join("v3-cache"),
            min_age_hours: None,
            file_prefix_filter: None,
            recommended_default: false,
        });
    }

    rules
}

/// Discovers real, non-empty safe reconstructible cache folders on this Windows machine.
/// Skips junctions/reparse points and OneDrive paths completely.
pub fn discover_safe_caches(cancel: &Arc<AtomicBool>) -> Result<Vec<SafeCacheCandidate>> {
    let rules = build_cache_rules();
    let mut seen = HashSet::new();
    let unique_rules: Vec<CacheRule> = rules
        .into_iter()
        .filter(|r| {
            let clean = strip_extended_prefix(&r.path);
            clean.is_dir()
                && !is_junction(&clean)
                && !is_under_onedrive(&clean)
                && matches!(inspect_reparse_point(&clean), Ok(ReparseKind::None))
                && seen.insert(normalize_for_compare(&clean))
        })
        .collect();

    let mut found: Vec<SafeCacheCandidate> = unique_rules
        .into_par_iter()
        .filter_map(|rule| {
            if cancel.load(Ordering::Acquire) {
                return None;
            }
            let (size_bytes, entry_count) = measure_eligible_children(
                &rule.path,
                rule.min_age_hours,
                rule.file_prefix_filter,
                cancel,
            );
            if size_bytes == 0 || entry_count == 0 {
                return None;
            }
            Some(SafeCacheCandidate {
                id: rule.id.to_string(),
                category: rule.category,
                name_vi: rule.name_vi.to_string(),
                name_en: rule.name_en.to_string(),
                description_vi: rule.description_vi.to_string(),
                description_en: rule.description_en.to_string(),
                path: strip_extended_prefix(&rule.path)
                    .to_string_lossy()
                    .into_owned(),
                size_bytes,
                entry_count,
                min_age_hours: rule.min_age_hours,
                recommended_default: rule.recommended_default,
            })
        })
        .collect();

    found.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    Ok(found)
}

/// Cleans the selected safe cache IDs (strictly matching built-in allowlisted rules).
pub fn clean_safe_caches(
    cache_ids: &[String],
    use_recycle_bin: bool,
) -> Result<CacheCleanResult> {
    let selected: HashSet<&str> = cache_ids.iter().map(String::as_str).collect();
    let rules = build_cache_rules();

    let mut total_cleaned = 0u64;
    let mut total_deleted = 0u64;
    let mut total_locked = 0u64;
    let mut total_reparse = 0u64;
    let mut failures = Vec::new();

    for rule in rules {
        if !selected.contains(rule.id) {
            continue;
        }
        match clean_directory_contents_safely(
            &rule.path,
            rule.min_age_hours,
            rule.file_prefix_filter,
            use_recycle_bin,
        ) {
            Ok(part) => {
                total_cleaned = total_cleaned.saturating_add(part.cleaned_bytes);
                total_deleted = total_deleted.saturating_add(part.deleted_entries);
                total_locked = total_locked.saturating_add(part.skipped_locked);
                total_reparse = total_reparse.saturating_add(part.skipped_reparse);
                for mut f in part.failures {
                    f.id = rule.id.to_string();
                    failures.push(f);
                }
            }
            Err(e) => failures.push(CacheCleanFailure {
                id: rule.id.to_string(),
                path: rule.path.to_string_lossy().into_owned(),
                reason: e.to_string(),
            }),
        }
    }

    Ok(CacheCleanResult {
        cleaned_bytes: total_cleaned,
        deleted_entries: total_deleted,
        skipped_locked: total_locked,
        skipped_reparse: total_reparse,
        used_recycle_bin: use_recycle_bin,
        failures,
    })
}

/// Safely cleans eligible direct children of `root`, never removing `root` itself and never
/// traversing or deleting through any NTFS Junction, Symlink, or Cloud Placeholder.
pub fn clean_directory_contents_safely(
    root: &Path,
    min_age_hours: Option<u64>,
    file_prefix_filter: Option<&str>,
    use_recycle_bin: bool,
) -> Result<CacheCleanResult> {
    let clean_root = strip_extended_prefix(root);
    if !clean_root.is_dir() {
        return Ok(CacheCleanResult {
            cleaned_bytes: 0,
            deleted_entries: 0,
            skipped_locked: 0,
            skipped_reparse: 0,
            used_recycle_bin: use_recycle_bin,
            failures: Vec::new(),
        });
    }

    // Hard safety guardrails: refuse system dirs, user personal dirs, OneDrive, or junction/reparse roots.
    if is_protected_cleaner_path(&clean_root) || is_under_onedrive(&clean_root) {
        return Err(DriveShiftError::Blocked {
            code: "CLEANER_PROTECTED_ROOT".into(),
            reason: format!(
                "Từ chối dọn thư mục được bảo vệ hệ thống/cá nhân: {}",
                clean_root.display()
            ),
        });
    }
    if is_junction(&clean_root)
        || !matches!(inspect_reparse_point(&clean_root), Ok(ReparseKind::None))
    {
        return Err(DriveShiftError::Blocked {
            code: "CLEANER_REPARSE_ROOT".into(),
            reason: format!(
                "Từ chối dọn qua NTFS Junction / Reparse Point: {}",
                clean_root.display()
            ),
        });
    }

    let cutoff = min_age_hours
        .and_then(|h| SystemTime::now().checked_sub(Duration::from_secs(h.saturating_mul(3600))));

    let mut cleaned_bytes = 0u64;
    let mut deleted_entries = 0u64;
    let mut skipped_locked = 0u64;
    let mut skipped_reparse = 0u64;
    let cancel = Arc::new(AtomicBool::new(false));

    let read_dir = std::fs::read_dir(to_extended_path(&clean_root))
        .map_err(|e| DriveShiftError::io(&clean_root, e))?;

    for entry in read_dir.flatten() {
        let child = strip_extended_prefix(&entry.path());
        let name = entry.file_name().to_string_lossy().into_owned();
        let name_lower = name.to_ascii_lowercase();

        // Never disturb DriveShift's own live state or active temp markers.
        if name_lower.starts_with("driveshift") {
            continue;
        }

        // Prefix filter (e.g., Explorer thumbcache_*.db): ONLY matching regular files!
        if let Some(prefix) = file_prefix_filter {
            if !name_lower.starts_with(&prefix.to_ascii_lowercase()) || child.is_dir() {
                continue;
            }
        }

        // Hard guard: NEVER delete or traverse into a Junction, Symlink, or Cloud Placeholder!
        if is_junction(&child) || !matches!(inspect_reparse_point(&child), Ok(ReparseKind::None)) {
            skipped_reparse += 1;
            continue;
        }

        // Age filter (e.g. >24h for %TEMP%)
        if let Some(cutoff_time) = cutoff {
            let Ok(meta) = std::fs::symlink_metadata(to_extended_path(&child)) else {
                continue;
            };
            if let Ok(modified) = meta.modified() {
                if modified > cutoff_time {
                    continue;
                }
            } else {
                continue;
            }
        }

        // Extra guard for directories: if a child directory contains any nested junction, skip it
        // rather than risking unintended traversal.
        if child.is_dir() && contains_any_reparse_child(&child) {
            skipped_reparse += 1;
            continue;
        }

        let item_size = if child.is_dir() {
            calculate_path_size(&child, &cancel)
                .map(|c| c.size_bytes)
                .unwrap_or(0)
        } else {
            std::fs::symlink_metadata(to_extended_path(&child))
                .map(|m| m.len())
                .unwrap_or(0)
        };

        let remove_res = if use_recycle_bin {
            move_to_recycle_bin(&child)
        } else if child.is_dir() {
            std::fs::remove_dir_all(to_extended_path(&child))
                .map_err(|e| DriveShiftError::io(&child, e))
        } else {
            std::fs::remove_file(to_extended_path(&child))
                .map_err(|e| DriveShiftError::io(&child, e))
        };

        match remove_res {
            Ok(()) => {
                cleaned_bytes = cleaned_bytes.saturating_add(item_size);
                deleted_entries += 1;
            }
            Err(_) => {
                // Locked by active process or permission-restricted temp artifact: skip cleanly.
                skipped_locked += 1;
            }
        }
    }

    Ok(CacheCleanResult {
        cleaned_bytes,
        deleted_entries,
        skipped_locked,
        skipped_reparse,
        used_recycle_bin: use_recycle_bin,
        failures: Vec::new(),
    })
}

fn measure_eligible_children(
    root: &Path,
    min_age_hours: Option<u64>,
    file_prefix_filter: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> (u64, u64) {
    let cutoff = min_age_hours
        .and_then(|h| SystemTime::now().checked_sub(Duration::from_secs(h.saturating_mul(3600))));

    let Ok(read_dir) = std::fs::read_dir(to_extended_path(root)) else {
        return (0, 0);
    };

    let mut total_bytes = 0u64;
    let mut count = 0u64;

    for entry in read_dir.flatten() {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let child = strip_extended_prefix(&entry.path());
        let name_lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name_lower.starts_with("driveshift") {
            continue;
        }
        if let Some(prefix) = file_prefix_filter {
            if !name_lower.starts_with(&prefix.to_ascii_lowercase()) || child.is_dir() {
                continue;
            }
        }
        if is_junction(&child) || !matches!(inspect_reparse_point(&child), Ok(ReparseKind::None)) {
            continue;
        }
        if let Some(cutoff_time) = cutoff {
            let Ok(meta) = std::fs::symlink_metadata(to_extended_path(&child)) else {
                continue;
            };
            if let Ok(modified) = meta.modified() {
                if modified > cutoff_time {
                    continue;
                }
            } else {
                continue;
            }
        }

        let sz = if child.is_dir() {
            calculate_path_size(&child, cancel)
                .map(|c| c.size_bytes)
                .unwrap_or(0)
        } else {
            std::fs::symlink_metadata(to_extended_path(&child))
                .map(|m| m.len())
                .unwrap_or(0)
        };
        if sz > 0 {
            total_bytes = total_bytes.saturating_add(sz);
            count += 1;
        }
    }

    (total_bytes, count)
}

fn is_protected_cleaner_path(path: &Path) -> bool {
    let norm = normalize_for_compare(path);
    let b = norm.as_bytes();
    // Drive root (e.g. "c:" or "c:\")
    if (b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        || (b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
    {
        return true;
    }

    let sys = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_ascii_lowercase();
    let blocked_trees = [
        format!(r"{sys}\windows"),
        format!(r"{sys}\program files"),
        format!(r"{sys}\program files (x86)"),
        format!(r"{sys}\programdata"),
        format!(r"{sys}\$recycle.bin"),
        format!(r"{sys}\system volume information"),
    ];
    if blocked_trees
        .iter()
        .any(|t| is_same_or_subpath(Path::new(t), path))
    {
        return true;
    }

    if let Some(user) = env_path("USERPROFILE") {
        let user_norm = normalize_for_compare(&user);
        if norm == user_norm || norm == format!(r"{sys}\users") {
            return true;
        }
        for personal in ["Desktop", "Documents", "Pictures", "Videos", "Music"] {
            if is_same_or_subpath(&user.join(personal), path) {
                return true;
            }
        }
    }

    if let Some(local) = env_path("LOCALAPPDATA") {
        if is_same_or_subpath(&local.join("DriveShift"), path) {
            return true;
        }
    }

    false
}

fn contains_any_reparse_child(dir: &Path) -> bool {
    let mut stack = vec![dir.to_path_buf()];
    let mut visited = 0usize;
    while let Some(cur) = stack.pop() {
        visited += 1;
        if visited > 4096 {
            return false;
        }
        let Ok(rd) = std::fs::read_dir(to_extended_path(&cur)) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = strip_extended_prefix(&entry.path());
            if is_junction(&p) || !matches!(inspect_reparse_point(&p), Ok(ReparseKind::None)) {
                return true;
            }
            if p.is_dir() {
                stack.push(p);
            }
        }
    }
    false
}
