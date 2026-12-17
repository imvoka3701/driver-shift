//! Phase 2: Perceptual Photo & Visual Media Deduplicator (`100% Pure Rust`, Offline, Zero-Admin).
//!
//! Replaces paid photo deduplication software (*Duplicate Cleaner Pro*, *Excire*, *AllDup Pro*):
//! - Decodes JPG/JPEG/PNG/WebP/BMP/GIF/TIFF in parallel via Rayon with strict **Decompression Bomb
//!   Guards** (`<= 16,384 px`, `<= 100 MP`, `<= 128 MB` decoded RAM cap, `<= 250 MB` file cap).
//! - Computes dual 64-bit perceptual fingerprints (**dHash** + **2D DCT pHash**) and indexes them
//!   with a **BK-Tree** + **Union-Find** for sub-linear visual clustering — catching Zalo/Facebook
//!   recompressed copies, resized variants, burst shots, and JPG↔PNG↔WebP conversions.
//! - Extracts EXIF metadata (`kamadak-exif`: camera model & date taken) and computes **Laplacian
//!   Variance** sharpness scores to automatically mark the sharpest/highest-resolution original as
//!   **"Recommended Keep"**.
//! - Generates CSP-safe `data:image/jpeg;base64,...` thumbnails for grouped duplicates only.
//! - Resolves duplicates strictly via **Windows Recycle Bin (`FOF_ALLOWUNDO`)** or atomic **NTFS
//!   Hardlink** (for exact-byte matches on the same NTFS volume) with handle-level Anti-TOCTOU and
//!   Read-Only system protection.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, ImageReader, Limits};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileExW, FindNextFileW, FindExInfoBasic, FindExSearchNameMatch,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_SYSTEM, FIND_FIRST_EX_LARGE_FETCH, WIN32_FIND_DATAW,
};

use crate::dedup::{resolve_duplicates, DedupAction, DedupResolutionRequest};
use crate::error::{DriveShiftError, Result};
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::extended_path::{normalize_for_compare, strip_extended_prefix, to_extended_path};
use crate::win_api::file_identity::{get_file_identity, move_to_recycle_bin};
use crate::win_api::fs_ops::{filetime_to_unix_nanos, get_file_attributes};
use crate::win_api::junction::is_junction;
use crate::win_api::known_folder::is_under_onedrive;
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};
use crate::win_api::to_wide_null;
use crate::xray::classify_xray_protection;

/// Hard Decompression Bomb limits enforced BEFORE allocating decoded pixel buffers.
pub const MAX_IMAGE_FILE_BYTES: u64 = 250 * 1024 * 1024; // 250 MB
pub const MAX_IMAGE_DIMENSION: u32 = 16_384;
pub const MAX_IMAGE_TOTAL_PIXELS: u64 = 100_000_000; // 100 MP
pub const MAX_DECODE_ALLOC_BYTES: u64 = 128 * 1024 * 1024; // 128 MB RAM cap per image

const MAX_GROUPS_DEFAULT: usize = 80;
const MAX_GROUPS_CAP: usize = 250;
const MAX_HELPER_ITEMS: usize = 60;
const THUMBNAIL_MAX_SIDE: u32 = 160;
const THUMBNAIL_JPEG_QUALITY: u8 = 72;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PhotoSimilarityLevel {
    /// Identical bytes or very tight recompression (e.g. Zalo/Messenger re-save, PNG↔JPG).
    ExactAndRecompressed,
    /// Resized, lightly cropped, recompressed, or slightly brightness-adjusted copies (Default).
    #[default]
    NearDuplicate,
    /// Burst shots, slight camera movement, or blurred duplicates.
    BurstShots,
}

impl PhotoSimilarityLevel {
    fn phash_radius(self) -> u32 {
        match self {
            Self::ExactAndRecompressed => 6,
            Self::NearDuplicate => 10,
            Self::BurstShots => 14,
        }
    }

    fn dhash_radius(self) -> u32 {
        match self {
            Self::ExactAndRecompressed => 8,
            Self::NearDuplicate => 12,
            Self::BurstShots => 16,
        }
    }

    fn combined_radius(self) -> u32 {
        match self {
            Self::ExactAndRecompressed => 12,
            Self::NearDuplicate => 18,
            Self::BurstShots => 26,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PhotoMatchKind {
    ExactByte,
    VisuallySimilar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PhotoDedupAction {
    RecycleBin,
    Hardlink,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoScanRequest {
    pub root_path: String,
    #[serde(default)]
    pub similarity_level: PhotoSimilarityLevel,
    #[serde(default = "default_min_photo_bytes")]
    pub min_file_bytes: u64,
    #[serde(default = "default_max_groups")]
    pub max_groups: usize,
    #[serde(default = "default_true")]
    pub include_thumbnails: bool,
}

fn default_min_photo_bytes() -> u64 {
    8 * 1024 // 8 KB (skip tiny favicons/UI icons by default)
}

fn default_max_groups() -> usize {
    MAX_GROUPS_DEFAULT
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoItem {
    pub path: String,
    pub name: String,
    pub format: String,
    pub size_bytes: u64,
    pub width: u32,
    pub height: u32,
    pub megapixels: f64,
    pub sharpness_score: f64,
    pub quality_score: u32,
    pub similarity_pct: u8,
    pub has_exif: bool,
    pub camera_model: Option<String>,
    pub date_taken: Option<String>,
    pub modified_epoch_secs: i64,
    pub recommended_keep: bool,
    pub keep_reason_vi: Option<String>,
    pub keep_reason_en: Option<String>,
    pub is_screenshot: bool,
    pub is_blurry: bool,
    pub is_protected_readonly: bool,
    pub thumbnail_data_uri: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoDuplicateGroup {
    pub id: String,
    pub match_kind: PhotoMatchKind,
    pub can_hardlink_all: bool,
    pub reclaimable_bytes: u64,
    pub items: Vec<PhotoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoScanReport {
    pub scan_id: String,
    pub root_path: String,
    pub similarity_level: PhotoSimilarityLevel,
    pub scanned_images: u64,
    pub total_scanned_bytes: u64,
    pub skipped_corrupt_or_bomb: u64,
    pub groups: Vec<PhotoDuplicateGroup>,
    pub total_reclaimable_bytes: u64,
    pub blurry_photos: Vec<PhotoItem>,
    pub screenshots: Vec<PhotoItem>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoResolveRequest {
    pub keep_path: String,
    pub duplicate_paths: Vec<String>,
    pub action: PhotoDedupAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoResolveFailure {
    pub path: String,
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoResolveResult {
    pub processed_count: usize,
    pub reclaimed_bytes: u64,
    pub blocked_count: usize,
    pub failures: Vec<PhotoResolveFailure>,
}

/// Internal analyzed image descriptor kept compact in memory during clustering.
#[derive(Debug, Clone)]
struct AnalyzedPhoto {
    path: PathBuf,
    path_str: String,
    name: String,
    format: String,
    size_bytes: u64,
    modified_epoch_secs: i64,
    width: u32,
    height: u32,
    blake3_hash: String,
    volume_serial: u32,
    file_index: u64,
    dhash: u64,
    phash: u64,
    sharpness: f64,
    quality_score: u32,
    has_exif: bool,
    camera_model: Option<String>,
    date_taken: Option<String>,
    is_screenshot: bool,
    is_blurry: bool,
    is_protected_readonly: bool,
}

/// Runs a parallel Perceptual Photo & Visual Media Deduplication scan over `req.root_path`.
pub fn scan_similar_photos(
    req: &PhotoScanRequest,
    cancel: &Arc<AtomicBool>,
) -> Result<PhotoScanReport> {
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

    let max_groups = req.max_groups.clamp(1, MAX_GROUPS_CAP);
    let candidate_files = collect_image_files(&root, req.min_file_bytes, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    let skipped_corrupt_or_bomb = AtomicU64::new(0);
    let total_scanned_bytes = AtomicU64::new(0);

    // Parallel decode + perceptual fingerprint + EXIF + sharpness scoring with Decompression Bomb Guards
    let analyzed: Vec<AnalyzedPhoto> = candidate_files
        .into_par_iter()
        .filter_map(|cand| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            match analyze_single_photo(&cand.path, cand.size_bytes, cand.mtime_secs, cand.is_hidden, cand.is_system) {
                Ok(photo) => {
                    total_scanned_bytes.fetch_add(photo.size_bytes, Ordering::Relaxed);
                    Some(photo)
                }
                Err(_) => {
                    skipped_corrupt_or_bomb.fetch_add(1, Ordering::Relaxed);
                    None
                }
            }
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    let scanned_images = analyzed.len() as u64;
    let level = req.similarity_level;

    // Build Union-Find clusters:
    // Pass 1: Exact BLAKE3 byte matches (skipping already-hardlinked identical inodes)
    let n = analyzed.len();
    let mut dsu = UnionFind::new(n);
    let mut exact_buckets: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, p) in analyzed.iter().enumerate() {
        exact_buckets.entry(p.blake3_hash.as_str()).or_default().push(idx);
    }

    let mut exact_reps: Vec<usize> = Vec::with_capacity(exact_buckets.len());
    for indices in exact_buckets.values() {
        if indices.len() > 1 {
            let first = indices[0];
            for &other in &indices[1..] {
                dsu.union(first, other);
            }
        }
        exact_reps.push(indices[0]);
    }

    // Pass 2: BK-Tree perceptual clustering on pHash representatives + dHash & aspect ratio verification
    let mut bk = BkTree::new();
    let p_rad = level.phash_radius();
    for &rep_idx in &exact_reps {
        if cancel.load(Ordering::Relaxed) {
            return Err(DriveShiftError::Cancelled);
        }
        let ph = analyzed[rep_idx].phash;
        let neighbors = bk.query(ph, p_rad);
        for nb_idx in neighbors {
            if are_visually_similar(&analyzed[rep_idx], &analyzed[nb_idx], level) {
                dsu.union(rep_idx, nb_idx);
            }
        }
        bk.insert(rep_idx, ph);
    }

    // Gather clusters with >= 2 distinct physical files (excluding already-hardlinked same-inode pairs)
    let mut cluster_map: HashMap<usize, Vec<usize>> = HashMap::new();
    for idx in 0..n {
        let root_id = dsu.find(idx);
        cluster_map.entry(root_id).or_default().push(idx);
    }

    let mut raw_groups: Vec<(u64, PhotoMatchKind, bool, Vec<usize>)> = Vec::new();
    for mut members in cluster_map.into_values() {
        if members.len() < 2 {
            continue;
        }
        // Check if every member is already the exact same NTFS hardlink inode -> skip (0 waste!)
        let distinct_inodes: HashSet<(u32, u64)> = members
            .iter()
            .map(|&i| {
                let p = &analyzed[i];
                if p.volume_serial != 0 && p.file_index != 0 {
                    (p.volume_serial, p.file_index)
                } else {
                    (0, i as u64 + 1)
                }
            })
            .collect();
        if distinct_inodes.len() < 2 {
            continue;
        }

        // Sort members best quality FIRST so index 0 is the Recommended Keep!
        members.sort_by(|&a, &b| {
            analyzed[b]
                .quality_score
                .cmp(&analyzed[a].quality_score)
                .then_with(|| {
                    (analyzed[b].width as u64 * analyzed[b].height as u64)
                        .cmp(&(analyzed[a].width as u64 * analyzed[a].height as u64))
                })
                .then_with(|| analyzed[b].size_bytes.cmp(&analyzed[a].size_bytes))
                .then_with(|| analyzed[a].path_str.cmp(&analyzed[b].path_str))
        });

        let first_hash = &analyzed[members[0]].blake3_hash;
        let all_exact = members
            .iter()
            .all(|&i| analyzed[i].blake3_hash == *first_hash);
        let match_kind = if all_exact {
            PhotoMatchKind::ExactByte
        } else {
            PhotoMatchKind::VisuallySimilar
        };

        let first_vol = analyzed[members[0]].volume_serial;
        let can_hardlink_all = all_exact
            && first_vol != 0
            && members
                .iter()
                .all(|&i| analyzed[i].volume_serial == first_vol);

        let reclaimable: u64 = members[1..].iter().map(|&i| analyzed[i].size_bytes).sum();
        raw_groups.push((reclaimable, match_kind, can_hardlink_all, members));
    }

    raw_groups.sort_by_key(|g| std::cmp::Reverse(g.0));
    let total_reclaimable_bytes: u64 = raw_groups.iter().map(|g| g.0).sum();
    raw_groups.truncate(max_groups);

    // Materialize final groups + safe CSP-compliant JPEG thumbnails in parallel
    let include_thumbs = req.include_thumbnails;
    let groups: Vec<PhotoDuplicateGroup> = raw_groups
        .into_par_iter()
        .enumerate()
        .map(|(g_idx, (reclaimable_bytes, match_kind, can_hardlink_all, members))| {
            let keeper = &analyzed[members[0]];
            let items: Vec<PhotoItem> = members
                .iter()
                .enumerate()
                .map(|(m_idx, &idx)| {
                    let p = &analyzed[idx];
                    let is_keeper = m_idx == 0;
                    let sim_pct = if is_keeper || p.blake3_hash == keeper.blake3_hash {
                        100
                    } else {
                        compute_similarity_pct(keeper, p)
                    };
                    let (reason_vi, reason_en) = if is_keeper {
                        build_keep_reason(p, match_kind)
                    } else {
                        (None, None)
                    };
                    let thumb = if include_thumbs {
                        encode_safe_thumbnail_data_uri(&p.path)
                    } else {
                        None
                    };
                    to_photo_item(p, sim_pct, is_keeper, reason_vi, reason_en, thumb)
                })
                .collect();

            PhotoDuplicateGroup {
                id: format!(
                    "pg-{g_idx:04}-{}",
                    keeper.blake3_hash.get(..10).unwrap_or(&keeper.blake3_hash)
                ),
                match_kind,
                can_hardlink_all,
                reclaimable_bytes,
                items,
            }
        })
        .collect();

    // Also collect standalone blurry photos & screenshots (readily reviewable in separate filter tabs)
    let mut blurry_idx: Vec<usize> = analyzed
        .iter()
        .enumerate()
        .filter(|(_, p)| p.is_blurry && !p.is_protected_readonly)
        .map(|(i, _)| i)
        .collect();
    blurry_idx.sort_by(|&a, &b| {
        analyzed[a]
            .sharpness
            .partial_cmp(&analyzed[b].sharpness)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    blurry_idx.truncate(MAX_HELPER_ITEMS);
    let blurry_photos: Vec<PhotoItem> = blurry_idx
        .into_par_iter()
        .map(|i| {
            let p = &analyzed[i];
            let thumb = if include_thumbs {
                encode_safe_thumbnail_data_uri(&p.path)
            } else {
                None
            };
            to_photo_item(p, 100, false, None, None, thumb)
        })
        .collect();

    let mut shot_idx: Vec<usize> = analyzed
        .iter()
        .enumerate()
        .filter(|(_, p)| p.is_screenshot && !p.is_protected_readonly)
        .map(|(i, _)| i)
        .collect();
    shot_idx.sort_by_key(|&i| std::cmp::Reverse(analyzed[i].size_bytes));
    shot_idx.truncate(MAX_HELPER_ITEMS);
    let screenshots: Vec<PhotoItem> = shot_idx
        .into_par_iter()
        .map(|i| {
            let p = &analyzed[i];
            let thumb = if include_thumbs {
                encode_safe_thumbnail_data_uri(&p.path)
            } else {
                None
            };
            to_photo_item(p, 100, false, None, None, thumb)
        })
        .collect();

    Ok(PhotoScanReport {
        scan_id: uuid::Uuid::new_v4().to_string(),
        root_path: root.to_string_lossy().into_owned(),
        similarity_level: level,
        scanned_images,
        total_scanned_bytes: total_scanned_bytes.load(Ordering::Relaxed),
        skipped_corrupt_or_bomb: skipped_corrupt_or_bomb.load(Ordering::Relaxed),
        groups,
        total_reclaimable_bytes,
        blurry_photos,
        screenshots,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Returns all non-protected photo paths surfaced in `report` (duplicate items + blurry + screenshots)
/// so `ExecutionTokenManager::issue_catalog_token` can authorize ONLY scanned safe photo paths.
pub fn collect_photo_catalog_paths(report: &PhotoScanReport) -> Vec<String> {
    let mut out = Vec::new();
    for g in &report.groups {
        for it in &g.items {
            if !it.is_protected_readonly {
                out.push(it.path.clone());
            }
        }
    }
    for it in &report.blurry_photos {
        if !it.is_protected_readonly {
            out.push(it.path.clone());
        }
    }
    for it in &report.screenshots {
        if !it.is_protected_readonly {
            out.push(it.path.clone());
        }
    }
    out
}

/// Resolves selected duplicate photos safely:
/// - `RecycleBin` (default): moves duplicate photos to **Windows Recycle Bin (`FOF_ALLOWUNDO`)**
///   after verifying `keep_path` is never deleted, path security, read-only protection, non-reparse,
///   and handle-level Anti-TOCTOU.
/// - `Hardlink`: delegates to `dedup::resolve_duplicates(Hardlink)` which re-verifies 100% live
///   BLAKE3 byte identity before atomically replacing with an NTFS Hardlink.
pub fn resolve_photo_duplicates(req: &PhotoResolveRequest) -> Result<PhotoResolveResult> {
    let keep_norm = if req.keep_path.trim().is_empty() {
        String::new()
    } else {
        let kp = strip_extended_prefix(Path::new(req.keep_path.trim()));
        if let Err(v) = validate_path_security(&kp) {
            return Err(DriveShiftError::Blocked {
                code: v.code().into(),
                reason: v.message_vi().into(),
            });
        }
        normalize_for_compare(&kp)
    };

    if req.action == PhotoDedupAction::Hardlink {
        if keep_norm.is_empty() {
            return Err(DriveShiftError::Blocked {
                code: "HARDLINK_REQUIRES_KEEPER".into(),
                reason: "Chế độ gộp Hardlink bắt buộc phải chỉ định ảnh gốc giữ lại.".into(),
            });
        }
        let res = resolve_duplicates(&DedupResolutionRequest {
            keep_path: req.keep_path.clone(),
            duplicate_paths: req.duplicate_paths.clone(),
            action: DedupAction::Hardlink,
        })?;
        return Ok(PhotoResolveResult {
            processed_count: res.processed_count as usize,
            reclaimed_bytes: res.reclaimed_bytes,
            blocked_count: 0,
            failures: res
                .failures
                .into_iter()
                .map(|f| PhotoResolveFailure {
                    path: f.path,
                    code: "HARDLINK_FAILED".into(),
                    reason: f.reason,
                })
                .collect(),
        });
    }

    let mut processed_count = 0usize;
    let mut reclaimed_bytes = 0u64;
    let mut blocked_count = 0usize;
    let mut failures = Vec::new();

    for raw in &req.duplicate_paths {
        let p = strip_extended_prefix(Path::new(raw.trim()));
        if let Err(v) = validate_path_security(&p) {
            blocked_count += 1;
            failures.push(PhotoResolveFailure {
                path: raw.clone(),
                code: v.code().into(),
                reason: v.message_vi().into(),
            });
            continue;
        }
        if !keep_norm.is_empty() && normalize_for_compare(&p) == keep_norm {
            blocked_count += 1;
            failures.push(PhotoResolveFailure {
                path: raw.clone(),
                code: "CANNOT_DELETE_KEEPER".into(),
                reason: "Không cho phép xóa chính ảnh gốc được chọn giữ lại.".into(),
            });
            continue;
        }
        if !p.is_file() {
            failures.push(PhotoResolveFailure {
                path: raw.clone(),
                code: "NOT_FOUND".into(),
                reason: "Ảnh không còn tồn tại trên đĩa.".into(),
            });
            continue;
        }

        let attrs = get_file_attributes(&p).unwrap_or(0);
        let is_hidden = (attrs & FILE_ATTRIBUTE_HIDDEN.0) != 0;
        let is_system = (attrs & FILE_ATTRIBUTE_SYSTEM.0) != 0;
        if is_junction(&p) || !matches!(inspect_reparse_point(&p), Ok(ReparseKind::None)) {
            blocked_count += 1;
            failures.push(PhotoResolveFailure {
                path: raw.clone(),
                code: "REPARSE_BLOCKED".into(),
                reason: "Không xóa trực tiếp liên kết Reparse / Cloud Placeholder.".into(),
            });
            continue;
        }
        if let Some(reason) = classify_xray_protection(&p, false, is_hidden, is_system) {
            blocked_count += 1;
            failures.push(PhotoResolveFailure {
                path: raw.clone(),
                code: "PROTECTED_READONLY".into(),
                reason,
            });
            continue;
        }
        if let Err(err) = verify_handle_path_unchanged(&p, &p, false) {
            blocked_count += 1;
            failures.push(PhotoResolveFailure {
                path: raw.clone(),
                code: "TOCTOU_BLOCKED".into(),
                reason: err.to_string(),
            });
            continue;
        }

        let sz = std::fs::symlink_metadata(to_extended_path(&p))
            .map(|m| m.len())
            .unwrap_or(0);
        match move_to_recycle_bin(&p) {
            Ok(()) => {
                processed_count += 1;
                reclaimed_bytes = reclaimed_bytes.saturating_add(sz);
            }
            Err(e) => {
                failures.push(PhotoResolveFailure {
                    path: raw.clone(),
                    code: e.code().into(),
                    reason: e.to_string(),
                });
            }
        }
    }

    Ok(PhotoResolveResult {
        processed_count,
        reclaimed_bytes,
        blocked_count,
        failures,
    })
}

/// Safely decodes an image using strict **Decompression Bomb Guards** (dimension + total pixel +
/// 128 MB allocation limits). Exposed for direct adversarial testing.
pub fn safe_decode_image_bounded(path: &Path) -> Result<(DynamicImage, u32, u32)> {
    let ext = to_extended_path(path);
    let meta = std::fs::symlink_metadata(&ext).map_err(|e| DriveShiftError::io(path, e))?;
    if meta.len() > MAX_IMAGE_FILE_BYTES {
        return Err(DriveShiftError::Blocked {
            code: "IMAGE_BOMB_FILE_TOO_LARGE".into(),
            reason: format!(
                "Tệp ảnh '{}' vượt giới hạn an toàn {} MB.",
                path.display(),
                MAX_IMAGE_FILE_BYTES / (1024 * 1024)
            ),
        });
    }

    // Step 1: Read ONLY header dimensions before allocating pixel memory
    let mut dim_reader = ImageReader::open(&ext)
        .map_err(|e| DriveShiftError::io(path, e))?
        .with_guessed_format()
        .map_err(|e| DriveShiftError::io(path, e))?;
    dim_reader.no_limits();
    let (w, h) = dim_reader.into_dimensions().map_err(|e| match e {
        image::ImageError::Limits(le) => DriveShiftError::Blocked {
            code: "IMAGE_DECOMPRESSION_BOMB".into(),
            reason: format!("Ảnh '{}' vượt giới hạn an toàn: {le}", path.display()),
        },
        other => DriveShiftError::Other(format!("Invalid image header: {other}")),
    })?;

    let pixels = (w as u64).saturating_mul(h as u64);
    if w == 0 || h == 0 || w > MAX_IMAGE_DIMENSION || h > MAX_IMAGE_DIMENSION || pixels > MAX_IMAGE_TOTAL_PIXELS {
        return Err(DriveShiftError::Blocked {
            code: "IMAGE_DECOMPRESSION_BOMB".into(),
            reason: format!(
                "Ảnh '{}' có kích thước bất thường ({w}×{h}) — bị chặn bởi Decompression Bomb Guard.",
                path.display()
            ),
        });
    }

    // Step 2: Decode with hard `Limits` enforced by `image` decoder
    let mut reader = ImageReader::open(&ext)
        .map_err(|e| DriveShiftError::io(path, e))?
        .with_guessed_format()
        .map_err(|e| DriveShiftError::io(path, e))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
    reader.limits(limits);

    let img = reader.decode().map_err(|e| match e {
        image::ImageError::Limits(le) => DriveShiftError::Blocked {
            code: "IMAGE_DECOMPRESSION_BOMB".into(),
            reason: format!("Ảnh '{}' vượt giới hạn RAM giải mã: {le}", path.display()),
        },
        other => DriveShiftError::Other(format!("Decode rejected/failed: {other}")),
    })?;
    Ok((img, w, h))
}

/// Computes a 64-bit Difference Hash (**dHash**): resize luminance to `9×8`, compare horizontal neighbors.
pub fn compute_dhash_64(gray: &GrayImage) -> u64 {
    let small = image::imageops::resize(gray, 9, 8, FilterType::Triangle);
    let mut bits = 0u64;
    let mut bit_idx = 0u32;
    for y in 0..8 {
        for x in 0..8 {
            let left = small.get_pixel(x, y)[0];
            let right = small.get_pixel(x + 1, y)[0];
            if left > right {
                bits |= 1u64 << bit_idx;
            }
            bit_idx += 1;
        }
    }
    bits
}

/// Computes a 64-bit 2D DCT Perceptual Hash (**pHash**): resize luminance to `32×32`, compute
/// top-left `8×8` separable 2D DCT-II low-frequency coefficients, threshold against AC median.
pub fn compute_phash_64(gray: &GrayImage) -> u64 {
    let small = image::imageops::resize(gray, 32, 32, FilterType::Triangle);
    let mut cos_tbl = [[0.0f64; 32]; 8];
    for (u, row) in cos_tbl.iter_mut().enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = (((2 * x + 1) as f64) * (u as f64) * std::f64::consts::PI / 64.0).cos();
        }
    }

    // Separable 1D row transform: 32 rows -> 32×8 intermediate
    let mut row_dct = [[0.0f64; 8]; 32];
    for (y, row_out) in row_dct.iter_mut().enumerate() {
        for (u, out_cell) in row_out.iter_mut().enumerate() {
            let mut sum = 0.0f64;
            for (x, &cos_ux) in cos_tbl[u].iter().enumerate() {
                sum += (small.get_pixel(x as u32, y as u32)[0] as f64) * cos_ux;
            }
            *out_cell = sum;
        }
    }

    // 1D column transform -> top-left 8×8 DCT coefficients
    let mut dct = [0.0f64; 64];
    for v in 0..8 {
        for u in 0..8 {
            let mut sum = 0.0f64;
            for (y, r) in row_dct.iter().enumerate() {
                sum += r[u] * cos_tbl[v][y];
            }
            dct[v * 8 + u] = sum;
        }
    }

    // Median of the 63 AC coefficients (excluding DC at index 0)
    let mut ac: Vec<f64> = dct[1..].to_vec();
    ac.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = ac[ac.len() / 2];

    let mut bits = 0u64;
    for (i, &val) in dct.iter().enumerate().skip(1) {
        if val > median {
            bits |= 1u64 << i;
        }
    }
    bits
}

/// Computes **Laplacian Variance** sharpness metric on a bounded `<= 256px` grayscale view.
/// Higher values indicate crisper edges/focus; lower values indicate blur or heavy compression.
pub fn compute_sharpness_laplacian(gray: &GrayImage) -> f64 {
    let (w, h) = gray.dimensions();
    let sample = if w > 256 || h > 256 {
        let scale = 256.0 / (w.max(h) as f64);
        let nw = ((w as f64 * scale).round() as u32).max(16);
        let nh = ((h as f64 * scale).round() as u32).max(16);
        image::imageops::resize(gray, nw, nh, FilterType::Triangle)
    } else {
        gray.clone()
    };

    let (sw, sh) = sample.dimensions();
    if sw < 4 || sh < 4 {
        return 0.0;
    }

    let mut count = 0u64;
    let mut sum = 0.0f64;
    let mut sum_sq = 0.0f64;

    for y in 1..(sh - 1) {
        for x in 1..(sw - 1) {
            let c = sample.get_pixel(x, y)[0] as f64;
            let l = sample.get_pixel(x - 1, y)[0] as f64;
            let r = sample.get_pixel(x + 1, y)[0] as f64;
            let u = sample.get_pixel(x, y - 1)[0] as f64;
            let d = sample.get_pixel(x, y + 1)[0] as f64;
            let lap = l + r + u + d - 4.0 * c;
            sum += lap;
            sum_sq += lap * lap;
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    let mean = sum / (count as f64);
    ((sum_sq / (count as f64)) - mean * mean).max(0.0)
}

#[inline]
pub fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn are_visually_similar(a: &AnalyzedPhoto, b: &AnalyzedPhoto, level: PhotoSimilarityLevel) -> bool {
    if a.blake3_hash == b.blake3_hash {
        return true;
    }
    // Aspect-ratio sanity guard prevents matching tall portraits with wide banners
    let ar_a = (a.width as f64) / (a.height.max(1) as f64);
    let ar_b = (b.width as f64) / (b.height.max(1) as f64);
    let ar_ratio = if ar_a > ar_b { ar_a / ar_b } else { ar_b / ar_a };
    if ar_ratio > 1.38 {
        return false;
    }

    let p_dist = hamming_distance(a.phash, b.phash);
    let d_dist = hamming_distance(a.dhash, b.dhash);
    (p_dist <= level.phash_radius() && d_dist <= level.dhash_radius())
        || (p_dist + d_dist <= level.combined_radius() && p_dist <= level.phash_radius() + 2)
}

fn compute_similarity_pct(a: &AnalyzedPhoto, b: &AnalyzedPhoto) -> u8 {
    let total_dist = hamming_distance(a.phash, b.phash) + hamming_distance(a.dhash, b.dhash);
    let raw = 100i32 - ((total_dist as i32) * 100 / 128);
    raw.clamp(65, 99) as u8
}

fn analyze_single_photo(
    path: &Path,
    size_bytes: u64,
    mtime_secs: i64,
    is_hidden: bool,
    is_system: bool,
) -> Result<AnalyzedPhoto> {
    let (img, width, height) = safe_decode_image_bounded(path)?;
    let gray = img.to_luma8();
    let dhash = compute_dhash_64(&gray);
    let phash = compute_phash_64(&gray);
    let sharpness = compute_sharpness_laplacian(&gray);

    let blake3_hash = hash_file_blake3(path)?;
    let (volume_serial, file_index) = get_file_identity(path)
        .map(|id| (id.volume_serial, id.file_index))
        .unwrap_or((0, 0));

    let (camera_model, date_taken) = extract_exif_summary(path);
    let has_exif = camera_model.is_some() || date_taken.is_some();

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let format = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_else(|| "IMG".into());

    let quality_score = compute_quality_score(width, height, sharpness, has_exif, size_bytes, &format);
    let is_screenshot = detect_screenshot_heuristic(&name, &format, has_exif, width, height);
    let is_blurry = !is_screenshot && width >= 320 && height >= 320 && sharpness < 28.0;
    let is_protected_readonly =
        classify_xray_protection(path, false, is_hidden, is_system).is_some();

    Ok(AnalyzedPhoto {
        path: path.to_path_buf(),
        path_str: path.to_string_lossy().into_owned(),
        name,
        format,
        size_bytes,
        modified_epoch_secs: mtime_secs,
        width,
        height,
        blake3_hash,
        volume_serial,
        file_index,
        dhash,
        phash,
        sharpness,
        quality_score,
        has_exif,
        camera_model,
        date_taken,
        is_screenshot,
        is_blurry,
        is_protected_readonly,
    })
}

fn compute_quality_score(
    width: u32,
    height: u32,
    sharpness: f64,
    has_exif: bool,
    size_bytes: u64,
    format_upper: &str,
) -> u32 {
    let pixels = (width as f64) * (height as f64);
    // Log-scaled resolution score (0..520): clearly favors 4K/12MP originals over 720p messenger copies
    let res_score = ((pixels.max(1.0).log10() - 3.5).clamp(0.0, 4.5) / 4.5 * 520.0) as u32;
    // Log-scaled sharpness score (0..300): sharp photo beats blurry burst
    let sharp_score = (((sharpness + 1.0).log10()).clamp(0.0, 4.0) / 4.0 * 300.0) as u32;
    // EXIF authenticity bonus (+80): messaging apps like Zalo/Messenger strip EXIF metadata
    let exif_bonus = if has_exif { 80 } else { 0 };
    // File size / lossless tie-breaker (0..100)
    let size_score = (((size_bytes as f64).max(1.0).log10() - 3.0).clamp(0.0, 5.0) / 5.0 * 80.0) as u32;
    let fmt_bonus = match format_upper {
        "PNG" | "TIFF" | "TIF" | "BMP" => 20,
        "JPG" | "JPEG" => 14,
        "WEBP" => 10,
        _ => 5,
    };
    (res_score + sharp_score + exif_bonus + size_score + fmt_bonus).min(1000)
}

fn detect_screenshot_heuristic(
    name: &str,
    format_upper: &str,
    has_exif: bool,
    width: u32,
    height: u32,
) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("screenshot")
        || lower.contains("screen shot")
        || lower.contains("snip")
        || lower.contains("capture")
        || lower.contains("ảnh chụp màn hình")
        || lower.starts_with("zalo_screenshot")
    {
        return true;
    }
    if !has_exif
        && format_upper == "PNG"
        && matches!(
            (width, height),
            (1920, 1080)
                | (2560, 1440)
                | (3840, 2160)
                | (1366, 768)
                | (1440, 900)
                | (1280, 720)
                | (1170, 2532)
                | (1179, 2556)
                | (1290, 2796)
                | (1080, 2400)
                | (1080, 2340)
        )
    {
        return true;
    }
    false
}

fn build_keep_reason(
    p: &AnalyzedPhoto,
    match_kind: PhotoMatchKind,
) -> (Option<String>, Option<String>) {
    let res = format!("{}×{}", p.width, p.height);
    if match_kind == PhotoMatchKind::ExactByte {
        return (
            Some(format!("Bản gốc giữ lại ({res} · khớp 100% byte)")),
            Some(format!("Primary copy ({res} · 100% byte identical)")),
        );
    }
    if p.has_exif {
        (
            Some(format!("Khuyên giữ: ảnh gốc nét nhất ({res} · còn EXIF)")),
            Some(format!("Recommended keep: sharpest original ({res} · EXIF intact)")),
        )
    } else {
        (
            Some(format!("Khuyên giữ: độ phân giải & độ nét cao nhất ({res})")),
            Some(format!("Recommended keep: highest resolution & sharpness ({res})")),
        )
    }
}

fn to_photo_item(
    p: &AnalyzedPhoto,
    similarity_pct: u8,
    recommended_keep: bool,
    keep_reason_vi: Option<String>,
    keep_reason_en: Option<String>,
    thumbnail_data_uri: Option<String>,
) -> PhotoItem {
    let mp = ((p.width as f64) * (p.height as f64) / 1_000_000.0 * 100.0).round() / 100.0;
    PhotoItem {
        path: p.path_str.clone(),
        name: p.name.clone(),
        format: p.format.clone(),
        size_bytes: p.size_bytes,
        width: p.width,
        height: p.height,
        megapixels: mp,
        sharpness_score: (p.sharpness * 10.0).round() / 10.0,
        quality_score: p.quality_score,
        similarity_pct,
        has_exif: p.has_exif,
        camera_model: p.camera_model.clone(),
        date_taken: p.date_taken.clone(),
        modified_epoch_secs: p.modified_epoch_secs,
        recommended_keep,
        keep_reason_vi,
        keep_reason_en,
        is_screenshot: p.is_screenshot,
        is_blurry: p.is_blurry,
        is_protected_readonly: p.is_protected_readonly,
        thumbnail_data_uri,
    }
}

fn encode_safe_thumbnail_data_uri(path: &Path) -> Option<String> {
    let (img, _, _) = safe_decode_image_bounded(path).ok()?;
    let thumb = img.thumbnail(THUMBNAIL_MAX_SIDE, THUMBNAIL_MAX_SIDE).to_rgb8();
    let mut buf = Cursor::new(Vec::with_capacity(4096));
    let mut enc = JpegEncoder::new_with_quality(&mut buf, THUMBNAIL_JPEG_QUALITY);
    enc.encode_image(&thumb).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(buf.into_inner());
    Some(format!("data:image/jpeg;base64,{b64}"))
}

fn extract_exif_summary(path: &Path) -> (Option<String>, Option<String>) {
    let ext = to_extended_path(path);
    let Ok(file) = File::open(&ext) else {
        return (None, None);
    };
    let mut reader = BufReader::new(file);
    let Ok(exif_data) = exif::Reader::new().read_from_container(&mut reader) else {
        return (None, None);
    };

    let make = exif_data
        .get_field(exif::Tag::Make, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string().trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty());
    let model = exif_data
        .get_field(exif::Tag::Model, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string().trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty());

    let camera = match (make, model) {
        (Some(mk), Some(md)) => {
            if md.to_ascii_lowercase().starts_with(&mk.to_ascii_lowercase()) {
                Some(md)
            } else {
                Some(format!("{mk} {md}"))
            }
        }
        (None, Some(md)) => Some(md),
        (Some(mk), None) => Some(mk),
        (None, None) => None,
    };

    let date_taken = exif_data
        .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
        .or_else(|| exif_data.get_field(exif::Tag::DateTime, exif::In::PRIMARY))
        .map(|f| f.display_value().to_string().trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty());

    (camera, date_taken)
}

fn hash_file_blake3(path: &Path) -> Result<String> {
    let ext = to_extended_path(path);
    let mut file = File::open(&ext).map_err(|e| DriveShiftError::io(path, e))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).map_err(|e| DriveShiftError::io(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

struct ImageCandidate {
    path: PathBuf,
    size_bytes: u64,
    mtime_secs: i64,
    is_hidden: bool,
    is_system: bool,
}

fn is_supported_photo_ext(ext_lower: &str) -> bool {
    matches!(
        ext_lower,
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" | "tif" | "tiff"
    )
}

fn collect_image_files(
    root: &Path,
    min_file_bytes: u64,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<ImageCandidate>> {
    let mut stack = vec![to_extended_path(root)];
    let mut out = Vec::new();
    let mut tick = 0u32;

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
            tick = tick.wrapping_add(1);
            if tick.is_multiple_of(32) && cancel.load(Ordering::Relaxed) {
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
                || (name_len == 2
                    && name_slice[0] == b'.' as u16
                    && name_slice[1] == b'.' as u16);

            if !is_dot {
                let attrs = data.dwFileAttributes;
                let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
                let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
                let is_hidden = (attrs & FILE_ATTRIBUTE_HIDDEN.0) != 0;
                let is_system = (attrs & FILE_ATTRIBUTE_SYSTEM.0) != 0;
                let name = String::from_utf16_lossy(name_slice);
                let child_ext = dir.join(&name);
                let child_clean = strip_extended_prefix(&child_ext);

                if is_dir {
                    if !is_reparse && !should_skip_photo_dir(&child_clean) {
                        stack.push(child_ext);
                    }
                } else if !is_reparse && !is_system {
                    let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
                    if size >= min_file_bytes && size <= MAX_IMAGE_FILE_BYTES {
                        let ext_lower = child_clean
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|s| s.to_ascii_lowercase())
                            .unwrap_or_default();
                        if is_supported_photo_ext(&ext_lower) {
                            let mtime_secs = filetime_to_unix_nanos(
                                data.ftLastWriteTime.dwLowDateTime,
                                data.ftLastWriteTime.dwHighDateTime,
                            ) / 1_000_000_000;
                            out.push(ImageCandidate {
                                path: child_clean,
                                size_bytes: size,
                                mtime_secs,
                                is_hidden,
                                is_system,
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

    Ok(out)
}

fn should_skip_photo_dir(clean: &Path) -> bool {
    if is_under_onedrive(clean) {
        return true;
    }
    let norm = normalize_for_compare(clean);
    if norm.ends_with(r"\$recycle.bin")
        || norm.ends_with(r"\system volume information")
        || norm.ends_with(r"\.git")
        || norm.ends_with(r"\node_modules")
    {
        return true;
    }
    let sys = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_ascii_lowercase();
    norm == format!(r"{sys}\windows")
        || norm == format!(r"{sys}\program files")
        || norm == format!(r"{sys}\program files (x86)")
        || norm == format!(r"{sys}\programdata")
}

/// Compact Burkhard-Keller Tree (BK-Tree) over 64-bit Hamming metric for sub-linear visual search.
struct BkNode {
    item_idx: usize,
    hash: u64,
    children: HashMap<u32, usize>,
}

struct BkTree {
    nodes: Vec<BkNode>,
}

impl BkTree {
    fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    fn insert(&mut self, item_idx: usize, hash: u64) {
        if self.nodes.is_empty() {
            self.nodes.push(BkNode {
                item_idx,
                hash,
                children: HashMap::new(),
            });
            return;
        }
        let mut cur = 0usize;
        loop {
            let d = hamming_distance(self.nodes[cur].hash, hash);
            if let Some(&next) = self.nodes[cur].children.get(&d) {
                cur = next;
            } else {
                let new_idx = self.nodes.len();
                self.nodes.push(BkNode {
                    item_idx,
                    hash,
                    children: HashMap::new(),
                });
                self.nodes[cur].children.insert(d, new_idx);
                break;
            }
        }
    }

    fn query(&self, target: u64, radius: u32) -> Vec<usize> {
        let mut out = Vec::new();
        if self.nodes.is_empty() {
            return out;
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            let d = hamming_distance(node.hash, target);
            if d <= radius {
                out.push(node.item_idx);
            }
            let low = d.saturating_sub(radius);
            let high = d.saturating_add(radius);
            for (&edge_d, &child_idx) in &node.children {
                if edge_d >= low && edge_d <= high {
                    stack.push(child_idx);
                }
            }
        }
        out
    }
}

/// Disjoint-Set Union (Union-Find) with path compression for clustering visual duplicates.
struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}
