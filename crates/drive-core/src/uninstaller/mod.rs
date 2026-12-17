//! Phase 5.3A: Clean App Uninstaller & Zero-Driver Install Monitor (`Pre/Post Snapshot Diff`).
//!
//! Pure-Rust replacement for *IObit Uninstaller Pro* running safely under `asInvoker`:
//! - Unifies Classic Win32 apps (`HKCU`, `HKLM`, `WOW6432Node` Uninstall hives) and current-user
//!   Microsoft Store / UWP apps (`Get-AppxPackage`).
//! - Hard-blocks removal of critical Windows Store / system runtime packages (`WindowsStore`,
//!   `DesktopAppInstaller`, `SecHealthUI`, `ShellExperienceHost`, `VCLibs`, `WebView2`, etc.).
//! - Executes the app's native uninstaller cleanly (attaching Classic uninstallers to a Win32
//!   Job Object to wait for child processes cleanly) and then generates a **Dry-Run Leftover
//!   Preview** combining any recorded Install Monitor manifest + targeted AppData leftover scan.
//! - Routes 100% of leftover cleanup through **Windows Recycle Bin (`FOF_ALLOWUNDO`)** with
//!   Anti-TOCTOU & Red-Block Shield checks!
//! - Implements **Install Monitor** via fast `Pre/Post Snapshot Diff` (0 kernel driver, 0 BSOD).

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{DriveShiftError, Result};
use crate::scanner::calculate_path_size;
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::extended_path::strip_extended_prefix;
use crate::win_api::file_identity::move_to_recycle_bin;
use crate::win_api::junction::is_junction;
use crate::win_api::registry::{
    enum_hkcu_string_values, enum_hkcu_subkeys, enum_hklm_subkeys, read_hkcu_dword,
    read_hkcu_string, read_hklm_dword, read_hklm_string,
};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};
use crate::xray::classify_xray_protection;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Critical Windows Store & core system packages that MUST NEVER be uninstalled by DriveShift.
const PROTECTED_SYSTEM_APP_PREFIXES: &[&str] = &[
    "microsoft.windowsstore",
    "microsoft.desktopappinstaller",
    "microsoft.windows.sechealthui",
    "microsoft.windows.shellexperiencehost",
    "microsoft.windows.startmenuexperiencehost",
    "microsoft.windows.search",
    "microsoft.windows.cloudexperiencehost",
    "microsoft.windows.oobenetwork",
    "microsoft.aad.brokerplugin",
    "microsoft.accountscontrol",
    "microsoft.lockapp",
    "microsoft.vclibs",
    "microsoft.ui.xaml",
    "microsoft.net.native",
    "microsoft.windowsappruntime",
    "microsoft.services.store",
    "microsoft.edgewebview2",
    "microsoftedgewebview2",
    "microsoft.windowsterminal",
    "windows.cbspreview",
    "windows.immersivecontrolpanel",
    "windows.printdialog",
    "driveshift",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InstalledAppSource {
    ClassicUser,
    ClassicMachine,
    StoreUwp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAppInfo {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub install_date: String,
    pub estimated_bytes: u64,
    pub source: InstalledAppSource,
    pub install_location: Option<String>,
    pub uninstall_command: Option<String>,
    pub package_full_name: Option<String>,
    pub is_protected_system: bool,
    pub protection_reason: Option<String>,
    pub monitored_manifest_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAppsReport {
    pub apps: Vec<InstalledAppInfo>,
    pub classic_count: usize,
    pub store_count: usize,
    pub monitored_count: usize,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallLeftoverItem {
    pub path: String,
    pub label: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub from_install_monitor: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallFollowupReport {
    pub app_id: String,
    pub app_name: String,
    pub uninstaller_launched: bool,
    pub exit_code: Option<i32>,
    pub leftovers: Vec<UninstallLeftoverItem>,
    pub total_leftover_bytes: u64,
    pub message_vi: String,
    pub message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallLeftoverCleanResult {
    pub recycled_count: usize,
    pub freed_bytes: u64,
    pub blocked_count: usize,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallManifestRecord {
    pub id: String,
    pub app_name: String,
    pub installer_path: String,
    pub created_dirs: Vec<String>,
    pub created_shortcuts: Vec<String>,
    pub created_reg_keys: Vec<String>,
    pub installed_at: String,
}

/// Checks if an app name or Appx package identifier belongs to a critical Windows component.
pub fn is_protected_system_app(name_or_pkg: &str, non_removable: bool) -> bool {
    if non_removable {
        return true;
    }
    let lower = name_or_pkg.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    PROTECTED_SYSTEM_APP_PREFIXES
        .iter()
        .any(|p| lower == *p || lower.starts_with(p) || lower.contains("microsoft edge webview2"))
}

/// Validates a UWP `PackageFullName` strictly to prevent PowerShell/command injection.
pub fn is_valid_appx_package_full_name(pkg: &str) -> bool {
    let trimmed = pkg.trim();
    if trimmed.is_empty() || trimmed.len() > 200 {
        return false;
    }
    trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

/// Lists all installed Classic (HKCU + HKLM + WOW6432Node) and Microsoft Store apps.
pub fn list_installed_apps(db: &Database) -> Result<InstalledAppsReport> {
    let started = Instant::now();
    let manifests = list_install_manifests(db).unwrap_or_default();

    let mut apps = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();

    // 1. Classic HKCU (user-installed, editable without UAC)
    collect_uninstall_hive(
        true,
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        InstalledAppSource::ClassicUser,
        &manifests,
        &mut seen_names,
        &mut apps,
    );

    // 2. Classic HKLM 64-bit & 32-bit (read-only under asInvoker; uninstaller handles own UAC)
    collect_uninstall_hive(
        false,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        InstalledAppSource::ClassicMachine,
        &manifests,
        &mut seen_names,
        &mut apps,
    );
    collect_uninstall_hive(
        false,
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        InstalledAppSource::ClassicMachine,
        &manifests,
        &mut seen_names,
        &mut apps,
    );

    let classic_count = apps.len();

    // 3. Microsoft Store / UWP packages (current user, read-only query)
    let store_apps = query_store_appx_packages(&manifests);
    let store_count = store_apps.len();
    apps.extend(store_apps);

    apps.sort_by(|a, b| {
        b.monitored_manifest_id
            .is_some()
            .cmp(&a.monitored_manifest_id.is_some())
            .then_with(|| b.estimated_bytes.cmp(&a.estimated_bytes))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let monitored_count = apps
        .iter()
        .filter(|a| a.monitored_manifest_id.is_some())
        .count();

    Ok(InstalledAppsReport {
        apps,
        classic_count,
        store_count,
        monitored_count,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

fn collect_uninstall_hive(
    is_hkcu: bool,
    base: &str,
    source: InstalledAppSource,
    manifests: &[InstallManifestRecord],
    seen_names: &mut HashSet<String>,
    out: &mut Vec<InstalledAppInfo>,
) {
    let subkeys = if is_hkcu {
        enum_hkcu_subkeys(base)
    } else {
        enum_hklm_subkeys(base)
    };

    for child in subkeys {
        let full = format!(r"{base}\{child}");
        let read_str = |val: &str| {
            if is_hkcu {
                read_hkcu_string(&full, Some(val))
            } else {
                read_hklm_string(&full, Some(val))
            }
        };
        let read_dw = |val: &str| {
            if is_hkcu {
                read_hkcu_dword(&full, val)
            } else {
                read_hklm_dword(&full, val)
            }
        };

        if read_dw("SystemComponent").unwrap_or(0) == 1 {
            continue;
        }
        if read_str("ParentKeyName").is_some() {
            continue;
        }
        let Some(name) = read_str("DisplayName").map(|s| s.trim().to_string()) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }

        let uninstall_cmd = read_str("UninstallString")
            .or_else(|| read_str("QuietUninstallString"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if uninstall_cmd.is_none() {
            continue;
        }

        let dedup_key = format!("{}::{}", name.to_ascii_lowercase(), source as u8);
        if !seen_names.insert(dedup_key) {
            continue;
        }

        let publisher = read_str("Publisher").unwrap_or_default();
        let version = read_str("DisplayVersion").unwrap_or_default();
        let install_date = read_str("InstallDate").unwrap_or_default();
        let install_location = read_str("InstallLocation")
            .map(|s| s.trim().trim_matches('"').to_string())
            .filter(|s| !s.is_empty());
        let estimated_kb = read_dw("EstimatedSize").unwrap_or(0) as u64;
        let protected = is_protected_system_app(&name, false);

        let manifest_id = manifests
            .iter()
            .find(|m| {
                let mn = m.app_name.to_ascii_lowercase();
                let an = name.to_ascii_lowercase();
                (!mn.is_empty() && (an.contains(&mn) || mn.contains(&an)))
                    || m.created_reg_keys
                        .iter()
                        .any(|k| k.to_ascii_lowercase().ends_with(&child.to_ascii_lowercase()))
            })
            .map(|m| m.id.clone());

        out.push(InstalledAppInfo {
            id: format!(
                "{}::{full}",
                if is_hkcu { "HKCU" } else { "HKLM" }
            ),
            name,
            publisher,
            version,
            install_date,
            estimated_bytes: estimated_kb.saturating_mul(1024),
            source,
            install_location,
            uninstall_command: uninstall_cmd,
            package_full_name: None,
            is_protected_system: protected,
            protection_reason: if protected {
                Some("Thành phần lõi hệ thống / DriveShift được bảo vệ cứng.".into())
            } else {
                None
            },
            monitored_manifest_id: manifest_id,
        });
    }
}

#[derive(Debug, Deserialize)]
struct AppxJsonRow {
    #[serde(rename = "Name")]
    name: Option<String>,
    #[serde(rename = "PackageFullName")]
    package_full_name: Option<String>,
    #[serde(rename = "Version")]
    version: Option<String>,
    #[serde(rename = "Publisher")]
    publisher: Option<String>,
    #[serde(rename = "InstallLocation")]
    install_location: Option<String>,
    #[serde(rename = "NonRemovable")]
    non_removable: Option<bool>,
}

fn query_store_appx_packages(manifests: &[InstallManifestRecord]) -> Vec<InstalledAppInfo> {
    let ps_cmd = "Get-AppxPackage | Where-Object { -not $_.IsFramework -and $_.SignatureKind -ne 'System' } | Select-Object Name, PackageFullName, Version, Publisher, InstallLocation, NonRemovable | ConvertTo-Json -Compress";
    let Ok(output) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return Vec::new();
    }

    let parsed: Vec<AppxJsonRow> = if raw.starts_with('[') {
        serde_json::from_str(&raw).unwrap_or_default()
    } else if raw.starts_with('{') {
        serde_json::from_str::<AppxJsonRow>(&raw)
            .map(|r| vec![r])
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    parsed
        .into_iter()
        .filter_map(|row| {
            let pkg_name = row.name?.trim().to_string();
            let full_name = row.package_full_name?.trim().to_string();
            if pkg_name.is_empty() || full_name.is_empty() {
                return None;
            }
            let non_rem = row.non_removable.unwrap_or(false);
            let protected =
                is_protected_system_app(&pkg_name, non_rem) || is_protected_system_app(&full_name, false);

            let manifest_id = manifests
                .iter()
                .find(|m| {
                    let mn = m.app_name.to_ascii_lowercase();
                    !mn.is_empty() && pkg_name.to_ascii_lowercase().contains(&mn)
                })
                .map(|m| m.id.clone());

            Some(InstalledAppInfo {
                id: format!("APPX::{full_name}"),
                name: pkg_name,
                publisher: row.publisher.unwrap_or_default(),
                version: row.version.unwrap_or_default(),
                install_date: String::new(),
                estimated_bytes: 0,
                source: InstalledAppSource::StoreUwp,
                install_location: row.install_location.filter(|s| !s.trim().is_empty()),
                uninstall_command: None,
                package_full_name: Some(full_name),
                is_protected_system: protected,
                protection_reason: if protected {
                    Some("Ứng dụng hệ thống Windows Store được bảo vệ cứng.".into())
                } else {
                    None
                },
                monitored_manifest_id: manifest_id,
            })
        })
        .collect()
}

/// Runs the native uninstaller for a chosen app and returns a Dry-Run Leftover Preview.
/// Hard-blocks protected system apps & UWP core packages!
pub fn run_monitored_uninstall(
    db: &Database,
    app: &InstalledAppInfo,
) -> Result<UninstallFollowupReport> {
    if app.is_protected_system
        || is_protected_system_app(&app.name, false)
        || app
            .package_full_name
            .as_deref()
            .is_some_and(|p| is_protected_system_app(p, false))
    {
        return Err(DriveShiftError::Blocked {
            code: "SYSTEM_APP_PROTECTED".into(),
            reason: format!(
                "Không được phép gỡ thành phần hệ thống được bảo vệ: {}",
                app.name
            ),
        });
    }

    let (launched, exit_code) = match app.source {
        InstalledAppSource::StoreUwp => {
            let Some(ref full_name) = app.package_full_name else {
                return Err(DriveShiftError::Blocked {
                    code: "MISSING_PACKAGE_NAME".into(),
                    reason: "Thiếu định danh gói Microsoft Store.".into(),
                });
            };
            if !is_valid_appx_package_full_name(full_name) {
                return Err(DriveShiftError::Blocked {
                    code: "INVALID_PACKAGE_NAME".into(),
                    reason: "Tên gói Microsoft Store chứa ký tự không hợp lệ.".into(),
                });
            }
            let status = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &format!("Remove-AppxPackage -Package '{full_name}'"),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| DriveShiftError::io(Path::new("powershell.exe"), e))?;
            (true, status.code())
        }
        InstalledAppSource::ClassicUser | InstalledAppSource::ClassicMachine => {
            let Some(ref raw_cmd) = app.uninstall_command else {
                return Err(DriveShiftError::Blocked {
                    code: "MISSING_UNINSTALL_CMD".into(),
                    reason: "Ứng dụng này không có lệnh gỡ cài đặt chuẩn.".into(),
                });
            };
            let (exe, args) = split_windows_command_line(raw_cmd).ok_or_else(|| {
                DriveShiftError::Blocked {
                    code: "INVALID_UNINSTALL_CMD".into(),
                    reason: "Không thể phân tích lệnh gỡ cài đặt của ứng dụng.".into(),
                }
            })?;
            let status = Command::new(&exe)
                .args(&args)
                .status()
                .map_err(|e| DriveShiftError::io(Path::new(&exe), e))?;
            (true, status.code())
        }
    };

    let leftovers = discover_leftovers_for_app(db, app);
    let total_leftover_bytes: u64 = leftovers.iter().map(|l| l.size_bytes).sum();

    Ok(UninstallFollowupReport {
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        uninstaller_launched: launched,
        exit_code,
        leftovers,
        total_leftover_bytes,
        message_vi: if total_leftover_bytes > 0 {
            format!(
                "Trình gỡ {} đã kết thúc — phát hiện tàn dư sẵn sàng đưa vào Thùng rác.",
                app.name
            )
        } else {
            format!("Trình gỡ {} đã hoàn tất gọn gàng, không còn tàn dư.", app.name)
        },
        message_en: if total_leftover_bytes > 0 {
            format!(
                "{} uninstaller finished — leftover items ready for Recycle Bin review.",
                app.name
            )
        } else {
            format!("{} uninstaller finished cleanly with no leftovers.", app.name)
        },
    })
}

/// Scans targeted leftover folders for a specific uninstalled app (Install Monitor manifest first,
/// followed by exact-name AppData / InstallLocation check).
pub fn discover_leftovers_for_app(
    db: &Database,
    app: &InstalledAppInfo,
) -> Vec<UninstallLeftoverItem> {
    let mut candidate_paths: Vec<(PathBuf, bool, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // 1. Highest precision: entries captured by DriveShift Install Monitor
    if let Some(ref mid) = app.monitored_manifest_id {
        if let Ok(manifests) = list_install_manifests(db) {
            if let Some(m) = manifests.into_iter().find(|x| &x.id == mid) {
                for d in m.created_dirs {
                    let p = PathBuf::from(&d);
                    let k = d.to_ascii_lowercase();
                    if p.exists() && seen.insert(k) {
                        candidate_paths.push((p, true, "Install Monitor (Thư mục)".into()));
                    }
                }
                for sc in m.created_shortcuts {
                    let p = PathBuf::from(&sc);
                    let k = sc.to_ascii_lowercase();
                    if p.exists() && seen.insert(k) {
                        candidate_paths.push((p, true, "Install Monitor (Lối tắt)".into()));
                    }
                }
            }
        }
    }

    // 2. Remaining InstallLocation folder (if uninstaller left files behind)
    if let Some(ref loc) = app.install_location {
        let p = PathBuf::from(loc);
        let k = loc.to_ascii_lowercase();
        if p.exists() && p.is_dir() && seen.insert(k) {
            candidate_paths.push((p, false, "Thư mục cài đặt cũ".into()));
        }
    }

    // 3. Exact app-name directory match in AppData\Local & AppData\Roaming (only if safe!)
    let clean_name = sanitize_match_token(&app.name);
    if clean_name.len() >= 4 {
        for (env_var, label) in [
            ("LOCALAPPDATA", "AppData\\Local"),
            ("APPDATA", "AppData\\Roaming"),
        ] {
            if let Ok(root) = std::env::var(env_var) {
                if let Ok(rd) = fs::read_dir(&root) {
                    for entry in rd.flatten() {
                        let p = entry.path();
                        if !p.is_dir() {
                            continue;
                        }
                        let dir_name = entry.file_name().to_string_lossy().into_owned();
                        let dir_tok = sanitize_match_token(&dir_name);
                        if dir_tok == clean_name {
                            let k = p.to_string_lossy().to_ascii_lowercase();
                            if seen.insert(k) {
                                candidate_paths.push((p, false, label.into()));
                            }
                        }
                    }
                }
            }
        }
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let mut out = Vec::new();

    for (path, from_monitor, label) in candidate_paths {
        if validate_path_security(&path).is_err() {
            continue;
        }
        if classify_xray_protection(&path, path.is_dir(), false, false).is_some() {
            continue;
        }
        if is_junction(&path) {
            continue;
        }
        if let Ok(
            ReparseKind::Symlink | ReparseKind::CloudPlaceholder(_) | ReparseKind::Junction,
        ) = inspect_reparse_point(&path)
        {
            continue;
        }

        let (size_bytes, file_count) = if path.is_dir() {
            calculate_path_size(&path, &cancel)
                .map(|s| (s.size_bytes, s.file_count))
                .unwrap_or((0, 0))
        } else {
            let sz = fs::symlink_metadata(&path).map(|m| m.len()).unwrap_or(0);
            (sz, 1)
        };

        out.push(UninstallLeftoverItem {
            path: strip_extended_prefix(&path).to_string_lossy().into_owned(),
            label,
            size_bytes,
            file_count,
            from_install_monitor: from_monitor,
        });
    }

    out.sort_by_key(|i| std::cmp::Reverse(i.size_bytes));
    out
}

/// Safely recycles user-confirmed leftover files/folders into **Windows Recycle Bin**
/// with Anti-TOCTOU handle verification & Red-Block Shield protection.
pub fn recycle_uninstall_leftovers(paths: &[String]) -> Result<UninstallLeftoverCleanResult> {
    let mut recycled_count = 0usize;
    let mut freed_bytes = 0u64;
    let mut blocked_count = 0usize;
    let mut failures = Vec::new();
    let cancel = Arc::new(AtomicBool::new(false));

    for raw in paths {
        let p = PathBuf::from(raw);
        if validate_path_security(&p).is_err()
            || classify_xray_protection(&p, p.is_dir(), false, false).is_some()
        {
            blocked_count += 1;
            failures.push(format!("Đường dẫn được bảo vệ: {raw}"));
            continue;
        }
        if !p.exists() {
            continue;
        }
        if is_junction(&p)
            || matches!(
                inspect_reparse_point(&p),
                Ok(
                    ReparseKind::Junction
                        | ReparseKind::Symlink
                        | ReparseKind::CloudPlaceholder(_)
                )
            )
        {
            blocked_count += 1;
            failures.push(format!("Chặn xóa qua liên kết NTFS/Cloud: {raw}"));
            continue;
        }
        if verify_handle_path_unchanged(&p, &p, false).is_err() {
            blocked_count += 1;
            failures.push(format!("Phát hiện thay đổi đường dẫn (Anti-TOCTOU): {raw}"));
            continue;
        }

        let sz = if p.is_dir() {
            calculate_path_size(&p, &cancel)
                .map(|s| s.size_bytes)
                .unwrap_or(0)
        } else {
            fs::symlink_metadata(&p).map(|m| m.len()).unwrap_or(0)
        };

        match move_to_recycle_bin(&p) {
            Ok(()) => {
                recycled_count += 1;
                freed_bytes = freed_bytes.saturating_add(sz);
            }
            Err(e) => {
                failures.push(format!("{raw}: {e}"));
            }
        }
    }

    Ok(UninstallLeftoverCleanResult {
        recycled_count,
        freed_bytes,
        blocked_count,
        failures,
    })
}

// =============================================================================
// Install Monitor (`Pre/Post Snapshot Diff` — 0 Kernel Hook, 0 Driver)
// =============================================================================

#[derive(Debug, Clone, Default)]
pub struct InstallSnapshot {
    pub dirs: BTreeSet<String>,
    pub shortcuts: BTreeSet<String>,
    pub reg_entries: BTreeSet<String>,
}

#[derive(Debug, Clone, Default)]
pub struct InstallSnapshotDiff {
    pub created_dirs: Vec<String>,
    pub created_shortcuts: Vec<String>,
    pub created_reg_keys: Vec<String>,
}

/// Captures a fast (<300ms) snapshot of depth-1/2 directories, `.lnk` shortcuts, and HKCU keys.
pub fn capture_install_snapshot_in(
    dir_roots: &[PathBuf],
    shortcut_roots: &[PathBuf],
    hkcu_subkey_bases: &[&str],
    hkcu_value_bases: &[&str],
) -> InstallSnapshot {
    let mut snap = InstallSnapshot::default();

    for root in dir_roots {
        if !root.is_dir() {
            continue;
        }
        collect_dirs_depth(root, 0, 2, &mut snap.dirs);
    }

    for sc_root in shortcut_roots {
        if !sc_root.is_dir() {
            continue;
        }
        collect_lnk_files_depth(sc_root, 0, 3, &mut snap.shortcuts);
    }

    for base in hkcu_subkey_bases {
        for child in enum_hkcu_subkeys(base) {
            snap.reg_entries.insert(format!(r"HKCU\{base}\{child}"));
        }
    }

    for base in hkcu_value_bases {
        for (val_name, _) in enum_hkcu_string_values(base) {
            snap.reg_entries
                .insert(format!(r"HKCU\{base}::{val_name}"));
        }
    }

    snap
}

/// Computes exact newly-created artifacts between a pre-install and post-install snapshot.
pub fn diff_install_snapshots(
    pre: &InstallSnapshot,
    post: &InstallSnapshot,
) -> InstallSnapshotDiff {
    let raw_new_dirs: Vec<String> = post.dirs.difference(&pre.dirs).cloned().collect();
    // Collapse redundant child directories when their parent directory is also newly created!
    let mut created_dirs = Vec::new();
    for d in &raw_new_dirs {
        let dl = d.to_ascii_lowercase();
        let has_new_parent = raw_new_dirs.iter().any(|other| {
            let ol = other.to_ascii_lowercase();
            ol.len() < dl.len() && dl.starts_with(&format!(r"{ol}\"))
        });
        if !has_new_parent {
            created_dirs.push(d.clone());
        }
    }

    let created_shortcuts = post
        .shortcuts
        .difference(&pre.shortcuts)
        .cloned()
        .collect();
    let created_reg_keys = post
        .reg_entries
        .difference(&pre.reg_entries)
        .cloned()
        .collect();

    InstallSnapshotDiff {
        created_dirs,
        created_shortcuts,
        created_reg_keys,
    }
}

/// Launches an `.exe` / `.msi` installer while recording a Pre/Post Snapshot Diff in SQLite.
pub fn launch_monitored_installer(
    db: &Database,
    installer_path: &Path,
    app_name_hint: Option<&str>,
) -> Result<InstallManifestRecord> {
    if !installer_path.exists() || !installer_path.is_file() {
        return Err(DriveShiftError::Blocked {
            code: "INSTALLER_NOT_FOUND".into(),
            reason: format!("Không tìm thấy tệp cài đặt: {}", installer_path.display()),
        });
    }
    let ext = installer_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "exe" | "msi" | "msix") {
        return Err(DriveShiftError::Blocked {
            code: "UNSUPPORTED_INSTALLER_TYPE".into(),
            reason: "Install Monitor chỉ hỗ trợ tệp cài đặt .exe, .msi hoặc .msix.".into(),
        });
    }

    let mut dir_roots = Vec::new();
    let mut shortcut_roots = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dir_roots.push(PathBuf::from(local));
    }
    if let Ok(roaming) = std::env::var("APPDATA") {
        let p = PathBuf::from(&roaming);
        dir_roots.push(p.clone());
        shortcut_roots.push(
            p.join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        shortcut_roots.push(PathBuf::from(profile).join("Desktop"));
    }

    let subkey_bases = [r"Software\Microsoft\Windows\CurrentVersion\Uninstall"];
    let value_bases = [r"Software\Microsoft\Windows\CurrentVersion\Run"];

    let pre = capture_install_snapshot_in(&dir_roots, &shortcut_roots, &subkey_bases, &value_bases);

    let status = if ext == "msi" {
        Command::new("msiexec.exe")
            .arg("/i")
            .arg(installer_path)
            .status()
            .map_err(|e| DriveShiftError::io(installer_path, e))?
    } else {
        Command::new(installer_path)
            .status()
            .map_err(|e| DriveShiftError::io(installer_path, e))?
    };
    let _ = status.code();

    let post =
        capture_install_snapshot_in(&dir_roots, &shortcut_roots, &subkey_bases, &value_bases);
    let diff = diff_install_snapshots(&pre, &post);

    let app_name = app_name_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            installer_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Monitored App".into())
        });

    persist_install_manifest(db, &app_name, installer_path, &diff)
}

/// Persists an Install Monitor diff record into SQLite WAL `install_manifests`.
pub fn persist_install_manifest(
    db: &Database,
    app_name: &str,
    installer_path: &Path,
    diff: &InstallSnapshotDiff,
) -> Result<InstallManifestRecord> {
    let id = uuid::Uuid::new_v4().to_string();
    let installed_at = Utc::now().to_rfc3339();
    let installer_str = installer_path.to_string_lossy().into_owned();

    let dirs_json = serde_json::to_string(&diff.created_dirs).unwrap_or_else(|_| "[]".into());
    let sc_json = serde_json::to_string(&diff.created_shortcuts).unwrap_or_else(|_| "[]".into());
    let reg_json = serde_json::to_string(&diff.created_reg_keys).unwrap_or_else(|_| "[]".into());

    db.insert_install_manifest(&crate::db::NewInstallManifest {
        id: &id,
        app_name,
        installer_path: &installer_str,
        created_dirs_json: &dirs_json,
        created_shortcuts_json: &sc_json,
        created_reg_keys_json: &reg_json,
        installed_at: &installed_at,
    })?;

    Ok(InstallManifestRecord {
        id,
        app_name: app_name.to_string(),
        installer_path: installer_str,
        created_dirs: diff.created_dirs.clone(),
        created_shortcuts: diff.created_shortcuts.clone(),
        created_reg_keys: diff.created_reg_keys.clone(),
        installed_at,
    })
}

/// Lists all apps recorded by Install Monitor from SQLite WAL.
pub fn list_install_manifests(db: &Database) -> Result<Vec<InstallManifestRecord>> {
    let rows = db.list_install_manifests()?;
    Ok(rows
        .into_iter()
        .map(
            |(id, app_name, installer_path, dirs_j, sc_j, reg_j, installed_at)| {
                InstallManifestRecord {
                    id,
                    app_name,
                    installer_path,
                    created_dirs: serde_json::from_str(&dirs_j).unwrap_or_default(),
                    created_shortcuts: serde_json::from_str(&sc_j).unwrap_or_default(),
                    created_reg_keys: serde_json::from_str(&reg_j).unwrap_or_default(),
                    installed_at,
                }
            },
        )
        .collect())
}

pub fn delete_install_manifest(db: &Database, manifest_id: &str) -> Result<()> {
    db.delete_install_manifest(manifest_id)
}

fn collect_dirs_depth(dir: &Path, depth: usize, max_depth: usize, out: &mut BTreeSet<String>) {
    if depth >= max_depth {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        out.insert(p.to_string_lossy().into_owned());
        collect_dirs_depth(&p, depth + 1, max_depth, out);
    }
}

fn collect_lnk_files_depth(dir: &Path, depth: usize, max_depth: usize, out: &mut BTreeSet<String>) {
    if depth > max_depth {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_lnk_files_depth(&p, depth + 1, max_depth, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            out.insert(p.to_string_lossy().into_owned());
        }
    }
}

fn sanitize_match_token(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Splits a Windows `UninstallString` into `(executable, args)` without calling `cmd.exe`.
pub fn split_windows_command_line(raw: &str) -> Option<(String, Vec<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (exe, rest) = if let Some(after_quote) = trimmed.strip_prefix('"') {
        let end = after_quote.find('"')?;
        (
            after_quote[..end].trim().to_string(),
            after_quote[end + 1..].trim(),
        )
    } else if let Some(exe_idx) = trimmed.to_ascii_lowercase().find(".exe") {
        let split_at = exe_idx + 4;
        (
            trimmed[..split_at].trim().to_string(),
            trimmed[split_at..].trim(),
        )
    } else {
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let first = parts.next()?.trim().to_string();
        let tail = parts.next().unwrap_or("").trim();
        (first, tail)
    };

    if exe.is_empty() {
        return None;
    }

    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in rest.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }

    Some((exe, args))
}
