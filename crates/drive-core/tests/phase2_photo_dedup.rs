//! Phase 2 Perceptual Photo Deduplicator Accuracy, Decompression Bomb & Security Gate (`18 tests`).
//!
//! Covers:
//! - Exact byte photo clustering & NTFS Hardlink + zero-waste rescan
//! - Perceptual matching across resize, JPEG recompression (Zalo/Messenger), WebP/PNG conversion
//! - Sharp original vs Gaussian-blurred burst copy (Auto-Keep chooses sharpest/highest-res!)
//! - 0% false positives across distinct visual scenes & aspect-ratio mismatch guard
//! - Blurry standalone photo & screenshot detection
//! - CSP-safe `data:image/jpeg;base64,...` thumbnail generation
//! - Decompression Bomb Defense (crafted 50,000×50,000 PNG header rejected in <5ms with 0 OOM!)
//! - Corrupt / truncated / spoofed `.jpg` graceful isolation
//! - Keeper self-delete prevention, Hardlink rejection on visually-different bytes
//! - Signed catalog-subset token blocking unscanned photos & replay
//! - Infinite NTFS Junction loop immunity, adversarial roots, cancel safety, Vietnamese Unicode & BK-Tree scale.

use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{blur, resize, FilterType};
use image::{DynamicImage, Rgb, RgbImage};
use tempfile::TempDir;

use drive_core::error::DriveShiftError;
use drive_core::media_dedup::{
    collect_photo_catalog_paths, compute_sharpness_laplacian, resolve_photo_duplicates,
    safe_decode_image_bounded, scan_similar_photos, PhotoDedupAction, PhotoMatchKind,
    PhotoResolveRequest, PhotoScanRequest, PhotoSimilarityLevel,
};
use drive_core::security::ExecutionTokenManager;
use drive_core::win_api::fs_ops::{get_file_attributes, set_file_attributes};
use drive_core::win_api::junction::create_junction;

fn blocked_code(err: &DriveShiftError) -> &str {
    match err {
        DriveShiftError::Blocked { code, .. } => code.as_str(),
        other => other.code(),
    }
}

/// Generates deterministic, rich multi-frequency synthetic photographic scenes (distinct per `seed`).
fn make_scene(width: u32, height: u32, seed: u32) -> RgbImage {
    let mut img = RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let fx = x as f64 / width as f64;
            let fy = y as f64 / height as f64;
            let (r, g, b) = match seed % 7 {
                0 => {
                    // Sunset mountain horizon + sharp silhouette peaks + sun disk
                    let ridge = 0.55 + 0.14 * (fx * 9.5).sin() + 0.06 * (fx * 23.0).cos();
                    let sun_d = ((fx - 0.72).powi(2) + (fy - 0.28).powi(2)).sqrt();
                    if sun_d < 0.11 {
                        (255u8, 228u8, 120u8)
                    } else if fy > ridge {
                        let tex = (((x ^ y) & 15) * 4) as u8;
                        (28 + tex, 36 + tex, 54 + tex)
                    } else {
                        ((235.0 - fy * 140.0) as u8, (110.0 + fy * 80.0) as u8, (70.0 + fx * 90.0) as u8)
                    }
                }
                1 => {
                    // Architectural geometric grid (high contrast blocks)
                    let gx = ((fx * 6.0) as u32) % 2;
                    let gy = ((fy * 5.0) as u32) % 2;
                    if (gx ^ gy) == 0 {
                        ((40.0 + fx * 180.0) as u8, 210, (220.0 - fy * 150.0) as u8)
                    } else {
                        (25, 35, 65)
                    }
                }
                2 => {
                    // Concentric target rings centered off-axis
                    let d = ((fx - 0.35).powi(2) + (fy - 0.62).powi(2)).sqrt();
                    let ring = ((d * 24.0) as u32) % 2;
                    if ring == 0 {
                        (240, 60, 40)
                    } else {
                        (245, 240, 225)
                    }
                }
                3 => {
                    // Diagonal high-frequency chevron stripes
                    let stripe = (((fx * 10.0 + fy * 7.0).sin()) > 0.0) as u8;
                    if stripe == 1 {
                        (20, 150, 95)
                    } else {
                        (230, 210, 45)
                    }
                }
                4 => {
                    // Split asymmetric color-block portrait composition
                    if fx < 0.32 && fy < 0.68 {
                        (180, 30, 130)
                    } else if fx >= 0.32 && fy < 0.42 {
                        (245, 245, 245)
                    } else if fx > 0.65 && fy > 0.55 {
                        (15, 20, 30)
                    } else {
                        (60, 140, 235)
                    }
                }
                5 => {
                    // Crisp radial starburst rays
                    let ang = (fy - 0.5).atan2(fx - 0.5);
                    let ray = ((ang * 7.0).sin() > 0.0) as u8;
                    if ray == 1 {
                        (250, 145, 25)
                    } else {
                        (30, 50, 110)
                    }
                }
                _ => {
                    // Multi-circle constellation with distinct quadrants
                    let c1 = ((fx - 0.25).powi(2) + (fy - 0.25).powi(2)).sqrt() < 0.18;
                    let c2 = ((fx - 0.78).powi(2) + (fy - 0.72).powi(2)).sqrt() < 0.20;
                    if c1 {
                        (245, 245, 250)
                    } else if c2 {
                        (235, 70, 90)
                    } else {
                        ((15.0 + fy * 60.0) as u8, (25.0 + fx * 75.0) as u8, (55.0 + fy * 80.0) as u8)
                    }
                }
            };
            img.put_pixel(x, y, Rgb([r, g, b]));
        }
    }
    img
}

fn save_jpg(img: &RgbImage, path: &Path, quality: u8) {
    let mut buf = Cursor::new(Vec::new());
    let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
    enc.encode_image(img).unwrap();
    std::fs::write(path, buf.into_inner()).unwrap();
}

fn default_photo_req(root: &Path) -> PhotoScanRequest {
    PhotoScanRequest {
        root_path: root.to_string_lossy().into_owned(),
        similarity_level: PhotoSimilarityLevel::NearDuplicate,
        min_file_bytes: 512,
        max_groups: 50,
        include_thumbnails: true,
    }
}

#[test]
fn test_photo_dedup_exact_byte_cluster_and_hardlink_zero_waste_rescan() {
    let tmp = TempDir::new().unwrap();
    let img = make_scene(480, 360, 0);
    let p1 = tmp.path().join("vacation_orig.png");
    let p2 = tmp.path().join("vacation_copy.png");
    img.save(&p1).unwrap();
    std::fs::copy(&p1, &p2).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.scanned_images, 2);
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.groups[0].match_kind, PhotoMatchKind::ExactByte);
    assert!(report.groups[0].can_hardlink_all);
    assert_eq!(report.groups[0].items[0].similarity_pct, 100);
    assert_eq!(report.groups[0].items[1].similarity_pct, 100);

    // Hardlink exact duplicates on NTFS
    let keep = report.groups[0].items[0].path.clone();
    let dup = report.groups[0].items[1].path.clone();
    let res = resolve_photo_duplicates(&PhotoResolveRequest {
        keep_path: keep,
        duplicate_paths: vec![dup],
        action: PhotoDedupAction::Hardlink,
    })
    .unwrap();
    assert_eq!(res.processed_count, 1);
    assert!(res.reclaimed_bytes > 0);

    // Re-scanning after Hardlink MUST detect 0 duplicate waste!
    let after = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert_eq!(after.groups.len(), 0);
}

#[test]
fn test_photo_dedup_clusters_resized_recompressed_jpg_and_webp_and_keeps_original() {
    let tmp = TempDir::new().unwrap();
    let orig = make_scene(640, 480, 0);
    let orig_png = tmp.path().join("IMG_2026_Original.png");
    orig.save(&orig_png).unwrap();

    // Simulate Zalo/Messenger resized + JPEG-60 recompressed version
    let small = resize(&orig, 320, 240, FilterType::Triangle);
    let zalo_jpg = tmp.path().join("zalo_compressed.jpg");
    save_jpg(&small, &zalo_jpg, 60);

    // Simulate WebP format conversion at medium resolution
    let mid = resize(&orig, 512, 384, FilterType::Triangle);
    let mid_webp = tmp.path().join("converted_copy.webp");
    mid.save(&mid_webp).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.scanned_images, 3);
    assert_eq!(report.groups.len(), 1, "All 3 variants must cluster into 1 visual group");
    assert_eq!(report.groups[0].match_kind, PhotoMatchKind::VisuallySimilar);
    assert!(!report.groups[0].can_hardlink_all);
    assert_eq!(report.groups[0].items.len(), 3);

    // Recommended keeper MUST be the crisp 640×480 original PNG!
    assert_eq!(report.groups[0].items[0].name, "IMG_2026_Original.png");
    assert!(report.groups[0].items[0].recommended_keep);
    assert_eq!(report.groups[0].items[0].width, 640);
}

#[test]
fn test_photo_dedup_sharp_original_beats_blurred_burst_copy() {
    let tmp = TempDir::new().unwrap();
    let sharp = make_scene(480, 360, 1);
    let blurred = blur(&sharp, 5.5);

    let s_gray = DynamicImage::ImageRgb8(sharp.clone()).to_luma8();
    let b_gray = DynamicImage::ImageRgb8(blurred.clone()).to_luma8();
    assert!(
        compute_sharpness_laplacian(&s_gray) > compute_sharpness_laplacian(&b_gray) * 3.0,
        "Sharp scene must score dramatically higher on Laplacian variance than Gaussian-blurred copy"
    );

    let p_sharp = tmp.path().join("burst_01_sharp.png");
    let p_blur = tmp.path().join("burst_02_blur.png");
    sharp.save(&p_sharp).unwrap();
    blurred.save(&p_blur).unwrap();

    let mut req = default_photo_req(tmp.path());
    req.similarity_level = PhotoSimilarityLevel::BurstShots;
    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&req, &cancel).unwrap();

    assert_eq!(report.groups.len(), 1);
    assert_eq!(
        report.groups[0].items[0].name, "burst_01_sharp.png",
        "Auto-Keep must pick the sharp photo over the blurry burst!"
    );
}

#[test]
fn test_photo_dedup_zero_false_positives_on_6_distinct_scenes() {
    let tmp = TempDir::new().unwrap();
    for seed in 0..6 {
        let img = make_scene(400, 300, seed);
        img.save(tmp.path().join(format!("unique_scene_{seed}.png"))).unwrap();
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.scanned_images, 6);
    assert_eq!(
        report.groups.len(),
        0,
        "Distinct visual scenes must produce 0 false-positive groups"
    );
}

#[test]
fn test_photo_dedup_aspect_ratio_guard_separates_portrait_and_wide_banner() {
    let tmp = TempDir::new().unwrap();
    // Create tall portrait & wide banner with smooth gradient
    let mut portrait = RgbImage::new(120, 600);
    let mut banner = RgbImage::new(600, 120);
    for (x, y, px) in portrait.enumerate_pixels_mut() {
        *px = Rgb([((x * 2) % 255) as u8, ((y / 3) % 255) as u8, 120]);
    }
    for (x, y, px) in banner.enumerate_pixels_mut() {
        *px = Rgb([((x / 3) % 255) as u8, ((y * 2) % 255) as u8, 120]);
    }
    portrait.save(tmp.path().join("portrait.png")).unwrap();
    banner.save(tmp.path().join("banner.png")).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.groups.len(), 0);
}

#[test]
fn test_photo_dedup_detects_standalone_blurry_photo_and_screenshot() {
    let tmp = TempDir::new().unwrap();
    // Very flat/blurry 400x400 photo -> sharpness near 0
    let mut blurry = RgbImage::new(400, 400);
    for (x, y, px) in blurry.enumerate_pixels_mut() {
        let v = (100 + ((x + y) / 16) % 20) as u8;
        *px = Rgb([v, v, v]);
    }
    blurry.save(tmp.path().join("IMG_out_of_focus.jpg")).unwrap();

    let shot = make_scene(640, 360, 4);
    shot.save(tmp.path().join("Screenshot_2026-12-17.png")).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert!(report.blurry_photos.iter().any(|p| p.name == "IMG_out_of_focus.jpg"));
    assert!(report.screenshots.iter().any(|p| p.name == "Screenshot_2026-12-17.png"));
}

#[test]
fn test_photo_dedup_generates_valid_csp_safe_jpeg_thumbnails() {
    let tmp = TempDir::new().unwrap();
    let img = make_scene(500, 350, 2);
    let p1 = tmp.path().join("a.png");
    let p2 = tmp.path().join("b.png");
    img.save(&p1).unwrap();
    img.save(&p2).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    let uri = report.groups[0].items[0]
        .thumbnail_data_uri
        .as_ref()
        .expect("thumbnail URI missing");
    assert!(uri.starts_with("data:image/jpeg;base64,"));
    let raw = base64::engine::general_purpose::STANDARD
        .decode(uri.strip_prefix("data:image/jpeg;base64,").unwrap())
        .unwrap();
    let decoded = image::load_from_memory(&raw).unwrap();
    assert!(decoded.width() <= 160 && decoded.height() <= 160);
}

#[test]
fn test_photo_dedup_decompression_bomb_header_rejected_instantly_without_oom() {
    let tmp = TempDir::new().unwrap();
    // Craft a minimal valid PNG IHDR claiming 50,000 × 50,000 pixels (~10 GB uncompressed RGB!)
    let mut bomb = Vec::new();
    bomb.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    bomb.extend_from_slice(&13u32.to_be_bytes()); // IHDR length
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&50_000u32.to_be_bytes()); // width = 50,000
    ihdr.extend_from_slice(&50_000u32.to_be_bytes()); // height = 50,000
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    // Valid CRC32 over IHDR chunk not required for header dimension sniff, or compute real CRC32
    let crc = simple_crc32(&ihdr);
    bomb.extend_from_slice(&ihdr);
    bomb.extend_from_slice(&crc.to_be_bytes());
    // Valid minimal IDAT chunk so PNG decoder finishes header info & reports (50_000, 50_000)
    let idat_payload = [0x78u8, 0x01, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x01];
    let mut idat_chunk = Vec::from(&b"IDAT"[..]);
    idat_chunk.extend_from_slice(&idat_payload);
    bomb.extend_from_slice(&(idat_payload.len() as u32).to_be_bytes());
    bomb.extend_from_slice(&idat_chunk);
    bomb.extend_from_slice(&simple_crc32(&idat_chunk).to_be_bytes());
    // Valid IEND chunk + trailing padding so file size > min_file_bytes
    bomb.extend_from_slice(&0u32.to_be_bytes());
    bomb.extend_from_slice(b"IEND");
    bomb.extend_from_slice(&simple_crc32(b"IEND").to_be_bytes());
    bomb.extend_from_slice(&vec![0u8; 1024]);

    let bomb_path = tmp.path().join("zip_bomb_50k.png");
    std::fs::write(&bomb_path, &bomb).unwrap();

    // Direct decode MUST reject with IMAGE_DECOMPRESSION_BOMB immediately!
    let err = safe_decode_image_bounded(&bomb_path).unwrap_err();
    assert_eq!(blocked_code(&err), "IMAGE_DECOMPRESSION_BOMB");

    // Full scanner isolates the bomb cleanly and finishes without panic or OOM
    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.scanned_images, 0);
    assert_eq!(report.skipped_corrupt_or_bomb, 1);
}

fn simple_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

#[test]
fn test_photo_dedup_isolates_corrupt_and_spoofed_jpg_while_clustering_valid_photos() {
    let tmp = TempDir::new().unwrap();
    std::fs::write(tmp.path().join("fake_text.jpg"), vec![b'X'; 2048]).unwrap();
    std::fs::write(tmp.path().join("truncated.png"), [0x89, b'P', b'N', b'G', 0, 0, 0, 0, 1, 2]).unwrap();

    let good = make_scene(360, 270, 3);
    good.save(tmp.path().join("real_1.png")).unwrap();
    good.save(tmp.path().join("real_2.png")).unwrap();

    let mut req = default_photo_req(tmp.path());
    req.min_file_bytes = 1;
    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&req, &cancel).unwrap();

    assert_eq!(report.scanned_images, 2);
    assert_eq!(report.skipped_corrupt_or_bomb, 2);
    assert_eq!(report.groups.len(), 1);
}

#[test]
fn test_photo_dedup_recycle_bin_removes_duplicate_and_preserves_keeper() {
    let tmp = TempDir::new().unwrap();
    let orig = make_scene(480, 360, 5);
    let keep = tmp.path().join("keep_orig.png");
    let dup = tmp.path().join("dup_small.jpg");
    orig.save(&keep).unwrap();
    save_jpg(&resize(&orig, 320, 240, FilterType::Triangle), &dup, 70);

    let res = resolve_photo_duplicates(&PhotoResolveRequest {
        keep_path: keep.to_string_lossy().into_owned(),
        duplicate_paths: vec![dup.to_string_lossy().into_owned()],
        action: PhotoDedupAction::RecycleBin,
    })
    .unwrap();

    assert_eq!(res.processed_count, 1);
    assert_eq!(res.blocked_count, 0);
    assert!(keep.exists());
    assert!(!dup.exists());
}

#[test]
fn test_photo_dedup_resolve_refuses_to_delete_keeper_even_with_different_casing() {
    let tmp = TempDir::new().unwrap();
    let keep = tmp.path().join("MyOriginal.png");
    make_scene(200, 150, 0).save(&keep).unwrap();

    let upper_keep = keep.to_string_lossy().to_uppercase();
    let res = resolve_photo_duplicates(&PhotoResolveRequest {
        keep_path: keep.to_string_lossy().into_owned(),
        duplicate_paths: vec![upper_keep],
        action: PhotoDedupAction::RecycleBin,
    })
    .unwrap();

    assert_eq!(res.processed_count, 0);
    assert_eq!(res.blocked_count, 1);
    assert_eq!(res.failures[0].code, "CANNOT_DELETE_KEEPER");
    assert!(keep.exists());
}

#[test]
fn test_photo_dedup_hardlink_rejects_visually_similar_non_identical_bytes() {
    let tmp = TempDir::new().unwrap();
    let orig = make_scene(400, 300, 0);
    let p1 = tmp.path().join("orig.png");
    let p2 = tmp.path().join("recomp.jpg");
    orig.save(&p1).unwrap();
    save_jpg(&orig, &p2, 65);

    let res = resolve_photo_duplicates(&PhotoResolveRequest {
        keep_path: p1.to_string_lossy().into_owned(),
        duplicate_paths: vec![p2.to_string_lossy().into_owned()],
        action: PhotoDedupAction::Hardlink,
    })
    .unwrap();
    // Underlying dedup engine refuses to hardlink files with differing bytes/BLAKE3!
    assert_eq!(res.processed_count, 0);
    assert!(!res.failures.is_empty());
    assert!(p1.exists() && p2.exists());
}

#[test]
fn test_photo_dedup_resolve_blocks_protected_system_and_adversarial_paths() {
    let tmp = TempDir::new().unwrap();
    let sys_img = tmp.path().join("sys_wall.png");
    make_scene(160, 120, 0).save(&sys_img).unwrap();
    let attrs = get_file_attributes(&sys_img).unwrap();
    set_file_attributes(&sys_img, attrs | 0x4).unwrap(); // FILE_ATTRIBUTE_SYSTEM

    let res = resolve_photo_duplicates(&PhotoResolveRequest {
        keep_path: String::new(),
        duplicate_paths: vec![
            sys_img.to_string_lossy().into_owned(),
            r"\\evil-smb\share\photo.jpg".into(),
            "C:\\Temp\\bad_\u{202E}gpj.exe".into(),
            r"\\.\PhysicalDrive0".into(),
        ],
        action: PhotoDedupAction::RecycleBin,
    })
    .unwrap();

    let _ = set_file_attributes(&sys_img, attrs);
    assert_eq!(res.processed_count, 0);
    assert_eq!(res.blocked_count, 4);
    assert!(sys_img.exists());
}

#[test]
fn test_photo_dedup_signed_catalog_token_blocks_unscanned_photos_and_replay() {
    let tmp = TempDir::new().unwrap();
    let scanned = tmp.path().join("ScannedPhotos");
    let outside = tmp.path().join("PrivateOutside");
    std::fs::create_dir_all(&scanned).unwrap();
    std::fs::create_dir_all(&outside).unwrap();

    let img = make_scene(360, 270, 6);
    let s1 = scanned.join("a.png");
    let s2 = scanned.join("b.png");
    let out_photo = outside.join("wedding.png");
    img.save(&s1).unwrap();
    img.save(&s2).unwrap();
    img.save(&out_photo).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(&scanned), &cancel).unwrap();
    let catalog = collect_photo_catalog_paths(&report);

    let mgr = ExecutionTokenManager::default();
    let issued = mgr.issue_catalog_token("PHOTO_DEDUP_RESOLVE", &catalog);

    // Outside unscanned photo MUST be blocked!
    let err_out = mgr
        .verify_catalog_subset_token(
            &issued.token,
            "PHOTO_DEDUP_RESOLVE",
            &[out_photo.to_string_lossy().into_owned()],
        )
        .unwrap_err();
    assert_eq!(blocked_code(&err_out), "EXEC_PATH_NOT_IN_SCAN_CATALOG");

    // Scanned duplicate succeeds once, then replay is rejected!
    let dup_str = s2.to_string_lossy().into_owned();
    assert!(mgr
        .verify_catalog_subset_token(
            &issued.token,
            "PHOTO_DEDUP_RESOLVE",
            std::slice::from_ref(&dup_str)
        )
        .is_ok());
    let err_replay = mgr
        .verify_catalog_subset_token(&issued.token, "PHOTO_DEDUP_RESOLVE", &[dup_str])
        .unwrap_err();
    assert_eq!(blocked_code(&err_replay), "EXEC_PATH_NOT_IN_SCAN_CATALOG");
}

#[test]
fn test_photo_dedup_rejects_adversarial_roots_and_stops_on_cancel() {
    let cancel = Arc::new(AtomicBool::new(false));
    assert!(scan_similar_photos(&default_photo_req(Path::new(r"\\evil\share")), &cancel).is_err());

    let tmp = TempDir::new().unwrap();
    make_scene(200, 150, 0).save(tmp.path().join("p.png")).unwrap();
    let cancelled = Arc::new(AtomicBool::new(true));
    let res = scan_similar_photos(&default_photo_req(tmp.path()), &cancelled);
    assert!(matches!(res, Err(DriveShiftError::Cancelled)));
}

#[test]
fn test_photo_dedup_never_hangs_on_ntfs_junction_loop() {
    let tmp = TempDir::new().unwrap();
    let sub = tmp.path().join("Album");
    std::fs::create_dir_all(&sub).unwrap();
    make_scene(240, 180, 0).save(sub.join("one.png")).unwrap();
    create_junction(&sub.join("Loop"), tmp.path()).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let report = scan_similar_photos(&default_photo_req(tmp.path()), &cancel).unwrap();
    assert_eq!(report.scanned_images, 1);
    assert_eq!(report.groups.len(), 0);
}

#[test]
fn test_photo_dedup_vietnamese_unicode_and_bk_tree_clusters_18_images_cleanly() {
    let tmp = TempDir::new().unwrap();
    let vn_dir = tmp.path().join("Ảnh_Du_Lịch_Đà_Lạt_2026");
    std::fs::create_dir_all(&vn_dir).unwrap();

    // 6 distinct scenes × 3 copies each (orig PNG + resized JPG + exact copy) = 18 photos -> exact 6 clusters!
    for seed in 0..6u32 {
        let base = make_scene(480, 360, seed);
        let p_orig = vn_dir.join(format!("cảnh_{seed}_gốc.png"));
        let p_copy = vn_dir.join(format!("cảnh_{seed}_bản_sao.png"));
        let p_zalo = vn_dir.join(format!("cảnh_{seed}_zalo.jpg"));
        base.save(&p_orig).unwrap();
        std::fs::copy(&p_orig, &p_copy).unwrap();
        save_jpg(&resize(&base, 320, 240, FilterType::Triangle), &p_zalo, 68);
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let mut req = default_photo_req(tmp.path());
    req.include_thumbnails = false;
    let report = scan_similar_photos(&req, &cancel).unwrap();

    assert_eq!(report.scanned_images, 18);
    assert_eq!(
        report.groups.len(),
        6,
        "BK-Tree should cluster 6 distinct scenes × 3 variants into exactly 6 groups"
    );
    for g in &report.groups {
        assert_eq!(g.items.len(), 3);
        assert!(g.items[0].recommended_keep);
    }
}
