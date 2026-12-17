//! Phase 5.1: Multi-Drive Instant Space Diagnosis ("Why Is My Drive Full?").
//!
//! Answers in 2-5 seconds across ALL mounted drives (`C:`, `D:`, `E:`, ...):
//! - Top-level heavy folders per drive using parallel native Win32 `FindFirstFileExW`
//!   (skipping NTFS Junctions & Symlinks so space is NEVER double-counted).
//! - Exact Recycle Bin size per drive via `SHQueryRecycleBinW` (< 1 ms).
//! - Hidden root OS files (`pagefile.sys`, `hiberfil.sys`, `swapfile.sys`).
//! - Multi-drive low-space warning flags so a red `D:` drive is surfaced just as clearly as `C:`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::recycle_mgr::query_recycle_bin_for_root;
use crate::scanner::calculate_path_size;
use crate::win_api::drives::list_drives;
use crate::win_api::extended_path::{strip_extended_prefix, to_extended_path};
use crate::win_api::junction::is_junction;
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

const TOP_ITEMS_PER_DRIVE: usize = 15;
const LOW_SPACE_ABSOLUTE_BYTES: u64 = 15 * 1024 * 1024 * 1024; // 15 GB

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SpaceEntryKind {
    Folder,
    SystemFile,
    RecycleBin,
    LargeRootFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveSpaceEntry {
    pub name: String,
    pub path: String,
    pub kind: SpaceEntryKind,
    pub size_bytes: u64,
    pub file_count: u64,
    pub percent_of_used: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveDiagnosis {
    pub drive_letter: String,
    pub root_path: String,
    pub label: String,
    pub drive_kind: String,
    pub file_system: String,
    pub is_system_drive: bool,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub is_low_space: bool,
    pub recycle_bin_bytes: u64,
    pub recycle_bin_items: u64,
    pub system_swap_bytes: u64,
    pub top_entries: Vec<DriveSpaceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiDriveDiagnosisReport {
    pub drives: Vec<DriveDiagnosis>,
    pub low_space_drives: Vec<String>,
    pub total_recycle_bin_bytes: u64,
    pub duration_ms: u64,
}

/// Diagnoses ALL mounted Windows drives (`C:`, `D:`, `E:`, ...) in parallel (100% read-only).
pub fn diagnose_all_drives_fast(cancel: &Arc<AtomicBool>) -> Result<MultiDriveDiagnosisReport> {
    let started = Instant::now();
    let mounted = list_drives()?;

    let mut diagnoses: Vec<DriveDiagnosis> = mounted
        .into_par_iter()
        .filter_map(|d| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let root = Path::new(&d.root_path);
            let used_bytes = d.total_bytes.saturating_sub(d.free_bytes);
            let (rb_items, rb_bytes) = query_recycle_bin_for_root(Some(&d.root_path));

            let (mut entries, swap_bytes) =
                diagnose_directory_breakdown(root, used_bytes.max(1), TOP_ITEMS_PER_DRIVE, cancel)
                    .unwrap_or_else(|_| (Vec::new(), 0));

            if rb_bytes > 0 {
                let pct = ((rb_bytes as f64 / used_bytes.max(1) as f64) * 100.0).min(100.0) as f32;
                entries.push(DriveSpaceEntry {
                    name: format!("Thùng rác ({}:)", d.letter),
                    path: format!("{}:\\$RECYCLE.BIN", d.letter),
                    kind: SpaceEntryKind::RecycleBin,
                    size_bytes: rb_bytes,
                    file_count: rb_items,
                    percent_of_used: pct,
                });
                entries.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                entries.truncate(TOP_ITEMS_PER_DRIVE);
            }

            let free_ratio = if d.total_bytes > 0 {
                d.free_bytes as f64 / d.total_bytes as f64
            } else {
                1.0
            };
            let is_low_space = d.free_bytes < LOW_SPACE_ABSOLUTE_BYTES || free_ratio < 0.10;

            Some(DriveDiagnosis {
                drive_letter: format!("{}:", d.letter),
                root_path: d.root_path,
                label: d.label,
                drive_kind: format!("{:?}", d.drive_kind).to_uppercase(),
                file_system: d.file_system,
                is_system_drive: d.is_system_drive,
                total_bytes: d.total_bytes,
                used_bytes,
                free_bytes: d.free_bytes,
                is_low_space,
                recycle_bin_bytes: rb_bytes,
                recycle_bin_items: rb_items,
                system_swap_bytes: swap_bytes,
                top_entries: entries,
            })
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    // Sort system drive first, then alphabetically by drive letter
    diagnoses.sort_by(|a, b| {
        b.is_system_drive
            .cmp(&a.is_system_drive)
            .then_with(|| a.drive_letter.cmp(&b.drive_letter))
    });

    let low_space_drives: Vec<String> = diagnoses
        .iter()
        .filter(|d| d.is_low_space)
        .map(|d| d.drive_letter.clone())
        .collect();
    let total_recycle_bin_bytes: u64 = diagnoses.iter().map(|d| d.recycle_bin_bytes).sum();

    Ok(MultiDriveDiagnosisReport {
        drives: diagnoses,
        low_space_drives,
        total_recycle_bin_bytes,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Pure, isolated top-level space breakdown for any directory or drive root (unit-testable in TempDir).
///
/// Guarantees:
/// - Skips NTFS Junctions & Symlinks at root level AND inside subdirectories (`calculate_path_size`),
///   so relocated folders are NEVER double-counted.
/// - Detects Windows swap/hibernation files (`pagefile.sys`, `hiberfil.sys`, `swapfile.sys`).
pub fn diagnose_directory_breakdown(
    root: &Path,
    denominator_bytes: u64,
    top_n: usize,
    cancel: &Arc<AtomicBool>,
) -> Result<(Vec<DriveSpaceEntry>, u64)> {
    let rd = std::fs::read_dir(to_extended_path(root))
        .map_err(|e| DriveShiftError::io(root, e))?;

    let mut raw_entries = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "system volume information"
                | "$recycle.bin"
                | "config.msi"
                | "recovery"
                | "documents and settings"
                | "$windows.~bt"
                | "perflogs"
        ) {
            continue;
        }
        raw_entries.push((name, strip_extended_prefix(&entry.path())));
    }

    let safe_denom = denominator_bytes.max(1) as f64;
    let computed: Vec<(DriveSpaceEntry, u64)> = raw_entries
        .into_par_iter()
        .filter_map(|(name, clean_path)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let meta = std::fs::symlink_metadata(to_extended_path(&clean_path)).ok()?;
            let lower = name.to_ascii_lowercase();

            if meta.is_file() {
                let sz = meta.len();
                let is_sys_swap =
                    matches!(lower.as_str(), "pagefile.sys" | "hiberfil.sys" | "swapfile.sys");
                if !is_sys_swap && sz < 10 * 1024 * 1024 {
                    return None;
                }
                let kind = if is_sys_swap {
                    SpaceEntryKind::SystemFile
                } else {
                    SpaceEntryKind::LargeRootFile
                };
                let pct = ((sz as f64 / safe_denom) * 100.0).min(100.0) as f32;
                return Some((
                    DriveSpaceEntry {
                        name,
                        path: clean_path.to_string_lossy().into_owned(),
                        kind,
                        size_bytes: sz,
                        file_count: 1,
                        percent_of_used: pct,
                    },
                    if is_sys_swap { sz } else { 0 },
                ));
            }

            if !meta.is_dir() {
                return None;
            }
            // Never double-count junctions / symlinks / OneDrive reparse roots
            if is_junction(&clean_path)
                || !matches!(inspect_reparse_point(&clean_path), Ok(ReparseKind::None))
            {
                return None;
            }

            let calc = calculate_path_size(&clean_path, cancel).ok()?;
            if calc.size_bytes == 0 {
                return None;
            }
            let pct = ((calc.size_bytes as f64 / safe_denom) * 100.0).min(100.0) as f32;
            Some((
                DriveSpaceEntry {
                    name,
                    path: clean_path.to_string_lossy().into_owned(),
                    kind: SpaceEntryKind::Folder,
                    size_bytes: calc.size_bytes,
                    file_count: calc.file_count,
                    percent_of_used: pct,
                },
                0,
            ))
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    let mut swap_total = 0u64;
    let mut entries: Vec<DriveSpaceEntry> = Vec::with_capacity(computed.len());
    for (entry, swap) in computed {
        swap_total = swap_total.saturating_add(swap);
        entries.push(entry);
    }

    entries.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    entries.truncate(top_n);
    Ok((entries, swap_total))
}
