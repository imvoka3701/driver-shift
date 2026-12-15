//! Smart App & Ecosystem Presets discovery engine (`asInvoker`, 100% offline).
//!
//! Discovers high-impact Windows storage consumers across:
//! - Local AI Models (Ollama, LM Studio, HuggingFace, ComfyUI)
//! - Game Launchers (Steam VDF/ACF, Epic Games `LauncherInstalled.dat`, Riot Games)
//! - WSL2 & Docker Desktop virtual disks (`HKCU\...\Lxss`)
//! - Apple iPhone / iPad Local Backups (`Apple Computer\MobileSync\Backup`)
//! - Creative & Video Editing Caches (Adobe, CapCut, DaVinci Resolve, Blender)
//! - Developer Toolchains & Caches (Android SDK/AVD, Gradle, Maven, Cargo, npm, pnpm, NuGet, pip, uv)
//! - Messaging & Productivity Apps (Zalo, Telegram, Discord, GitHub Desktop)
//! - Windows Known Folders (Downloads, Documents, Videos, Pictures)

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::Result;
use crate::models::MoveMode;
use crate::scanner::calculate_path_size;
use crate::win_api::extended_path::{normalize_for_compare, strip_extended_prefix};
use crate::win_api::junction::{get_junction_target, is_junction};
use crate::win_api::known_folder::{
    detect_known_folder, get_known_folder_path, guid_from_str, is_under_onedrive,
};
use crate::win_api::registry::{enum_hkcu_subkeys, read_hkcu_string};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PresetCategory {
    AiModels,
    Games,
    WslDocker,
    MobileBackup,
    Creative,
    Developer,
    Messaging,
    KnownFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PresetSafety {
    Recommended,
    Safe,
    Caution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedPreset {
    pub id: String,
    pub name: String,
    pub category: PresetCategory,
    pub path: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub recommended_mode: MoveMode,
    pub safety: PresetSafety,
    pub already_relocated: bool,
    pub junction_target: Option<String>,
    pub drive_letter: String,
    pub description_vi: String,
    pub description_en: String,
    pub advisory_vi: Option<String>,
    pub advisory_en: Option<String>,
}

#[derive(Debug, Clone)]
struct CandidateSeed {
    id: String,
    name: String,
    category: PresetCategory,
    path: PathBuf,
    recommended_mode: MoveMode,
    safety: PresetSafety,
    description_vi: String,
    description_en: String,
    advisory_vi: Option<String>,
    advisory_en: Option<String>,
}

/// Discovers real installed app ecosystems and heavy caches on the local Windows machine.
/// Skips tiny/empty directories below `min_size_bytes` unless already relocated, and computes
/// exact folder sizes in parallel using Win32 `FindFirstFileExW`.
pub fn discover_presets(
    db: Option<&Database>,
    min_size_bytes: u64,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<DetectedPreset>> {
    let mut seeds = Vec::new();
    collect_ai_model_seeds(&mut seeds);
    collect_game_launcher_seeds(&mut seeds);
    collect_wsl_docker_seeds(&mut seeds);
    collect_mobile_backup_seeds(&mut seeds);
    collect_creative_seeds(&mut seeds);
    collect_developer_seeds(&mut seeds);
    collect_messaging_seeds(&mut seeds);
    collect_known_folder_seeds(&mut seeds);

    // Track already-relocated canonical paths from Vault DB (path -> (target_path, recorded_size_bytes)).
    let relocated_map: HashMap<String, (String, u64)> = db
        .and_then(|d| d.list_relocated_items().ok())
        .unwrap_or_default()
        .into_iter()
        .map(|item| {
            (
                normalize_for_compare(Path::new(&item.original_path)),
                (item.current_target_path, item.size_bytes),
            )
        })
        .collect();

    // Deduplicate candidate seeds by canonical path and keep only existing entries.
    let mut seen_paths = HashSet::new();
    let mut unique_seeds = Vec::new();
    for seed in seeds {
        let clean = strip_extended_prefix(&seed.path);
        if !clean.exists() {
            continue;
        }
        // Skip OneDrive cloud placeholders to prevent accidental hydration.
        if is_under_onedrive(&clean) {
            continue;
        }
        if matches!(
            inspect_reparse_point(&clean),
            Ok(ReparseKind::CloudPlaceholder(_))
        ) {
            continue;
        }
        let norm = normalize_for_compare(&clean);
        if seen_paths.insert(norm) {
            unique_seeds.push(CandidateSeed {
                path: clean,
                ..seed
            });
        }
    }

    // Parallel Win32 size calculation.
    let mut detected: Vec<DetectedPreset> = unique_seeds
        .into_par_iter()
        .filter_map(|seed| {
            let norm = normalize_for_compare(&seed.path);
            let junction_flag = is_junction(&seed.path);
            let db_record = relocated_map.get(&norm);
            let already_relocated = junction_flag || db_record.is_some();

            let junction_target = if junction_flag {
                get_junction_target(&seed.path)
                    .ok()
                    .map(|p| strip_extended_prefix(&p).to_string_lossy().into_owned())
                    .or_else(|| db_record.map(|(tgt, _)| tgt.clone()))
            } else {
                db_record.map(|(tgt, _)| tgt.clone())
            };

            // If already relocated, reuse DB size (0 extra I/O) instead of re-walking the target drive.
            let (size_bytes, file_count) = if already_relocated {
                (db_record.map(|(_, sz)| *sz).unwrap_or(0), 0u64)
            } else {
                match calculate_path_size(&seed.path, cancel) {
                    Ok(calc) => (calc.size_bytes, calc.file_count),
                    Err(_) => return None,
                }
            };

            if !already_relocated && size_bytes < min_size_bytes {
                return None;
            }

            let drive_letter = seed
                .path
                .to_string_lossy()
                .chars()
                .next()
                .map(|c| format!("{}:", c.to_ascii_uppercase()))
                .unwrap_or_else(|| "C:".to_string());

            // Check if this path is actually a Windows Known Folder (e.g. Downloads).
            let mode = if detect_known_folder(&seed.path).is_some() {
                MoveMode::KnownFolder
            } else {
                seed.recommended_mode
            };

            Some(DetectedPreset {
                id: seed.id,
                name: seed.name,
                category: seed.category,
                path: seed.path.to_string_lossy().into_owned(),
                size_bytes,
                file_count,
                recommended_mode: mode,
                safety: seed.safety,
                already_relocated,
                junction_target,
                drive_letter,
                description_vi: seed.description_vi,
                description_en: seed.description_en,
                advisory_vi: seed.advisory_vi,
                advisory_en: seed.advisory_en,
            })
        })
        .collect();

    // Sort: non-relocated largest first, then already-relocated at bottom.
    detected.sort_by(|a, b| {
        a.already_relocated
            .cmp(&b.already_relocated)
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(detected)
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn collect_ai_model_seeds(out: &mut Vec<CandidateSeed>) {
    let user = env_path("USERPROFILE");
    if let Some(ollama_dir) = env_path("OLLAMA_MODELS")
        .or_else(|| user.as_ref().map(|u| u.join(".ollama").join("models")))
    {
        out.push(CandidateSeed {
            id: "ai-ollama".into(),
            name: "Ollama Local Models".into(),
            category: PresetCategory::AiModels,
            path: ollama_dir,
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Recommended,
            description_vi: "Kho mô hình LLM cục bộ của Ollama (thường chiếm 10–100+ GB).".into(),
            description_en: "Local LLM model weights stored by Ollama (often 10–100+ GB).".into(),
            advisory_vi: Some("Đóng Ollama dưới khay hệ thống trước khi chuyển.".into()),
            advisory_en: Some("Quit Ollama from the system tray before relocating.".into()),
        });
    }

    if let Some(hf_dir) = env_path("HF_HOME")
        .or_else(|| user.as_ref().map(|u| u.join(".cache").join("huggingface")))
    {
        out.push(CandidateSeed {
            id: "ai-huggingface".into(),
            name: "HuggingFace Hub Cache".into(),
            category: PresetCategory::AiModels,
            path: hf_dir,
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Recommended,
            description_vi: "Bộ đệm trọng số mô hình AI tải từ HuggingFace Hub.".into(),
            description_en: "Downloaded AI model weights & tokenizers cached by HuggingFace.".into(),
            advisory_vi: None,
            advisory_en: None,
        });
    }

    if let Some(ref u) = user {
        for (id, name, rel) in [
            ("ai-lmstudio-cache", "LM Studio Models", PathBuf::from(".cache").join("lm-studio")),
            ("ai-lmstudio-home", "LM Studio Data", PathBuf::from(".lmstudio")),
            ("ai-torch", "PyTorch Hub Cache", PathBuf::from(".cache").join("torch")),
        ] {
            out.push(CandidateSeed {
                id: id.into(),
                name: name.into(),
                category: PresetCategory::AiModels,
                path: u.join(rel),
                recommended_mode: MoveMode::Junction,
                safety: PresetSafety::Recommended,
                description_vi: "Trọng số mô hình AI / Deep Learning chạy cục bộ.".into(),
                description_en: "Local AI / Deep Learning model storage.".into(),
                advisory_vi: None,
                advisory_en: None,
            });
        }
    }
}

fn collect_game_launcher_seeds(out: &mut Vec<CandidateSeed>) {
    // 1. Steam via HKCU\Software\Valve\Steam\SteamPath + default C:\Program Files (x86)\Steam
    let mut steam_roots = Vec::new();
    if let Some(reg_path) = read_hkcu_string(r"Software\Valve\Steam", Some("SteamPath")) {
        steam_roots.push(PathBuf::from(reg_path.replace('/', "\\")));
    }
    steam_roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));

    let mut visited_libs = HashSet::new();
    for steam_root in steam_roots {
        let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
        let mut libs = vec![steam_root.clone()];
        if let Ok(content) = std::fs::read_to_string(&vdf_path) {
            libs.extend(parse_steam_library_folders_vdf(&content));
        }

        for lib in libs {
            let steamapps = lib.join("steamapps");
            let norm = normalize_for_compare(&steamapps);
            if !visited_libs.insert(norm) || !steamapps.is_dir() {
                continue;
            }
            // Discover individual installed games via appmanifest_*.acf
            if let Ok(entries) = std::fs::read_dir(&steamapps) {
                for entry in entries.flatten() {
                    let fname = entry.file_name().to_string_lossy().into_owned();
                    if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                        if let Ok(acf_text) = std::fs::read_to_string(entry.path()) {
                            if let Some((app_id, game_name, install_dir)) =
                                parse_steam_appmanifest_acf(&acf_text)
                            {
                                let game_path = steamapps.join("common").join(&install_dir);
                                if game_path.is_dir() {
                                    out.push(CandidateSeed {
                                        id: format!("steam-{app_id}"),
                                        name: format!("{game_name} (Steam)"),
                                        category: PresetCategory::Games,
                                        path: game_path,
                                        recommended_mode: MoveMode::Junction,
                                        safety: PresetSafety::Safe,
                                        description_vi: "Thư mục cài đặt game Steam — giữ nguyên save & bản cập nhật.".into(),
                                        description_en: "Steam game install folder — preserves saves and updates.".into(),
                                        advisory_vi: Some("Đóng Steam trước khi chuyển để tránh khóa tệp.".into()),
                                        advisory_en: Some("Exit Steam before moving to avoid file locks.".into()),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Epic Games via %PROGRAMDATA%\Epic\UnrealEngineLauncher\LauncherInstalled.dat
    if let Some(prog_data) = env_path("PROGRAMDATA") {
        let epic_dat = prog_data
            .join("Epic")
            .join("UnrealEngineLauncher")
            .join("LauncherInstalled.dat");
        if let Ok(content) = std::fs::read_to_string(&epic_dat) {
            for (app_name, install_loc) in parse_epic_launcher_installed_json(&content) {
                out.push(CandidateSeed {
                    id: format!("epic-{}", app_name.to_lowercase()),
                    name: format!("{app_name} (Epic Games)"),
                    category: PresetCategory::Games,
                    path: install_loc,
                    recommended_mode: MoveMode::Junction,
                    safety: PresetSafety::Safe,
                    description_vi: "Game cài đặt từ Epic Games Launcher.".into(),
                    description_en: "Game installed via Epic Games Launcher.".into(),
                    advisory_vi: Some("Đóng Epic Games Launcher trước khi chuyển.".into()),
                    advisory_en: Some("Exit Epic Games Launcher before moving.".into()),
                });
            }
        }
    }

    // 3. Riot Games default root
    let riot_root = PathBuf::from(r"C:\Riot Games");
    if riot_root.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&riot_root) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.eq_ignore_ascii_case("Riot Client") {
                        continue;
                    }
                    out.push(CandidateSeed {
                        id: format!("riot-{}", name.to_lowercase().replace(' ', "-")),
                        name: format!("{name} (Riot Games)"),
                        category: PresetCategory::Games,
                        path: entry.path(),
                        recommended_mode: MoveMode::Junction,
                        safety: PresetSafety::Caution,
                        description_vi: "Thư mục game Riot Games.".into(),
                        description_en: "Riot Games title directory.".into(),
                        advisory_vi: Some("Đóng Riot Client và game hoàn toàn trước khi chuyển.".into()),
                        advisory_en: Some("Close Riot Client and the game before relocating.".into()),
                    });
                }
            }
        }
    }
}

fn collect_wsl_docker_seeds(out: &mut Vec<CandidateSeed>) {
    // Enumerate HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss\{GUID}
    let lxss_base = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    for sub in enum_hkcu_subkeys(lxss_base) {
        let key_path = format!(r"{lxss_base}\{sub}");
        let Some(distro_name) = read_hkcu_string(&key_path, Some("DistributionName")) else {
            continue;
        };
        let Some(raw_base) = read_hkcu_string(&key_path, Some("BasePath")) else {
            continue;
        };
        let base_path = strip_extended_prefix(Path::new(&raw_base));
        if !base_path.exists() {
            continue;
        }
        out.push(CandidateSeed {
            id: format!("wsl-{}", distro_name.to_lowercase().replace(' ', "-")),
            name: format!("WSL2: {distro_name}"),
            category: PresetCategory::WslDocker,
            path: base_path,
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Caution,
            description_vi: "Ổ đĩa ảo ext4.vhdx của WSL2 / Docker Desktop (thường 20–100+ GB).".into(),
            description_en: "WSL2 / Docker Desktop virtual disk ext4.vhdx (typically 20–100+ GB).".into(),
            advisory_vi: Some("Bắt buộc chạy lệnh `wsl --shutdown` và tắt Docker Desktop trước khi chuyển.".into()),
            advisory_en: Some("Run `wsl --shutdown` and quit Docker Desktop before relocating.".into()),
        });
    }

    if let Some(local) = env_path("LOCALAPPDATA") {
        let docker_wsl = local.join("Docker").join("wsl");
        if docker_wsl.is_dir() {
            out.push(CandidateSeed {
                id: "docker-desktop-wsl".into(),
                name: "Docker Desktop Disk Data".into(),
                category: PresetCategory::WslDocker,
                path: docker_wsl,
                recommended_mode: MoveMode::Junction,
                safety: PresetSafety::Caution,
                description_vi: "Dữ liệu container & image Docker Desktop trên Windows.".into(),
                description_en: "Docker Desktop container and image disk storage.".into(),
                advisory_vi: Some("Thoát hoàn toàn Docker Desktop và chạy `wsl --shutdown` trước khi chuyển.".into()),
                advisory_en: Some("Quit Docker Desktop and run `wsl --shutdown` before moving.".into()),
            });
        }
    }
}

fn collect_mobile_backup_seeds(out: &mut Vec<CandidateSeed>) {
    if let Some(roaming) = env_path("APPDATA") {
        out.push(CandidateSeed {
            id: "apple-backup-itunes".into(),
            name: "iPhone / iPad Backup (iTunes)".into(),
            category: PresetCategory::MobileBackup,
            path: roaming
                .join("Apple Computer")
                .join("MobileSync")
                .join("Backup"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Recommended,
            description_vi: "Bản sao lưu iPhone/iPad cục bộ từ iTunes — thường chiếm 30–150 GB trên ổ C:.".into(),
            description_en: "Local iPhone/iPad backups created by iTunes (often 30–150 GB on C:).".into(),
            advisory_vi: Some("Đóng iTunes / Apple Devices trước khi chuyển.".into()),
            advisory_en: Some("Close iTunes / Apple Devices before moving.".into()),
        });
    }
    if let Some(user) = env_path("USERPROFILE") {
        out.push(CandidateSeed {
            id: "apple-backup-store".into(),
            name: "iPhone / iPad Backup (Apple Devices)".into(),
            category: PresetCategory::MobileBackup,
            path: user.join("Apple").join("MobileSync").join("Backup"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Recommended,
            description_vi: "Bản sao lưu iPhone/iPad từ ứng dụng Apple Devices (Microsoft Store).".into(),
            description_en: "Local iPhone/iPad backups from the Microsoft Store Apple Devices app.".into(),
            advisory_vi: Some("Đóng ứng dụng Apple Devices trước khi chuyển.".into()),
            advisory_en: Some("Close Apple Devices before moving.".into()),
        });
    }
}

fn collect_creative_seeds(out: &mut Vec<CandidateSeed>) {
    if let Some(roaming) = env_path("APPDATA") {
        out.push(CandidateSeed {
            id: "creative-adobe-cache".into(),
            name: "Adobe Media Cache Files".into(),
            category: PresetCategory::Creative,
            path: roaming
                .join("Adobe")
                .join("Common")
                .join("Media Cache Files"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Recommended,
            description_vi: "Bộ nhớ đệm video của Premiere Pro / After Effects / Media Encoder.".into(),
            description_en: "Video media cache for Premiere Pro, After Effects, and Media Encoder.".into(),
            advisory_vi: None,
            advisory_en: None,
        });
        out.push(CandidateSeed {
            id: "creative-blender".into(),
            name: "Blender Assets & Config".into(),
            category: PresetCategory::Creative,
            path: roaming.join("Blender Foundation"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Safe,
            description_vi: "Tài nguyên, addon và cấu hình Blender 3D.".into(),
            description_en: "Blender 3D addons, assets, and user configuration.".into(),
            advisory_vi: None,
            advisory_en: None,
        });
    }

    if let Some(local) = env_path("LOCALAPPDATA") {
        out.push(CandidateSeed {
            id: "creative-capcut".into(),
            name: "CapCut Desktop & Drafts".into(),
            category: PresetCategory::Creative,
            path: local.join("CapCut"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Recommended,
            description_vi: "Ứng dụng, hiệu ứng và bản nháp dựng video CapCut (bảo toàn NTFS Sparse).".into(),
            description_en: "CapCut desktop app, effects, and video drafts (preserves NTFS Sparse).".into(),
            advisory_vi: Some("Đóng CapCut trước khi chuyển.".into()),
            advisory_en: Some("Close CapCut before moving.".into()),
        });
    }
}

fn collect_developer_seeds(out: &mut Vec<CandidateSeed>) {
    let user = env_path("USERPROFILE");
    let local = env_path("LOCALAPPDATA");

    if let Some(ref u) = user {
        let user_dev_items = [
            (
                "dev-gradle",
                "Gradle Cache (.gradle)",
                u.join(".gradle"),
                "Kho thư viện và daemon build Android/Java Gradle.",
                "Android/Java Gradle dependency caches and wrapper distributions.",
            ),
            (
                "dev-android-avd",
                "Android Emulator AVDs (.android)",
                u.join(".android"),
                "Ảnh máy ảo Android Emulator (thường 5–30 GB, có tệp sparse).",
                "Android Emulator virtual device images (typically 5–30 GB, sparse-safe).",
            ),
            (
                "dev-maven",
                "Maven Repository (.m2)",
                u.join(".m2"),
                "Kho gói phụ thuộc Java Maven.",
                "Local Java Maven artifact repository.",
            ),
            (
                "dev-cargo",
                "Rust Cargo Cache (.cargo)",
                u.join(".cargo"),
                "Kho crate và công cụ biên dịch Rust Cargo.",
                "Rust Cargo crate registry and installed binaries.",
            ),
            (
                "dev-nuget",
                "NuGet Packages (.nuget)",
                u.join(".nuget").join("packages"),
                "Gói thư viện .NET / C# NuGet cục bộ.",
                "Local .NET / C# NuGet package cache.",
            ),
        ];

        for (id, name, path, desc_vi, desc_en) in user_dev_items {
            out.push(CandidateSeed {
                id: id.into(),
                name: name.into(),
                category: PresetCategory::Developer,
                path,
                recommended_mode: MoveMode::Junction,
                safety: PresetSafety::Recommended,
                description_vi: desc_vi.into(),
                description_en: desc_en.into(),
                advisory_vi: None,
                advisory_en: None,
            });
        }
    }

    if let Some(ref l) = local {
        let local_dev_items = [
            (
                "dev-android-sdk",
                "Android SDK",
                l.join("Android").join("Sdk"),
                "Bộ công cụ phát triển và system images Android SDK (10–40 GB).",
                "Android SDK platforms, build tools, and system images (10–40 GB).",
            ),
            (
                "dev-npm-cache",
                "npm Cache",
                l.join("npm-cache"),
                "Bộ đệm gói JavaScript/Node.js npm.",
                "Node.js npm package cache.",
            ),
            (
                "dev-pnpm-store",
                "pnpm Global Store",
                l.join("pnpm").join("store"),
                "Kho lưu trữ gói dùng chung của pnpm.",
                "Global content-addressable store for pnpm.",
            ),
            (
                "dev-pip-cache",
                "Python pip Cache",
                l.join("pip").join("Cache"),
                "Bộ đệm gói Python wheel/pip.",
                "Python pip wheel and HTTP package cache.",
            ),
            (
                "dev-uv-cache",
                "Python uv Cache",
                l.join("uv").join("cache"),
                "Bộ đệm siêu tốc của trình quản lý Python uv.",
                "uv Python package manager cache.",
            ),
            (
                "dev-github-desktop",
                "GitHub Desktop",
                l.join("GitHubDesktop"),
                "Ứng dụng GitHub Desktop cài đặt ở LocalAppData.",
                "GitHub Desktop application files in LocalAppData.",
            ),
        ];

        for (id, name, path, desc_vi, desc_en) in local_dev_items {
            out.push(CandidateSeed {
                id: id.into(),
                name: name.into(),
                category: PresetCategory::Developer,
                path,
                recommended_mode: MoveMode::Junction,
                safety: PresetSafety::Recommended,
                description_vi: desc_vi.into(),
                description_en: desc_en.into(),
                advisory_vi: None,
                advisory_en: None,
            });
        }
    }
}

fn collect_messaging_seeds(out: &mut Vec<CandidateSeed>) {
    if let Some(local) = env_path("LOCALAPPDATA") {
        out.push(CandidateSeed {
            id: "msg-zalo-prog".into(),
            name: "Zalo Desktop (App)".into(),
            category: PresetCategory::Messaging,
            path: local.join("Programs").join("Zalo"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Recommended,
            description_vi: "Tệp chương trình Zalo Desktop cài tại AppData\\Local\\Programs.".into(),
            description_en: "Zalo Desktop application binaries in LocalAppData.".into(),
            advisory_vi: Some("Thoát Zalo ở khay hệ thống trước khi chuyển.".into()),
            advisory_en: Some("Quit Zalo from the system tray before moving.".into()),
        });
        out.push(CandidateSeed {
            id: "msg-zalo-data".into(),
            name: "Zalo PC Chat Media".into(),
            category: PresetCategory::Messaging,
            path: local.join("ZaloPC"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Safe,
            description_vi: "Dữ liệu ảnh, video và tệp đính kèm lưu cục bộ của Zalo PC.".into(),
            description_en: "Local images, videos, and attachments cached by Zalo PC.".into(),
            advisory_vi: Some("Thoát hoàn toàn Zalo trước khi chuyển.".into()),
            advisory_en: Some("Fully quit Zalo before relocating.".into()),
        });
    }
    if let Some(roaming) = env_path("APPDATA") {
        out.push(CandidateSeed {
            id: "msg-telegram".into(),
            name: "Telegram Desktop Data".into(),
            category: PresetCategory::Messaging,
            path: roaming.join("Telegram Desktop"),
            recommended_mode: MoveMode::Junction,
            safety: PresetSafety::Safe,
            description_vi: "Bộ đệm media và dữ liệu của Telegram Desktop.".into(),
            description_en: "Telegram Desktop media cache and local data.".into(),
            advisory_vi: Some("Thoát Telegram hoàn toàn trước khi chuyển.".into()),
            advisory_en: Some("Quit Telegram Desktop before relocating.".into()),
        });
    }
}

fn collect_known_folder_seeds(out: &mut Vec<CandidateSeed>) {
    for (guid_str, id, name, desc_vi, desc_en) in [
        (
            "374DE290-123F-4565-9164-39C4925E467B",
            "kf-downloads",
            "Downloads (Tệp tải xuống)",
            "Chuyển chuẩn bằng Windows Known Folder API — trình duyệt tự lưu sang ổ mới.",
            "Relocated natively via Windows Known Folder API — browsers save to the new drive automatically.",
        ),
        (
            "18989B1D-99B5-455B-841C-AB7C74E4DDFC",
            "kf-videos",
            "Videos",
            "Thư mục video cá nhân — chuyển chuẩn bằng Windows Known Folder API.",
            "Personal Videos library — relocated via Windows Known Folder API.",
        ),
        (
            "FDD39AD0-238F-46AF-ADB4-6C85480369C7",
            "kf-documents",
            "Documents (Tài liệu)",
            "Thư mục tài liệu cá nhân (tự bỏ qua nếu đang bật OneDrive KFM).",
            "Personal Documents library (automatically guarded if OneDrive KFM is active).",
        ),
        (
            "33E28130-4E1E-4676-835A-98395C3BC3BB",
            "kf-pictures",
            "Pictures (Hình ảnh)",
            "Thư mục hình ảnh cá nhân — chuyển chuẩn bằng Windows Known Folder API.",
            "Personal Pictures library — relocated via Windows Known Folder API.",
        ),
    ] {
        if let Some(guid) = guid_from_str(guid_str) {
            if let Ok(path) = get_known_folder_path(&guid) {
                out.push(CandidateSeed {
                    id: id.into(),
                    name: name.into(),
                    category: PresetCategory::KnownFolder,
                    path,
                    recommended_mode: MoveMode::KnownFolder,
                    safety: PresetSafety::Recommended,
                    description_vi: desc_vi.into(),
                    description_en: desc_en.into(),
                    advisory_vi: None,
                    advisory_en: None,
                });
            }
        }
    }
}

/// Parses Valve's `libraryfolders.vdf` format to extract all `"path"` entries.
pub fn parse_steam_library_folders_vdf(content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in content.lines() {
        if let Some((key, val)) = parse_vdf_kv(line) {
            if key.eq_ignore_ascii_case("path") && !val.is_empty() {
                paths.push(PathBuf::from(val.replace("\\\\", "\\")));
            }
        }
    }
    paths
}

/// Parses a Steam `appmanifest_<id>.acf` file and returns `(appid, name, installdir)`.
pub fn parse_steam_appmanifest_acf(content: &str) -> Option<(String, String, String)> {
    let mut app_id = None;
    let mut name = None;
    let mut install_dir = None;
    for line in content.lines() {
        if let Some((key, val)) = parse_vdf_kv(line) {
            match key.to_ascii_lowercase().as_str() {
                "appid" => app_id = Some(val),
                "name" => name = Some(val),
                "installdir" => install_dir = Some(val),
                _ => {}
            }
        }
    }
    match (app_id, name, install_dir) {
        (Some(a), Some(n), Some(d)) if !d.is_empty() => Some((a, n, d)),
        _ => None,
    }
}

fn parse_vdf_kv(line: &str) -> Option<(String, String)> {
    let mut parts = Vec::new();
    let mut in_quotes = false;
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && in_quotes {
            if let Some(next) = chars.next() {
                current.push('\\');
                current.push(next);
            }
            continue;
        }
        if c == '"' {
            if in_quotes {
                parts.push(std::mem::take(&mut current));
                in_quotes = false;
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            current.push(c);
        }
    }
    if parts.len() >= 2 {
        Some((parts[0].clone(), parts[1].clone()))
    } else {
        None
    }
}

#[derive(Deserialize)]
struct EpicInstalledFile {
    #[serde(rename = "InstallationList", default)]
    installation_list: Vec<EpicInstallEntry>,
}

#[derive(Deserialize)]
struct EpicInstallEntry {
    #[serde(rename = "AppName", default)]
    app_name: String,
    #[serde(rename = "InstallLocation", default)]
    install_location: String,
}

/// Parses Epic Games' `LauncherInstalled.dat` JSON into `(AppName, InstallLocation)`.
pub fn parse_epic_launcher_installed_json(content: &str) -> Vec<(String, PathBuf)> {
    let Ok(parsed) = serde_json::from_str::<EpicInstalledFile>(content) else {
        return Vec::new();
    };
    parsed
        .installation_list
        .into_iter()
        .filter(|e| !e.app_name.is_empty() && !e.install_location.is_empty())
        .map(|e| (e.app_name, PathBuf::from(e.install_location)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_vdf_and_acf_accurately() {
        let vdf = r#"
        "libraryfolders"
        {
            "0"
            {
                "path"      "C:\\Program Files (x86)\\Steam"
            }
            "1"
            {
                "path"      "D:\\SteamLibrary"
            }
        }
        "#;
        let libs = parse_steam_library_folders_vdf(vdf);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[0], PathBuf::from(r"C:\Program Files (x86)\Steam"));
        assert_eq!(libs[1], PathBuf::from(r"D:\SteamLibrary"));

        let acf = r#"
        "AppState"
        {
            "appid"         "1091500"
            "name"          "Cyberpunk 2077"
            "installdir"    "Cyberpunk 2077"
        }
        "#;
        let parsed = parse_steam_appmanifest_acf(acf).expect("acf parsed");
        assert_eq!(parsed.0, "1091500");
        assert_eq!(parsed.1, "Cyberpunk 2077");
        assert_eq!(parsed.2, "Cyberpunk 2077");
    }

    #[test]
    fn parses_epic_launcher_installed_json() {
        let json = r#"{
            "InstallationList": [
                { "AppName": "Fortnite", "InstallLocation": "C:\\Program Files\\Epic Games\\Fortnite" },
                { "AppName": "RocketLeague", "InstallLocation": "D:\\Games\\RocketLeague" }
            ]
        }"#;
        let items = parse_epic_launcher_installed_json(json);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, "Fortnite");
        assert_eq!(items[1].1, PathBuf::from(r"D:\Games\RocketLeague"));
    }
}
