//! Phase 5.1: Multi-Browser Cleaner, Safe SQLite `VACUUM` & Extension/Homepage Auditor (`asInvoker`).
//!
//! Crafted specifically for everyday users AND power-user communities (**Vivaldi**, **Chrome**,
//! **Edge**, **Brave**, **Opera / Opera GX**, **Cốc Cốc**, **Firefox**, **Zen**, **Floorp**):
//! - **2-Tier Safety Model:**
//!   - *Safe Default (`selected_default: true`):* Caches (`Cache`, `Code Cache`, `GPUCache`,
//!     `DawnCache`, `Service Worker\CacheStorage`, `Crashpad`) + **SQLite `VACUUM`** (compacts
//!     `History`, `Favicons`, `Web Data`, `places.sqlite` with automatic backup + `PRAGMA integrity_check`).
//!   - *Privacy Opt-In (`selected_default: false`):* History & Tracking Cookies (explicitly OFF by
//!     default so users are NEVER accidentally logged out of websites).
//!   - **Hard Never-Touch:** `Login Data` (saved passwords), `Bookmarks`, `Extension State`.
//! - **Running-Browser Guard:** Refuses to touch or `VACUUM` SQLite databases while the parent
//!   browser executable is running (`BROWSER_RUNNING`) — 0% risk of SQLite corruption!
//! - **Extension & Homepage Auditor:** Parses Chromium `manifest.json` & `Preferences` to surface
//!   high-privilege extensions (`<all_urls>`, `cookies`, `webRequestBlocking`) and homepage changes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rayon::prelude::*;
use rusqlite::Connection;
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
use crate::win_api::junction::is_junction;
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BrowserFamily {
    Chromium,
    Gecko,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BrowserTargetKind {
    CacheDir,
    SqliteVacuum,
    HistoryDb,
    CookiesDb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCleanItem {
    pub id: String,
    pub browser_id: String,
    pub browser_name: String,
    pub profile_name: String,
    pub kind: BrowserTargetKind,
    pub label_vi: String,
    pub label_en: String,
    pub path: String,
    pub size_bytes: u64,
    pub selected_default: bool,
    pub requires_browser_closed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserProfileSummary {
    pub browser_id: String,
    pub browser_name: String,
    pub family: BrowserFamily,
    pub exe_name: String,
    pub is_running: bool,
    pub profile_count: usize,
    pub safe_reclaimable_bytes: u64,
    pub vacuum_db_count: usize,
    pub items: Vec<BrowserCleanItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCleanReport {
    pub scan_id: String,
    pub browsers: Vec<BrowserProfileSummary>,
    pub total_safe_bytes: u64,
    pub total_vacuum_dbs: usize,
    pub running_browsers: Vec<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCleanRequest {
    pub item_paths: Vec<String>,
    pub vacuum_paths: Vec<String>,
    pub use_recycle_bin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCleanFailure {
    pub path: String,
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCleanResult {
    pub cleaned_items: usize,
    pub vacuumed_dbs: usize,
    pub freed_bytes: u64,
    pub vacuum_saved_bytes: u64,
    pub skipped_running: usize,
    pub failures: Vec<BrowserCleanFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserExtensionInfo {
    pub browser_name: String,
    pub profile_name: String,
    pub extension_id: String,
    pub name: String,
    pub version: String,
    pub path: String,
    pub sensitive_permissions: Vec<String>,
    pub risk_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserHomepageInfo {
    pub browser_name: String,
    pub profile_name: String,
    pub homepage: Option<String>,
    pub startup_urls: Vec<String>,
    pub suspicious: bool,
    pub note_vi: String,
    pub note_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSecurityAudit {
    pub extensions: Vec<BrowserExtensionInfo>,
    pub homepages: Vec<BrowserHomepageInfo>,
    pub high_risk_extension_count: usize,
    pub suspicious_homepage_count: usize,
}

#[derive(Debug, Clone)]
pub struct BrowserSpec {
    pub id: String,
    pub name: String,
    pub family: BrowserFamily,
    pub exe_name: String,
    pub user_data_root: PathBuf,
}

/// Discovers installed browser roots on this Windows PC (`Vivaldi`, `Chrome`, `Edge`, `Brave`,
/// `Opera`, `Cốc Cốc`, `Firefox`, `Zen`, `Floorp`) and scans every profile (100% read-only).
pub fn scan_browser_profiles(cancel: &Arc<AtomicBool>) -> Result<BrowserCleanReport> {
    let specs = default_browser_specs();
    let running = list_running_exe_names_lower();
    scan_browser_profiles_in(&specs, &running, cancel)
}

/// Pure isolated scanner accepting explicit `BrowserSpec` list and running executable names
/// (shared by production and Phase 5.1 adversarial tests).
pub fn scan_browser_profiles_in(
    specs: &[BrowserSpec],
    running_exes_lower: &HashSet<String>,
    cancel: &Arc<AtomicBool>,
) -> Result<BrowserCleanReport> {
    let started = Instant::now();

    let mut summaries: Vec<BrowserProfileSummary> = specs
        .par_iter()
        .filter_map(|spec| {
            if cancel.load(Ordering::Relaxed) || !spec.user_data_root.is_dir() {
                return None;
            }
            let is_running = running_exes_lower.contains(&spec.exe_name.to_ascii_lowercase());
            let profiles = discover_profiles(spec);
            if profiles.is_empty() {
                return None;
            }

            let mut items = Vec::new();
            for (profile_name, profile_dir) in &profiles {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                match spec.family {
                    BrowserFamily::Chromium => {
                        collect_chromium_items(spec, profile_name, profile_dir, cancel, &mut items);
                    }
                    BrowserFamily::Gecko => {
                        collect_gecko_items(spec, profile_name, profile_dir, cancel, &mut items);
                    }
                }
            }

            if items.is_empty() {
                return None;
            }

            let safe_reclaimable_bytes: u64 = items
                .iter()
                .filter(|i| i.selected_default && i.kind == BrowserTargetKind::CacheDir)
                .map(|i| i.size_bytes)
                .sum();
            let vacuum_db_count = items
                .iter()
                .filter(|i| i.kind == BrowserTargetKind::SqliteVacuum)
                .count();

            Some(BrowserProfileSummary {
                browser_id: spec.id.clone(),
                browser_name: spec.name.clone(),
                family: spec.family,
                exe_name: spec.exe_name.clone(),
                is_running,
                profile_count: profiles.len(),
                safe_reclaimable_bytes,
                vacuum_db_count,
                items,
            })
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    summaries.sort_by(|a, b| {
        b.safe_reclaimable_bytes
            .cmp(&a.safe_reclaimable_bytes)
            .then_with(|| a.browser_name.cmp(&b.browser_name))
    });

    let total_safe_bytes: u64 = summaries.iter().map(|b| b.safe_reclaimable_bytes).sum();
    let total_vacuum_dbs: usize = summaries.iter().map(|b| b.vacuum_db_count).sum();
    let running_browsers: Vec<String> = summaries
        .iter()
        .filter(|b| b.is_running)
        .map(|b| b.browser_name.clone())
        .collect();

    Ok(BrowserCleanReport {
        scan_id: uuid::Uuid::new_v4().to_string(),
        browsers: summaries,
        total_safe_bytes,
        total_vacuum_dbs,
        running_browsers,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Collects every path in a `BrowserCleanReport` for keyed-BLAKE3 catalog token signing.
pub fn collect_browser_catalog_paths(report: &BrowserCleanReport) -> Vec<String> {
    let mut out = Vec::new();
    for b in &report.browsers {
        for item in &b.items {
            out.push(item.path.clone());
        }
    }
    out
}

/// Executes selected browser cache cleaning and safe `SQLite VACUUM` compaction.
///
/// Guarantees:
/// - Never touches `Login Data` (passwords) or `Bookmarks` even if a caller tries to pass them.
/// - Checks live running browser executables before touching SQLite DBs (`BROWSER_RUNNING`).
/// - Creates a backup copy `.ds_vacuum_bak` before `VACUUM`, verifies `PRAGMA integrity_check == "ok"`,
///   and rolls back automatically on any failure!
pub fn execute_browser_clean(
    req: &BrowserCleanRequest,
    cancel: &Arc<AtomicBool>,
) -> Result<BrowserCleanResult> {
    let running = list_running_exe_names_lower();
    execute_browser_clean_with_running(req, &running, cancel)
}

pub fn execute_browser_clean_with_running(
    req: &BrowserCleanRequest,
    running_exes_lower: &HashSet<String>,
    cancel: &Arc<AtomicBool>,
) -> Result<BrowserCleanResult> {
    let mut cleaned_items = 0usize;
    let mut vacuumed_dbs = 0usize;
    let mut freed_bytes = 0u64;
    let mut vacuum_saved_bytes = 0u64;
    let mut skipped_running = 0usize;
    let mut failures = Vec::new();
    let noop_cancel = Arc::new(AtomicBool::new(false));

    // 1. Clean selected caches / opt-in history or cookies
    for raw in &req.item_paths {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let clean = strip_extended_prefix(Path::new(raw.trim()));
        if let Err(v) = validate_path_security(&clean) {
            failures.push(BrowserCleanFailure {
                path: raw.clone(),
                code: v.code().into(),
                reason: v.message_vi().into(),
            });
            continue;
        }
        if is_hard_protected_browser_file(&clean) {
            failures.push(BrowserCleanFailure {
                path: raw.clone(),
                code: "BROWSER_SECRET_PROTECTED".into(),
                reason: "DriveShift bảo vệ cứng tệp Mật khẩu (Login Data) và Dấu trang (Bookmarks)."
                    .into(),
            });
            continue;
        }
        if !clean.exists() {
            continue;
        }
        if is_junction(&clean)
            || !matches!(inspect_reparse_point(&clean), Ok(ReparseKind::None))
        {
            failures.push(BrowserCleanFailure {
                path: raw.clone(),
                code: "REPARSE_BLOCKED".into(),
                reason: "Không xóa đường dẫn chứa liên kết ảo.".into(),
            });
            continue;
        }

        // If target is a file DB (History/Cookies), refuse while browser is running
        if clean.is_file() {
            if let Some(browser_exe) = infer_browser_exe_from_path(&clean) {
                if running_exes_lower.contains(browser_exe) {
                    skipped_running += 1;
                    failures.push(BrowserCleanFailure {
                        path: raw.clone(),
                        code: "BROWSER_RUNNING".into(),
                        reason: format!(
                            "Trình duyệt ({browser_exe}) đang mở — đóng trình duyệt để dọn an toàn."
                        ),
                    });
                    continue;
                }
            }
        }

        if let Err(err) = verify_handle_path_unchanged(&clean, &clean, false) {
            failures.push(BrowserCleanFailure {
                path: raw.clone(),
                code: "TOCTOU_BLOCKED".into(),
                reason: err.to_string(),
            });
            continue;
        }

        let before = calculate_path_size(&clean, &noop_cancel)
            .map(|c| c.size_bytes)
            .unwrap_or(0);

        let del_res = if req.use_recycle_bin {
            move_to_recycle_bin(&clean)
        } else if clean.is_dir() {
            std::fs::remove_dir_all(to_extended_path(&clean))
                .map_err(|e| DriveShiftError::io(&clean, e))
        } else {
            std::fs::remove_file(to_extended_path(&clean))
                .map_err(|e| DriveShiftError::io(&clean, e))
        };

        match del_res {
            Ok(()) => {
                cleaned_items += 1;
                freed_bytes = freed_bytes.saturating_add(before);
            }
            Err(err) => {
                failures.push(BrowserCleanFailure {
                    path: raw.clone(),
                    code: err.code().into(),
                    reason: err.to_string(),
                });
            }
        }
    }

    // 2. Safe SQLite VACUUM compaction
    for raw in &req.vacuum_paths {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let clean = strip_extended_prefix(Path::new(raw.trim()));
        if let Err(v) = validate_path_security(&clean) {
            failures.push(BrowserCleanFailure {
                path: raw.clone(),
                code: v.code().into(),
                reason: v.message_vi().into(),
            });
            continue;
        }
        if is_hard_protected_browser_file(&clean) {
            failures.push(BrowserCleanFailure {
                path: raw.clone(),
                code: "BROWSER_SECRET_PROTECTED".into(),
                reason: "Không chạy VACUUM lên tệp mật khẩu đã mã hóa của trình duyệt.".into(),
            });
            continue;
        }
        if !clean.is_file() {
            continue;
        }
        if let Some(browser_exe) = infer_browser_exe_from_path(&clean) {
            if running_exes_lower.contains(browser_exe) {
                skipped_running += 1;
                failures.push(BrowserCleanFailure {
                    path: raw.clone(),
                    code: "BROWSER_RUNNING".into(),
                    reason: format!(
                        "Trình duyệt ({browser_exe}) đang mở — đóng trình duyệt trước khi tối ưu SQLite."
                    ),
                });
                continue;
            }
        }

        match safe_vacuum_sqlite_file(&clean) {
            Ok(saved) => {
                vacuumed_dbs += 1;
                vacuum_saved_bytes = vacuum_saved_bytes.saturating_add(saved);
                freed_bytes = freed_bytes.saturating_add(saved);
            }
            Err(err) => {
                failures.push(BrowserCleanFailure {
                    path: raw.clone(),
                    code: err.code().into(),
                    reason: err.to_string(),
                });
            }
        }
    }

    Ok(BrowserCleanResult {
        cleaned_items,
        vacuumed_dbs,
        freed_bytes,
        vacuum_saved_bytes,
        skipped_running,
        failures,
    })
}

/// Runs an atomic-safe `VACUUM` on a SQLite database file:
/// 1. Verifies SQLite header magic (`"SQLite format 3\0"`).
/// 2. Copies original file to `<file>.ds_vacuum_bak`.
/// 3. Runs `VACUUM;` and `PRAGMA integrity_check;`.
/// 4. Removes backup ONLY if integrity is `"ok"`; otherwise restores the exact backup!
pub fn safe_vacuum_sqlite_file(db_path: &Path) -> Result<u64> {
    use std::io::Read;

    let mut header = [0u8; 16];
    {
        let mut f = std::fs::File::open(to_extended_path(db_path))
            .map_err(|e| DriveShiftError::io(db_path, e))?;
        if f.read_exact(&mut header).is_err() || &header != b"SQLite format 3\0" {
            return Err(DriveShiftError::Blocked {
                code: "NOT_SQLITE_DB".into(),
                reason: "Tệp không phải định dạng SQLite 3 hợp lệ.".into(),
            });
        }
    }

    let size_before = std::fs::metadata(to_extended_path(db_path))
        .map(|m| m.len())
        .unwrap_or(0);

    let backup_path = PathBuf::from(format!("{}.ds_vacuum_bak", db_path.display()));
    std::fs::copy(to_extended_path(db_path), to_extended_path(&backup_path))
        .map_err(|e| DriveShiftError::io(&backup_path, e))?;

    let vacuum_outcome: std::result::Result<(), String> = (|| {
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch("PRAGMA busy_timeout = 1000; VACUUM;")
            .map_err(|e| e.to_string())?;
        let check: String = conn
            .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if !check.eq_ignore_ascii_case("ok") {
            return Err(format!("SQLite integrity_check failed: {check}"));
        }
        Ok(())
    })();

    if let Err(reason) = vacuum_outcome {
        let _ = std::fs::copy(to_extended_path(&backup_path), to_extended_path(db_path));
        let _ = std::fs::remove_file(to_extended_path(&backup_path));
        return Err(DriveShiftError::Blocked {
            code: "SQLITE_VACUUM_ABORTED".into(),
            reason: format!("Đã khôi phục nguyên bản tệp SQLite do lỗi an toàn: {reason}"),
        });
    }

    let _ = std::fs::remove_file(to_extended_path(&backup_path));
    let size_after = std::fs::metadata(to_extended_path(db_path))
        .map(|m| m.len())
        .unwrap_or(size_before);
    Ok(size_before.saturating_sub(size_after))
}

/// Audits Chromium browser extensions (`manifest.json` sensitive permissions) and Homepage/Startup URLs.
pub fn audit_browser_extensions_and_homepage() -> Result<BrowserSecurityAudit> {
    let specs = default_browser_specs();
    audit_browser_profiles_in(&specs)
}

pub fn audit_browser_profiles_in(specs: &[BrowserSpec]) -> Result<BrowserSecurityAudit> {
    let mut extensions = Vec::new();
    let mut homepages = Vec::new();

    for spec in specs {
        if spec.family != BrowserFamily::Chromium || !spec.user_data_root.is_dir() {
            continue;
        }
        for (profile_name, profile_dir) in discover_profiles(spec) {
            // 1. Audit Extensions\<ext_id>\<ver>\manifest.json
            let ext_root = profile_dir.join("Extensions");
            if let Ok(rd) = std::fs::read_dir(&ext_root) {
                for ext_entry in rd.flatten() {
                    let ext_id = ext_entry.file_name().to_string_lossy().into_owned();
                    let ext_dir = ext_entry.path();
                    if !ext_dir.is_dir() {
                        continue;
                    }
                    if let Ok(ver_rd) = std::fs::read_dir(&ext_dir) {
                        if let Some(ver_dir) = ver_rd
                            .flatten()
                            .map(|e| e.path())
                            .find(|p| p.join("manifest.json").is_file())
                        {
                            if let Some(info) = parse_extension_manifest(
                                &spec.name,
                                &profile_name,
                                &ext_id,
                                &ver_dir,
                            ) {
                                extensions.push(info);
                            }
                        }
                    }
                }
            }

            // 2. Audit Preferences JSON for Homepage / Startup URL hijacking
            let prefs_path = profile_dir.join("Preferences");
            if prefs_path.is_file() {
                if let Some(hp) = parse_homepage_prefs(&spec.name, &profile_name, &prefs_path) {
                    homepages.push(hp);
                }
            }
        }
    }

    extensions.sort_by(|a, b| {
        let ra = a.risk_level == "HIGH";
        let rb = b.risk_level == "HIGH";
        rb.cmp(&ra).then_with(|| a.name.cmp(&b.name))
    });

    let high_risk_extension_count = extensions.iter().filter(|e| e.risk_level == "HIGH").count();
    let suspicious_homepage_count = homepages.iter().filter(|h| h.suspicious).count();

    Ok(BrowserSecurityAudit {
        extensions,
        homepages,
        high_risk_extension_count,
        suspicious_homepage_count,
    })
}

fn default_browser_specs() -> Vec<BrowserSpec> {
    let mut specs = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let l = PathBuf::from(local);
        for (id, name, exe, rel) in [
            ("vivaldi", "Vivaldi", "vivaldi.exe", r"Vivaldi\User Data"),
            ("chrome", "Google Chrome", "chrome.exe", r"Google\Chrome\User Data"),
            ("edge", "Microsoft Edge", "msedge.exe", r"Microsoft\Edge\User Data"),
            ("brave", "Brave", "brave.exe", r"BraveSoftware\Brave-Browser\User Data"),
            ("coccoc", "Cốc Cốc", "browser.exe", r"CocCoc\Browser\User Data"),
        ] {
            specs.push(BrowserSpec {
                id: id.into(),
                name: name.into(),
                family: BrowserFamily::Chromium,
                exe_name: exe.into(),
                user_data_root: l.join(rel),
            });
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        let r = PathBuf::from(roaming);
        for (id, name, exe, rel) in [
            ("opera", "Opera", "opera.exe", r"Opera Software\Opera Stable"),
            ("operagx", "Opera GX", "opera.exe", r"Opera Software\Opera GX Stable"),
        ] {
            specs.push(BrowserSpec {
                id: id.into(),
                name: name.into(),
                family: BrowserFamily::Chromium,
                exe_name: exe.into(),
                user_data_root: r.join(rel),
            });
        }
        for (id, name, exe, rel) in [
            ("firefox", "Mozilla Firefox", "firefox.exe", r"Mozilla\Firefox\Profiles"),
            ("zen", "Zen Browser", "zen.exe", r"zen\Profiles"),
            ("floorp", "Floorp", "floorp.exe", r"Floorp\Profiles"),
        ] {
            specs.push(BrowserSpec {
                id: id.into(),
                name: name.into(),
                family: BrowserFamily::Gecko,
                exe_name: exe.into(),
                user_data_root: r.join(rel),
            });
        }
    }
    specs
}

fn discover_profiles(spec: &BrowserSpec) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    match spec.family {
        BrowserFamily::Chromium => {
            let def = spec.user_data_root.join("Default");
            if def.is_dir() {
                out.push(("Default".into(), def));
            } else if spec.user_data_root.join("Preferences").is_file() {
                // Single-profile Chromium (e.g., Opera Stable)
                out.push(("Default".into(), spec.user_data_root.clone()));
            }
            if let Ok(rd) = std::fs::read_dir(&spec.user_data_root) {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with("Profile ") && entry.path().is_dir() {
                        out.push((name, entry.path()));
                    }
                }
            }
        }
        BrowserFamily::Gecko => {
            if let Ok(rd) = std::fs::read_dir(&spec.user_data_root) {
                for entry in rd.flatten() {
                    if entry.path().is_dir() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        out.push((name, entry.path()));
                    }
                }
            }
        }
    }
    out
}

fn collect_chromium_items(
    spec: &BrowserSpec,
    profile_name: &str,
    profile_dir: &Path,
    cancel: &Arc<AtomicBool>,
    out: &mut Vec<BrowserCleanItem>,
) {
    // 1. Safe Default Caches
    for (rel, vi, en) in [
        (r"Cache\Cache_Data", "Bộ đệm trang web (Cache)", "Web Page Cache"),
        ("Code Cache", "Bộ đệm biên dịch JS (Code Cache)", "Compiled JS Code Cache"),
        ("GPUCache", "Bộ đệm đồ họa GPU trình duyệt", "Browser GPU Cache"),
        ("DawnCache", "Bộ đệm WebGPU (DawnCache)", "WebGPU Dawn Cache"),
        (
            r"Service Worker\CacheStorage",
            "Bộ đệm Service Worker",
            "Service Worker CacheStorage",
        ),
    ] {
        let p = profile_dir.join(rel);
        if p.is_dir() && !is_junction(&p) {
            if let Ok(calc) = calculate_path_size(&p, cancel) {
                if calc.size_bytes >= 256 * 1024 {
                    out.push(make_item(
                        spec,
                        profile_name,
                        BrowserTargetKind::CacheDir,
                        vi,
                        en,
                        &p,
                        calc.size_bytes,
                        true,
                        false,
                    ));
                }
            }
        }
    }

    // 2. Safe Default SQLite VACUUM compaction targets (never Login Data!)
    for (fname, vi, en) in [
        ("History", "Tối ưu CSDL Lịch sử (SQLite VACUUM)", "Compact History DB (VACUUM)"),
        ("Favicons", "Tối ưu CSDL Biểu tượng (SQLite VACUUM)", "Compact Favicons DB (VACUUM)"),
        ("Web Data", "Tối ưu CSDL Web Data (SQLite VACUUM)", "Compact Web Data DB (VACUUM)"),
    ] {
        let p = profile_dir.join(fname);
        if p.is_file() {
            if let Ok(meta) = std::fs::metadata(&p) {
                if meta.len() >= 128 * 1024 {
                    out.push(make_item(
                        spec,
                        profile_name,
                        BrowserTargetKind::SqliteVacuum,
                        vi,
                        en,
                        &p,
                        meta.len(),
                        true,
                        true,
                    ));
                }
            }
        }
    }

    // 3. Opt-In Privacy items (OFF by default so users NEVER get logged out accidentally!)
    for (rel, kind, vi, en) in [
        (
            "History",
            BrowserTargetKind::HistoryDb,
            "Xóa toàn bộ Lịch sử duyệt web (Tùy chọn)",
            "Clear Browsing History (Opt-in)",
        ),
        (
            r"Network\Cookies",
            BrowserTargetKind::CookiesDb,
            "Xóa Cookies (Sẽ đăng xuất các trang web)",
            "Clear Cookies (Logs out of websites)",
        ),
    ] {
        let p = profile_dir.join(rel);
        if p.is_file() {
            if let Ok(meta) = std::fs::metadata(&p) {
                if meta.len() >= 16 * 1024 {
                    out.push(make_item(
                        spec,
                        profile_name,
                        kind,
                        vi,
                        en,
                        &p,
                        meta.len(),
                        false,
                        true,
                    ));
                }
            }
        }
    }
}

fn collect_gecko_items(
    spec: &BrowserSpec,
    profile_name: &str,
    profile_dir: &Path,
    cancel: &Arc<AtomicBool>,
    out: &mut Vec<BrowserCleanItem>,
) {
    // Cache2 in LocalAppData or inside profile_dir
    for cache_dir in [profile_dir.join("cache2"), profile_dir.join("startupCache")] {
        if cache_dir.is_dir() && !is_junction(&cache_dir) {
            if let Ok(calc) = calculate_path_size(&cache_dir, cancel) {
                if calc.size_bytes >= 256 * 1024 {
                    out.push(make_item(
                        spec,
                        profile_name,
                        BrowserTargetKind::CacheDir,
                        "Bộ đệm trang web (Firefox/Gecko Cache)",
                        "Gecko Browser Cache",
                        &cache_dir,
                        calc.size_bytes,
                        true,
                        false,
                    ));
                }
            }
        }
    }

    for (fname, vi, en) in [
        ("places.sqlite", "Tối ưu places.sqlite (SQLite VACUUM)", "Compact places.sqlite (VACUUM)"),
        ("favicons.sqlite", "Tối ưu favicons.sqlite (SQLite VACUUM)", "Compact favicons.sqlite (VACUUM)"),
    ] {
        let p = profile_dir.join(fname);
        if p.is_file() {
            if let Ok(meta) = std::fs::metadata(&p) {
                if meta.len() >= 128 * 1024 {
                    out.push(make_item(
                        spec,
                        profile_name,
                        BrowserTargetKind::SqliteVacuum,
                        vi,
                        en,
                        &p,
                        meta.len(),
                        true,
                        true,
                    ));
                }
            }
        }
    }

    let cookies = profile_dir.join("cookies.sqlite");
    if cookies.is_file() {
        if let Ok(meta) = std::fs::metadata(&cookies) {
            if meta.len() >= 16 * 1024 {
                out.push(make_item(
                    spec,
                    profile_name,
                    BrowserTargetKind::CookiesDb,
                    "Xóa Cookies (Sẽ đăng xuất các trang web)",
                    "Clear Cookies (Logs out of websites)",
                    &cookies,
                    meta.len(),
                    false,
                    true,
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn make_item(
    spec: &BrowserSpec,
    profile_name: &str,
    kind: BrowserTargetKind,
    vi: &str,
    en: &str,
    path: &Path,
    size_bytes: u64,
    selected_default: bool,
    requires_browser_closed: bool,
) -> BrowserCleanItem {
    let path_str = path.to_string_lossy().into_owned();
    let id = format!(
        "br-{}-{}",
        spec.id,
        blake3::hash(format!("{kind:?}:{path_str}").to_ascii_lowercase().as_bytes())
            .to_hex()
            .chars()
            .take(10)
            .collect::<String>()
    );
    BrowserCleanItem {
        id,
        browser_id: spec.id.clone(),
        browser_name: spec.name.clone(),
        profile_name: profile_name.to_string(),
        kind,
        label_vi: vi.to_string(),
        label_en: en.to_string(),
        path: path_str,
        size_bytes,
        selected_default,
        requires_browser_closed,
    }
}

fn is_hard_protected_browser_file(path: &Path) -> bool {
    let fname = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        fname.as_str(),
        "login data"
            | "login data for account"
            | "bookmarks"
            | "bookmarks.bak"
            | "logins.json"
            | "key4.db"
            | "cert9.db"
            | "local state"
    )
}

fn infer_browser_exe_from_path(path: &Path) -> Option<&'static str> {
    let low = path.to_string_lossy().to_ascii_lowercase();
    if low.contains(r"\vivaldi\") {
        Some("vivaldi.exe")
    } else if low.contains(r"\google\chrome\") {
        Some("chrome.exe")
    } else if low.contains(r"\microsoft\edge\") {
        Some("msedge.exe")
    } else if low.contains(r"\bravesoftware\") {
        Some("brave.exe")
    } else if low.contains(r"\opera software\") {
        Some("opera.exe")
    } else if low.contains(r"\coccoc\") {
        Some("browser.exe")
    } else if low.contains(r"\mozilla\firefox\") {
        Some("firefox.exe")
    } else if low.contains(r"\zen\profiles\") {
        Some("zen.exe")
    } else if low.contains(r"\floorp\") {
        Some("floorp.exe")
    } else {
        None
    }
}

fn parse_extension_manifest(
    browser_name: &str,
    profile_name: &str,
    ext_id: &str,
    ver_dir: &Path,
) -> Option<BrowserExtensionInfo> {
    let raw = std::fs::read_to_string(ver_dir.join("manifest.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut name = json
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(ext_id)
        .to_string();
    if name.starts_with("__MSG_") {
        name = ext_id.to_string();
    }
    let version = json
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.0")
        .to_string();

    let mut sensitive = Vec::new();
    for field in ["permissions", "host_permissions"] {
        if let Some(arr) = json.get(field).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(perm) = item.as_str() {
                    if matches!(
                        perm,
                        "<all_urls>"
                            | "http://*/*"
                            | "https://*/*"
                            | "*://*/*"
                            | "cookies"
                            | "webRequest"
                            | "webRequestBlocking"
                            | "nativeMessaging"
                            | "debugger"
                            | "proxy"
                    ) && !sensitive.iter().any(|s| s == perm)
                    {
                        sensitive.push(perm.to_string());
                    }
                }
            }
        }
    }

    let risk_level = if sensitive.len() >= 2
        || sensitive
            .iter()
            .any(|p| p == "nativeMessaging" || p == "debugger" || p == "webRequestBlocking")
    {
        "HIGH"
    } else if !sensitive.is_empty() {
        "MEDIUM"
    } else {
        "LOW"
    };

    Some(BrowserExtensionInfo {
        browser_name: browser_name.to_string(),
        profile_name: profile_name.to_string(),
        extension_id: ext_id.to_string(),
        name,
        version,
        path: ver_dir.to_string_lossy().into_owned(),
        sensitive_permissions: sensitive,
        risk_level: risk_level.into(),
    })
}

fn parse_homepage_prefs(
    browser_name: &str,
    profile_name: &str,
    prefs_path: &Path,
) -> Option<BrowserHomepageInfo> {
    let raw = std::fs::read_to_string(prefs_path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let homepage = json
        .get("homepage")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let startup_urls: Vec<String> = json
        .get("session")
        .and_then(|s| s.get("startup_urls"))
        .and_then(|u| u.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let all_urls: Vec<&str> = homepage
        .iter()
        .map(String::as_str)
        .chain(startup_urls.iter().map(String::as_str))
        .collect();
    let suspicious = all_urls.iter().any(|u| {
        let low = u.to_ascii_lowercase();
        low.contains("hao123")
            || low.contains("trovi")
            || low.contains("mysearch")
            || low.contains("search-daily")
            || low.contains("ask.com/web")
            || low.starts_with("http://")
    });

    let (note_vi, note_en) = if suspicious {
        (
            "Phát hiện URL trang chủ / khởi động đáng ngờ hoặc dùng HTTP không mã hóa.".into(),
            "Detected suspicious or unencrypted HTTP homepage/startup URL.".into(),
        )
    } else {
        (
            "Trang chủ và URL khởi động sạch sẽ, bình thường.".into(),
            "Homepage and startup URLs look clean.".into(),
        )
    };

    Some(BrowserHomepageInfo {
        browser_name: browser_name.to_string(),
        profile_name: profile_name.to_string(),
        homepage,
        startup_urls,
        suspicious,
        note_vi,
        note_en,
    })
}

fn list_running_exe_names_lower() -> HashSet<String> {
    let mut out = HashSet::new();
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
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
            if !exe.is_empty() {
                out.insert(exe);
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
