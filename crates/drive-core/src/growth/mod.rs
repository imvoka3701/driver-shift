//! Drive Growth Timeline ("Why did C: fill up this week?").
//!
//! Captures lightweight storage & top-folder snapshots into SQLite `state.db` and computes
//! exact signed growth deltas (`top_growers`, `top_shrinkers`, drive used-space delta).

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::Result;
use crate::scanner::scan_candidates;
use crate::win_api::drives::get_drive_info_for_path;
use crate::win_api::extended_path::{normalize_for_compare, strip_extended_prefix};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSnapshotSummary {
    pub id: String,
    pub taken_at: DateTime<Utc>,
    pub drive_root: String,
    pub scan_root: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub folder_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSnapshotEntry {
    pub folder_path: String,
    pub size_bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderGrowthDelta {
    pub folder_path: String,
    pub name: String,
    pub previous_bytes: u64,
    pub current_bytes: u64,
    pub delta_bytes: i64,
    pub is_new: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageGrowthReport {
    pub drive_root: String,
    pub scan_root: String,
    pub snapshot_count: u64,
    pub previous_taken_at: Option<DateTime<Utc>>,
    pub latest_taken_at: Option<DateTime<Utc>>,
    pub drive_delta_used_bytes: i64,
    pub top_growers: Vec<FolderGrowthDelta>,
    pub top_shrinkers: Vec<FolderGrowthDelta>,
}

/// Captures a real-time drive + heavy-folder snapshot under `scan_root` and persists it to SQLite.
pub fn capture_storage_snapshot(
    db: &Database,
    scan_root: &Path,
    min_folder_bytes: u64,
    cancel: &Arc<AtomicBool>,
) -> Result<StorageSnapshotSummary> {
    let clean_root = strip_extended_prefix(scan_root);
    let drive_info = get_drive_info_for_path(&clean_root)?;
    let candidates = scan_candidates(&clean_root, min_folder_bytes, cancel)?;

    let entries: Vec<FolderSnapshotEntry> = candidates
        .into_iter()
        .take(200)
        .map(|c| FolderSnapshotEntry {
            folder_path: c.path,
            size_bytes: c.size_bytes,
            file_count: c.file_count,
        })
        .collect();

    let total_bytes = drive_info.total_bytes;
    let free_bytes = drive_info.free_bytes;
    let used_bytes = total_bytes.saturating_sub(free_bytes);

    db.insert_storage_snapshot(
        &drive_info.root_path,
        &clean_root.to_string_lossy(),
        total_bytes,
        free_bytes,
        used_bytes,
        &entries,
    )
}

/// Computes the signed folder-level & drive-level growth diff between the latest two snapshots
/// recorded for `scan_root` (or `drive_root`).
pub fn compute_growth_diff(db: &Database, scan_root: &Path) -> Result<StorageGrowthReport> {
    let clean_root = strip_extended_prefix(scan_root);
    let clean_str = clean_root.to_string_lossy().into_owned();
    let snapshots = db.list_storage_snapshots(&clean_str, 20)?;
    let snapshot_count = snapshots.len() as u64;

    if snapshots.is_empty() {
        let drive_root = clean_str
            .chars()
            .next()
            .map(|c| format!("{}:\\", c.to_ascii_uppercase()))
            .unwrap_or_else(|| "C:\\".into());
        return Ok(StorageGrowthReport {
            drive_root,
            scan_root: clean_str,
            snapshot_count: 0,
            previous_taken_at: None,
            latest_taken_at: None,
            drive_delta_used_bytes: 0,
            top_growers: Vec::new(),
            top_shrinkers: Vec::new(),
        });
    }

    let latest = &snapshots[0];
    if snapshots.len() < 2 {
        return Ok(StorageGrowthReport {
            drive_root: latest.drive_root.clone(),
            scan_root: latest.scan_root.clone(),
            snapshot_count,
            previous_taken_at: None,
            latest_taken_at: Some(latest.taken_at),
            drive_delta_used_bytes: 0,
            top_growers: Vec::new(),
            top_shrinkers: Vec::new(),
        });
    }

    let previous = &snapshots[1];
    let latest_folders = db.list_folder_snapshots(&latest.id)?;
    let prev_folders = db.list_folder_snapshots(&previous.id)?;

    let prev_map: HashMap<String, (String, u64)> = prev_folders
        .into_iter()
        .map(|f| (normalize_for_compare(Path::new(&f.folder_path)), (f.folder_path, f.size_bytes)))
        .collect();

    let latest_map: HashMap<String, (String, u64)> = latest_folders
        .into_iter()
        .map(|f| (normalize_for_compare(Path::new(&f.folder_path)), (f.folder_path, f.size_bytes)))
        .collect();

    let mut growers = Vec::new();
    let mut shrinkers = Vec::new();

    for (norm, (path, cur_bytes)) in &latest_map {
        let (prev_bytes, is_new) = match prev_map.get(norm) {
            Some((_, b)) => (*b, false),
            None => (0, true),
        };
        let delta = (*cur_bytes as i128 - prev_bytes as i128)
            .clamp(i64::MIN as i128, i64::MAX as i128) as i64;
        if delta == 0 {
            continue;
        }
        let name = Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());
        let entry = FolderGrowthDelta {
            folder_path: path.clone(),
            name,
            previous_bytes: prev_bytes,
            current_bytes: *cur_bytes,
            delta_bytes: delta,
            is_new,
        };
        if delta > 0 {
            growers.push(entry);
        } else {
            shrinkers.push(entry);
        }
    }

    // Folders present previously that disappeared / dropped below threshold.
    for (norm, (path, prev_bytes)) in &prev_map {
        if !latest_map.contains_key(norm) && *prev_bytes > 0 {
            let name = Path::new(path)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone());
            shrinkers.push(FolderGrowthDelta {
                folder_path: path.clone(),
                name,
                previous_bytes: *prev_bytes,
                current_bytes: 0,
                delta_bytes: -((*prev_bytes).min(i64::MAX as u64) as i64),
                is_new: false,
            });
        }
    }

    growers.sort_by_key(|a| std::cmp::Reverse(a.delta_bytes));
    shrinkers.sort_by_key(|a| a.delta_bytes);
    growers.truncate(20);
    shrinkers.truncate(20);

    let drive_delta_used_bytes = (latest.used_bytes as i128 - previous.used_bytes as i128)
        .clamp(i64::MIN as i128, i64::MAX as i128) as i64;

    Ok(StorageGrowthReport {
        drive_root: latest.drive_root.clone(),
        scan_root: latest.scan_root.clone(),
        snapshot_count,
        previous_taken_at: Some(previous.taken_at),
        latest_taken_at: Some(latest.taken_at),
        drive_delta_used_bytes,
        top_growers: growers,
        top_shrinkers: shrinkers,
    })
}
