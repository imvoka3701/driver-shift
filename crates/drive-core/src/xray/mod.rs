//! Phase 1: Deep Disk X-Ray, Hidden/System File Inspector & NTFS Alternate Data Streams (ADS) Engine.
//!
//! Replaces paid Windows disk analyzers (*TreeSize Pro*, *WizTree Pro*, *FolderSizes Pro*) with a
//! 100% Pure-Rust, bounded-memory, zero-Admin (`asInvoker`) parallel Win32 scanner:
//! - Walks directories using native `FindFirstFileExW(FindExInfoBasic, FIND_FIRST_EX_LARGE_FETCH)`
//!   across Rayon worker threads without ever descending into NTFS Junctions, Symlinks, or Cloud
//!   On-Demand reparse traps.
//! - Categorizes every byte across 9 semantic buckets (Images, Videos, Audio, Documents,
//!   Installers, Archives, DiskImages, LogsTemp, Other) and maintains bounded top-K heaps so RAM
//!   usage stays tiny even across 500,000+ files.
//! - Surfaces `FILE_ATTRIBUTE_HIDDEN`, `FILE_ATTRIBUTE_SYSTEM`, zero-byte orphans, empty leaf
//!   directories, and hidden **NTFS Alternate Data Streams (ADS)** via `FindFirstStreamW`/`FindNextStreamW`.
//! - Enforces hard Read-Only protection on OS/System/Hidden-Critical/VCS/Anti-Cheat paths so users
//!   can inspect everything transparently while DriveShift refuses to delete dangerous files.
//! - Every cleanup action routes strictly through the **Windows Recycle Bin (`FOF_ALLOWUNDO`)**
//!   with handle-level Anti-TOCTOU verification.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileExW, FindFirstStreamW, FindNextFileW, FindNextStreamW, FindExInfoBasic,
    FindExSearchNameMatch, FindStreamInfoStandard, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FIND_FIRST_EX_LARGE_FETCH,
    WIN32_FIND_DATAW, WIN32_FIND_STREAM_DATA,
};

use crate::error::{DriveShiftError, Result};
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::extended_path::{
    is_same_or_subpath, normalize_for_compare, strip_extended_prefix, to_extended_path,
};
use crate::win_api::file_identity::move_to_recycle_bin;
use crate::win_api::fs_ops::{filetime_to_unix_nanos, get_file_attributes};
use crate::win_api::junction::is_junction;
use crate::win_api::known_folder::is_under_onedrive;
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};
use crate::win_api::to_wide_null;

const MAX_RESULTS_DEFAULT: usize = 120;
const MAX_RESULTS_CAP: usize = 400;
const PER_CATEGORY_TOP_LIMIT: usize = 40;
const MAX_ADS_PROBES_PER_SUBTREE: usize = 25_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum XrayCategory {
    Images,
    Videos,
    Audio,
    Documents,
    Installers,
    Archives,
    DiskImages,
    LogsTemp,
    Other,
}

impl XrayCategory {
    pub const ALL: [Self; 9] = [
        Self::Images,
        Self::Videos,
        Self::Audio,
        Self::Documents,
        Self::Installers,
        Self::Archives,
        Self::DiskImages,
        Self::LogsTemp,
        Self::Other,
    ];

    pub fn from_extension(ext_lower: &str) -> Self {
        match ext_lower {
            "jpg" | "jpeg" | "png" | "webp" | "heic" | "heif" | "avif" | "bmp" | "gif" | "tif"
            | "tiff" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" | "svg" | "ico" => {
                Self::Images
            }
            "mp4" | "mkv" | "mov" | "avi" | "wmv" | "flv" | "webm" | "m4v" | "ts" | "m2ts"
            | "mpg" | "mpeg" | "3gp" | "mts" | "vob" => Self::Videos,
            "mp3" | "flac" | "wav" | "aac" | "m4a" | "ogg" | "opus" | "wma" | "aiff" | "alac"
            | "mid" | "midi" => Self::Audio,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "csv"
            | "epub" | "rtf" | "odt" | "ods" | "odp" | "json" | "xml" => Self::Documents,
            "exe" | "msi" | "msix" | "msixbundle" | "appx" | "iso" | "img" | "cab" | "msp"
            | "dmg" | "deb" | "rpm" => Self::Installers,
            "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" | "lz4" | "lzma" => {
                Self::Archives
            }
            "vhdx" | "vhd" | "vmdk" | "vdi" | "qcow2" | "ova" | "ovf" | "wim" | "esd" | "swm" => {
                Self::DiskImages
            }
            "log" | "dmp" | "mdmp" | "hdmp" | "tmp" | "temp" | "bak" | "old" | "etl" | "trace"
            | "chk" => Self::LogsTemp,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayScanRequest {
    pub root_path: String,
    #[serde(default = "default_min_file_bytes")]
    pub min_file_bytes: u64,
    #[serde(default = "default_true")]
    pub include_ads: bool,
    #[serde(default = "default_max_results")]
    pub max_results_per_bucket: usize,
}

fn default_min_file_bytes() -> u64 {
    1024 * 1024 // 1 MB default for top-files table (hidden/ADS/zero-byte/empty always tracked!)
}

fn default_true() -> bool {
    true
}

fn default_max_results() -> usize {
    MAX_RESULTS_DEFAULT
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayCategorySummary {
    pub category: XrayCategory,
    pub file_count: u64,
    pub total_bytes: u64,
    pub top_files: Vec<XrayFileItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayFileItem {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub category: XrayCategory,
    pub size_bytes: u64,
    pub modified_epoch_secs: i64,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub is_system: bool,
    pub is_protected_readonly: bool,
    pub protection_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayAdsStreamItem {
    pub file_path: String,
    pub file_name: String,
    pub stream_name: String,
    pub size_bytes: u64,
    pub is_zone_identifier: bool,
    pub is_protected_readonly: bool,
    pub protection_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayReport {
    pub scan_id: String,
    pub root_path: String,
    pub total_files: u64,
    pub total_dirs: u64,
    pub total_bytes: u64,
    pub hidden_file_count: u64,
    pub hidden_total_bytes: u64,
    pub system_file_count: u64,
    pub zero_byte_file_count: u64,
    pub empty_dir_count: u64,
    pub ads_stream_count: u64,
    pub ads_total_bytes: u64,
    pub categories: Vec<XrayCategorySummary>,
    pub top_files: Vec<XrayFileItem>,
    pub hidden_items: Vec<XrayFileItem>,
    pub ads_streams: Vec<XrayAdsStreamItem>,
    pub empty_dirs: Vec<XrayFileItem>,
    pub zero_byte_files: Vec<XrayFileItem>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayCleanupFailure {
    pub path: String,
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayCleanupResult {
    pub recycled_count: usize,
    pub cleaned_bytes: u64,
    pub blocked_count: usize,
    pub failures: Vec<XrayCleanupFailure>,
}

/// Wrapper for bounded min-heap keeping the top-K largest `XrayFileItem`s in O(K) RAM.
#[derive(Clone)]
struct HeapFileItem(XrayFileItem);

impl PartialEq for HeapFileItem {
    fn eq(&self, other: &Self) -> bool {
        self.0.size_bytes == other.0.size_bytes && self.0.path == other.0.path
    }
}
impl Eq for HeapFileItem {}
impl PartialOrd for HeapFileItem {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapFileItem {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .size_bytes
            .cmp(&other.0.size_bytes)
            .then_with(|| other.0.path.cmp(&self.0.path))
    }
}

#[derive(Clone)]
struct HeapAdsItem(XrayAdsStreamItem);

impl PartialEq for HeapAdsItem {
    fn eq(&self, other: &Self) -> bool {
        self.0.size_bytes == other.0.size_bytes && self.0.file_path == other.0.file_path
    }
}
impl Eq for HeapAdsItem {}
impl PartialOrd for HeapAdsItem {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapAdsItem {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .size_bytes
            .cmp(&other.0.size_bytes)
            .then_with(|| other.0.file_path.cmp(&self.0.file_path))
    }
}

struct SubtreeAcc {
    total_files: u64,
    total_dirs: u64,
    total_bytes: u64,
    hidden_file_count: u64,
    hidden_total_bytes: u64,
    system_file_count: u64,
    zero_byte_file_count: u64,
    empty_dir_count: u64,
    ads_stream_count: u64,
    ads_total_bytes: u64,
    cat_counts: HashMap<XrayCategory, (u64, u64)>,
    cat_top: HashMap<XrayCategory, BinaryHeap<Reverse<HeapFileItem>>>,
    top_files: BinaryHeap<Reverse<HeapFileItem>>,
    hidden_items: BinaryHeap<Reverse<HeapFileItem>>,
    ads_streams: BinaryHeap<Reverse<HeapAdsItem>>,
    empty_dirs: Vec<XrayFileItem>,
    zero_byte_files: Vec<XrayFileItem>,
}

impl SubtreeAcc {
    fn new() -> Self {
        Self {
            total_files: 0,
            total_dirs: 0,
            total_bytes: 0,
            hidden_file_count: 0,
            hidden_total_bytes: 0,
            system_file_count: 0,
            zero_byte_file_count: 0,
            empty_dir_count: 0,
            ads_stream_count: 0,
            ads_total_bytes: 0,
            cat_counts: HashMap::new(),
            cat_top: HashMap::new(),
            top_files: BinaryHeap::new(),
            hidden_items: BinaryHeap::new(),
            ads_streams: BinaryHeap::new(),
            empty_dirs: Vec::new(),
            zero_byte_files: Vec::new(),
        }
    }

    fn merge(&mut self, other: Self, max_bucket: usize) {
        self.total_files = self.total_files.saturating_add(other.total_files);
        self.total_dirs = self.total_dirs.saturating_add(other.total_dirs);
        self.total_bytes = self.total_bytes.saturating_add(other.total_bytes);
        self.hidden_file_count = self
            .hidden_file_count
            .saturating_add(other.hidden_file_count);
        self.hidden_total_bytes = self
            .hidden_total_bytes
            .saturating_add(other.hidden_total_bytes);
        self.system_file_count = self
            .system_file_count
            .saturating_add(other.system_file_count);
        self.zero_byte_file_count = self
            .zero_byte_file_count
            .saturating_add(other.zero_byte_file_count);
        self.empty_dir_count = self.empty_dir_count.saturating_add(other.empty_dir_count);
        self.ads_stream_count = self.ads_stream_count.saturating_add(other.ads_stream_count);
        self.ads_total_bytes = self.ads_total_bytes.saturating_add(other.ads_total_bytes);

        for (cat, (cnt, sz)) in other.cat_counts {
            let entry = self.cat_counts.entry(cat).or_insert((0, 0));
            entry.0 = entry.0.saturating_add(cnt);
            entry.1 = entry.1.saturating_add(sz);
        }
        for (cat, heap) in other.cat_top {
            let dst = self.cat_top.entry(cat).or_default();
            for item in heap {
                push_bounded_file(dst, item.0 .0, PER_CATEGORY_TOP_LIMIT);
            }
        }
        for item in other.top_files {
            push_bounded_file(&mut self.top_files, item.0 .0, max_bucket);
        }
        for item in other.hidden_items {
            push_bounded_file(&mut self.hidden_items, item.0 .0, max_bucket);
        }
        for item in other.ads_streams {
            push_bounded_ads(&mut self.ads_streams, item.0 .0, max_bucket);
        }
        for item in other.empty_dirs {
            if self.empty_dirs.len() < max_bucket {
                self.empty_dirs.push(item);
            }
        }
        for item in other.zero_byte_files {
            if self.zero_byte_files.len() < max_bucket {
                self.zero_byte_files.push(item);
            }
        }
    }
}

fn push_bounded_file(
    heap: &mut BinaryHeap<Reverse<HeapFileItem>>,
    item: XrayFileItem,
    limit: usize,
) {
    if limit == 0 {
        return;
    }
    if heap.len() < limit {
        heap.push(Reverse(HeapFileItem(item)));
    } else if let Some(min_top) = heap.peek() {
        if item.size_bytes > min_top.0 .0.size_bytes {
            heap.pop();
            heap.push(Reverse(HeapFileItem(item)));
        }
    }
}

fn push_bounded_ads(
    heap: &mut BinaryHeap<Reverse<HeapAdsItem>>,
    item: XrayAdsStreamItem,
    limit: usize,
) {
    if limit == 0 {
        return;
    }
    if heap.len() < limit {
        heap.push(Reverse(HeapAdsItem(item)));
    } else if let Some(min_top) = heap.peek() {
        if item.size_bytes > min_top.0 .0.size_bytes {
            heap.pop();
            heap.push(Reverse(HeapAdsItem(item)));
        }
    }
}

fn drain_sorted_files(heap: BinaryHeap<Reverse<HeapFileItem>>) -> Vec<XrayFileItem> {
    let mut v: Vec<XrayFileItem> = heap.into_iter().map(|r| r.0 .0).collect();
    v.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.path.cmp(&b.path)));
    v
}

fn drain_sorted_ads(heap: BinaryHeap<Reverse<HeapAdsItem>>) -> Vec<XrayAdsStreamItem> {
    let mut v: Vec<XrayAdsStreamItem> = heap.into_iter().map(|r| r.0 .0).collect();
    v.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.file_path.cmp(&b.file_path))
    });
    v
}

/// Runs a parallel, bounded-memory Deep Disk X-Ray scan over `req.root_path`.
pub fn scan_disk_xray(req: &XrayScanRequest, cancel: &Arc<AtomicBool>) -> Result<XrayReport> {
    let started = Instant::now();
    let root = strip_extended_prefix(Path::new(req.root_path.trim()));
    if let Err(v) = validate_path_security(&root) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    if !root.is_dir() {
        return Err(DriveShiftError::NotFound(root.to_string_lossy().into_owned()));
    }

    let max_bucket = req.max_results_per_bucket.clamp(20, MAX_RESULTS_CAP);
    let min_file_bytes = req.min_file_bytes;
    let include_ads = req.include_ads;
    let skip_heavy_os = is_drive_root_path(&root);

    // Split top-level entries across Rayon workers while scanning top-level files directly.
    let mut top_acc = SubtreeAcc::new();
    let mut child_dirs: Vec<(PathBuf, bool, bool)> = Vec::new();
    let mut top_level_entries = 0u64;

    scan_single_dir_entries(
        &to_extended_path(&root),
        false,
        false,
        &mut top_acc,
        &mut child_dirs,
        &mut top_level_entries,
        min_file_bytes,
        include_ads,
        max_bucket,
        skip_heavy_os,
        &mut 0usize,
        cancel,
    )?;

    // Parallelize traversal across all top-level subdirectories
    let sub_accs: Vec<SubtreeAcc> = child_dirs
        .into_par_iter()
        .filter_map(|(sub_dir, sub_hidden, sub_system)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let mut acc = SubtreeAcc::new();
            let mut ads_probes = 0usize;
            walk_subtree_iterative(
                sub_dir,
                sub_hidden,
                sub_system,
                &mut acc,
                min_file_bytes,
                include_ads,
                max_bucket,
                skip_heavy_os,
                &mut ads_probes,
                cancel,
            );
            Some(acc)
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    for sub in sub_accs {
        top_acc.merge(sub, max_bucket);
    }

    let mut categories: Vec<XrayCategorySummary> = XrayCategory::ALL
        .iter()
        .map(|&cat| {
            let (file_count, total_bytes) = top_acc.cat_counts.get(&cat).copied().unwrap_or((0, 0));
            let top_files = top_acc
                .cat_top
                .remove(&cat)
                .map(drain_sorted_files)
                .unwrap_or_default();
            XrayCategorySummary {
                category: cat,
                file_count,
                total_bytes,
                top_files,
            }
        })
        .collect();
    categories.sort_by_key(|a| std::cmp::Reverse(a.total_bytes));

    top_acc.empty_dirs.sort_by(|a, b| a.path.cmp(&b.path));
    top_acc.zero_byte_files.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(XrayReport {
        scan_id: uuid::Uuid::new_v4().to_string(),
        root_path: root.to_string_lossy().into_owned(),
        total_files: top_acc.total_files,
        total_dirs: top_acc.total_dirs,
        total_bytes: top_acc.total_bytes,
        hidden_file_count: top_acc.hidden_file_count,
        hidden_total_bytes: top_acc.hidden_total_bytes,
        system_file_count: top_acc.system_file_count,
        zero_byte_file_count: top_acc.zero_byte_file_count,
        empty_dir_count: top_acc.empty_dir_count,
        ads_stream_count: top_acc.ads_stream_count,
        ads_total_bytes: top_acc.ads_total_bytes,
        categories,
        top_files: drain_sorted_files(top_acc.top_files),
        hidden_items: drain_sorted_files(top_acc.hidden_items),
        ads_streams: drain_sorted_ads(top_acc.ads_streams),
        empty_dirs: top_acc.empty_dirs,
        zero_byte_files: top_acc.zero_byte_files,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Returns all non-protected file & empty-directory paths discovered in `report`
/// so `ExecutionTokenManager::issue_catalog_token` can cryptographically authorize ONLY safe items.
pub fn collect_deletable_catalog_paths(report: &XrayReport) -> Vec<String> {
    let mut out = Vec::new();
    for f in &report.top_files {
        if !f.is_protected_readonly {
            out.push(f.path.clone());
        }
    }
    for cat in &report.categories {
        for f in &cat.top_files {
            if !f.is_protected_readonly {
                out.push(f.path.clone());
            }
        }
    }
    for f in &report.hidden_items {
        if !f.is_protected_readonly {
            out.push(f.path.clone());
        }
    }
    for f in &report.empty_dirs {
        if !f.is_protected_readonly {
            out.push(f.path.clone());
        }
    }
    for f in &report.zero_byte_files {
        if !f.is_protected_readonly {
            out.push(f.path.clone());
        }
    }
    out
}

/// Safely recycles user-selected items from an X-Ray scan into the **Windows Recycle Bin**
/// (`FOF_ALLOWUNDO`, 100% reversible). Re-enforces path security, Read-Only Red-Block protection,
/// handle-level Anti-TOCTOU, and non-reparse invariants before touching every single path!
pub fn recycle_xray_items(paths: &[String]) -> Result<XrayCleanupResult> {
    let mut recycled_count = 0usize;
    let mut cleaned_bytes = 0u64;
    let mut blocked_count = 0usize;
    let mut failures = Vec::new();

    for raw in paths {
        let p = strip_extended_prefix(Path::new(raw.trim()));
        if let Err(v) = validate_path_security(&p) {
            blocked_count += 1;
            failures.push(XrayCleanupFailure {
                path: raw.clone(),
                code: v.code().into(),
                reason: v.message_vi().into(),
            });
            continue;
        }

        if !p.exists() && std::fs::symlink_metadata(&p).is_err() {
            failures.push(XrayCleanupFailure {
                path: raw.clone(),
                code: "NOT_FOUND".into(),
                reason: "Mục không còn tồn tại trên đĩa.".into(),
            });
            continue;
        }

        let attrs = get_file_attributes(&p).unwrap_or(0);
        let is_hidden = (attrs & FILE_ATTRIBUTE_HIDDEN.0) != 0;
        let is_system = (attrs & FILE_ATTRIBUTE_SYSTEM.0) != 0;
        let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;

        if is_junction(&p) || !matches!(inspect_reparse_point(&p), Ok(ReparseKind::None)) {
            blocked_count += 1;
            failures.push(XrayCleanupFailure {
                path: raw.clone(),
                code: "REPARSE_BLOCKED".into(),
                reason: "Không xóa trực tiếp NTFS Junction / Symlink / Cloud Placeholder từ X-Ray."
                    .into(),
            });
            continue;
        }

        if let Some(reason) = classify_xray_protection(&p, is_dir, is_hidden, is_system) {
            blocked_count += 1;
            failures.push(XrayCleanupFailure {
                path: raw.clone(),
                code: "PROTECTED_READONLY".into(),
                reason,
            });
            continue;
        }

        // Handle-level Anti-TOCTOU check right before moving to Recycle Bin
        if let Err(err) = verify_handle_path_unchanged(&p, &p, false) {
            blocked_count += 1;
            failures.push(XrayCleanupFailure {
                path: raw.clone(),
                code: "TOCTOU_BLOCKED".into(),
                reason: err.to_string(),
            });
            continue;
        }

        // Directories in X-Ray cleanup are strictly restricted to empty leaf directories
        if is_dir {
            let is_still_empty = std::fs::read_dir(to_extended_path(&p))
                .map(|mut rd| rd.next().is_none())
                .unwrap_or(false);
            if !is_still_empty {
                blocked_count += 1;
                failures.push(XrayCleanupFailure {
                    path: raw.clone(),
                    code: "DIR_NOT_EMPTY".into(),
                    reason: "Thư mục không còn rỗng — từ chối xóa để bảo toàn dữ liệu.".into(),
                });
                continue;
            }
        }

        let size_before = if is_dir {
            0
        } else {
            std::fs::symlink_metadata(to_extended_path(&p))
                .map(|m| m.len())
                .unwrap_or(0)
        };

        match move_to_recycle_bin(&p) {
            Ok(()) => {
                recycled_count += 1;
                cleaned_bytes = cleaned_bytes.saturating_add(size_before);
            }
            Err(e) => {
                failures.push(XrayCleanupFailure {
                    path: raw.clone(),
                    code: e.code().into(),
                    reason: e.to_string(),
                });
            }
        }
    }

    Ok(XrayCleanupResult {
        recycled_count,
        cleaned_bytes,
        blocked_count,
        failures,
    })
}

/// Enumerates real **NTFS Alternate Data Streams (ADS)** attached to `path` via Win32
/// `FindFirstStreamW` / `FindNextStreamW`, ignoring the primary `::$DATA` stream.
pub fn enumerate_ntfs_ads(path: &Path) -> Vec<(String, u64)> {
    let ext = to_extended_path(path);
    let wide = to_wide_null(ext.as_os_str());
    let mut data = WIN32_FIND_STREAM_DATA::default();

    let handle = match unsafe {
        FindFirstStreamW(
            PCWSTR(wide.as_ptr()),
            FindStreamInfoStandard,
            &mut data as *mut _ as *mut _,
            0,
        )
    } {
        Ok(h) if h != INVALID_HANDLE_VALUE => h,
        _ => return Vec::new(),
    };

    let mut streams = Vec::new();
    loop {
        let len = data
            .cStreamName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cStreamName.len());
        let raw_name = String::from_utf16_lossy(&data.cStreamName[..len]);
        // Skip default primary file data stream "::$DATA"
        if !raw_name.is_empty() && !raw_name.eq_ignore_ascii_case("::$DATA") {
            let clean_name = raw_name
                .trim_start_matches(':')
                .strip_suffix(":$DATA")
                .unwrap_or(raw_name.trim_start_matches(':'))
                .to_string();
            let sz = data.StreamSize.max(0) as u64;
            streams.push((clean_name, sz));
        }

        if unsafe { FindNextStreamW(handle, &mut data as *mut _ as *mut _) }.is_err() {
            break;
        }
    }

    unsafe {
        let _ = FindClose(handle);
    }
    streams
}

/// Classifies whether `path` is **Protected Read-Only** in File X-Ray (visible for inspection,
/// strictly forbidden from Recycle/Delete). Returns `Some(reason_vi)` if protected, `None` if safe.
pub fn classify_xray_protection(
    path: &Path,
    is_dir: bool,
    _is_hidden: bool,
    is_system: bool,
) -> Option<String> {
    if is_system {
        return Some(
            "Tệp/thư mục có thuộc tính Hệ thống (SYSTEM) — chỉ cho phép xem, khóa xóa để bảo vệ Windows."
                .into(),
        );
    }

    if is_under_onedrive(path) {
        return Some(
            "Nằm trong vùng đồng bộ OneDrive — không cho phép xóa trực tiếp từ X-Ray.".into(),
        );
    }

    let norm = normalize_for_compare(path);
    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_ascii_lowercase();

    let protected_trees = [
        format!(r"{sys_drive}\windows"),
        format!(r"{sys_drive}\boot"),
        format!(r"{sys_drive}\recovery"),
        format!(r"{sys_drive}\program files"),
        format!(r"{sys_drive}\program files (x86)"),
        format!(r"{sys_drive}\programdata"),
        format!(r"{sys_drive}\$windows.~bt"),
        format!(r"{sys_drive}\$windows.~ws"),
    ];
    if protected_trees
        .iter()
        .any(|t| is_same_or_subpath(Path::new(t), path))
    {
        return Some(
            "Nằm trong phân vùng lõi hệ điều hành / Program Files — khóa chỉ đọc.".into(),
        );
    }

    if norm.contains(r"\$recycle.bin") || norm.contains(r"\system volume information") {
        return Some("Vùng hệ thống đặc biệt của ổ đĩa NTFS — khóa chỉ đọc.".into());
    }

    // Kernel Anti-Cheat & Riot Client protection
    for marker in [
        r"\riot vanguard",
        r"\riot games\riot client",
        r"\easyanticheat",
        r"\battleye",
        r"\faceit ac",
        r"\gameguard",
        r"\xigncode",
    ] {
        if norm.ends_with(marker) || norm.contains(&format!("{marker}\\")) {
            return Some("Thư mục Anti-Cheat / Riot Client — khóa chỉ đọc để tránh lỗi game.".into());
        }
    }

    // Protected AppData & DriveShift state
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = normalize_for_compare(Path::new(&profile));
        if norm == p
            || norm == format!(r"{p}\appdata")
            || norm == format!(r"{p}\appdata\local")
            || norm == format!(r"{p}\appdata\roaming")
        {
            return Some("Thư mục gốc hồ sơ người dùng — không được xóa.".into());
        }
        for sub in [
            format!(r"{p}\appdata\local\packages"),
            format!(r"{p}\appdata\local\microsoft\windows"),
            format!(r"{p}\appdata\local\microsoft\windowsapps"),
            format!(r"{p}\appdata\local\driveshift"),
        ] {
            if is_same_or_subpath(Path::new(&sub), path) {
                return Some("Thư mục hệ thống AppData/UWP hoặc dữ liệu DriveShift — khóa chỉ đọc.".into());
            }
        }
    }

    // Protect VCS, SSH keys, secrets, and DriveShift portable manifests anywhere on disk
    for sensitive_dir in [r"\.git", r"\.ssh", r"\.gnupg", r"\.aws", r"\.kube"] {
        if norm.ends_with(sensitive_dir) || norm.contains(&format!("{sensitive_dir}\\")) {
            return Some(
                "Thư mục kho mã nguồn / khóa bảo mật (.git, .ssh, .gnupg...) — khóa chỉ đọc."
                    .into(),
            );
        }
    }

    let file_name_lower = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    if !is_dir
        && (file_name_lower.starts_with("ntuser.")
            || file_name_lower.starts_with("usrclass.")
            || matches!(
                file_name_lower.as_str(),
                "desktop.ini"
                    | "thumbs.db"
                    | "pagefile.sys"
                    | "hiberfil.sys"
                    | "swapfile.sys"
                    | "bootmgr"
                    | "bootnxt"
                    | ".driveshift-vault.json"
                    | ".env"
                    | ".gitkeep"
                    | ".keep"
                    | ".nomedia"
            ))
    {
        return Some(format!(
            "Tệp cấu hình/hệ thống nhạy cảm ({file_name_lower}) — khóa chỉ đọc."
        ));
    }

    None
}

#[allow(clippy::too_many_arguments)]
fn walk_subtree_iterative(
    root_dir: PathBuf,
    root_hidden: bool,
    root_system: bool,
    acc: &mut SubtreeAcc,
    min_file_bytes: u64,
    include_ads: bool,
    max_bucket: usize,
    skip_heavy_os: bool,
    ads_probes: &mut usize,
    cancel: &Arc<AtomicBool>,
) {
    let mut stack: Vec<(PathBuf, bool, bool)> = vec![(root_dir, root_hidden, root_system)];

    while let Some((dir, dir_hidden, dir_system)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        acc.total_dirs += 1;

        let mut child_dirs = Vec::new();
        let mut entry_count = 0u64;
        if scan_single_dir_entries(
            &dir,
            dir_hidden,
            dir_system,
            acc,
            &mut child_dirs,
            &mut entry_count,
            min_file_bytes,
            include_ads,
            max_bucket,
            skip_heavy_os,
            ads_probes,
            cancel,
        )
        .is_err()
        {
            return;
        }

        // Record empty leaf directories (strictly excluding protected/system trees)
        if entry_count == 0 {
            let clean = strip_extended_prefix(&dir);
            let prot = classify_xray_protection(&clean, true, dir_hidden, dir_system);
            if prot.is_none() {
                acc.empty_dir_count += 1;
                if acc.empty_dirs.len() < max_bucket {
                    let name = clean
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    acc.empty_dirs.push(XrayFileItem {
                        path: clean.to_string_lossy().into_owned(),
                        name,
                        extension: String::new(),
                        category: XrayCategory::Other,
                        size_bytes: 0,
                        modified_epoch_secs: 0,
                        is_dir: true,
                        is_hidden: dir_hidden,
                        is_system: dir_system,
                        is_protected_readonly: false,
                        protection_reason: None,
                    });
                }
            }
        }

        for child in child_dirs {
            stack.push(child);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_single_dir_entries(
    ext_dir: &Path,
    parent_hidden: bool,
    parent_system: bool,
    acc: &mut SubtreeAcc,
    out_child_dirs: &mut Vec<(PathBuf, bool, bool)>,
    out_entry_count: &mut u64,
    min_file_bytes: u64,
    include_ads: bool,
    max_bucket: usize,
    skip_heavy_os: bool,
    ads_probes: &mut usize,
    cancel: &Arc<AtomicBool>,
) -> Result<()> {
    let mut pattern = ext_dir.to_string_lossy().into_owned();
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
        Err(_) => return Ok(()),
    };

    let mut tick = 0u32;
    loop {
        tick = tick.wrapping_add(1);
        if tick.is_multiple_of(64) && cancel.load(Ordering::Relaxed) {
            unsafe {
                let _ = FindClose(handle);
            }
            return Err(DriveShiftError::Cancelled);
        }

        let name_len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name_slice = &data.cFileName[..name_len];
        let is_dot = (name_len == 1 && name_slice[0] == b'.' as u16)
            || (name_len == 2 && name_slice[0] == b'.' as u16 && name_slice[1] == b'.' as u16);

        if !is_dot {
            *out_entry_count += 1;
            let attrs = data.dwFileAttributes;
            let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
            let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
            let is_hidden = parent_hidden || (attrs & FILE_ATTRIBUTE_HIDDEN.0) != 0;
            let is_system = parent_system || (attrs & FILE_ATTRIBUTE_SYSTEM.0) != 0;
            let name = String::from_utf16_lossy(name_slice);
            let child_ext = ext_dir.join(&name);
            let child_clean = strip_extended_prefix(&child_ext);

            if is_dir {
                // Never descend into nested junctions, symlinks, cloud placeholders, or OS recycle traps
                if !is_reparse && !should_skip_xray_dir(&child_clean, skip_heavy_os) {
                    out_child_dirs.push((child_ext, is_hidden, is_system));
                }
            } else if !is_reparse {
                let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
                let ext_lower = child_clean
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let category = XrayCategory::from_extension(&ext_lower);
                let mtime_secs = filetime_to_unix_nanos(
                    data.ftLastWriteTime.dwLowDateTime,
                    data.ftLastWriteTime.dwHighDateTime,
                ) / 1_000_000_000;

                acc.total_files += 1;
                acc.total_bytes = acc.total_bytes.saturating_add(size);

                let cat_entry = acc.cat_counts.entry(category).or_insert((0, 0));
                cat_entry.0 += 1;
                cat_entry.1 = cat_entry.1.saturating_add(size);

                if is_hidden {
                    acc.hidden_file_count += 1;
                    acc.hidden_total_bytes = acc.hidden_total_bytes.saturating_add(size);
                }
                if is_system {
                    acc.system_file_count += 1;
                }

                let make_item = || {
                    let prot = classify_xray_protection(&child_clean, false, is_hidden, is_system);
                    XrayFileItem {
                        path: child_clean.to_string_lossy().into_owned(),
                        name: name.clone(),
                        extension: ext_lower.clone(),
                        category,
                        size_bytes: size,
                        modified_epoch_secs: mtime_secs,
                        is_dir: false,
                        is_hidden,
                        is_system,
                        is_protected_readonly: prot.is_some(),
                        protection_reason: prot,
                    }
                };

                if size >= min_file_bytes {
                    let item = make_item();
                    push_bounded_file(&mut acc.top_files, item.clone(), max_bucket);
                    let cat_heap = acc.cat_top.entry(category).or_default();
                    push_bounded_file(cat_heap, item, PER_CATEGORY_TOP_LIMIT);
                } else if size > 0 {
                    // Always populate per-category top lists even for folders with smaller files
                    let cat_heap = acc.cat_top.entry(category).or_default();
                    let worth_checking = cat_heap.len() < PER_CATEGORY_TOP_LIMIT
                        || cat_heap
                            .peek()
                            .map(|m| size > m.0 .0.size_bytes)
                            .unwrap_or(true);
                    if worth_checking {
                        push_bounded_file(cat_heap, make_item(), PER_CATEGORY_TOP_LIMIT);
                    }
                }

                if is_hidden || is_system {
                    let worth = acc.hidden_items.len() < max_bucket
                        || acc
                            .hidden_items
                            .peek()
                            .map(|m| size > m.0 .0.size_bytes)
                            .unwrap_or(true);
                    if worth {
                        push_bounded_file(&mut acc.hidden_items, make_item(), max_bucket);
                    }
                }

                if size == 0 {
                    let prot = classify_xray_protection(&child_clean, false, is_hidden, is_system);
                    if prot.is_none() {
                        acc.zero_byte_file_count += 1;
                        if acc.zero_byte_files.len() < max_bucket {
                            acc.zero_byte_files.push(make_item());
                        }
                    }
                }

                if include_ads && *ads_probes < MAX_ADS_PROBES_PER_SUBTREE && !is_system {
                    *ads_probes += 1;
                    let streams = enumerate_ntfs_ads(&child_clean);
                    if !streams.is_empty() {
                        let prot =
                            classify_xray_protection(&child_clean, false, is_hidden, is_system);
                        for (stream_name, stream_bytes) in streams {
                            acc.ads_stream_count += 1;
                            acc.ads_total_bytes = acc.ads_total_bytes.saturating_add(stream_bytes);
                            let is_zone = stream_name.eq_ignore_ascii_case("Zone.Identifier");
                            push_bounded_ads(
                                &mut acc.ads_streams,
                                XrayAdsStreamItem {
                                    file_path: child_clean.to_string_lossy().into_owned(),
                                    file_name: name.clone(),
                                    stream_name,
                                    size_bytes: stream_bytes,
                                    is_zone_identifier: is_zone,
                                    is_protected_readonly: prot.is_some(),
                                    protection_reason: prot.clone(),
                                },
                                max_bucket,
                            );
                        }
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
    Ok(())
}

fn is_drive_root_path(path: &Path) -> bool {
    let norm = normalize_for_compare(path);
    let b = norm.as_bytes();
    (b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        || (b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
}

fn should_skip_xray_dir(clean: &Path, skip_heavy_os: bool) -> bool {
    let norm = normalize_for_compare(clean);
    if norm.ends_with(r"\$recycle.bin") || norm.ends_with(r"\system volume information") {
        return true;
    }
    if is_under_onedrive(clean) {
        return true;
    }
    if skip_heavy_os {
        let sys = std::env::var("SystemDrive")
            .unwrap_or_else(|_| "C:".into())
            .to_ascii_lowercase();
        if norm == format!(r"{sys}\windows")
            || norm == format!(r"{sys}\$windows.~bt")
            || norm == format!(r"{sys}\$windows.~ws")
        {
            return true;
        }
    }
    false
}
