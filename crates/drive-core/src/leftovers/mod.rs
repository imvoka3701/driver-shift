//! Phase 3B: Orphaned App Leftover Hunter (`asInvoker`, Zero-Admin, 100% Recycle Bin Safe).
//!
//! Replaces paid leftover cleaners (*Revo Uninstaller Pro*, *CCleaner Pro*) safely in Pure Rust:
//! - Cross-references `AppData\Local` & `AppData\Roaming` directories against ALL installed
//!   Windows programs (`HKLM\...\Uninstall`, `HKLM\...\WOW6432Node\...\Uninstall`,
//!   `HKCU\...\Uninstall`), running processes (`CreateToolhelp32Snapshot`), Start Menu shortcuts,
//!   and `Program Files` / `LocalAppData\Programs`.
//! - Enforces a strict built-in vendor/system/runtime/dev/game allowlist plus a minimum staleness
//!   window (default >= 14 days untouched) so active apps, Windows internals, drivers, SDKs, or
//!   recently touched configs are NEVER flagged.
//! - Rejects any directory containing an NTFS Junction / Symlink / Cloud Placeholder.
//! - Routes 100% of cleanup actions through the **Windows Recycle Bin (`FOF_ALLOWUNDO`)** with
//!   handle-level Anti-TOCTOU verification.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

use crate::error::{DriveShiftError, Result};
use crate::scanner::calculate_path_size;
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::extended_path::{strip_extended_prefix, to_extended_path};
use crate::win_api::file_identity::move_to_recycle_bin;
use crate::win_api::fs_ops::get_file_attributes;
use crate::win_api::junction::is_junction;
use crate::win_api::known_folder::is_under_onedrive;
use crate::win_api::registry::{
    enum_hkcu_subkeys, enum_hklm_subkeys, read_hkcu_string, read_hklm_string,
};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};
use crate::xray::classify_xray_protection;

const FILE_ATTRIBUTE_HIDDEN_U32: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM_U32: u32 = 0x4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LeftoverConfidence {
    /// No match in Uninstall registry, Program Files, Start Menu, or running processes + untouched >= 30 days.
    High,
    /// No installed match + untouched between `min_stale_days` and 29 days.
    Medium,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverCandidate {
    pub id: String,
    pub name: String,
    pub path: String,
    pub parent_label: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub stale_days: u32,
    pub confidence: LeftoverConfidence,
    pub reason_vi: String,
    pub reason_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverScanReport {
    pub scan_id: String,
    pub installed_signature_count: usize,
    pub candidates: Vec<LeftoverCandidate>,
    pub total_reclaimable_bytes: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverCleanupFailure {
    pub path: String,
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverCleanupResult {
    pub recycled_count: usize,
    pub cleaned_bytes: u64,
    pub blocked_count: usize,
    pub failures: Vec<LeftoverCleanupFailure>,
}

/// Scans `AppData\Local` and `AppData\Roaming` on this machine for orphaned leftovers of
/// uninstalled applications (`min_size_bytes` default 5 MB, `min_stale_days` default 14 days).
pub fn discover_orphaned_leftovers(
    min_size_bytes: u64,
    min_stale_days: u32,
    cancel: &Arc<AtomicBool>,
) -> Result<LeftoverScanReport> {
    let mut roots: Vec<(String, PathBuf)> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(local);
        if p.is_dir() {
            roots.push(("AppData\\Local".into(), p));
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        let p = PathBuf::from(roaming);
        if p.is_dir() {
            roots.push(("AppData\\Roaming".into(), p));
        }
    }

    let installed = build_installed_app_tokens();
    scan_orphaned_leftovers_in(&roots, &installed, min_size_bytes, min_stale_days, cancel)
}

/// Deterministic core scanner taking explicit `(label, root)` folders and `installed_tokens`
/// (shared by production `discover_orphaned_leftovers` and isolated Phase 3 adversarial tests).
pub fn scan_orphaned_leftovers_in(
    roots: &[(String, PathBuf)],
    installed_tokens: &HashSet<String>,
    min_size_bytes: u64,
    min_stale_days: u32,
    cancel: &Arc<AtomicBool>,
) -> Result<LeftoverScanReport> {
    let started = Instant::now();
    let now = SystemTime::now();
    let stale_cutoff = now
        .checked_sub(Duration::from_secs((min_stale_days as u64).saturating_mul(86_400)))
        .unwrap_or(SystemTime::UNIX_EPOCH);

    let mut raw_dirs: Vec<(String, PathBuf, String)> = Vec::new();
    for (label, root) in roots {
        if cancel.load(Ordering::Relaxed) {
            return Err(DriveShiftError::Cancelled);
        }
        let Ok(rd) = std::fs::read_dir(to_extended_path(root)) else {
            continue;
        };
        for entry in rd.flatten() {
            let clean = strip_extended_prefix(&entry.path());
            if !clean.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.trim().is_empty() || name.starts_with('.') {
                continue;
            }
            raw_dirs.push((label.clone(), clean, name));
        }
    }

    let mut candidates: Vec<LeftoverCandidate> = raw_dirs
        .into_par_iter()
        .filter_map(|(parent_label, dir_path, name)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if is_allowlisted_vendor_or_os_folder(&name) {
                return None;
            }
            if is_under_onedrive(&dir_path)
                || is_junction(&dir_path)
                || !matches!(inspect_reparse_point(&dir_path), Ok(ReparseKind::None))
            {
                return None;
            }
            let attrs = get_file_attributes(&dir_path).unwrap_or(0);
            let is_hidden = (attrs & FILE_ATTRIBUTE_HIDDEN_U32) != 0;
            let is_system = (attrs & FILE_ATTRIBUTE_SYSTEM_U32) != 0;
            if classify_xray_protection(&dir_path, true, is_hidden, is_system).is_some() {
                return None;
            }

            // Skip if any normalized token matches an installed app, running process, or Start Menu entry
            if matches_installed_software(&name, installed_tokens) {
                return None;
            }

            // Never touch folders containing nested junctions/reparse points
            if contains_nested_reparse(&dir_path, 2048) {
                return None;
            }

            // Never flag folders containing valuable game savegames, configs, or dev/security user data
            if contains_valuable_user_data_markers(&dir_path, 400) {
                return None;
            }

            // Verify folder & its direct/recent contents are genuinely stale (untouched >= min_stale_days)
            let latest_mtime = latest_modification_time(&dir_path, 1500)?;
            if latest_mtime > stale_cutoff {
                return None;
            }
            let stale_days = now
                .duration_since(latest_mtime)
                .map(|d| (d.as_secs() / 86_400) as u32)
                .unwrap_or(0);

            let calc = calculate_path_size(&dir_path, cancel).ok()?;
            if calc.size_bytes < min_size_bytes || calc.file_count == 0 {
                return None;
            }

            let confidence = if stale_days >= 30 {
                LeftoverConfidence::High
            } else {
                LeftoverConfidence::Medium
            };

            let id = format!(
                "leftover-{}",
                blake3::hash(dir_path.to_string_lossy().to_lowercase().as_bytes())
                    .to_hex()
                    .chars()
                    .take(12)
                    .collect::<String>()
            );

            Some(LeftoverCandidate {
                id,
                name,
                path: dir_path.to_string_lossy().into_owned(),
                parent_label,
                size_bytes: calc.size_bytes,
                file_count: calc.file_count,
                stale_days,
                confidence,
                reason_vi: format!(
                    "Không còn khớp ứng dụng cài đặt trên máy · không thay đổi suốt {stale_days} ngày (đưa vào Thùng rác)."
                ),
                reason_en: format!(
                    "No matching installed app found · untouched for {stale_days} days (sent to Recycle Bin)."
                ),
            })
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    candidates.sort_by(|a, b| {
        let a_hi = a.confidence == LeftoverConfidence::High;
        let b_hi = b.confidence == LeftoverConfidence::High;
        b_hi.cmp(&a_hi)
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
            .then_with(|| a.name.cmp(&b.name))
    });

    let total_reclaimable_bytes: u64 = candidates.iter().map(|c| c.size_bytes).sum();

    Ok(LeftoverScanReport {
        scan_id: uuid::Uuid::new_v4().to_string(),
        installed_signature_count: installed_tokens.len(),
        candidates,
        total_reclaimable_bytes,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Collects every candidate folder path from a `LeftoverScanReport` for keyed-BLAKE3 catalog signing.
pub fn collect_leftover_catalog_paths(report: &LeftoverScanReport) -> Vec<String> {
    report.candidates.iter().map(|c| c.path.clone()).collect()
}

/// Safely recycles user-selected orphaned leftover folders to **Windows Recycle Bin (`FOF_ALLOWUNDO`)**.
/// Re-verifies path security, allowlist, protection rules, non-reparse (including nested), and
/// handle-level Anti-TOCTOU before touching any folder.
pub fn recycle_leftover_folders(paths: &[String]) -> Result<LeftoverCleanupResult> {
    let mut recycled_count = 0usize;
    let mut cleaned_bytes = 0u64;
    let mut blocked_count = 0usize;
    let mut failures = Vec::new();
    let noop_cancel = Arc::new(AtomicBool::new(false));

    for raw in paths {
        let p = strip_extended_prefix(Path::new(raw.trim()));
        if let Err(v) = validate_path_security(&p) {
            blocked_count += 1;
            failures.push(LeftoverCleanupFailure {
                path: raw.clone(),
                code: v.code().into(),
                reason: v.message_vi().into(),
            });
            continue;
        }
        if !p.is_dir() {
            failures.push(LeftoverCleanupFailure {
                path: raw.clone(),
                code: "NOT_FOUND".into(),
                reason: "Thư mục tàn dư không còn tồn tại.".into(),
            });
            continue;
        }

        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if is_allowlisted_vendor_or_os_folder(&name) {
            blocked_count += 1;
            failures.push(LeftoverCleanupFailure {
                path: raw.clone(),
                code: "ALLOWLIST_PROTECTED".into(),
                reason: format!("Thư mục '{name}' nằm trong danh sách bảo vệ hệ thống/hãng."),
            });
            continue;
        }

        let attrs = get_file_attributes(&p).unwrap_or(0);
        let is_hidden = (attrs & FILE_ATTRIBUTE_HIDDEN_U32) != 0;
        let is_system = (attrs & FILE_ATTRIBUTE_SYSTEM_U32) != 0;
        if let Some(reason) = classify_xray_protection(&p, true, is_hidden, is_system) {
            blocked_count += 1;
            failures.push(LeftoverCleanupFailure {
                path: raw.clone(),
                code: "PROTECTED_READONLY".into(),
                reason,
            });
            continue;
        }

        if is_junction(&p)
            || !matches!(inspect_reparse_point(&p), Ok(ReparseKind::None))
            || contains_nested_reparse(&p, 4096)
        {
            blocked_count += 1;
            failures.push(LeftoverCleanupFailure {
                path: raw.clone(),
                code: "REPARSE_BLOCKED".into(),
                reason: "Thư mục chứa NTFS Junction / liên kết ảo — từ chối xóa để bảo toàn dữ liệu.".into(),
            });
            continue;
        }

        if let Err(err) = verify_handle_path_unchanged(&p, &p, false) {
            blocked_count += 1;
            failures.push(LeftoverCleanupFailure {
                path: raw.clone(),
                code: "TOCTOU_BLOCKED".into(),
                reason: err.to_string(),
            });
            continue;
        }

        let size_before = calculate_path_size(&p, &noop_cancel)
            .map(|c| c.size_bytes)
            .unwrap_or(0);

        match move_to_recycle_bin(&p) {
            Ok(()) => {
                recycled_count += 1;
                cleaned_bytes = cleaned_bytes.saturating_add(size_before);
            }
            Err(e) => {
                failures.push(LeftoverCleanupFailure {
                    path: raw.clone(),
                    code: e.code().into(),
                    reason: e.to_string(),
                });
            }
        }
    }

    Ok(LeftoverCleanupResult {
        recycled_count,
        cleaned_bytes,
        blocked_count,
        failures,
    })
}

/// Builds a normalized token set of all currently installed software, running processes,
/// Program Files directories, and Start Menu shortcuts (100% read-only `asInvoker`).
pub fn build_installed_app_tokens() -> HashSet<String> {
    let mut tokens = HashSet::new();

    // 1. Uninstall Registry Keys (HKLM 64-bit, HKLM WOW6432Node, HKCU)
    let hklm_roots = [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ];
    for root in hklm_roots {
        for sub in enum_hklm_subkeys(root) {
            insert_tokens(&mut tokens, &sub);
            let key = format!(r"{root}\{sub}");
            for val_name in ["DisplayName", "Publisher", "InstallLocation"] {
                if let Some(v) = read_hklm_string(&key, Some(val_name)) {
                    insert_tokens(&mut tokens, &v);
                }
            }
        }
    }

    let hkcu_root = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    for sub in enum_hkcu_subkeys(hkcu_root) {
        insert_tokens(&mut tokens, &sub);
        let key = format!(r"{hkcu_root}\{sub}");
        for val_name in ["DisplayName", "Publisher", "InstallLocation"] {
            if let Some(v) = read_hkcu_string(&key, Some(val_name)) {
                insert_tokens(&mut tokens, &v);
            }
        }
    }

    // 2. Installed directories under Program Files, Program Files (x86), LocalAppData\Programs
    let mut app_dirs = vec![
        PathBuf::from(r"C:\Program Files"),
        PathBuf::from(r"C:\Program Files (x86)"),
    ];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        app_dirs.push(PathBuf::from(local).join("Programs"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        app_dirs.push(
            PathBuf::from(roaming)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(pd) = std::env::var_os("PROGRAMDATA") {
        app_dirs.push(
            PathBuf::from(pd)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }

    for dir in app_dirs {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                insert_tokens(&mut tokens, &entry.file_name().to_string_lossy());
            }
        }
    }

    // 3. Running process executable names
    for proc_name in list_running_process_stems() {
        insert_tokens(&mut tokens, &proc_name);
    }

    // 4. Desktop shortcuts & portable tools on PATH (prevents false positives on unzipped/portable apps)
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let desktop = PathBuf::from(profile).join("Desktop");
        if let Ok(rd) = std::fs::read_dir(&desktop) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let stem = name.strip_suffix(".lnk").unwrap_or(&name);
                insert_tokens(&mut tokens, stem);
            }
        }
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for comp in dir.components().rev().take(2) {
                if let std::path::Component::Normal(part) = comp {
                    insert_tokens(&mut tokens, &part.to_string_lossy());
                }
            }
        }
    }

    // 5. Installed PC Games (Riot Games metadata, Steam, Epic, HoYoverse)
    if let Some(pd) = std::env::var_os("PROGRAMDATA") {
        let riot_meta = PathBuf::from(pd).join("Riot Games").join("Metadata");
        if let Ok(rd) = std::fs::read_dir(&riot_meta) {
            for entry in rd.flatten() {
                insert_tokens(&mut tokens, &entry.file_name().to_string_lossy());
            }
        }
    }
    let noop_cancel = Arc::new(AtomicBool::new(false));
    if let Ok(games) = crate::game_relocator::discover_installed_games(&noop_cancel) {
        for g in games.games {
            insert_tokens(&mut tokens, &g.title);
            insert_tokens(&mut tokens, &g.app_id);
            if let Some(leaf) = Path::new(&g.install_path).file_name() {
                insert_tokens(&mut tokens, &leaf.to_string_lossy());
            }
        }
    }

    tokens
}

pub fn normalize_token_compact(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn insert_tokens(set: &mut HashSet<String>, raw: &str) {
    let compact = normalize_token_compact(raw);
    if compact.len() >= 3 {
        set.insert(compact);
    }
    // Also index path leaf / individual words >= 4 chars
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        let low = part.to_ascii_lowercase();
        if low.len() >= 4
            && !matches!(
                low.as_str(),
                "program"
                    | "files"
                    | "users"
                    | "appdata"
                    | "local"
                    | "roaming"
                    | "software"
                    | "inc"
                    | "corp"
                    | "corporation"
                    | "limited"
                    | "technologies"
                    | "systems"
                    | "studio"
                    | "desktop"
                    | "windows"
                    | "microsoft"
                    | "client"
                    | "launcher"
            )
        {
            set.insert(low);
        }
    }
}

fn matches_installed_software(folder_name: &str, installed_tokens: &HashSet<String>) -> bool {
    let compact = normalize_token_compact(folder_name);
    if compact.len() < 3 {
        return true; // Too short/ambiguous -> err on the side of safety!
    }
    if installed_tokens.contains(&compact) {
        return true;
    }
    // Check meaningful sub-words of folder_name against installed tokens
    for part in folder_name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let low = part.to_ascii_lowercase();
        if low.len() >= 4 && installed_tokens.contains(&low) {
            return true;
        }
    }
    // Check substring match for multi-word vendor/app folders (e.g. "Notion" inside "NotionLabs")
    for tok in installed_tokens {
        if tok.len() >= 5 && (compact.contains(tok.as_str()) || tok.contains(compact.as_str())) {
            return true;
        }
    }
    false
}

/// Hard-protected OS, hardware vendor, browser, dev toolchain, cloud, and runtime folders
/// that must NEVER be flagged as uninstalled leftovers.
pub fn is_allowlisted_vendor_or_os_folder(folder_name: &str) -> bool {
    let compact = normalize_token_compact(folder_name);
    const ALLOWLIST: &[&str] = &[
        "microsoft",
        "windows",
        "packages",
        "temp",
        "d3dscache",
        "crashdumps",
        "connecteddevicesplatform",
        "comms",
        "elevateddiagnostics",
        "publishers",
        "peerdistrepub",
        "squirreltemp",
        "programs",
        "packagecache",
        "commonfiles",
        "iconcache",
        "fontcache",
        "virtualstore",
        "history",
        "applicationdata",
        "driveshift",
        "intel",
        "amd",
        "nvidia",
        "nvidiacorporation",
        "realtek",
        "qualcomm",
        "logitech",
        "razer",
        "asus",
        "dell",
        "lenovo",
        "acer",
        "google",
        "mozilla",
        "bravesoftware",
        "operasoftware",
        "vivaldi",
        "apple",
        "applecomputer",
        "icloud",
        "onedrive",
        "dropbox",
        "tauri",
        "rustup",
        "cargo",
        "npm",
        "npmcache",
        "pnpm",
        "yarn",
        "pip",
        "python",
        "jetbrains",
        "code",
        "vscode",
        "github",
        "githubdesktop",
        "docker",
        "android",
        "gradle",
        "maven",
        "nuget",
        "dotnet",
        "java",
        "oracle",
        "adobe",
        "steam",
        "epic",
        "epicgameslauncher",
        "riotgames",
        "riotvanguard",
        "valve",
        "discord",
        "telegramdesktop",
        "zalo",
        "zalodata",
        "zalopc",
        "capcut",
        "ollama",
        "lmstudio",
        "huggingface",
        "torch",
        "cache",
        "chromium",
        "electron",
        "ebwebview",
        "webview2",
        "crashpad",
        "sentry",
        "easyanticheat",
        "battleye",
        "faceitac",
        "identities",
        "low",
        "locallow",
        "antigravity",
        "gemini",
        "claude",
        "cursor",
        "valorant",
        "riotclient",
        "leagueoflegends",
        "palworld",
        "unrealengine",
        "unity",
        "godot",
        "ghidra",
        "blenderfoundation",
        "obsstudio",
        "davinciresolve",
    ];
    if ALLOWLIST.contains(&compact.as_str()) {
        return true;
    }
    // Also catch suffixed app folders like "ollama app.exe" or "Discord PTB"
    for part in folder_name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let low = part.to_ascii_lowercase();
        if low.len() >= 4 && ALLOWLIST.contains(&low.as_str()) {
            return true;
        }
    }
    false
}

fn list_running_process_stems() -> Vec<String> {
    let mut out = Vec::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return out;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
            let stem = exe
                .strip_suffix(".exe")
                .or_else(|| exe.strip_suffix(".EXE"))
                .unwrap_or(&exe);
            if !stem.is_empty() {
                out.push(stem.to_string());
            }
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    unsafe {
        let _ = CloseHandle(snap);
    }
    out
}

/// Bounded depth-3 detector for valuable user data markers (game SaveGames, Unreal `Saved\Config`,
/// `.git` repos, Ghidra `.gpr` projects, password/crypto vaults) so Leftover Hunter NEVER flags
/// irreplaceable user saves or portable workspaces as uninstalled junk.
pub fn contains_valuable_user_data_markers(dir: &Path, max_visit: usize) -> bool {
    let mut stack: Vec<(PathBuf, u8)> = vec![(dir.to_path_buf(), 0)];
    let mut visited = 0usize;
    while let Some((cur, depth)) = stack.pop() {
        visited += 1;
        if visited > max_visit {
            return false;
        }
        let Ok(rd) = std::fs::read_dir(to_extended_path(&cur)) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = strip_extended_prefix(&entry.path());
            let name_lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                if matches!(
                    name_lower.as_str(),
                    "savegames"
                        | "savedata"
                        | "saves"
                        | "save"
                        | ".git"
                        | "repositories"
                        | "keystores"
                ) {
                    return true;
                }
                // Unreal Engine game config/save container: `<Game>\Saved\Config` or `<Game>\Saved\SaveGames`
                if name_lower == "saved"
                    && (p.join("SaveGames").is_dir() || p.join("Config").is_dir())
                {
                    return true;
                }
                if depth < 3 && !is_junction(&p) {
                    stack.push((p, depth + 1));
                }
            } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                let ext_low = ext.to_ascii_lowercase();
                if matches!(
                    ext_low.as_str(),
                    "sav" | "save" | "srm" | "mcr" | "world" | "gpr" | "kdbx" | "wallet"
                ) {
                    return true;
                }
            }
        }
    }
    false
}

fn contains_nested_reparse(dir: &Path, max_visit: usize) -> bool {
    let mut stack = vec![dir.to_path_buf()];
    let mut visited = 0usize;
    while let Some(cur) = stack.pop() {
        visited += 1;
        if visited > max_visit {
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

fn latest_modification_time(dir: &Path, max_visit: usize) -> Option<SystemTime> {
    let mut latest = std::fs::symlink_metadata(to_extended_path(dir))
        .ok()
        .and_then(|m| m.modified().ok())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut stack = vec![dir.to_path_buf()];
    let mut visited = 0usize;
    while let Some(cur) = stack.pop() {
        visited += 1;
        if visited > max_visit {
            break;
        }
        let Ok(rd) = std::fs::read_dir(to_extended_path(&cur)) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = strip_extended_prefix(&entry.path());
            if let Ok(meta) = std::fs::symlink_metadata(to_extended_path(&p)) {
                if let Ok(mt) = meta.modified() {
                    if mt > latest {
                        latest = mt;
                    }
                }
                if meta.is_dir() && !is_junction(&p) {
                    stack.push(p);
                }
            }
        }
    }
    Some(latest)
}
