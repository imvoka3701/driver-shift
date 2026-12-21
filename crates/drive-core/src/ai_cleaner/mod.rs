//! DriveShift v4.2 — AI Vibe-Coding & AI IDE Deep Cleaner (100% Pure Rust, `asInvoker`).
//!
//! Deeply audits AI coding ecosystems & developer project footprints that mainstream cleaners ignore:
//! - Antigravity / Gemini brain sessions (separating active <24h sessions from old screenshots/scratch/logs)
//! - Cursor, Windsurf & VS Code AI caches + orphaned `workspaceStorage` (verified via `workspace.json`)
//! - Claude Code debug/file-history/shell-snapshots
//! - Playwright duplicate older browser revisions (keeps newest revision intact!)
//! - Package & MCP runner caches (`_npx`, `uv/cache`, `cargo/registry/cache`)
//! - Project-aware build/dependency artifacts (`target/debug/incremental`, `target/debug`, `target/release`,
//!   `node_modules`, `.next`, `.venv`, `__pycache__`) scored by TRUE project activity (`src`/`.git` mtime).
//!
//! Hard Security Invariants:
//! - 3-Tier Safety Classification: `GREEN_SAFE` | `AMBER_REVIEW` | `RED_PROTECTED`.
//! - Ironclad Red-Block AI Guard runs BOTH during scan AND right before execution:
//!   NEVER touches `.env*`, credentials, tokens, API keys, `mcp_config.json`, `settings.json`,
//!   `SKILL.md`, `AGENTS.md`, `CLAUDE.md`, `.cursorrules`, `.git/`, OS/System paths, OneDrive placeholders,
//!   NTFS Junctions/Symlinks, or active AI sessions (<24h).
//! - Supports 3 safe actions: Windows Recycle Bin (`Recycle`), Fast Parallel Build Purge (`PurgeBuild`),
//!   and In-Place Transparent NTFS WOF Compression (`CompressWof`) to shrink heavy folders 35–55% without deleting.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use chrono::Utc;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    DeleteFileW, RemoveDirectoryW, SetFileAttributesW, FILE_ATTRIBUTE_NORMAL,
};

use crate::compactor::{compress_folder_in_place, CompressionAlgorithm};
use crate::error::{DriveShiftError, Result};
use crate::scanner::calculate_path_size;
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::drives::list_drives;
use crate::win_api::extended_path::{normalize_for_compare, strip_extended_prefix, to_extended_path};
use crate::win_api::file_identity::move_to_recycle_bin;
use crate::win_api::junction::is_junction;
use crate::win_api::known_folder::is_under_onedrive;
use crate::win_api::locks::find_locking_processes;
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};
use crate::win_api::to_wide_null;
use crate::xray::classify_xray_protection;

const MAX_PROJECT_WALK_DEPTH: usize = 5;
const MIN_AI_CACHE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB floor to avoid noisy tiny items
const ACTIVE_AI_SESSION_PROTECT_HOURS: u64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiSafetyTier {
    GreenSafe,
    AmberReview,
    RedProtected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiEcosystem {
    AntigravityGemini,
    CursorIde,
    WindsurfIde,
    VsCodeAi,
    ClaudeCode,
    PlaywrightMcp,
    PackageCache,
    ProjectBuild,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiCleanMode {
    /// Sends selected paths to Windows Recycle Bin (`FOF_ALLOWUNDO`, 100% recoverable).
    Recycle,
    /// Fast parallel Win32 delete strictly restricted to verified build/cache directories.
    PurgeBuild,
    /// Transparent in-place NTFS WOF (`XPRESS8K`) compression — keeps folder intact while saving 35–55%.
    CompressWof,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiFootprintItem {
    pub id: String,
    pub ecosystem: AiEcosystem,
    pub tier: AiSafetyTier,
    pub title: String,
    pub project_name: Option<String>,
    pub project_root: Option<String>,
    pub path: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub last_active_days: u32,
    pub is_active_locked: bool,
    pub recommended_default: bool,
    pub can_compress_wof: bool,
    pub allow_fast_purge: bool,
    pub reason_vi: String,
    pub reason_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProtectedGuardSummary {
    pub protected_items_skipped: usize,
    pub active_sessions_protected: usize,
    pub red_block_examples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiFootprintReport {
    pub scan_id: String,
    pub scanned_roots: Vec<String>,
    pub items: Vec<AiFootprintItem>,
    pub total_reclaimable_bytes: u64,
    pub green_safe_bytes: u64,
    pub amber_review_bytes: u64,
    pub protected_summary: AiProtectedGuardSummary,
    pub duration_ms: u64,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCleanItemOutcome {
    pub path: String,
    pub succeeded: bool,
    pub freed_bytes: u64,
    pub deleted_files: u64,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCleanExecutionReport {
    pub mode: AiCleanMode,
    pub cleaned_count: usize,
    pub blocked_count: usize,
    pub freed_bytes: u64,
    pub deleted_files: u64,
    pub outcomes: Vec<AiCleanItemOutcome>,
    pub duration_ms: u64,
    pub message_vi: String,
    pub message_en: String,
}

/// Inspects path components for sensitive AI/dev secrets, credentials, configs, prompts, or VCS.
fn check_component_red_block(clean: &Path) -> Option<&'static str> {
    for comp in clean.components() {
        let name = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if name == ".git" || name == ".ssh" || name == ".gnupg" || name == ".aws" {
            return Some("VCS_OR_KEY_DIR_PROTECTED");
        }
        if name == ".env"
            || name.starts_with(".env.")
            || name.ends_with(".env")
            || name == "mcp_config.json"
            || name == "settings.json"
            || name == "keybindings.json"
            || name == "skill.md"
            || name == "agents.md"
            || name == "claude.md"
            || name == ".cursorrules"
            || name == ".windsurfrules"
            || name == "copilot-instructions.md"
            || name == "state.db"
            || name == "state.vscdb"
        {
            return Some("AI_CONFIG_OR_SECRET_PROTECTED");
        }
        if name.contains("credential")
            || name.contains("secret")
            || name.contains("api_key")
            || name.contains("apikey")
            || name.contains("id_rsa")
            || name.contains("id_ed25519")
            || name.ends_with(".pem")
            || name.ends_with(".key")
            || name.ends_with(".p12")
            || name.ends_with(".pfx")
            || name.ends_with(".kdbx")
        {
            return Some("CREDENTIAL_KEY_PROTECTED");
        }
        if (name.contains("auth") || name.contains("token"))
            && (name.ends_with(".json")
                || name.ends_with(".toml")
                || name.ends_with(".yaml")
                || name.ends_with(".yml")
                || name.ends_with(".txt"))
        {
            return Some("AUTH_TOKEN_PROTECTED");
        }
    }
    None
}

/// Hard Red-Block AI Guard: returns `Some(reason)` if `path` matches ANY sensitive credential,
/// secret, config, prompt/rule, git repo, OS protected tree, OneDrive placeholder, or NTFS reparse point.
/// Enforced BOTH during scanning AND right before execution (defense-in-depth).
pub fn is_red_blocked_ai_path(path: &Path) -> Option<&'static str> {
    let clean = strip_extended_prefix(path);
    if clean.as_os_str().is_empty() || clean.parent().is_none() {
        return Some("DRIVE_ROOT_PROTECTED");
    }

    // 1. Check component-level secrets/configs/VCS FIRST so specific guard codes ALWAYS take priority!
    if let Some(reason) = check_component_red_block(&clean) {
        return Some(reason);
    }

    // 2. OS / System / Security / Program Files protection
    if classify_xray_protection(&clean, clean.is_dir(), false, false).is_some() {
        return Some("WINDOWS_SYSTEM_PROTECTED");
    }
    if is_under_onedrive(&clean) {
        return Some("ONEDRIVE_CLOUD_PROTECTED");
    }
    if is_junction(&clean)
        || (clean.exists() && !matches!(inspect_reparse_point(&clean), Ok(ReparseKind::None)))
    {
        return Some("REPARSE_JUNCTION_PROTECTED");
    }

    None
}

/// Checks whether a directory contains any immediate Red-Block sensitive files at its top level
/// (prevents deleting a whole directory that directly contains `.env`, `.git`, `mcp_config.json`, etc.).
fn directory_contains_top_level_red_block(dir: &Path) -> Option<&'static str> {
    let Ok(rd) = fs::read_dir(dir) else {
        return None;
    };
    for entry in rd.flatten().take(128) {
        let p = entry.path();
        if let Some(reason) = check_component_red_block(&p) {
            return Some(reason);
        }
    }
    None
}

fn stable_item_id(path: &Path) -> String {
    let norm = normalize_for_compare(path);
    let hash = blake3::hash(norm.as_bytes()).to_hex();
    format!("ai-{}", &hash[..16])
}

fn days_since(time: SystemTime, now: SystemTime) -> u32 {
    now.duration_since(time)
        .map(|d| (d.as_secs() / 86_400) as u32)
        .unwrap_or(0)
}

fn hours_since(time: SystemTime, now: SystemTime) -> u64 {
    now.duration_since(time)
        .map(|d| d.as_secs() / 3600)
        .unwrap_or(0)
}

/// Computes the newest modification time across top-level entries & key subdirs of a folder.
fn newest_mtime_shallow(dir: &Path) -> SystemTime {
    let mut newest = fs::metadata(dir)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let Ok(rd) = fs::read_dir(dir) else {
        return newest;
    };
    for entry in rd.flatten().take(96) {
        if let Ok(meta) = entry.metadata() {
            if let Ok(m) = meta.modified() {
                if m > newest {
                    newest = m;
                }
            }
            if meta.is_dir() {
                let p = entry.path();
                if let Ok(sub_rd) = fs::read_dir(&p) {
                    for sub in sub_rd.flatten().take(32) {
                        if let Ok(sm) = sub.metadata().and_then(|m| m.modified()) {
                            if sm > newest {
                                newest = sm;
                            }
                        }
                    }
                }
            }
        }
    }
    newest
}

/// Computes true project activity age from `.git/HEAD`, `.git/index`, manifest file, and `src/`
/// (deliberately IGNORING `target/` or `node_modules/` mtimes).
fn compute_project_active_days(project_root: &Path, marker: &str, now: SystemTime) -> u32 {
    let mut newest = SystemTime::UNIX_EPOCH;
    let probe_paths = [
        project_root.join(marker),
        project_root.join(".git").join("HEAD"),
        project_root.join(".git").join("index"),
        project_root.join("src"),
        project_root.join("app"),
        project_root.join("crates"),
    ];
    for p in &probe_paths {
        if let Ok(m) = fs::metadata(p).and_then(|m| m.modified()) {
            if m > newest {
                newest = m;
            }
        }
        if p.is_dir() {
            if let Ok(rd) = fs::read_dir(p) {
                for entry in rd.flatten().take(40) {
                    if let Ok(m) = entry.metadata().and_then(|m| m.modified()) {
                        if m > newest {
                            newest = m;
                        }
                    }
                }
            }
        }
    }
    if newest == SystemTime::UNIX_EPOCH {
        newest = fs::metadata(project_root)
            .and_then(|m| m.modified())
            .unwrap_or(now);
    }
    days_since(newest, now)
}

#[derive(Debug, Clone)]
struct RawCandidate {
    ecosystem: AiEcosystem,
    tier: AiSafetyTier,
    title: String,
    project_name: Option<String>,
    project_root: Option<String>,
    path: PathBuf,
    last_active_days: u32,
    recommended_default: bool,
    can_compress_wof: bool,
    allow_fast_purge: bool,
    check_locks: bool,
    min_bytes: u64,
    reason_vi: String,
    reason_en: String,
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn default_project_roots(user_profile: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(drives) = list_drives() {
        for d in drives {
            if !d.is_system_drive {
                let p = PathBuf::from(&d.root_path);
                if p.is_dir() && seen.insert(normalize_for_compare(&p)) {
                    roots.push(p);
                }
            }
        }
    }
    if let Some(profile) = user_profile {
        for sub in ["Projects", "projects", "Dev", "dev", "Code", "code", "source", "repos", "Desktop", "Documents"] {
            let p = profile.join(sub);
            if p.is_dir() && !is_under_onedrive(&p) && seen.insert(normalize_for_compare(&p)) {
                roots.push(p);
            }
        }
    }
    roots
}

/// Discovers AI Vibe-Coding & developer project footprints across this Windows PC (read-only, zero Admin).
pub fn scan_ai_coding_footprint(
    custom_roots: Option<&[PathBuf]>,
    stale_project_days: Option<u32>,
    cancel: &Arc<AtomicBool>,
) -> Result<AiFootprintReport> {
    let user_profile = env_path("USERPROFILE");
    let appdata = env_path("APPDATA");
    let localappdata = env_path("LOCALAPPDATA");
    let project_roots: Vec<PathBuf> = if let Some(list) = custom_roots.filter(|l| !l.is_empty()) {
        list.to_vec()
    } else {
        default_project_roots(user_profile.as_deref())
    };
    scan_ai_coding_footprint_with_env(
        user_profile.as_deref(),
        appdata.as_deref(),
        localappdata.as_deref(),
        &project_roots,
        stale_project_days.unwrap_or(14),
        cancel,
    )
}

/// Pure, deterministic scanner accepting explicit environment directories (shared by production & isolated tests).
pub fn scan_ai_coding_footprint_with_env(
    user_profile: Option<&Path>,
    appdata: Option<&Path>,
    localappdata: Option<&Path>,
    project_roots: &[PathBuf],
    stale_project_days: u32,
    cancel: &Arc<AtomicBool>,
) -> Result<AiFootprintReport> {
    let started = Instant::now();
    let now = SystemTime::now();
    let mut raw_candidates: Vec<RawCandidate> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut protected_skipped: usize = 0;
    let mut active_sessions_protected: usize = 0;
    let mut red_examples: Vec<String> = Vec::new();
    let mut scanned_roots_labels: Vec<String> = Vec::new();

    let mut record_red = |label: String, is_active_session: bool| {
        protected_skipped += 1;
        if is_active_session {
            active_sessions_protected += 1;
        }
        if red_examples.len() < 8 && !red_examples.contains(&label) {
            red_examples.push(label);
        }
    };

    // =========================================================================
    // 1. Antigravity / Gemini Brain Sessions (`%USERPROFILE%\.gemini\antigravity\brain\<id>`)
    // =========================================================================
    if let Some(profile) = user_profile {
        let brain_dir = profile.join(".gemini").join("antigravity").join("brain");
        if brain_dir.is_dir() {
            scanned_roots_labels.push(brain_dir.display().to_string());
            if let Ok(rd) = fs::read_dir(&brain_dir) {
                for entry in rd.flatten() {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(DriveShiftError::Cancelled);
                    }
                    let conv_dir = entry.path();
                    if !conv_dir.is_dir() || is_junction(&conv_dir) {
                        continue;
                    }
                    let conv_name = entry.file_name().to_string_lossy().to_string();
                    let newest = newest_mtime_shallow(&conv_dir);
                    let age_h = hours_since(newest, now);
                    let age_d = days_since(newest, now);

                    if age_h < ACTIVE_AI_SESSION_PROTECT_HOURS {
                        record_red(
                            format!(
                                "Antigravity active session ({}… · <24h)",
                                conv_name.chars().take(8).collect::<String>()
                            ),
                            true,
                        );
                        continue;
                    }

                    // Older conversation: inspect disposable media/scratch/sandbox/logs subdirs
                    let sub_targets = [
                        (
                            "scratch",
                            AiSafetyTier::GreenSafe,
                            true,
                            "Thư mục scratch tạm của phiên AI cũ",
                            "Temporary scratch outputs from past AI session",
                        ),
                        (
                            ".user_uploaded",
                            AiSafetyTier::GreenSafe,
                            age_d >= 7,
                            "Ảnh & tệp đính kèm tạm đã tải lên phiên AI cũ",
                            "Uploaded temporary media from past AI session",
                        ),
                        (
                            "browser_sandbox",
                            AiSafetyTier::GreenSafe,
                            true,
                            "Bộ đệm trình duyệt tạm của AI Browser Agent",
                            "Temporary AI Browser Agent sandbox cache",
                        ),
                        (
                            ".system_generated",
                            AiSafetyTier::AmberReview,
                            false,
                            "Log & transcript hội thoại AI cũ (có thể xem trước trước khi dọn)",
                            "Historical AI agent logs & transcripts (review before cleaning)",
                        ),
                    ];

                    for (sub_name, tier, rec_default, r_vi, r_en) in sub_targets {
                        let target = conv_dir.join(sub_name);
                        if !target.is_dir() {
                            continue;
                        }
                        if is_red_blocked_ai_path(&target).is_some() {
                            record_red(format!("Protected: {sub_name}"), false);
                            continue;
                        }
                        if seen_paths.insert(normalize_for_compare(&target)) {
                            let short_id: String = conv_name.chars().take(8).collect();
                            raw_candidates.push(RawCandidate {
                                ecosystem: AiEcosystem::AntigravityGemini,
                                tier,
                                title: format!("Antigravity · {sub_name} ({short_id}…)"),
                                project_name: Some(format!("Session {short_id}…")),
                                project_root: Some(conv_dir.display().to_string()),
                                path: target,
                                last_active_days: age_d,
                                recommended_default: rec_default,
                                can_compress_wof: false,
                                allow_fast_purge: false,
                                check_locks: false,
                                min_bytes: 512 * 1024, // 512 KiB for session dumps
                                reason_vi: format!("{r_vi} (cũ {age_d} ngày). Đưa vào Thùng rác an toàn."),
                                reason_en: format!("{r_en} ({age_d}d old). Safely sent to Recycle Bin."),
                            });
                        }
                    }
                }
            }
        }

        // =====================================================================
        // 2. Claude Code (`~/.claude/debug`, `shell-snapshots`, `file-history`)
        // =====================================================================
        let claude_dir = profile.join(".claude");
        if claude_dir.is_dir() {
            scanned_roots_labels.push(claude_dir.display().to_string());
            let claude_targets = [
                (
                    "debug",
                    AiSafetyTier::GreenSafe,
                    true,
                    "Nhật ký debug tạm của Claude Code",
                    "Temporary Claude Code debug logs",
                ),
                (
                    "shell-snapshots",
                    AiSafetyTier::GreenSafe,
                    true,
                    "Ảnh chụp shell tạm sinh ra bởi Claude Code",
                    "Temporary shell snapshots generated by Claude Code",
                ),
                (
                    "file-history",
                    AiSafetyTier::AmberReview,
                    false,
                    "Bản lưu lịch sử chỉnh sửa file cũ của Claude Code",
                    "Historical Claude Code file edit snapshots",
                ),
            ];
            for (sub, tier, rec, r_vi, r_en) in claude_targets {
                let target = claude_dir.join(sub);
                if target.is_dir()
                    && is_red_blocked_ai_path(&target).is_none()
                    && seen_paths.insert(normalize_for_compare(&target))
                {
                    let age_d = days_since(newest_mtime_shallow(&target), now);
                    raw_candidates.push(RawCandidate {
                        ecosystem: AiEcosystem::ClaudeCode,
                        tier,
                        title: format!("Claude Code · {sub}"),
                        project_name: None,
                        project_root: None,
                        path: target,
                        last_active_days: age_d,
                        recommended_default: rec && age_d >= 1,
                        can_compress_wof: false,
                        allow_fast_purge: false,
                        check_locks: false,
                        min_bytes: MIN_AI_CACHE_BYTES,
                        reason_vi: r_vi.into(),
                        reason_en: r_en.into(),
                    });
                }
            }
        }

        // Cargo download `.crate` cache (`~/.cargo/registry/cache`)
        let cargo_cache = profile.join(".cargo").join("registry").join("cache");
        if cargo_cache.is_dir()
            && is_red_blocked_ai_path(&cargo_cache).is_none()
            && seen_paths.insert(normalize_for_compare(&cargo_cache))
        {
            let age_d = days_since(newest_mtime_shallow(&cargo_cache), now);
            raw_candidates.push(RawCandidate {
                ecosystem: AiEcosystem::PackageCache,
                tier: AiSafetyTier::GreenSafe,
                title: "Rust Cargo · Registry Download Cache (.crate)".into(),
                project_name: None,
                project_root: None,
                path: cargo_cache,
                last_active_days: age_d,
                recommended_default: true,
                can_compress_wof: false,
                allow_fast_purge: true,
                check_locks: false,
                min_bytes: MIN_AI_CACHE_BYTES,
                reason_vi: "Gói nén .crate tải về sẵn của Cargo; tự tải lại khi cần build mới.".into(),
                reason_en: "Reconstructible Cargo .crate tarball download cache.".into(),
            });
        }
    }

    // =========================================================================
    // 3. Cursor, Windsurf & VS Code AI Caches + Orphaned workspaceStorage
    // =========================================================================
    if let Some(roaming) = appdata {
        let ide_specs = [
            ("Cursor", AiEcosystem::CursorIde),
            ("Windsurf", AiEcosystem::WindsurfIde),
            ("Code", AiEcosystem::VsCodeAi),
        ];
        for (folder_name, eco) in ide_specs {
            let ide_root = roaming.join(folder_name);
            if !ide_root.is_dir() {
                continue;
            }
            scanned_roots_labels.push(ide_root.display().to_string());

            // Always note settings.json as protected in summary
            if ide_root.join("User").join("settings.json").is_file() {
                record_red(format!("{folder_name} settings.json (Red-Block)"), false);
            }

            for cache_sub in ["Cache", "CachedData", "GPUCache", "Code Cache", "logs"] {
                let target = ide_root.join(cache_sub);
                if target.is_dir()
                    && is_red_blocked_ai_path(&target).is_none()
                    && seen_paths.insert(normalize_for_compare(&target))
                {
                    let age_d = days_since(newest_mtime_shallow(&target), now);
                    raw_candidates.push(RawCandidate {
                        ecosystem: eco,
                        tier: AiSafetyTier::GreenSafe,
                        title: format!("{folder_name} IDE · {cache_sub}"),
                        project_name: None,
                        project_root: None,
                        path: target,
                        last_active_days: age_d,
                        recommended_default: true,
                        can_compress_wof: false,
                        allow_fast_purge: true,
                        check_locks: false,
                        min_bytes: MIN_AI_CACHE_BYTES,
                        reason_vi: format!(
                            "Bộ đệm hiển thị/log tự tái tạo của {folder_name} (giữ nguyên settings, extensions & đăng nhập)."
                        ),
                        reason_en: format!(
                            "Reconstructible {folder_name} cache/logs (preserves settings, extensions & sign-in)."
                        ),
                    });
                }
            }

            // Detect ORPHANED workspaceStorage folders (where original project folder no longer exists!)
            let ws_root = ide_root.join("User").join("workspaceStorage");
            if ws_root.is_dir() {
                if let Ok(rd) = fs::read_dir(&ws_root) {
                    for entry in rd.flatten() {
                        let ws_dir = entry.path();
                        if !ws_dir.is_dir() || is_junction(&ws_dir) {
                            continue;
                        }
                        let ws_json = ws_dir.join("workspace.json");
                        if let Some(missing_path) = detect_orphaned_vscode_workspace(&ws_json) {
                            if seen_paths.insert(normalize_for_compare(&ws_dir)) {
                                let age_d = days_since(newest_mtime_shallow(&ws_dir), now);
                                let short_hash: String = entry
                                    .file_name()
                                    .to_string_lossy()
                                    .chars()
                                    .take(8)
                                    .collect();
                                raw_candidates.push(RawCandidate {
                                    ecosystem: eco,
                                    tier: AiSafetyTier::GreenSafe,
                                    title: format!(
                                        "{folder_name} · Orphan Workspace ({short_hash}…)"
                                    ),
                                    project_name: Some(missing_path.clone()),
                                    project_root: Some(missing_path.clone()),
                                    path: ws_dir,
                                    last_active_days: age_d,
                                    recommended_default: true,
                                    can_compress_wof: false,
                                    allow_fast_purge: false,
                                    check_locks: false,
                                    min_bytes: 512 * 1024,
                                    reason_vi: format!(
                                        "Dữ liệu workspace mồ côi của {folder_name} — thư mục dự án gốc ({missing_path}) không còn tồn tại."
                                    ),
                                    reason_en: format!(
                                        "Orphaned {folder_name} workspace storage — original folder ({missing_path}) no longer exists."
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // =========================================================================
    // 4. Playwright Duplicate Old Browsers & MCP / Package Runner Caches
    // =========================================================================
    if let Some(local) = localappdata {
        // Playwright: keep highest revision of each browser family, flag older duplicates!
        let pw_dir = local.join("ms-playwright");
        if pw_dir.is_dir() {
            scanned_roots_labels.push(pw_dir.display().to_string());
            collect_playwright_old_revisions(&pw_dir, now, &mut seen_paths, &mut raw_candidates);
        }

        // uv cache (`%LOCALAPPDATA%\uv\cache`) & npx cache (`%LOCALAPPDATA%\npm-cache\_npx`)
        let pkg_caches = [
            (
                local.join("uv").join("cache"),
                AiEcosystem::PackageCache,
                "Python uv · Package Download Cache",
                "Bộ đệm tải gói của Python uv (tự tải lại khi cần).",
                "Reconstructible Python uv package download cache.",
            ),
            (
                local.join("npm-cache").join("_npx"),
                AiEcosystem::PlaywrightMcp,
                "NPM / MCP · _npx Runner Cache",
                "Thư mục chạy tạm _npx từ các công cụ CLI & MCP server.",
                "Temporary _npx runner cache used by CLI & MCP tools.",
            ),
        ];
        for (p, eco, title, r_vi, r_en) in pkg_caches {
            if p.is_dir()
                && is_red_blocked_ai_path(&p).is_none()
                && seen_paths.insert(normalize_for_compare(&p))
            {
                let age_d = days_since(newest_mtime_shallow(&p), now);
                raw_candidates.push(RawCandidate {
                    ecosystem: eco,
                    tier: AiSafetyTier::GreenSafe,
                    title: title.into(),
                    project_name: None,
                    project_root: None,
                    path: p,
                    last_active_days: age_d,
                    recommended_default: true,
                    can_compress_wof: false,
                    allow_fast_purge: true,
                    check_locks: false,
                    min_bytes: MIN_AI_CACHE_BYTES,
                    reason_vi: r_vi.into(),
                    reason_en: r_en.into(),
                });
            }
        }
    }

    // =========================================================================
    // 5. Project-Aware Build & Dependency Scanner (`target/`, `node_modules/`, `.venv/`, `.next/`)
    // =========================================================================
    for root in project_roots {
        if cancel.load(Ordering::Relaxed) {
            return Err(DriveShiftError::Cancelled);
        }
        if !root.is_dir() {
            continue;
        }
        scanned_roots_labels.push(root.display().to_string());
        walk_ai_projects(
            root,
            0,
            now,
            stale_project_days,
            cancel,
            &mut seen_paths,
            &mut raw_candidates,
            &mut record_red,
        );
    }

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    // Parallel sizing + safety verification + lock checks
    let mut items: Vec<AiFootprintItem> = raw_candidates
        .into_par_iter()
        .filter_map(|raw| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if is_red_blocked_ai_path(&raw.path).is_some() {
                return None;
            }
            if directory_contains_top_level_red_block(&raw.path).is_some() {
                return None;
            }
            let sz = calculate_path_size(&raw.path, cancel).ok()?;
            let size_bytes = sz.size_bytes;
            let file_count = sz.file_count;
            if size_bytes < raw.min_bytes {
                return None;
            }

            let is_active_locked = if raw.check_locks && raw.last_active_days <= 3 {
                find_locking_processes(&raw.path)
                    .map(|procs| !procs.is_empty())
                    .unwrap_or(false)
            } else {
                false
            };

            let recommended_default = raw.recommended_default
                && raw.tier == AiSafetyTier::GreenSafe
                && !is_active_locked;

            Some(AiFootprintItem {
                id: stable_item_id(&raw.path),
                ecosystem: raw.ecosystem,
                tier: raw.tier,
                title: raw.title,
                project_name: raw.project_name,
                project_root: raw.project_root,
                path: raw.path.display().to_string(),
                size_bytes,
                file_count,
                last_active_days: raw.last_active_days,
                is_active_locked,
                recommended_default,
                can_compress_wof: raw.can_compress_wof,
                allow_fast_purge: raw.allow_fast_purge,
                reason_vi: if is_active_locked {
                    format!("{} (Đang có tiến trình mở — tạm khóa để tránh gián đoạn)", raw.reason_vi)
                } else {
                    raw.reason_vi
                },
                reason_en: if is_active_locked {
                    format!("{} (Locked by active process — protected)", raw.reason_en)
                } else {
                    raw.reason_en
                },
            })
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    items.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));

    // Avoid double-counting nested subpaths (e.g., `target\debug\incremental` inside `target\debug`)
    let norm_paths: Vec<String> = items
        .iter()
        .map(|i| normalize_for_compare(Path::new(&i.path)))
        .collect();
    let total_reclaimable_bytes: u64 = items
        .iter()
        .enumerate()
        .filter(|(idx, _)| {
            let p = &norm_paths[*idx];
            !norm_paths.iter().enumerate().any(|(other_idx, other)| {
                other_idx != *idx && p.starts_with(&format!("{other}\\"))
            })
        })
        .map(|(_, i)| i.size_bytes)
        .sum();
    let green_safe_bytes: u64 = items
        .iter()
        .filter(|i| i.tier == AiSafetyTier::GreenSafe && !i.is_active_locked)
        .map(|i| i.size_bytes)
        .sum();
    let amber_review_bytes: u64 = items
        .iter()
        .filter(|i| i.tier == AiSafetyTier::AmberReview)
        .map(|i| i.size_bytes)
        .sum();

    Ok(AiFootprintReport {
        scan_id: format!("ai-scan-{}", Utc::now().timestamp_millis()),
        scanned_roots: scanned_roots_labels,
        items,
        total_reclaimable_bytes,
        green_safe_bytes,
        amber_review_bytes,
        protected_summary: AiProtectedGuardSummary {
            protected_items_skipped: protected_skipped,
            active_sessions_protected,
            red_block_examples: red_examples,
        },
        duration_ms: started.elapsed().as_millis() as u64,
        scanned_at: Utc::now().to_rfc3339(),
    })
}

/// Extracts catalog paths for `ActionTokenManager::issue_catalog_token`.
pub fn collect_ai_footprint_catalog_paths(report: &AiFootprintReport) -> Vec<String> {
    report.items.iter().map(|i| i.path.clone()).collect()
}

/// Parses VS Code / Cursor / Windsurf `workspace.json` and returns `Some(missing_local_path)` ONLY
/// if it points to a local `file:///X:/...` directory that definitively no longer exists on disk.
fn detect_orphaned_vscode_workspace(ws_json: &Path) -> Option<String> {
    let raw = fs::read_to_string(ws_json).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let uri = val.get("folder").and_then(|v| v.as_str())?;
    let rest = uri.strip_prefix("file:///")?;
    // Ignore remote SSH / WSL / dev-container URIs
    if rest.contains("vscode-remote") {
        return None;
    }
    let decoded = percent_decode_path(rest);
    // Must look like a Windows local drive path (`C:/...` or `D:/...`)
    let bytes = decoded.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    let win_path = decoded.replace('/', "\\");
    let drive_root = format!("{}:\\", (bytes[0] as char).to_ascii_uppercase());
    // If the drive itself is currently unplugged (e.g. external USB), NEVER mark as orphaned!
    if !Path::new(&drive_root).exists() {
        return None;
    }
    if !Path::new(&win_path).exists() {
        Some(win_path)
    } else {
        None
    }
}

fn percent_decode_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn collect_playwright_old_revisions(
    pw_dir: &Path,
    now: SystemTime,
    seen_paths: &mut HashSet<String>,
    raw_candidates: &mut Vec<RawCandidate>,
) {
    let Ok(rd) = fs::read_dir(pw_dir) else {
        return;
    };
    let mut by_family: HashMap<String, Vec<(u64, PathBuf)>> = HashMap::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() || is_junction(&p) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some((family, rev_str)) = name.rsplit_once('-') {
            if let Ok(rev) = rev_str.parse::<u64>() {
                by_family
                    .entry(family.to_ascii_lowercase())
                    .or_default()
                    .push((rev, p));
            }
        }
    }

    for (family, mut versions) in by_family {
        if versions.len() <= 1 {
            continue;
        }
        versions.sort_by_key(|(rev, _)| *rev);
        let latest_rev = versions.last().map(|(r, _)| *r).unwrap_or(0);
        // Flag all revisions older than the newest one!
        for (rev, path) in versions.into_iter().take_while(|(r, _)| *r < latest_rev) {
            if seen_paths.insert(normalize_for_compare(&path)) {
                let age_d = days_since(newest_mtime_shallow(&path), now);
                raw_candidates.push(RawCandidate {
                    ecosystem: AiEcosystem::PlaywrightMcp,
                    tier: AiSafetyTier::GreenSafe,
                    title: format!("Playwright · {family}-{rev} (Bản cũ — đã có -{latest_rev})"),
                    project_name: None,
                    project_root: None,
                    path,
                    last_active_days: age_d,
                    recommended_default: true,
                    can_compress_wof: false,
                    allow_fast_purge: true,
                    check_locks: false,
                    min_bytes: MIN_AI_CACHE_BYTES,
                    reason_vi: format!(
                        "Trình duyệt Playwright bản cũ ({family}-{rev}); máy bạn đã cài bản mới hơn ({family}-{latest_rev})."
                    ),
                    reason_en: format!(
                        "Older duplicate Playwright browser ({family}-{rev}); newer revision ({family}-{latest_rev}) is already installed."
                    ),
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_ai_projects<F>(
    dir: &Path,
    depth: usize,
    now: SystemTime,
    stale_project_days: u32,
    cancel: &Arc<AtomicBool>,
    seen_paths: &mut HashSet<String>,
    out: &mut Vec<RawCandidate>,
    record_red: &mut F,
) where
    F: FnMut(String, bool),
{
    if depth > MAX_PROJECT_WALK_DEPTH || cancel.load(Ordering::Relaxed) {
        return;
    }
    if is_junction(dir) || is_under_onedrive(dir) {
        return;
    }

    // Check if `dir` is a project root
    let proj_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| dir.display().to_string());

    if dir.join(".env").is_file() {
        record_red(format!("{proj_name}\\.env (Red-Block)"), false);
    }

    // 1. Rust project (`Cargo.toml`)
    if dir.join("Cargo.toml").is_file() {
        let active_days = compute_project_active_days(dir, "Cargo.toml", now);
        let inc = dir.join("target").join("debug").join("incremental");
        let debug_dir = dir.join("target").join("debug");
        let release_dir = dir.join("target").join("release");

        if active_days >= stale_project_days && debug_dir.is_dir() {
            if seen_paths.insert(normalize_for_compare(&debug_dir)) {
                out.push(RawCandidate {
                    ecosystem: AiEcosystem::ProjectBuild,
                    tier: AiSafetyTier::GreenSafe,
                    title: format!("{proj_name} · Rust target\\debug"),
                    project_name: Some(proj_name.clone()),
                    project_root: Some(dir.display().to_string()),
                    path: debug_dir,
                    last_active_days: active_days,
                    recommended_default: true,
                    can_compress_wof: true,
                    allow_fast_purge: true,
                    check_locks: true,
                    min_bytes: 10 * 1024 * 1024,
                    reason_vi: format!(
                        "Dự án Rust chưa sửa {active_days} ngày — bộ đệm debug tái tạo dễ dàng bằng cargo build."
                    ),
                    reason_en: format!(
                        "Rust project idle for {active_days}d — debug cache rebuilds cleanly with cargo build."
                    ),
                });
            }
        } else {
            // Active Rust project: separate safe `incremental` (Green) vs full `debug` (Amber)
            if inc.is_dir() && seen_paths.insert(normalize_for_compare(&inc)) {
                out.push(RawCandidate {
                    ecosystem: AiEcosystem::ProjectBuild,
                    tier: AiSafetyTier::GreenSafe,
                    title: format!("{proj_name} · Rust incremental cache"),
                    project_name: Some(proj_name.clone()),
                    project_root: Some(dir.display().to_string()),
                    path: inc,
                    last_active_days: active_days,
                    recommended_default: true,
                    can_compress_wof: false,
                    allow_fast_purge: true,
                    check_locks: true,
                    min_bytes: 15 * 1024 * 1024,
                    reason_vi: "Bộ đệm biên dịch tăng dần (incremental) phình to theo thời gian — xóa an toàn, giữ nguyên bản build chính.".into(),
                    reason_en: "Rust incremental compilation cache — safe to prune while preserving main build.".into(),
                });
            }
            if debug_dir.is_dir() && seen_paths.insert(normalize_for_compare(&debug_dir)) {
                out.push(RawCandidate {
                    ecosystem: AiEcosystem::ProjectBuild,
                    tier: AiSafetyTier::AmberReview,
                    title: format!("{proj_name} · Rust target\\debug (Dự án đang làm)"),
                    project_name: Some(proj_name.clone()),
                    project_root: Some(dir.display().to_string()),
                    path: debug_dir,
                    last_active_days: active_days,
                    recommended_default: false,
                    can_compress_wof: true,
                    allow_fast_purge: true,
                    check_locks: true,
                    min_bytes: 50 * 1024 * 1024,
                    reason_vi: format!(
                        "Dự án mới dùng {active_days} ngày trước — khuyên Nén WOF hoặc chỉ dọn khi hết ổ."
                    ),
                    reason_en: format!(
                        "Active project ({active_days}d ago) — prefer WOF compression or clean only if low on disk."
                    ),
                });
            }
        }

        if release_dir.is_dir() && seen_paths.insert(normalize_for_compare(&release_dir)) {
            out.push(RawCandidate {
                ecosystem: AiEcosystem::ProjectBuild,
                tier: AiSafetyTier::AmberReview,
                title: format!("{proj_name} · Rust target\\release (Chứa .exe/.msi)"),
                project_name: Some(proj_name.clone()),
                project_root: Some(dir.display().to_string()),
                path: release_dir,
                last_active_days: active_days,
                recommended_default: false,
                can_compress_wof: true,
                allow_fast_purge: true,
                check_locks: true,
                min_bytes: 30 * 1024 * 1024,
                reason_vi: "Chứa tệp phát hành (.exe/.msi) — luôn bỏ tích mặc định để bạn tự quyết định.".into(),
                reason_en: "Contains compiled release binaries (.exe/.msi) — unchecked by default.".into(),
            });
        }
    }

    // 2. Node / Web AI project (`package.json`)
    if dir.join("package.json").is_file() {
        let active_days = compute_project_active_days(dir, "package.json", now);
        for web_cache in [".next", ".nuxt", ".vite", ".turbo", ".parcel-cache"] {
            let p = dir.join(web_cache);
            if p.is_dir() && seen_paths.insert(normalize_for_compare(&p)) {
                out.push(RawCandidate {
                    ecosystem: AiEcosystem::ProjectBuild,
                    tier: AiSafetyTier::GreenSafe,
                    title: format!("{proj_name} · {web_cache} build cache"),
                    project_name: Some(proj_name.clone()),
                    project_root: Some(dir.display().to_string()),
                    path: p,
                    last_active_days: active_days,
                    recommended_default: true,
                    can_compress_wof: false,
                    allow_fast_purge: true,
                    check_locks: true,
                    min_bytes: MIN_AI_CACHE_BYTES,
                    reason_vi: "Bộ đệm biên dịch web tự tái tạo 100% khi chạy npm run dev/build.".into(),
                    reason_en: "Reconstructible frontend build cache.".into(),
                });
            }
        }
        let nm = dir.join("node_modules");
        if nm.is_dir() && seen_paths.insert(normalize_for_compare(&nm)) {
            let stale = active_days >= stale_project_days;
            out.push(RawCandidate {
                ecosystem: AiEcosystem::ProjectBuild,
                tier: AiSafetyTier::AmberReview,
                title: format!(
                    "{proj_name} · node_modules ({})",
                    if stale { "Dự án cũ" } else { "Đang dùng" }
                ),
                project_name: Some(proj_name.clone()),
                project_root: Some(dir.display().to_string()),
                path: nm,
                last_active_days: active_days,
                recommended_default: false,
                can_compress_wof: true,
                allow_fast_purge: true,
                check_locks: true,
                min_bytes: 25 * 1024 * 1024,
                reason_vi: format!(
                    "Dự án hoạt động lần cuối {active_days} ngày trước — cài lại bằng npm install hoặc Nén WOF tại chỗ."
                ),
                reason_en: format!(
                    "Last active {active_days}d ago — reinstallable via npm install or shrink in place via WOF."
                ),
            });
        }
    }

    // 3. Python AI project (`pyproject.toml` or `requirements.txt`)
    let py_marker = if dir.join("pyproject.toml").is_file() {
        Some("pyproject.toml")
    } else if dir.join("requirements.txt").is_file() {
        Some("requirements.txt")
    } else {
        None
    };
    if let Some(marker) = py_marker {
        let active_days = compute_project_active_days(dir, marker, now);
        for cache_sub in ["__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache"] {
            let p = dir.join(cache_sub);
            if p.is_dir() && seen_paths.insert(normalize_for_compare(&p)) {
                out.push(RawCandidate {
                    ecosystem: AiEcosystem::ProjectBuild,
                    tier: AiSafetyTier::GreenSafe,
                    title: format!("{proj_name} · Python {cache_sub}"),
                    project_name: Some(proj_name.clone()),
                    project_root: Some(dir.display().to_string()),
                    path: p,
                    last_active_days: active_days,
                    recommended_default: true,
                    can_compress_wof: false,
                    allow_fast_purge: true,
                    check_locks: false,
                    min_bytes: 1024 * 1024,
                    reason_vi: "Bộ đệm bytecode/linter Python tự tạo lại ngay.".into(),
                    reason_en: "Reconstructible Python bytecode/linter cache.".into(),
                });
            }
        }
        for venv_name in [".venv", "venv"] {
            let p = dir.join(venv_name);
            if p.is_dir() && seen_paths.insert(normalize_for_compare(&p)) {
                out.push(RawCandidate {
                    ecosystem: AiEcosystem::ProjectBuild,
                    tier: AiSafetyTier::AmberReview,
                    title: format!("{proj_name} · Python {venv_name}"),
                    project_name: Some(proj_name.clone()),
                    project_root: Some(dir.display().to_string()),
                    path: p,
                    last_active_days: active_days,
                    recommended_default: false,
                    can_compress_wof: true,
                    allow_fast_purge: true,
                    check_locks: true,
                    min_bytes: 20 * 1024 * 1024,
                    reason_vi: format!(
                        "Môi trường ảo Python (dự án cũ {active_days} ngày) — có thể tạo lại bằng uv/pip hoặc Nén WOF."
                    ),
                    reason_en: format!(
                        "Python virtual environment ({active_days}d idle) — recreatable via uv/pip or WOF-compressible."
                    ),
                });
            }
        }
    }

    // Recurse into child folders (skipping giant/system directories)
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let child_name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if matches!(
            child_name.as_str(),
            "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "$recycle.bin"
                | "system volume information"
                | "recovery"
                | "perflogs"
                | "node_modules"
                | "target"
                | ".git"
                | ".venv"
                | "venv"
                | ".next"
                | "appdata"
                | "steamapps"
                | "riot games"
        ) || child_name.starts_with('.')
        {
            continue;
        }
        walk_ai_projects(
            &entry.path(),
            depth + 1,
            now,
            stale_project_days,
            cancel,
            seen_paths,
            out,
            record_red,
        );
    }
}

/// Validates that a path is eligible for fast parallel `PurgeBuild` (must be a verified build/cache dir).
fn is_verified_fast_purge_dir(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(
        name.as_str(),
        "incremental"
            | "debug"
            | "release"
            | "node_modules"
            | ".next"
            | ".nuxt"
            | ".vite"
            | ".turbo"
            | ".parcel-cache"
            | "__pycache__"
            | ".pytest_cache"
            | ".mypy_cache"
            | ".ruff_cache"
            | ".venv"
            | "venv"
            | "cache"
            | "cacheddata"
            | "gpucache"
            | "code cache"
            | "logs"
            | "_npx"
    ) {
        return true;
    }
    lower.contains("\\ms-playwright\\")
}

/// Executes cleaning or in-place WOF compression on verified AI Coding paths with defense-in-depth
/// Red-Block AI Guard, Anti-TOCTOU, and zero-junction-follow enforcement.
pub fn execute_ai_coding_clean(
    paths: &[String],
    mode: AiCleanMode,
    cancel: &Arc<AtomicBool>,
) -> Result<AiCleanExecutionReport> {
    let started = Instant::now();
    let mut cleaned_count = 0usize;
    let mut blocked_count = 0usize;
    let mut freed_bytes = 0u64;
    let mut deleted_files = 0u64;
    let mut outcomes = Vec::with_capacity(paths.len());

    for raw in paths {
        if cancel.load(Ordering::Relaxed) {
            return Err(DriveShiftError::Cancelled);
        }
        let p = strip_extended_prefix(Path::new(raw));

        // Defense-in-depth Red-Block AI Guard check!
        if let Some(reason) = is_red_blocked_ai_path(&p) {
            blocked_count += 1;
            outcomes.push(AiCleanItemOutcome {
                path: raw.clone(),
                succeeded: false,
                freed_bytes: 0,
                deleted_files: 0,
                code: reason.into(),
                message: format!("Bị chặn bởi Red-Block AI Guard ({reason})."),
            });
            continue;
        }
        if let Err(err) = validate_path_security(&p) {
            blocked_count += 1;
            outcomes.push(AiCleanItemOutcome {
                path: raw.clone(),
                succeeded: false,
                freed_bytes: 0,
                deleted_files: 0,
                code: err.code().into(),
                message: err.message_vi().into(),
            });
            continue;
        }
        if !p.exists() {
            outcomes.push(AiCleanItemOutcome {
                path: raw.clone(),
                succeeded: true,
                freed_bytes: 0,
                deleted_files: 0,
                code: "ALREADY_CLEAN".into(),
                message: "Đường dẫn đã được dọn trước đó.".into(),
            });
            continue;
        }
        if p.is_dir() {
            if let Some(reason) = directory_contains_top_level_red_block(&p) {
                blocked_count += 1;
                outcomes.push(AiCleanItemOutcome {
                    path: raw.clone(),
                    succeeded: false,
                    freed_bytes: 0,
                    deleted_files: 0,
                    code: reason.into(),
                    message: format!("Thư mục chứa tệp nhạy cảm được bảo vệ ({reason})."),
                });
                continue;
            }
        }
        // Protect active Antigravity/Gemini session (<24h) even on direct call!
        let lower_norm = p.to_string_lossy().to_ascii_lowercase();
        if lower_norm.contains("\\.gemini\\antigravity\\brain\\") {
            let newest = newest_mtime_shallow(&p);
            if hours_since(newest, SystemTime::now()) < ACTIVE_AI_SESSION_PROTECT_HOURS {
                blocked_count += 1;
                outcomes.push(AiCleanItemOutcome {
                    path: raw.clone(),
                    succeeded: false,
                    freed_bytes: 0,
                    deleted_files: 0,
                    code: "ACTIVE_AI_SESSION_PROTECTED".into(),
                    message: "Phiên AI đang hoạt động (<24h) — bị khóa bảo vệ tuyệt đối.".into(),
                });
                continue;
            }
        }

        let before_sz = calculate_path_size(&p, cancel).unwrap_or_default();
        let before_size = before_sz.size_bytes;
        let before_files = before_sz.file_count;

        match mode {
            AiCleanMode::CompressWof => {
                if !p.is_dir() {
                    blocked_count += 1;
                    outcomes.push(AiCleanItemOutcome {
                        path: raw.clone(),
                        succeeded: false,
                        freed_bytes: 0,
                        deleted_files: 0,
                        code: "NOT_A_DIRECTORY".into(),
                        message: "Nén WOF chỉ hỗ trợ thư mục.".into(),
                    });
                    continue;
                }
                match compress_folder_in_place(&p, CompressionAlgorithm::Xpress8k, false, cancel) {
                    Ok(rep) => {
                        let pct = if rep.on_disk_bytes_before > 0 {
                            (rep.bytes_saved as f64 / rep.on_disk_bytes_before as f64) * 100.0
                        } else {
                            0.0
                        };
                        cleaned_count += 1;
                        freed_bytes = freed_bytes.saturating_add(rep.bytes_saved);
                        outcomes.push(AiCleanItemOutcome {
                            path: raw.clone(),
                            succeeded: true,
                            freed_bytes: rep.bytes_saved,
                            deleted_files: 0,
                            code: "COMPRESSED_WOF".into(),
                            message: format!(
                                "Đã nén trong suốt NTFS WOF (tiết kiệm {pct:.1}%)."
                            ),
                        });
                    }
                    Err(e) => {
                        blocked_count += 1;
                        outcomes.push(AiCleanItemOutcome {
                            path: raw.clone(),
                            succeeded: false,
                            freed_bytes: 0,
                            deleted_files: 0,
                            code: e.code().into(),
                            message: e.to_string(),
                        });
                    }
                }
            }
            AiCleanMode::Recycle => {
                if let Err(e) = verify_handle_path_unchanged(&p, &p, false) {
                    blocked_count += 1;
                    outcomes.push(AiCleanItemOutcome {
                        path: raw.clone(),
                        succeeded: false,
                        freed_bytes: 0,
                        deleted_files: 0,
                        code: e.code().into(),
                        message: e.to_string(),
                    });
                    continue;
                }
                match move_to_recycle_bin(&p) {
                    Ok(()) => {
                        cleaned_count += 1;
                        freed_bytes = freed_bytes.saturating_add(before_size);
                        deleted_files = deleted_files.saturating_add(before_files.max(1));
                        outcomes.push(AiCleanItemOutcome {
                            path: raw.clone(),
                            succeeded: true,
                            freed_bytes: before_size,
                            deleted_files: before_files.max(1),
                            code: "RECYCLED".into(),
                            message: "Đã đưa an toàn vào Thùng rác Windows (khôi phục được).".into(),
                        });
                    }
                    Err(e) => {
                        blocked_count += 1;
                        outcomes.push(AiCleanItemOutcome {
                            path: raw.clone(),
                            succeeded: false,
                            freed_bytes: 0,
                            deleted_files: 0,
                            code: e.code().into(),
                            message: e.to_string(),
                        });
                    }
                }
            }
            AiCleanMode::PurgeBuild => {
                if !p.is_dir() || !is_verified_fast_purge_dir(&p) {
                    blocked_count += 1;
                    outcomes.push(AiCleanItemOutcome {
                        path: raw.clone(),
                        succeeded: false,
                        freed_bytes: 0,
                        deleted_files: 0,
                        code: "FAST_PURGE_NOT_ALLOWED".into(),
                        message:
                            "Đường dẫn này không phải thư mục build/cache — vui lòng dùng chế độ Thùng rác."
                                .into(),
                    });
                    continue;
                }
                if let Err(e) = verify_handle_path_unchanged(&p, &p, false) {
                    blocked_count += 1;
                    outcomes.push(AiCleanItemOutcome {
                        path: raw.clone(),
                        succeeded: false,
                        freed_bytes: 0,
                        deleted_files: 0,
                        code: e.code().into(),
                        message: e.to_string(),
                    });
                    continue;
                }
                let (del_files, ok_all) = fast_delete_tree_safe(&p, cancel);
                let after_size = if p.exists() {
                    calculate_path_size(&p, cancel)
                        .map(|s| s.size_bytes)
                        .unwrap_or(0)
                } else {
                    0
                };
                let saved = before_size.saturating_sub(after_size);
                cleaned_count += 1;
                freed_bytes = freed_bytes.saturating_add(saved);
                deleted_files = deleted_files.saturating_add(del_files);
                outcomes.push(AiCleanItemOutcome {
                    path: raw.clone(),
                    succeeded: ok_all || saved > 0,
                    freed_bytes: saved,
                    deleted_files: del_files,
                    code: if ok_all { "PURGED" } else { "PARTIAL_LOCKED" }.into(),
                    message: if ok_all {
                        "Đã xóa nhanh sạch sẽ thư mục build/cache.".into()
                    } else {
                        "Đã dọn phần lớn; một vài tệp đang bị tiến trình khóa được bỏ qua an toàn.".into()
                    },
                });
            }
        }
    }

    let freed_mb = freed_bytes as f64 / (1024.0 * 1024.0);
    let action_vi = match mode {
        AiCleanMode::Recycle => "đưa vào Thùng rác",
        AiCleanMode::PurgeBuild => "dọn sạch",
        AiCleanMode::CompressWof => "nén trong suốt WOF",
    };
    let action_en = match mode {
        AiCleanMode::Recycle => "recycled",
        AiCleanMode::PurgeBuild => "purged",
        AiCleanMode::CompressWof => "WOF-compressed",
    };

    Ok(AiCleanExecutionReport {
        mode,
        cleaned_count,
        blocked_count,
        freed_bytes,
        deleted_files,
        outcomes,
        duration_ms: started.elapsed().as_millis() as u64,
        message_vi: format!(
            "Đã {action_vi} {cleaned_count} mục, giải phóng {freed_mb:.1} MB{}.",
            if blocked_count > 0 {
                format!(" ({blocked_count} mục bị khóa bảo vệ)")
            } else {
                String::new()
            }
        ),
        message_en: format!(
            "{action_en} {cleaned_count} item(s), reclaimed {freed_mb:.1} MB{}.",
            if blocked_count > 0 {
                format!(" ({blocked_count} protected/skipped)")
            } else {
                String::new()
            }
        ),
    })
}

/// Safe parallel Win32 tree deletion that NEVER traverses NTFS Junctions/Symlinks or Red-Block files.
fn fast_delete_tree_safe(root: &Path, cancel: &Arc<AtomicBool>) -> (u64, bool) {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(cur) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return (0, false);
        }
        if is_junction(&cur) {
            continue;
        }
        dirs.push(cur.clone());
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if is_red_blocked_ai_path(&p).is_some() {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !is_junction(&p) {
                    stack.push(p);
                }
            } else {
                files.push(p);
            }
        }
    }

    let deleted_counter = AtomicU64::new(0);
    let any_failed = AtomicBool::new(false);

    files.par_iter().for_each(|f| {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let ext = to_extended_path(f);
        let wide = to_wide_null(&ext);
        unsafe {
            let _ = SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_NORMAL);
            if DeleteFileW(PCWSTR(wide.as_ptr())).is_ok() {
                deleted_counter.fetch_add(1, Ordering::Relaxed);
            } else {
                any_failed.store(true, Ordering::Relaxed);
            }
        }
    });

    // Remove directories deepest-first
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in dirs {
        let ext = to_extended_path(&d);
        let wide = to_wide_null(&ext);
        unsafe {
            let _ = SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_NORMAL);
            if RemoveDirectoryW(PCWSTR(wide.as_ptr())).is_err() {
                any_failed.store(true, Ordering::Relaxed);
            }
        }
    }

    let _ = Duration::from_millis(0);
    (
        deleted_counter.load(Ordering::Relaxed),
        !any_failed.load(Ordering::Relaxed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn red_block_ai_guard_blocks_all_secrets_configs_and_git() {
        let tmp = tempfile::tempdir().unwrap();
        let must_block = [
            ".env",
            ".env.local",
            ".env.production",
            "mcp_config.json",
            "settings.json",
            "SKILL.md",
            "AGENTS.md",
            "CLAUDE.md",
            ".cursorrules",
            "credentials.json",
            "auth_token.json",
            "private.pem",
            "id_rsa",
        ];
        for name in must_block {
            let p = tmp.path().join(name);
            fs::write(&p, b"secret").unwrap();
            assert!(
                is_red_blocked_ai_path(&p).is_some(),
                "CRITICAL: Red-Block AI Guard MUST block {name}"
            );
        }
        let git_dir = tmp.path().join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        assert!(is_red_blocked_ai_path(&git_dir).is_some());
    }

    #[test]
    fn playwright_keeps_newest_revision_and_flags_older_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let pw = tmp.path().join("ms-playwright");
        let old_chr = pw.join("chromium-1140");
        let new_chr = pw.join("chromium-1208");
        fs::create_dir_all(&old_chr).unwrap();
        fs::create_dir_all(&new_chr).unwrap();
        fs::write(old_chr.join("bin.dat"), vec![0u8; 3 * 1024 * 1024]).unwrap();
        fs::write(new_chr.join("bin.dat"), vec![0u8; 3 * 1024 * 1024]).unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let rep = scan_ai_coding_footprint_with_env(
            None,
            None,
            Some(tmp.path()),
            &[],
            14,
            &cancel,
        )
        .unwrap();
        assert_eq!(rep.items.len(), 1);
        assert!(rep.items[0].path.contains("chromium-1140"));
        assert!(!rep.items[0].path.contains("chromium-1208"));
        assert_eq!(rep.items[0].tier, AiSafetyTier::GreenSafe);
    }

    #[test]
    fn execute_ai_clean_refuses_red_blocked_files_even_if_forced() {
        let tmp = tempfile::tempdir().unwrap();
        let env_file = tmp.path().join(".env");
        let mcp = tmp.path().join("mcp_config.json");
        fs::write(&env_file, b"API_KEY=supersecret").unwrap();
        fs::write(&mcp, b"{}").unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let rep = execute_ai_coding_clean(
            &[
                env_file.display().to_string(),
                mcp.display().to_string(),
            ],
            AiCleanMode::Recycle,
            &cancel,
        )
        .unwrap();

        assert_eq!(rep.cleaned_count, 0);
        assert_eq!(rep.blocked_count, 2);
        assert!(env_file.exists(), ".env MUST survive!");
        assert!(mcp.exists(), "mcp_config.json MUST survive!");
    }

    #[test]
    fn active_antigravity_session_under_24h_is_protected() {
        let tmp = tempfile::tempdir().unwrap();
        let brain = tmp
            .path()
            .join(".gemini")
            .join("antigravity")
            .join("brain")
            .join("active-conv-12345678");
        let scratch = brain.join("scratch");
        fs::create_dir_all(&scratch).unwrap();
        fs::write(scratch.join("dump.bin"), vec![1u8; 2 * 1024 * 1024]).unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let rep = scan_ai_coding_footprint_with_env(
            Some(tmp.path()),
            None,
            None,
            &[],
            14,
            &cancel,
        )
        .unwrap();
        assert_eq!(rep.items.len(), 0, "Active <24h AI session MUST NOT appear as cleanable");
        assert_eq!(rep.protected_summary.active_sessions_protected, 1);
    }
}
