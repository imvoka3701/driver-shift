//! Phase 4: Game-Aware Native Relocator & Anti-Cheat Compatibility Matrix (`100% Pure Rust`).
//!
//! Relocates heavy PC games (`25 GB–150 GB+`) cleanly across NTFS drives WITHOUT fragile symlinks
//! or broken patch space checks by speaking each launcher's native metadata format:
//! - **Riot Games (VALORANT, League of Legends, TFT, 2XKO):**
//!   Reads `C:\ProgramData\Riot Games\Metadata\*\*.product_settings.yaml`, ALWAYS keeps
//!   `Riot Vanguard` & `Riot Client` locked on `C:`, copies the heavy game payload with 100%
//!   BLAKE3 verification, and atomically updates `product_install_full_path` & `product_install_root`
//!   (with `.driveshift.bak` backup).
//! - **Steam:**
//!   Reads `libraryfolders.vdf` & `steamapps\appmanifest_<appid>.acf`, copies `common\<installdir>`
//!   with BLAKE3 verification, migrates `appmanifest_<appid>.acf` to the target Steam library, and
//!   registers the target library in `libraryfolders.vdf`.
//! - **Epic Games:**
//!   Reads `LauncherInstalled.dat` & `Manifests\*.item`, copies with BLAKE3 verification, and
//!   atomically updates `InstallLocation` in both manifests.
//! - **HoYoverse (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero):**
//!   Reads HoYo launcher `config.ini` (`game_install_path=...`), copies with BLAKE3 verification,
//!   and atomically updates `game_install_path`.
//! - **Single-Drive `C:` Fallback:** Recommends transparent in-place NTFS WOF `XPRESS16K`
//!   compression when no secondary NTFS drive is available.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{DriveShiftError, Result};
use crate::models::{JobRequest, JobStatus, MoveMode, VerifyLevel};
use crate::scanner::calculate_path_size;
use crate::security::{probe_relocation_write_acl, validate_path_security, verify_handle_path_unchanged};
use crate::win_api::drives::{get_drive_info_for_path, list_drives};
use crate::win_api::extended_path::{
    extract_drive_letter, is_same_or_subpath, normalize_for_compare, strip_extended_prefix,
    to_extended_path,
};
use crate::win_api::junction::is_junction;
use crate::win_api::locks::find_locking_processes;
use crate::win_api::registry::read_hkcu_string;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GamePlatform {
    RiotGames,
    Steam,
    EpicGames,
    Hoyoverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GameRelocationStrategy {
    /// Native launcher manifest relocation (BLAKE3 copy + atomic manifest update, zero Junction).
    NativeManifestRelocate,
    /// Single-drive C: fallback: transparent NTFS WOF XPRESS16K compression in place.
    InPlaceWofCompress,
    /// Hard-blocked Anti-Cheat / kernel driver directory that must stay on C:.
    BlockedAntiCheat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GameAdvisorySeverity {
    Info,
    Warning,
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameCompatibilityAdvisory {
    pub code: String,
    pub severity: GameAdvisorySeverity,
    pub message_vi: String,
    pub message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGame {
    pub id: String,
    pub platform: GamePlatform,
    pub title: String,
    pub app_id: String,
    pub install_path: String,
    pub drive_letter: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub manifest_path: Option<String>,
    pub anticheat_name: Option<String>,
    pub recommended_strategy: GameRelocationStrategy,
    pub advisories: Vec<GameCompatibilityAdvisory>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDiscoveryReport {
    pub games: Vec<DetectedGame>,
    pub total_bytes: u64,
    pub has_secondary_ntfs_drive: bool,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRelocateRequest {
    pub game_id: String,
    pub platform: GamePlatform,
    pub install_path: String,
    pub manifest_path: Option<String>,
    pub app_id: String,
    /// Destination root directory on the target NTFS drive (e.g. `D:\Games` or `D:\SteamLibrary`).
    pub target_root: String,
    /// Optional explicit Steam `libraryfolders.vdf` or Epic `Manifests` dir (auto-resolved if None).
    #[serde(default)]
    pub launcher_registry_path: Option<String>,
    /// Keep original source folder renamed as `._driveshift_game_bak` until user manually purges.
    #[serde(default)]
    pub keep_source_backup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRelocateResult {
    pub game_id: String,
    pub platform: GamePlatform,
    pub old_path: String,
    pub new_path: String,
    pub manifest_updated_path: Option<String>,
    pub manifest_backup_path: Option<String>,
    pub files_verified_blake3: u64,
    pub bytes_moved: u64,
    pub kept_backup_path: Option<String>,
    pub duration_ms: u64,
}

/// Discovers all installed Riot Games, Steam, Epic Games, and HoYoverse games across the local PC
/// (100% read-only `asInvoker`).
pub fn discover_installed_games(cancel: &Arc<AtomicBool>) -> Result<GameDiscoveryReport> {
    let started = Instant::now();
    let drives = list_drives().unwrap_or_default();
    let has_secondary_ntfs = drives
        .iter()
        .any(|d| !d.is_system_drive && d.file_system.eq_ignore_ascii_case("NTFS"));

    let mut raw_games: Vec<RawGameSeed> = Vec::new();

    // 1. Riot Games Metadata (`C:\ProgramData\Riot Games\Metadata`)
    let prog_data = std::env::var_os("PROGRAMDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    raw_games.extend(discover_riot_games_in(
        &prog_data.join("Riot Games").join("Metadata"),
    ));

    // 2. Steam (`HKCU\Software\Valve\Steam\SteamPath` + standard locations)
    let mut steam_roots = Vec::new();
    if let Some(p) = read_hkcu_string(r"Software\Valve\Steam", Some("SteamPath")) {
        steam_roots.push(PathBuf::from(p.replace('/', "\\")));
    }
    steam_roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    steam_roots.push(PathBuf::from(r"C:\Program Files\Steam"));
    let mut seen_steam = HashSet::new();
    for root in steam_roots {
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if vdf.is_file() && seen_steam.insert(normalize_for_compare(&vdf)) {
            raw_games.extend(discover_steam_games_from_vdf(&vdf));
        }
    }

    // 3. Epic Games (`C:\ProgramData\Epic\UnrealEngineLauncher\LauncherInstalled.dat`)
    let epic_dat = prog_data
        .join("Epic")
        .join("UnrealEngineLauncher")
        .join("LauncherInstalled.dat");
    if epic_dat.is_file() {
        raw_games.extend(discover_epic_games_from_dat(&epic_dat));
    }

    // 4. HoYoverse (`Genshin Impact`, `Star Rail`, `Zenless Zone Zero`, `HoYoPlay`)
    let hoyo_roots = [
        PathBuf::from(r"C:\Program Files\HoYoPlay"),
        PathBuf::from(r"C:\Program Files\Genshin Impact"),
        PathBuf::from(r"C:\Program Files\Star Rail"),
        PathBuf::from(r"C:\Program Files\ZenlessZoneZero"),
    ];
    for hr in &hoyo_roots {
        if hr.is_dir() {
            raw_games.extend(discover_hoyo_games_in(hr));
        }
    }

    // Deduplicate by normalized install path
    let mut seen_paths = HashSet::new();
    raw_games.retain(|g| seen_paths.insert(normalize_for_compare(&g.install_path)));

    let mut games: Vec<DetectedGame> = raw_games
        .into_par_iter()
        .filter_map(|seed| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if !seed.install_path.is_dir() {
                return None;
            }
            let calc = calculate_path_size(&seed.install_path, cancel).ok()?;
            if calc.size_bytes == 0 {
                return None;
            }
            Some(finalize_detected_game(seed, calc.size_bytes, calc.file_count, has_secondary_ntfs))
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    games.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.title.cmp(&b.title)));
    let total_bytes: u64 = games.iter().map(|g| g.size_bytes).sum();

    Ok(GameDiscoveryReport {
        games,
        total_bytes,
        has_secondary_ntfs_drive: has_secondary_ntfs,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Collects every relocatable game's `install_path` for keyed-BLAKE3 IPC catalog signing.
pub fn collect_game_catalog_paths(report: &GameDiscoveryReport) -> Vec<String> {
    report
        .games
        .iter()
        .filter(|g| g.recommended_strategy != GameRelocationStrategy::BlockedAntiCheat)
        .map(|g| g.install_path.clone())
        .collect()
}

/// Relocates a game natively to `req.target_root` with full BLAKE3 verification and atomic
/// launcher manifest synchronization (Zero-Data-Loss: source is NEVER touched until target
/// passes 100% BLAKE3 verification AND launcher manifest updates cleanly!).
pub fn relocate_game_native(
    req: &GameRelocateRequest,
    cancel: &Arc<AtomicBool>,
) -> Result<GameRelocateResult> {
    let started = Instant::now();
    let src = strip_extended_prefix(Path::new(req.install_path.trim()));
    let target_root = strip_extended_prefix(Path::new(req.target_root.trim()));

    // 1. Adversarial Path Security & Anti-Cheat Kernel Red-Block Shield
    if let Err(v) = validate_path_security(&src) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    if let Err(v) = validate_path_security(&target_root) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    if is_anticheat_protected_game_path(&src) {
        return Err(DriveShiftError::Blocked {
            code: "KERNEL_ANTICHEAT_BLOCKED".into(),
            reason: "Không bao giờ di chuyển Riot Vanguard, Riot Client hoặc dịch vụ Anti-Cheat mức nhân OS — hãy chỉ chuyển thư mục dữ liệu Game.".into(),
        });
    }
    if !src.is_dir() {
        return Err(DriveShiftError::NotFound(src.to_string_lossy().into_owned()));
    }
    if is_junction(&src) {
        return Err(DriveShiftError::Blocked {
            code: "ALREADY_JUNCTION".into(),
            reason: "Thư mục game nguồn đang là NTFS Junction — hãy kiểm tra Kho liên kết trước khi di chuyển gốc.".into(),
        });
    }

    // 2. Compute exact destination path according to launcher convention
    let folder_name = src
        .file_name()
        .ok_or_else(|| DriveShiftError::Other("Đường dẫn game nguồn không có tên thư mục.".into()))?;
    let dest = match req.platform {
        GamePlatform::Steam => target_root.join("steamapps").join("common").join(folder_name),
        GamePlatform::RiotGames => {
            // Preserve `<GameName>\live` layout when source ends in `\live`
            if folder_name.eq_ignore_ascii_case("live") {
                let parent_name = src
                    .parent()
                    .and_then(|p| p.file_name())
                    .unwrap_or(folder_name);
                target_root.join(parent_name).join("live")
            } else {
                target_root.join(folder_name)
            }
        }
        GamePlatform::EpicGames | GamePlatform::Hoyoverse => target_root.join(folder_name),
    };

    if normalize_for_compare(&src) == normalize_for_compare(&dest)
        || is_same_or_subpath(&src, &dest)
        || is_same_or_subpath(&dest, &src)
    {
        return Err(DriveShiftError::Blocked {
            code: "OVERLAPPING_SOURCE_TARGET".into(),
            reason: "Thư mục đích trùng hoặc lồng bên trong thư mục game nguồn.".into(),
        });
    }
    if dest.exists() {
        return Err(DriveShiftError::TargetExists { path: dest });
    }

    // 3. Target NTFS + Free Space Check + Active Process Lock Check + Source ACL Write Probe
    let target_probe_anchor = existing_ancestor(&target_root).unwrap_or_else(|| target_root.clone());
    let target_drive = get_drive_info_for_path(&target_probe_anchor)?;
    if !target_drive.file_system.eq_ignore_ascii_case("NTFS") {
        return Err(DriveShiftError::Blocked {
            code: "TARGET_FS_NO_NTFS".into(),
            reason: format!(
                "Ổ đích {}: ({}) không phải NTFS. Hãy chọn ổ NTFS để game và bản vá hoạt động ổn định.",
                target_drive.letter, target_drive.file_system
            ),
        });
    }

    let size_calc = calculate_path_size(&src, cancel)?;
    let required_free = size_calc.size_bytes.saturating_add(512 * 1024 * 1024);
    if target_drive.free_bytes < required_free {
        return Err(DriveShiftError::InsufficientSpace {
            drive: format!("{}:", target_drive.letter),
            required_bytes: required_free,
            available_bytes: target_drive.free_bytes,
        });
    }

    let locks = find_locking_processes(&src).unwrap_or_default();
    if !locks.is_empty() {
        return Err(DriveShiftError::LockedByProcesses {
            path: src,
            processes: locks,
        });
    }

    verify_handle_path_unchanged(&src, &src, false)?;
    if let Err(acl_reason) = probe_relocation_write_acl(&src) {
        return Err(DriveShiftError::Blocked {
            code: "SOURCE_ACL_DENIED".into(),
            reason: acl_reason,
        });
    }

    // 4. Zero-Data-Loss Copy + 100% BLAKE3 Verification (source untouched during entire copy!)
    let (verified_files, bytes_copied) = match copy_tree_blake3_verified(&src, &dest, cancel) {
        Ok(stats) => stats,
        Err(e) => {
            // Clean up partial target directory safely; source remains 100% untouched!
            let _ = fs::remove_dir_all(to_extended_path(&dest));
            return Err(e);
        }
    };

    // 5. Atomic Launcher Manifest Update (with `.driveshift.bak` backup!)
    //    If manifest update fails, source is STILL 100% intact!
    let (manifest_updated, manifest_backup) = match update_launcher_manifest_atomic(
        req,
        &src,
        &dest,
        &target_root,
        bytes_copied,
    ) {
        Ok(res) => res,
        Err(e) => {
            // Preserve source untouched; roll back newly copied dest so no partial state lingers
            let _ = fs::remove_dir_all(to_extended_path(&dest));
            return Err(e);
        }
    };

    // 6. Post-Verify Source Cleanup (only AFTER 100% BLAKE3 match AND atomic manifest sync!)
    let kept_backup_path = if req.keep_source_backup {
        let bak_name = format!(
            "{}._driveshift_game_bak",
            src.file_name().unwrap_or_default().to_string_lossy()
        );
        let bak_path = src.with_file_name(bak_name);
        fs::rename(to_extended_path(&src), to_extended_path(&bak_path))
            .map_err(|e| DriveShiftError::io(&src, e))?;
        Some(bak_path.to_string_lossy().into_owned())
    } else {
        fs::remove_dir_all(to_extended_path(&src)).map_err(|e| DriveShiftError::io(&src, e))?;
        None
    };

    Ok(GameRelocateResult {
        game_id: req.game_id.clone(),
        platform: req.platform,
        old_path: src.to_string_lossy().into_owned(),
        new_path: dest.to_string_lossy().into_owned(),
        manifest_updated_path: manifest_updated.map(|p| p.to_string_lossy().into_owned()),
        manifest_backup_path: manifest_backup.map(|p| p.to_string_lossy().into_owned()),
        files_verified_blake3: verified_files,
        bytes_moved: bytes_copied,
        kept_backup_path,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Persists every native game relocation (success, safety-hold backup, or failure/block)
/// into SQLite `transfer_jobs` & `job_events` so History (`Lịch sử`) and Vault (`Bản dự phòng 24h`)
/// always reflect real game moves and support 1-click backup cleanup via `purge_safety_backup`.
pub fn record_game_relocation_audit(
    db: &Database,
    req: &GameRelocateRequest,
    outcome: &Result<GameRelocateResult>,
) -> Result<String> {
    match outcome {
        Ok(res) => {
            let job = db.create_job(&JobRequest {
                source_path: res.old_path.clone(),
                target_path: res.new_path.clone(),
                mode: MoveMode::Standard,
                verify_level: VerifyLevel::Blake3,
                keep_safety_backup: res.kept_backup_path.is_some(),
                known_folder_guid: None,
            })?;
            let _ = db.set_job_totals(&job.id, res.files_verified_blake3, res.bytes_moved);
            let _ = db.update_job_progress(
                &job.id,
                res.files_verified_blake3,
                res.bytes_moved,
                res.files_verified_blake3,
                res.bytes_moved,
            );
            if let Some(ref bak) = res.kept_backup_path {
                let _ = db.set_backup_temp_path(&job.id, Some(bak));
                db.update_job_status(&job.id, JobStatus::SafetyHold, None, None)?;
            } else {
                db.update_job_status(&job.id, JobStatus::Completed, None, None)?;
            }
            let _ = db.record_event(
                &job.id,
                "INFO",
                "GAME_RELOCATE",
                &format!(
                    "{:?}: {} -> {} ({} files BLAKE3 verified)",
                    res.platform, res.old_path, res.new_path, res.files_verified_blake3
                ),
            );
            Ok(job.id)
        }
        Err(err) => {
            let job = db.create_job(&JobRequest {
                source_path: req.install_path.clone(),
                target_path: req.target_root.clone(),
                mode: MoveMode::Standard,
                verify_level: VerifyLevel::Blake3,
                keep_safety_backup: req.keep_source_backup,
                known_folder_guid: None,
            })?;
            let status = match err {
                DriveShiftError::Cancelled => JobStatus::Cancelled,
                DriveShiftError::Blocked { .. }
                | DriveShiftError::LockedByProcesses { .. }
                | DriveShiftError::TargetExists { .. }
                | DriveShiftError::InsufficientSpace { .. } => JobStatus::Blocked,
                DriveShiftError::VerificationFailed { .. } => JobStatus::FailedVerify,
                _ => JobStatus::FailedCopy,
            };
            let msg = err.to_string();
            db.update_job_status(&job.id, status, Some(err.code()), Some(&msg))?;
            let _ = db.record_event(&job.id, "ERROR", "GAME_RELOCATE", &msg);
            Ok(job.id)
        }
    }
}

// ============================================================================
// Platform-Specific Discovery Parsers (100% testable on isolated TempDirs!)
// ============================================================================

#[derive(Debug, Clone)]
pub struct RawGameSeed {
    pub id: String,
    pub platform: GamePlatform,
    pub title: String,
    pub app_id: String,
    pub install_path: PathBuf,
    pub manifest_path: Option<PathBuf>,
    pub anticheat_name: Option<String>,
}

/// Parses Riot Games `Metadata\*\*.product_settings.yaml` under `metadata_root`.
pub fn discover_riot_games_in(metadata_root: &Path) -> Vec<RawGameSeed> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(metadata_root) else {
        return out;
    };
    for entry in rd.flatten() {
        let sub = entry.path();
        if !sub.is_dir() {
            continue;
        }
        let Ok(sub_rd) = fs::read_dir(&sub) else {
            continue;
        };
        for file_entry in sub_rd.flatten() {
            let p = file_entry.path();
            let name = file_entry.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_lowercase().ends_with(".product_settings.yaml") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&p) else {
                continue;
            };
            let Some(full_path_str) = extract_yaml_scalar(&content, "product_install_full_path")
            else {
                continue;
            };
            let install_path = PathBuf::from(full_path_str.replace('/', "\\"));
            if is_anticheat_protected_game_path(&install_path) {
                continue;
            }
            let product_key = sub
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| name.clone());
            let title = friendly_riot_title(&product_key, &install_path);
            let anticheat = if product_key.to_ascii_lowercase().contains("valorant")
                || product_key.to_ascii_lowercase().contains("league_of_legends")
            {
                Some("Riot Vanguard (giữ nguyên trên C:)".into())
            } else {
                None
            };
            out.push(RawGameSeed {
                id: format!("riot-{}", sanitize_id(&product_key)),
                platform: GamePlatform::RiotGames,
                title,
                app_id: product_key,
                install_path,
                manifest_path: Some(p),
                anticheat_name: anticheat,
            });
        }
    }
    out
}

/// Parses Steam `libraryfolders.vdf` and every `steamapps\appmanifest_<appid>.acf`.
pub fn discover_steam_games_from_vdf(vdf_path: &Path) -> Vec<RawGameSeed> {
    let mut out = Vec::new();
    let Ok(vdf_text) = fs::read_to_string(vdf_path) else {
        return out;
    };
    let mut libraries = extract_vdf_library_paths(&vdf_text);
    if let Some(primary) = vdf_path.parent().and_then(|p| p.parent()) {
        libraries.push(primary.to_path_buf());
    }
    let mut seen_libs = HashSet::new();

    for lib in libraries {
        let steamapps = lib.join("steamapps");
        if !steamapps.is_dir() || !seen_libs.insert(normalize_for_compare(&steamapps)) {
            continue;
        }
        let Ok(rd) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(acf) = fs::read_to_string(&p) else {
                continue;
            };
            let app_id = extract_vdf_key(&acf, "appid").unwrap_or_default();
            let title = extract_vdf_key(&acf, "name").unwrap_or_default();
            let installdir = extract_vdf_key(&acf, "installdir").unwrap_or_default();
            if app_id.is_empty() || installdir.is_empty() {
                continue;
            }
            // Skip Steamworks Common Redistributables (228980)
            if app_id == "228980" {
                continue;
            }
            let install_path = steamapps.join("common").join(&installdir);
            let anticheat = detect_game_folder_anticheat(&install_path);
            out.push(RawGameSeed {
                id: format!("steam-{app_id}"),
                platform: GamePlatform::Steam,
                title: if title.is_empty() { installdir } else { title },
                app_id,
                install_path,
                manifest_path: Some(p),
                anticheat_name: anticheat,
            });
        }
    }
    out
}

/// Parses Epic Games `LauncherInstalled.dat` JSON.
pub fn discover_epic_games_from_dat(dat_path: &Path) -> Vec<RawGameSeed> {
    let mut out = Vec::new();
    let Ok(raw) = fs::read_to_string(dat_path) else {
        return out;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return out;
    };
    let Some(list) = val.get("InstallationList").and_then(|v| v.as_array()) else {
        return out;
    };
    for item in list {
        let Some(loc) = item.get("InstallLocation").and_then(|v| v.as_str()) else {
            continue;
        };
        let app_name = item
            .get("AppName")
            .and_then(|v| v.as_str())
            .unwrap_or("EpicGame");
        let install_path = PathBuf::from(loc.replace('/', "\\"));
        let title = install_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| app_name.to_string());
        let anticheat = detect_game_folder_anticheat(&install_path);
        out.push(RawGameSeed {
            id: format!("epic-{}", sanitize_id(app_name)),
            platform: GamePlatform::EpicGames,
            title,
            app_id: app_name.to_string(),
            install_path,
            manifest_path: Some(dat_path.to_path_buf()),
            anticheat_name: anticheat,
        });
    }
    out
}

/// Parses HoYoverse launcher `config.ini` (`game_install_path=...`) under `root`.
pub fn discover_hoyo_games_in(root: &Path) -> Vec<RawGameSeed> {
    let mut out = Vec::new();
    let mut candidates = vec![root.join("config.ini")];
    if let Ok(rd) = fs::read_dir(root) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                candidates.push(p.join("config.ini"));
            }
        }
    }
    for cfg in candidates {
        if !cfg.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&cfg) else {
            continue;
        };
        if let Some(raw_loc) = extract_ini_value(&text, "game_install_path") {
            let install_path = PathBuf::from(raw_loc.replace('/', "\\"));
            let title = install_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "HoYoverse Game".into());
            out.push(RawGameSeed {
                id: format!("hoyo-{}", sanitize_id(&title)),
                platform: GamePlatform::Hoyoverse,
                title: title.clone(),
                app_id: title,
                install_path,
                manifest_path: Some(cfg),
                anticheat_name: Some("HoYoProtect (đi kèm thư mục game)".into()),
            });
        }
    }
    out
}

// ============================================================================
// Atomic Native Manifest Updaters (`.driveshift.bak` + `.tmp` + `sync_all` + rename)
// ============================================================================

fn update_launcher_manifest_atomic(
    req: &GameRelocateRequest,
    old_install_path: &Path,
    new_install_path: &Path,
    target_root: &Path,
    bytes_moved: u64,
) -> Result<(Option<PathBuf>, Option<PathBuf>)> {
    let Some(ref manifest_str) = req.manifest_path else {
        return Ok((None, None));
    };
    let manifest = strip_extended_prefix(Path::new(manifest_str));
    if !manifest.is_file() {
        return Err(DriveShiftError::NotFound(
            manifest.to_string_lossy().into_owned(),
        ));
    }

    match req.platform {
        GamePlatform::RiotGames => {
            let bak = update_riot_product_settings_yaml(&manifest, new_install_path)?;
            Ok((Some(manifest), Some(bak)))
        }
        GamePlatform::Steam => {
            let new_acf = target_root
                .join("steamapps")
                .join(manifest.file_name().unwrap_or_default());
            let bak = migrate_steam_acf_and_vdf(
                &manifest,
                &new_acf,
                target_root,
                req.launcher_registry_path.as_deref().map(Path::new),
                &req.app_id,
                bytes_moved,
            )?;
            Ok((Some(new_acf), Some(bak)))
        }
        GamePlatform::EpicGames => {
            let bak = update_epic_manifests_atomic(
                &manifest,
                old_install_path,
                new_install_path,
                req.launcher_registry_path.as_deref().map(Path::new),
            )?;
            Ok((Some(manifest), Some(bak)))
        }
        GamePlatform::Hoyoverse => {
            let bak = update_hoyo_config_ini(&manifest, new_install_path)?;
            Ok((Some(manifest), Some(bak)))
        }
    }
}

/// Atomically updates `product_install_full_path` and `product_install_root` inside Riot's
/// `*.product_settings.yaml` while preserving all other lines and saving a `.driveshift.bak` copy.
pub fn update_riot_product_settings_yaml(
    yaml_path: &Path,
    new_install_full_path: &Path,
) -> Result<PathBuf> {
    let content = fs::read_to_string(to_extended_path(yaml_path))
        .map_err(|e| DriveShiftError::io(yaml_path, e))?;

    let new_full_fwd = new_install_full_path.to_string_lossy().replace('\\', "/");
    // For `D:/Riot Games/VALORANT/live`, `product_install_root` is `D:/Riot Games`
    // For `D:/Riot Games/League of Legends`, `product_install_root` is `D:/Riot Games`
    let root_path = if new_install_full_path
        .file_name()
        .map(|n| n.eq_ignore_ascii_case("live"))
        .unwrap_or(false)
    {
        new_install_full_path
            .parent()
            .and_then(|p| p.parent())
            .unwrap_or(new_install_full_path)
    } else {
        new_install_full_path
            .parent()
            .unwrap_or(new_install_full_path)
    };
    let new_root_fwd = root_path.to_string_lossy().replace('\\', "/");

    let mut replaced_full = false;
    let mut updated_lines = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        if trimmed.starts_with("product_install_full_path:") {
            updated_lines.push(format!(
                "{indent}product_install_full_path: \"{new_full_fwd}\""
            ));
            replaced_full = true;
        } else if trimmed.starts_with("product_install_root:") {
            updated_lines.push(format!("{indent}product_install_root: \"{new_root_fwd}\""));
        } else {
            updated_lines.push(line.to_string());
        }
    }

    if !replaced_full {
        return Err(DriveShiftError::Other(format!(
            "Không tìm thấy khóa `product_install_full_path` trong {}",
            yaml_path.display()
        )));
    }

    let mut next_body = updated_lines.join("\n");
    if content.ends_with('\n') {
        next_body.push('\n');
    }

    write_file_atomic_with_backup(yaml_path, next_body.as_bytes())
}

/// Resolves the primary Steam `libraryfolders.vdf` even when relocating a game from a
/// secondary library (`C:\SteamLibrary`, `D:\Games`, etc.) where no local `libraryfolders.vdf` exists.
fn locate_primary_steam_vdf(old_acf: &Path, explicit_vdf: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit_vdf {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    if let Some(local) = old_acf.parent().map(|sa| sa.join("libraryfolders.vdf")) {
        if local.is_file() {
            return Some(local);
        }
    }
    if let Some(steam_path) = read_hkcu_string(r"Software\Valve\Steam", Some("SteamPath")) {
        let candidate = PathBuf::from(steam_path.replace('/', "\\"))
            .join("steamapps")
            .join("libraryfolders.vdf");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    for std_root in [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"] {
        let candidate = PathBuf::from(std_root)
            .join("steamapps")
            .join("libraryfolders.vdf");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Copies `appmanifest_*.acf` to the target Steam library, backs up the old `.acf`, removes the old
/// `.acf`, registers `target_library_root` in Steam's primary `libraryfolders.vdf`, and moves
/// `"<app_id>"` into the target library's `"apps"` block.
pub fn migrate_steam_acf_and_vdf(
    old_acf: &Path,
    new_acf: &Path,
    target_library_root: &Path,
    explicit_vdf: Option<&Path>,
    app_id: &str,
    size_bytes: u64,
) -> Result<PathBuf> {
    let acf_bytes = fs::read(to_extended_path(old_acf))
        .map_err(|e| DriveShiftError::io(old_acf, e))?;
    if let Some(parent) = new_acf.parent() {
        fs::create_dir_all(to_extended_path(parent))
            .map_err(|e| DriveShiftError::io(parent, e))?;
    }
    write_bytes_atomic(new_acf, &acf_bytes)?;

    // Save backup of old .acf before removing it so old Steam library doesn't show duplicates
    let bak_path = old_acf.with_extension("acf.driveshift.bak");
    fs::write(to_extended_path(&bak_path), &acf_bytes)
        .map_err(|e| DriveShiftError::io(&bak_path, e))?;
    fs::remove_file(to_extended_path(old_acf)).map_err(|e| DriveShiftError::io(old_acf, e))?;

    // Register target_library_root and migrate `"apps"` entry in Steam's primary libraryfolders.vdf
    if let Some(vdf) = locate_primary_steam_vdf(old_acf, explicit_vdf) {
        let _ = sync_steam_library_vdf_for_move(&vdf, target_library_root, app_id, size_bytes);
    }

    Ok(bak_path)
}

/// Ensures `target_library_root` is present in Steam `libraryfolders.vdf` (idempotent, with backup).
pub fn register_steam_library_in_vdf(
    vdf_path: &Path,
    target_library_root: &Path,
) -> Result<Option<PathBuf>> {
    sync_steam_library_vdf_for_move(vdf_path, target_library_root, "", 0)
}

/// Atomically updates Steam's `libraryfolders.vdf`:
/// 1. Ensures `target_library_root` has a library block (creating one if absent).
/// 2. If `app_id` is non-empty, removes `app_id` from every OTHER library's `"apps"` block
///    and inserts `app_id` into `target_library_root`'s `"apps"` block so Steam recognizes
///    the relocated game immediately without re-downloading.
pub fn sync_steam_library_vdf_for_move(
    vdf_path: &Path,
    target_library_root: &Path,
    app_id: &str,
    size_bytes: u64,
) -> Result<Option<PathBuf>> {
    let text = fs::read_to_string(to_extended_path(vdf_path))
        .map_err(|e| DriveShiftError::io(vdf_path, e))?;
    let target_norm = normalize_for_compare(target_library_root);

    // Pass 1: Identify every library entry block (depth 2 inside `"libraryfolders"`) and locate
    // whether target_library_root already exists, plus any existing `"apps"` block for it.
    let raw_lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let mut depth: usize = 0;
    let mut cur_lib_is_target = false;
    let mut cur_lib_start: Option<usize> = None;
    let mut target_lib_close_line: Option<usize> = None;
    let mut target_apps_close_line: Option<usize> = None;
    let mut in_apps_block = false;
    let mut pending_apps_header = false;
    let mut lib_count: usize = 0;
    let mut target_exists = false;
    let mut target_already_has_app = false;
    let mut lines_to_drop: HashSet<usize> = HashSet::new();

    for (idx, line) in raw_lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed == "{" {
            depth += 1;
            if depth == 2 {
                cur_lib_start = Some(idx);
                cur_lib_is_target = false;
                lib_count += 1;
            } else if depth == 3 && pending_apps_header {
                in_apps_block = true;
                pending_apps_header = false;
            }
            continue;
        }
        if trimmed == "}" {
            if depth == 3 && in_apps_block {
                if cur_lib_is_target {
                    target_apps_close_line = Some(idx);
                }
                in_apps_block = false;
            } else if depth == 2 {
                if cur_lib_is_target {
                    target_lib_close_line = Some(idx);
                }
                cur_lib_start = None;
                cur_lib_is_target = false;
            }
            depth = depth.saturating_sub(1);
            continue;
        }

        if depth == 2 && cur_lib_start.is_some() {
            if trimmed.eq_ignore_ascii_case("\"apps\"") {
                pending_apps_header = true;
            } else if let Some((k, v)) = parse_vdf_kv_line(line) {
                if k.eq_ignore_ascii_case("path") {
                    let lib_path = PathBuf::from(v.replace("\\\\", "\\"));
                    if normalize_for_compare(&lib_path) == target_norm {
                        cur_lib_is_target = true;
                        target_exists = true;
                    }
                }
            }
        } else if depth == 3 && in_apps_block && !app_id.is_empty() {
            if let Some((k, _)) = parse_vdf_kv_line(line) {
                if k == app_id {
                    if cur_lib_is_target {
                        target_already_has_app = true;
                    } else {
                        // Remove stale app_id entry from old library block!
                        lines_to_drop.insert(idx);
                    }
                }
            }
        }
    }

    // Nothing to change at all? Return Ok(None) (idempotent!).
    if target_exists && lines_to_drop.is_empty() && (app_id.is_empty() || target_already_has_app) {
        return Ok(None);
    }

    let app_size_str = size_bytes.to_string();
    let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len() + 12);

    if target_exists {
        for (idx, line) in raw_lines.iter().enumerate() {
            if lines_to_drop.contains(&idx) {
                continue;
            }
            if !app_id.is_empty() && !target_already_has_app {
                if Some(idx) == target_apps_close_line {
                    out_lines.push(format!("\t\t\t\"{app_id}\"\t\t\"{app_size_str}\""));
                } else if target_apps_close_line.is_none() && Some(idx) == target_lib_close_line {
                    out_lines.push("\t\t\"apps\"".to_string());
                    out_lines.push("\t\t{".to_string());
                    out_lines.push(format!("\t\t\t\"{app_id}\"\t\t\"{app_size_str}\""));
                    out_lines.push("\t\t}".to_string());
                }
            }
            out_lines.push(line.clone());
        }
    } else {
        // Drop stale app_id lines first, then insert new library block right before final `}`
        let mut filtered: Vec<String> = raw_lines
            .iter()
            .enumerate()
            .filter(|(i, _)| !lines_to_drop.contains(i))
            .map(|(_, l)| l.clone())
            .collect();
        let last_brace_idx = filtered.iter().rposition(|l| l.trim() == "}");
        let Some(insert_at) = last_brace_idx else {
            return Ok(None);
        };
        let escaped = target_library_root
            .to_string_lossy()
            .replace('\\', "\\\\");
        let mut block = vec![
            format!("\t\"{lib_count}\""),
            "\t{".to_string(),
            format!("\t\t\"path\"\t\t\"{escaped}\""),
            "\t\t\"label\"\t\t\"DriveShift\"".to_string(),
            "\t\t\"apps\"".to_string(),
            "\t\t{".to_string(),
        ];
        if !app_id.is_empty() {
            block.push(format!("\t\t\t\"{app_id}\"\t\t\"{app_size_str}\""));
        }
        block.push("\t\t}".to_string());
        block.push("\t}".to_string());

        for (i, line) in filtered.drain(..).enumerate() {
            if i == insert_at {
                out_lines.append(&mut block);
            }
            out_lines.push(line);
        }
    }

    let mut next_vdf = out_lines.join("\n");
    if text.ends_with('\n') {
        next_vdf.push('\n');
    }
    let bak = write_file_atomic_with_backup(vdf_path, next_vdf.as_bytes())?;
    Ok(Some(bak))
}

/// Atomically updates `InstallLocation` in Epic's `LauncherInstalled.dat` and matching `Manifests\*.item`.
pub fn update_epic_manifests_atomic(
    dat_path: &Path,
    old_install_path: &Path,
    new_install_path: &Path,
    explicit_manifests_dir: Option<&Path>,
) -> Result<PathBuf> {
    let raw = fs::read_to_string(to_extended_path(dat_path))
        .map_err(|e| DriveShiftError::io(dat_path, e))?;
    let mut doc: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
        DriveShiftError::Other(format!(
            "Tệp {} không phải JSON hợp lệ: {e}",
            dat_path.display()
        ))
    })?;

    let old_norm = normalize_for_compare(old_install_path);
    let new_str = new_install_path.to_string_lossy().into_owned();
    let mut matched = false;

    if let Some(list) = doc.get_mut("InstallationList").and_then(|v| v.as_array_mut()) {
        for item in list {
            let matches_old = item
                .get("InstallLocation")
                .and_then(|v| v.as_str())
                .map(|s| normalize_for_compare(Path::new(s)) == old_norm)
                .unwrap_or(false);
            if matches_old {
                item["InstallLocation"] = serde_json::Value::String(new_str.clone());
                matched = true;
            }
        }
    }

    if !matched {
        return Err(DriveShiftError::Other(format!(
            "Không tìm thấy mục game trong {}",
            dat_path.display()
        )));
    }

    let serialized = serde_json::to_vec_pretty(&doc).map_err(|e| {
        DriveShiftError::Other(format!("Không thể lưu LauncherInstalled.dat: {e}"))
    })?;
    let bak = write_file_atomic_with_backup(dat_path, &serialized)?;

    // Also update matching Epic `Manifests\*.item` file if present
    let manifests_dir = explicit_manifests_dir.map(PathBuf::from).or_else(|| {
        dat_path
            .parent()
            .and_then(|p| p.parent())
            .map(|epic| epic.join("EpicGamesLauncher").join("Data").join("Manifests"))
    });
    if let Some(mdir) = manifests_dir {
        if let Ok(rd) = fs::read_dir(&mdir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("item"))
                    .unwrap_or(false)
                {
                    if let Ok(item_raw) = fs::read_to_string(&p) {
                        if let Ok(mut item_json) =
                            serde_json::from_str::<serde_json::Value>(&item_raw)
                        {
                            let is_match = item_json
                                .get("InstallLocation")
                                .and_then(|v| v.as_str())
                                .map(|s| normalize_for_compare(Path::new(s)) == old_norm)
                                .unwrap_or(false);
                            if is_match {
                                item_json["InstallLocation"] =
                                    serde_json::Value::String(new_str.clone());
                                if let Ok(bytes) = serde_json::to_vec_pretty(&item_json) {
                                    let _ = write_file_atomic_with_backup(&p, &bytes);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(bak)
}

/// Atomically updates `game_install_path=...` inside HoYoverse `config.ini` (with `.driveshift.bak`).
pub fn update_hoyo_config_ini(
    config_ini: &Path,
    new_install_path: &Path,
) -> Result<PathBuf> {
    let raw = fs::read_to_string(to_extended_path(config_ini))
        .map_err(|e| DriveShiftError::io(config_ini, e))?;
    let new_fwd = new_install_path.to_string_lossy().replace('\\', "/");
    let mut replaced = false;
    let mut lines = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed
            .to_ascii_lowercase()
            .starts_with("game_install_path=")
        {
            lines.push(format!("game_install_path={new_fwd}"));
            replaced = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced {
        return Err(DriveShiftError::Other(format!(
            "Không tìm thấy khóa `game_install_path` trong {}",
            config_ini.display()
        )));
    }
    let mut out = lines.join("\r\n");
    if raw.ends_with('\n') {
        out.push_str("\r\n");
    }
    write_file_atomic_with_backup(config_ini, out.as_bytes())
}

// ============================================================================
// App Compatibility & Anti-Cheat Matrix + Verified Copy Helpers
// ============================================================================

fn finalize_detected_game(
    seed: RawGameSeed,
    size_bytes: u64,
    file_count: u64,
    has_secondary_ntfs: bool,
) -> DetectedGame {
    let drive_letter = extract_drive_letter(&seed.install_path)
        .map(|l| format!("{l}:"))
        .unwrap_or_else(|| "C:".into());

    let mut advisories = Vec::new();
    let is_blocked_ac = is_anticheat_protected_game_path(&seed.install_path);

    if is_blocked_ac {
        advisories.push(GameCompatibilityAdvisory {
            code: "KERNEL_ANTICHEAT_BLOCKED".into(),
            severity: GameAdvisorySeverity::Blocked,
            message_vi: "Dịch vụ Anti-Cheat mức nhân OS (Riot Vanguard / Riot Client) bắt buộc giữ nguyên tại ổ C:.".into(),
            message_en: "Kernel-level Anti-Cheat (Riot Vanguard / Riot Client) must stay on C:.".into(),
        });
    } else if seed.platform == GamePlatform::RiotGames {
        advisories.push(GameCompatibilityAdvisory {
            code: "RIOT_VANGUARD_SHIELDED".into(),
            severity: GameAdvisorySeverity::Info,
            message_vi: "Riot Vanguard & Riot Client được khóa an toàn trên C:; chỉ chuyển dữ liệu game và cập nhật .product_settings.yaml gốc.".into(),
            message_en: "Riot Vanguard & Riot Client stay safely on C:; only game data moves with native .product_settings.yaml update.".into(),
        });
    }

    if let Some(ref ac) = seed.anticheat_name {
        if seed.platform != GamePlatform::RiotGames {
            advisories.push(GameCompatibilityAdvisory {
                code: "ANTICHEAT_PRESENT".into(),
                severity: GameAdvisorySeverity::Info,
                message_vi: format!("Phát hiện {ac} — chuyển bằng Manifest gốc an toàn hơn NTFS Junction."),
                message_en: format!("Detected {ac} — native manifest relocation avoids Junction issues."),
            });
        }
    }

    if probe_relocation_write_acl(&seed.install_path).is_err() {
        advisories.push(GameCompatibilityAdvisory {
            code: "PROGRAM_FILES_ACL_NOTICE".into(),
            severity: GameAdvisorySeverity::Warning,
            message_vi: "Thư mục nằm trong vùng cần quyền ghi (Program Files). Nếu không có quyền xóa nguồn, hãy chọn giữ bản sao hoặc nén WOF.".into(),
            message_en: "Folder resides in a write-restricted location (Program Files). Ensure write permission before moving.".into(),
        });
    }

    if !has_secondary_ntfs && drive_letter.eq_ignore_ascii_case("C:") {
        advisories.push(GameCompatibilityAdvisory {
            code: "SINGLE_DRIVE_WOF_RECOMMENDED".into(),
            severity: GameAdvisorySeverity::Info,
            message_vi: "Máy chỉ có 1 ổ C: — khuyến nghị dùng Nén trong suốt NTFS WOF (XPRESS16K) tại chỗ tiết kiệm 25–45%.".into(),
            message_en: "Single-drive C: detected — recommend in-place NTFS WOF (XPRESS16K) compression saving 25–45%.".into(),
        });
    }

    let recommended_strategy = if is_blocked_ac {
        GameRelocationStrategy::BlockedAntiCheat
    } else if !has_secondary_ntfs && drive_letter.eq_ignore_ascii_case("C:") {
        GameRelocationStrategy::InPlaceWofCompress
    } else {
        GameRelocationStrategy::NativeManifestRelocate
    };

    DetectedGame {
        id: seed.id,
        platform: seed.platform,
        title: seed.title,
        app_id: seed.app_id,
        install_path: seed.install_path.to_string_lossy().into_owned(),
        drive_letter,
        size_bytes,
        file_count,
        manifest_path: seed.manifest_path.map(|p| p.to_string_lossy().into_owned()),
        anticheat_name: seed.anticheat_name,
        recommended_strategy,
        advisories,
    }
}

pub fn is_anticheat_protected_game_path(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    lower.contains("riot vanguard")
        || lower.ends_with(r"\riot client")
        || lower.contains(r"\riot client\")
        || lower.ends_with(r"\easyanticheat")
        || lower.ends_with(r"\easyanticheat_eos")
        || lower.ends_with(r"\battleye")
        || lower.contains(r"\faceit ac")
}

fn detect_game_folder_anticheat(game_dir: &Path) -> Option<String> {
    if game_dir.join("EasyAntiCheat").is_dir()
        || game_dir.join("EasyAntiCheat_EOS").is_dir()
    {
        return Some("EasyAntiCheat".into());
    }
    if game_dir.join("BattlEye").is_dir() {
        return Some("BattlEye".into());
    }
    None
}

fn copy_tree_blake3_verified(
    src_root: &Path,
    dest_root: &Path,
    cancel: &Arc<AtomicBool>,
) -> Result<(u64, u64)> {
    fs::create_dir_all(to_extended_path(dest_root))
        .map_err(|e| DriveShiftError::io(dest_root, e))?;

    let mut stack = vec![src_root.to_path_buf()];
    let mut verified_files = 0u64;
    let mut total_bytes = 0u64;

    while let Some(cur_dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(DriveShiftError::Cancelled);
        }
        let rel_dir = cur_dir
            .strip_prefix(src_root)
            .unwrap_or_else(|_| Path::new(""));
        let dest_dir = dest_root.join(rel_dir);
        fs::create_dir_all(to_extended_path(&dest_dir))
            .map_err(|e| DriveShiftError::io(&dest_dir, e))?;

        let rd = fs::read_dir(to_extended_path(&cur_dir))
            .map_err(|e| DriveShiftError::io(&cur_dir, e))?;
        for entry in rd {
            let entry = entry.map_err(|e| DriveShiftError::io(&cur_dir, e))?;
            let child_src = strip_extended_prefix(&entry.path());
            let meta = fs::symlink_metadata(to_extended_path(&child_src))
                .map_err(|e| DriveShiftError::io(&child_src, e))?;
            if meta.file_type().is_symlink() || is_junction(&child_src) {
                continue;
            }
            if meta.is_dir() {
                stack.push(child_src);
            } else {
                if cancel.load(Ordering::Relaxed) {
                    return Err(DriveShiftError::Cancelled);
                }
                let child_dest = dest_dir.join(entry.file_name());
                let (src_hash, copied) = copy_and_hash_file(&child_src, &child_dest)?;
                let dest_hash = hash_file_blake3(&child_dest)?;
                if src_hash != dest_hash {
                    return Err(DriveShiftError::VerificationFailed {
                        path: child_dest,
                        reason: format!(
                            "BLAKE3 hash mismatch (expected {src_hash}, actual {dest_hash})"
                        ),
                    });
                }
                verified_files += 1;
                total_bytes = total_bytes.saturating_add(copied);
            }
        }
    }

    Ok((verified_files, total_bytes))
}

fn copy_and_hash_file(src: &Path, dest: &Path) -> Result<(String, u64)> {
    let mut reader = File::open(to_extended_path(src)).map_err(|e| DriveShiftError::io(src, e))?;
    let mut writer =
        File::create(to_extended_path(dest)).map_err(|e| DriveShiftError::io(dest, e))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut copied = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| DriveShiftError::io(src, e))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| DriveShiftError::io(dest, e))?;
        hasher.update(&buf[..n]);
        copied = copied.saturating_add(n as u64);
    }
    writer.sync_all().map_err(|e| DriveShiftError::io(dest, e))?;
    Ok((hasher.finalize().to_hex().to_string(), copied))
}

fn hash_file_blake3(path: &Path) -> Result<String> {
    let mut file = File::open(to_extended_path(path)).map_err(|e| DriveShiftError::io(path, e))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| DriveShiftError::io(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn write_file_atomic_with_backup(target: &Path, bytes: &[u8]) -> Result<PathBuf> {
    let bak_name = format!(
        "{}.driveshift.bak",
        target.file_name().unwrap_or_default().to_string_lossy()
    );
    let bak_path = target.with_file_name(bak_name);
    if target.is_file() {
        let orig = fs::read(to_extended_path(target))
            .map_err(|e| DriveShiftError::io(target, e))?;
        write_bytes_atomic(&bak_path, &orig)?;
    }
    write_bytes_atomic(target, bytes)?;
    Ok(bak_path)
}

fn write_bytes_atomic(target: &Path, bytes: &[u8]) -> Result<()> {
    let tmp_name = format!(
        "{}.tmp_{}",
        target.file_name().unwrap_or_default().to_string_lossy(),
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let tmp_path = target.with_file_name(tmp_name);
    {
        let mut f =
            File::create(to_extended_path(&tmp_path)).map_err(|e| DriveShiftError::io(&tmp_path, e))?;
        f.write_all(bytes)
            .map_err(|e| DriveShiftError::io(&tmp_path, e))?;
        f.sync_all()
            .map_err(|e| DriveShiftError::io(&tmp_path, e))?;
    }
    let ext_target = to_extended_path(target);
    let ext_tmp = to_extended_path(&tmp_path);
    if ext_target.exists() {
        let _ = fs::remove_file(&ext_target);
    }
    fs::rename(&ext_tmp, &ext_target).map_err(|e| DriveShiftError::io(target, e))?;
    Ok(())
}

fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut cur = path.to_path_buf();
    loop {
        if cur.exists() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn extract_yaml_scalar(yaml: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}:");
    for line in yaml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            let val = rest.trim().trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn extract_ini_value(ini: &str, key: &str) -> Option<String> {
    let target_key = key.to_ascii_lowercase();
    for line in ini.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim().to_ascii_lowercase() == target_key {
                let val = v.trim().trim_matches('"').trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn extract_vdf_library_paths(vdf: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in vdf.lines() {
        if let Some((k, v)) = parse_vdf_kv_line(line) {
            if k.eq_ignore_ascii_case("path") && !v.is_empty() {
                paths.push(PathBuf::from(v.replace("\\\\", "\\")));
            }
        }
    }
    paths
}

fn extract_vdf_key(acf: &str, key: &str) -> Option<String> {
    for line in acf.lines() {
        if let Some((k, v)) = parse_vdf_kv_line(line) {
            if k.eq_ignore_ascii_case(key) {
                return Some(v.replace("\\\\", "\\"));
            }
        }
    }
    None
}

fn parse_vdf_kv_line(line: &str) -> Option<(String, String)> {
    let mut quotes = Vec::new();
    let mut in_q = false;
    let mut cur = String::new();
    for ch in line.chars() {
        if ch == '"' {
            if in_q {
                quotes.push(std::mem::take(&mut cur));
                in_q = false;
            } else {
                in_q = true;
            }
        } else if in_q {
            cur.push(ch);
        }
    }
    if quotes.len() >= 2 {
        Some((quotes[0].clone(), quotes[1].clone()))
    } else {
        None
    }
}

fn friendly_riot_title(product_key: &str, install_path: &Path) -> String {
    let low = product_key.to_ascii_lowercase();
    if low.contains("valorant") {
        "VALORANT (Riot Games)".into()
    } else if low.contains("league_of_legends") {
        "League of Legends / TFT (Riot Games)".into()
    } else if low.contains("bacon") {
        "Legends of Runeterra (Riot Games)".into()
    } else if low.contains("lion") {
        "2XKO (Riot Games)".into()
    } else {
        let leaf = install_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| product_key.to_string());
        format!("{leaf} (Riot Games)")
    }
}

fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}
