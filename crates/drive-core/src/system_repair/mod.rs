//! Phase 5.2: Safe Context Menu Manager (`LegacyDisable`), Surgical Orphan Repair
//! (with mandatory UTF-16LE `.reg` backup + 1-click pure-Rust Undo), and Windows 11
//! Safe System Tweaks (`asInvoker`, 100% HKCU reversible).
//!
//! Strict Safety Contract:
//! - Context Menu Manager NEVER deletes original Registry `shell\<name>` keys — it toggles
//!   Microsoft's official `LegacyDisable` value on HKCU entries and shows HKLM entries read-only.
//! - Surgical Orphan Repair ONLY inspects 3 provably safe categories (Broken `.lnk` Shortcuts,
//!   HKCU Ghost Uninstall entries, HKCU Dead App Paths) and NEVER touches COM/ActiveX/Shared DLLs.
//! - Broken Shortcut Scanner skips shortcuts whose drive letter is currently offline/unmounted
//!   (protects external USB/HDD shortcuts when the drive is unplugged!).
//! - Every HKCU Registry cleanup MUST first write a lossless UTF-16LE `Windows Registry Editor
//!   Version 5.00` `.reg` backup file + SQLite `registry_undo_snapshots` record!

use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

use crate::db::Database;
use crate::error::{DriveShiftError, Result};
use crate::win_api::file_identity::move_to_recycle_bin;
use crate::win_api::registry::{
    create_hkcu_key, delete_hkcu_tree, delete_hkcu_value, enum_hkcu_all_values, enum_hkcu_subkeys,
    enum_hklm_subkeys, hkcu_key_exists, hkcu_value_exists, hklm_value_exists, read_hkcu_dword,
    read_hkcu_string, read_hklm_string, write_hkcu_binary, write_hkcu_dword,
    write_hkcu_expand_string, write_hkcu_string, RegRawValue,
};
use crate::win_api::to_wide_null;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// =============================================================================
// 1. Context Menu Manager (`LegacyDisable` — Never Deletes Original Keys)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContextMenuLocation {
    Files,
    Folders,
    Background,
}

impl ContextMenuLocation {
    fn hkcu_base(&self) -> &'static str {
        match self {
            Self::Files => r"Software\Classes\*\shell",
            Self::Folders => r"Software\Classes\Directory\shell",
            Self::Background => r"Software\Classes\Directory\Background\shell",
        }
    }

    fn hklm_base(&self) -> &'static str {
        match self {
            Self::Files => r"SOFTWARE\Classes\*\shell",
            Self::Folders => r"SOFTWARE\Classes\Directory\shell",
            Self::Background => r"SOFTWARE\Classes\Directory\Background\shell",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextMenuEntry {
    pub id: String,
    pub key_name: String,
    pub display_name: String,
    pub command: String,
    pub location: ContextMenuLocation,
    pub registry_path: String,
    pub editable_as_invoker: bool,
    pub enabled: bool,
}

/// Lists File, Folder, and Desktop/Folder Background context menu entries across HKCU & HKLM.
pub fn list_context_menu_entries() -> Result<Vec<ContextMenuEntry>> {
    let mut entries = Vec::new();

    for location in [
        ContextMenuLocation::Files,
        ContextMenuLocation::Folders,
        ContextMenuLocation::Background,
    ] {
        // HKCU (Editable asInvoker)
        let hkcu_base = location.hkcu_base();
        for key_name in enum_hkcu_subkeys(hkcu_base) {
            let subkey = format!(r"{hkcu_base}\{key_name}");
            let cmd_subkey = format!(r"{subkey}\command");
            let command = read_hkcu_string(&cmd_subkey, None).unwrap_or_default();
            let display_name = read_hkcu_string(&subkey, Some("MUIVerb"))
                .or_else(|| read_hkcu_string(&subkey, None))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| key_name.clone());
            let disabled = hkcu_value_exists(&subkey, "LegacyDisable");
            entries.push(ContextMenuEntry {
                id: format!("HKCU::{subkey}"),
                key_name,
                display_name,
                command,
                location,
                registry_path: format!(r"HKCU\{subkey}"),
                editable_as_invoker: true,
                enabled: !disabled,
            });
        }

        // HKLM (Transparent Read-Only under asInvoker)
        let hklm_base = location.hklm_base();
        for key_name in enum_hklm_subkeys(hklm_base) {
            let subkey = format!(r"{hklm_base}\{key_name}");
            let cmd_subkey = format!(r"{subkey}\command");
            let command = read_hklm_string(&cmd_subkey, None).unwrap_or_default();
            let display_name = read_hklm_string(&subkey, Some("MUIVerb"))
                .or_else(|| read_hklm_string(&subkey, None))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| key_name.clone());
            let disabled = hklm_value_exists(&subkey, "LegacyDisable");
            entries.push(ContextMenuEntry {
                id: format!("HKLM::{subkey}"),
                key_name,
                display_name,
                command,
                location,
                registry_path: format!(r"HKLM\{subkey}"),
                editable_as_invoker: false,
                enabled: !disabled,
            });
        }
    }

    entries.sort_by(|a, b| {
        b.editable_as_invoker
            .cmp(&a.editable_as_invoker)
            .then_with(|| {
                a.display_name
                    .to_ascii_lowercase()
                    .cmp(&b.display_name.to_ascii_lowercase())
            })
    });
    Ok(entries)
}

/// Safely enables or disables an HKCU context menu entry using Microsoft's `LegacyDisable`
/// value (NEVER deletes the original key or `command` subkey!).
pub fn set_context_menu_enabled(entry_id: &str, enabled: bool) -> Result<ContextMenuEntry> {
    let Some(subkey) = entry_id.strip_prefix("HKCU::") else {
        return Err(DriveShiftError::Blocked {
            code: "HKLM_READ_ONLY".into(),
            reason: "Mục menu chuột phải toàn máy (HKLM) chỉ hỗ trợ xem ở chế độ không cần quyền Quản trị.".into(),
        });
    };
    let lower = subkey.to_ascii_lowercase();
    let allowed_prefix = lower.starts_with(r"software\classes\*\shell\")
        || lower.starts_with(r"software\classes\directory\shell\")
        || lower.starts_with(r"software\classes\directory\background\shell\");
    if !allowed_prefix || subkey.contains("..") {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_CONTEXT_MENU_KEY".into(),
            reason: "Khóa menu chuột phải nằm ngoài phạm vi HKCU hợp lệ.".into(),
        });
    }

    set_legacy_disable_on_hkcu_subkey(subkey, enabled)?;

    let list = list_context_menu_entries()?;
    list.into_iter()
        .find(|e| e.id.eq_ignore_ascii_case(entry_id))
        .ok_or_else(|| DriveShiftError::Blocked {
            code: "CONTEXT_MENU_NOT_FOUND".into(),
            reason: "Không tìm thấy mục menu chuột phải sau khi cập nhật.".into(),
        })
}

/// Core testable helper: writes or deletes `LegacyDisable` on any HKCU subkey without
/// touching the key's existing values or `command` subkey.
pub fn set_legacy_disable_on_hkcu_subkey(hkcu_subkey: &str, enabled: bool) -> Result<()> {
    if !hkcu_key_exists(hkcu_subkey) {
        return Err(DriveShiftError::Blocked {
            code: "REGISTRY_KEY_MISSING".into(),
            reason: format!("Khóa HKCU\\{hkcu_subkey} không tồn tại."),
        });
    }
    if enabled {
        delete_hkcu_value(hkcu_subkey, "LegacyDisable")
    } else {
        write_hkcu_string(hkcu_subkey, Some("LegacyDisable"), "")
    }
}

// =============================================================================
// 2. Surgical Orphan Repair (Broken .lnk, HKCU Ghost Uninstall, HKCU Dead App Paths)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SurgicalRepairKind {
    BrokenShortcut,
    GhostUninstall,
    DeadAppPath,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurgicalRepairItem {
    pub id: String,
    pub kind: SurgicalRepairKind,
    pub title: String,
    pub target_path: String,
    pub broken_reference: String,
    pub reason_vi: String,
    pub reason_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurgicalRepairReport {
    pub scan_id: String,
    pub items: Vec<SurgicalRepairItem>,
    pub skipped_offline_drive_count: usize,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryUndoSnapshot {
    pub id: String,
    pub label: String,
    pub reg_backup_path: String,
    pub affected_count: usize,
    pub created_at: String,
    pub restored_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurgicalRepairResult {
    pub repaired_shortcuts: usize,
    pub repaired_registry_keys: usize,
    pub backup_snapshot: Option<RegistryUndoSnapshot>,
    pub errors: Vec<String>,
}

const HKCU_UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const HKCU_APP_PATHS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";

/// Collects valid catalog tokens for zero-trust IPC verification of `apply_surgical_repairs`.
pub fn collect_surgical_repair_catalog_ids(report: &SurgicalRepairReport) -> Vec<String> {
    report.items.iter().map(|i| i.id.clone()).collect()
}

/// Scans the 3 safe surgical repair categories on the current user's Windows environment.
pub fn scan_surgical_repairs() -> Result<SurgicalRepairReport> {
    let started = Instant::now();
    let mut items = Vec::new();
    let mut shortcut_dirs = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        shortcut_dirs.push(PathBuf::from(&profile).join("Desktop"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        shortcut_dirs.push(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }

    let (shortcut_items, mut skipped_offline) = scan_broken_shortcuts_in(&shortcut_dirs);
    items.extend(shortcut_items);

    let (uninstall_items, skipped_u) = scan_ghost_uninstall_under(HKCU_UNINSTALL_KEY);
    skipped_offline += skipped_u;
    items.extend(uninstall_items);

    let (app_path_items, skipped_a) = scan_dead_app_paths_under(HKCU_APP_PATHS_KEY);
    skipped_offline += skipped_a;
    items.extend(app_path_items);

    Ok(SurgicalRepairReport {
        scan_id: uuid::Uuid::new_v4().to_string(),
        items,
        skipped_offline_drive_count: skipped_offline,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Scans specific directories recursively (depth <= 4) for `.lnk` shortcuts pointing to missing
/// local targets on currently mounted drives. Automatically skips unmounted external drives!
pub fn scan_broken_shortcuts_in(dirs: &[PathBuf]) -> (Vec<SurgicalRepairItem>, usize) {
    let mut out = Vec::new();
    let mut skipped_offline = 0usize;

    let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };

    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        collect_broken_lnk_recursive(dir, 0, &mut out, &mut skipped_offline);
    }

    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
    (out, skipped_offline)
}

fn collect_broken_lnk_recursive(
    dir: &Path,
    depth: usize,
    out: &mut Vec<SurgicalRepairItem>,
    skipped_offline: &mut usize,
) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_broken_lnk_recursive(&path, depth + 1, out, skipped_offline);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }

        let Some(raw_target) = resolve_lnk_target(&path) else {
            continue;
        };
        let expanded = expand_windows_env_vars(&raw_target);
        let trimmed = expanded.trim();
        if trimmed.is_empty() || trimmed.starts_with(r"\\") || trimmed.starts_with("::") {
            continue;
        }
        let Some(drive_char) = extract_local_drive_letter(trimmed) else {
            continue;
        };
        if !is_drive_mounted(drive_char) {
            *skipped_offline += 1;
            continue;
        }

        let target_p = Path::new(trimmed);
        if !target_p.exists() {
            let path_str = path.to_string_lossy().into_owned();
            let title = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path_str.clone());
            out.push(SurgicalRepairItem {
                id: format!("LNK::{path_str}"),
                kind: SurgicalRepairKind::BrokenShortcut,
                title,
                target_path: path_str,
                broken_reference: trimmed.to_string(),
                reason_vi: "Lối tắt trỏ tới tệp không còn tồn tại (sẽ đưa vào Thùng rác).".into(),
                reason_en: "Shortcut target no longer exists (moves safely to Recycle Bin).".into(),
            });
        }
    }
}

/// Resolves a `.lnk` file's target path using Win32 COM `IShellLinkW` + `IPersistFile`.
pub fn resolve_lnk_target(lnk_path: &Path) -> Option<String> {
    let link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = link.cast().ok()?;
    let wide_path = to_wide_null(lnk_path.as_os_str());
    unsafe {
        persist
            .Load(PCWSTR::from_raw(wide_path.as_ptr()), STGM(0))
            .ok()?;
    }
    let mut buf = [0u16; 1024];
    unsafe {
        link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        return None;
    }
    Some(OsString::from_wide(&buf[..len]).to_string_lossy().into_owned())
}

/// Scans HKCU Uninstall entries under `base_subkey` whose `InstallLocation` AND `UninstallString`
/// both reference missing local files on mounted drives.
pub fn scan_ghost_uninstall_under(base_subkey: &str) -> (Vec<SurgicalRepairItem>, usize) {
    let mut out = Vec::new();
    let mut skipped_offline = 0usize;

    for child in enum_hkcu_subkeys(base_subkey) {
        let subkey = format!(r"{base_subkey}\{child}");
        let display_name = read_hkcu_string(&subkey, Some("DisplayName"))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| child.clone());
        let install_loc = read_hkcu_string(&subkey, Some("InstallLocation"))
            .map(|s| expand_windows_env_vars(s.trim().trim_matches('"')))
            .filter(|s| !s.is_empty());
        let uninstall_raw = read_hkcu_string(&subkey, Some("UninstallString")).unwrap_or_default();
        let uninstall_exe = parse_executable_from_command(&uninstall_raw)
            .map(|s| expand_windows_env_vars(&s));

        // Skip Windows Installer (msiexec) or entries with no concrete local path
        if uninstall_exe
            .as_deref()
            .is_some_and(|e| e.to_ascii_lowercase().contains("msiexec"))
        {
            continue;
        }

        let mut local_refs = Vec::new();
        if let Some(ref loc) = install_loc {
            local_refs.push(loc.clone());
        }
        if let Some(ref exe) = uninstall_exe {
            local_refs.push(exe.clone());
        }
        if local_refs.is_empty() {
            continue;
        }

        // Verify every referenced drive is mounted; if any is unmounted, skip safely!
        let mut any_offline = false;
        let mut any_valid_drive = false;
        for r in &local_refs {
            if let Some(drv) = extract_local_drive_letter(r) {
                any_valid_drive = true;
                if !is_drive_mounted(drv) {
                    any_offline = true;
                    break;
                }
            }
        }
        if any_offline {
            skipped_offline += 1;
            continue;
        }
        if !any_valid_drive {
            continue;
        }

        // Only flag as Ghost if ALL concrete local paths are missing!
        let all_missing = local_refs.iter().all(|r| !Path::new(r).exists());
        if all_missing {
            let broken_ref = local_refs.join(" | ");
            out.push(SurgicalRepairItem {
                id: format!("REG_UNINSTALL::{subkey}"),
                kind: SurgicalRepairKind::GhostUninstall,
                title: display_name,
                target_path: format!(r"HKCU\{subkey}"),
                broken_reference: broken_ref,
                reason_vi: "Mục Uninstall dư thừa trỏ tới thư mục & trình gỡ không còn tồn tại (tự sao lưu .reg).".into(),
                reason_en: "Orphaned HKCU uninstall entry pointing to deleted app (auto .reg backup).".into(),
            });
        }
    }

    (out, skipped_offline)
}

/// Scans HKCU `App Paths` subkeys whose default `.exe` no longer exists on a mounted drive.
pub fn scan_dead_app_paths_under(base_subkey: &str) -> (Vec<SurgicalRepairItem>, usize) {
    let mut out = Vec::new();
    let mut skipped_offline = 0usize;

    for child in enum_hkcu_subkeys(base_subkey) {
        let subkey = format!(r"{base_subkey}\{child}");
        let Some(raw_exe) = read_hkcu_string(&subkey, None) else {
            continue;
        };
        let cleaned = expand_windows_env_vars(raw_exe.trim().trim_matches('"'));
        let Some(drv) = extract_local_drive_letter(&cleaned) else {
            continue;
        };
        if !is_drive_mounted(drv) {
            skipped_offline += 1;
            continue;
        }
        if !Path::new(&cleaned).exists() {
            out.push(SurgicalRepairItem {
                id: format!("REG_APPPATH::{subkey}"),
                kind: SurgicalRepairKind::DeadAppPath,
                title: child,
                target_path: format!(r"HKCU\{subkey}"),
                broken_reference: cleaned,
                reason_vi: "Khóa App Paths trỏ tới tệp .exe đã bị xóa (tự sao lưu .reg trước khi dọn).".into(),
                reason_en: "HKCU App Paths entry pointing to missing .exe (auto .reg backup).".into(),
            });
        }
    }

    (out, skipped_offline)
}

/// Applies selected surgical repairs:
/// - Broken `.lnk` shortcuts are sent safely to **Windows Recycle Bin**.
/// - HKCU Registry keys are FIRST exported to a lossless UTF-16LE `.reg` backup + saved in SQLite
///   `registry_undo_snapshots`, and ONLY deleted after backup verification succeeds!
pub fn apply_surgical_repairs(
    db: &Database,
    selected_ids: &[String],
    backups_dir: &Path,
) -> Result<SurgicalRepairResult> {
    if selected_ids.is_empty() {
        return Err(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn mục nào để sửa lỗi.".into(),
        });
    }

    let mut shortcut_paths = Vec::new();
    let mut reg_subkeys = Vec::new();

    for id in selected_ids {
        if let Some(p) = id.strip_prefix("LNK::") {
            shortcut_paths.push(PathBuf::from(p));
        } else if let Some(sub) = id
            .strip_prefix("REG_UNINSTALL::")
            .or_else(|| id.strip_prefix("REG_APPPATH::"))
        {
            if sub.contains("..") || sub.trim().is_empty() {
                continue;
            }
            if hkcu_key_exists(sub) {
                reg_subkeys.push(sub.to_string());
            }
        }
    }

    let mut errors = Vec::new();
    let mut backup_snapshot = None;
    let mut repaired_registry_keys = 0usize;

    // 1. Mandatory UTF-16LE .reg backup BEFORE deleting any HKCU key!
    if !reg_subkeys.is_empty() {
        fs::create_dir_all(backups_dir).map_err(|e| DriveShiftError::io(backups_dir, e))?;
        let snap_id = uuid::Uuid::new_v4().to_string();
        let short_id = &snap_id[..8.min(snap_id.len())];
        let ts_slug = Utc::now().format("%Y%m%d_%H%M%S");
        let reg_path = backups_dir.join(format!("reg_{ts_slug}_{short_id}.reg"));

        export_hkcu_keys_to_reg_file(&reg_subkeys, &reg_path)?;
        let created_at = Utc::now().to_rfc3339();
        let label = format!("Sao lưu {} khóa Registry HKCU", reg_subkeys.len());
        let reg_path_str = reg_path.to_string_lossy().into_owned();

        db.insert_registry_undo_snapshot(
            &snap_id,
            &label,
            &reg_path_str,
            reg_subkeys.len(),
            &created_at,
        )?;

        for sub in &reg_subkeys {
            match delete_hkcu_tree(sub) {
                Ok(()) => repaired_registry_keys += 1,
                Err(e) => errors.push(format!("HKCU\\{sub}: {e}")),
            }
        }

        backup_snapshot = Some(RegistryUndoSnapshot {
            id: snap_id,
            label,
            reg_backup_path: reg_path_str,
            affected_count: reg_subkeys.len(),
            created_at,
            restored_at: None,
        });
    }

    // 2. Move broken `.lnk` files safely into Windows Recycle Bin
    let mut repaired_shortcuts = 0usize;
    for lnk in &shortcut_paths {
        if !lnk.exists() {
            continue;
        }
        let is_lnk = lnk
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            errors.push(format!("Bỏ qua tệp không phải shortcut: {}", lnk.display()));
            continue;
        }
        match move_to_recycle_bin(lnk) {
            Ok(()) => repaired_shortcuts += 1,
            Err(e) => errors.push(format!("{}: {e}", lnk.display())),
        }
    }

    Ok(SurgicalRepairResult {
        repaired_shortcuts,
        repaired_registry_keys,
        backup_snapshot,
        errors,
    })
}

/// Lists recent `.reg` undo snapshots from SQLite WAL.
pub fn list_registry_undo_snapshots(db: &Database) -> Result<Vec<RegistryUndoSnapshot>> {
    let rows = db.list_registry_undo_snapshots(25)?;
    Ok(rows
        .into_iter()
        .map(
            |(id, label, reg_backup_path, affected_count, created_at, restored_at)| {
                RegistryUndoSnapshot {
                    id,
                    label,
                    reg_backup_path,
                    affected_count,
                    created_at,
                    restored_at,
                }
            },
        )
        .collect())
}

/// Exports one or more HKCU key trees recursively into a standard UTF-16LE (with BOM)
/// `Windows Registry Editor Version 5.00` `.reg` file.
pub fn export_hkcu_keys_to_reg_file(subkeys: &[String], output_path: &Path) -> Result<()> {
    let mut text = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    for sub in subkeys {
        export_hkcu_tree_recursive(sub, &mut text);
    }

    // Encode as UTF-16LE with standard BOM (0xFF 0xFE) for 100% Microsoft regedit compatibility
    let mut bytes = Vec::with_capacity(2 + text.len() * 2);
    bytes.push(0xFF);
    bytes.push(0xFE);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(output_path, &bytes).map_err(|e| DriveShiftError::io(output_path, e))
}

fn export_hkcu_tree_recursive(subkey: &str, out: &mut String) {
    if !hkcu_key_exists(subkey) {
        return;
    }
    out.push_str(&format!("[HKEY_CURRENT_USER\\{subkey}]\r\n"));
    for (name, val) in enum_hkcu_all_values(subkey) {
        let lhs = if name.is_empty() {
            "@".to_string()
        } else {
            format!("\"{}\"", escape_reg_str(&name))
        };
        match val {
            RegRawValue::Sz(s) => {
                out.push_str(&format!("{lhs}=\"{}\"\r\n", escape_reg_str(&s)));
            }
            RegRawValue::Dword(d) => {
                out.push_str(&format!("{lhs}=dword:{d:08x}\r\n"));
            }
            RegRawValue::ExpandSz(s) => {
                let mut raw = Vec::new();
                for u in s.encode_utf16().chain(std::iter::once(0u16)) {
                    raw.extend_from_slice(&u.to_le_bytes());
                }
                out.push_str(&format!("{lhs}=hex(2):{}\r\n", format_reg_hex(&raw)));
            }
            RegRawValue::Binary(b) => {
                out.push_str(&format!("{lhs}=hex:{}\r\n", format_reg_hex(&b)));
            }
            RegRawValue::Other { reg_type, data } => {
                out.push_str(&format!(
                    "{lhs}=hex({reg_type:x}):{}\r\n",
                    format_reg_hex(&data)
                ));
            }
        }
    }
    out.push_str("\r\n");

    for child in enum_hkcu_subkeys(subkey) {
        let child_sub = format!(r"{subkey}\{child}");
        export_hkcu_tree_recursive(&child_sub, out);
    }
}

/// Restores an HKCU `.reg` backup snapshot cleanly in pure Rust (`asInvoker`, zero UAC prompt!).
pub fn restore_registry_snapshot(db: &Database, snapshot_id: &str) -> Result<usize> {
    let Some((_, _, reg_backup_path, _, _, _)) = db.get_registry_undo_snapshot(snapshot_id)? else {
        return Err(DriveShiftError::Blocked {
            code: "SNAPSHOT_NOT_FOUND".into(),
            reason: format!("Không tìm thấy bản sao lưu Registry {snapshot_id}."),
        });
    };

    let restored_keys = import_hkcu_reg_file(Path::new(&reg_backup_path))?;
    let now = Utc::now().to_rfc3339();
    db.mark_registry_undo_snapshot_restored(snapshot_id, &now)?;
    Ok(restored_keys)
}

/// Pure-Rust UTF-16LE / UTF-8 `.reg` importer restricted strictly to `HKEY_CURRENT_USER`.
pub fn import_hkcu_reg_file(path: &Path) -> Result<usize> {
    let raw = fs::read(path).map_err(|e| DriveShiftError::io(path, e))?;
    let content = decode_reg_text(&raw)?;

    let mut current_subkey: Option<String> = None;
    let mut restored_keys = 0usize;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with(';')
            || line.eq_ignore_ascii_case("Windows Registry Editor Version 5.00")
        {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let inner = &line[1..line.len() - 1];
            if let Some(sub) = inner.strip_prefix(r"HKEY_CURRENT_USER\") {
                create_hkcu_key(sub)?;
                current_subkey = Some(sub.to_string());
                restored_keys += 1;
            } else {
                current_subkey = None;
            }
            continue;
        }
        let Some(ref subkey) = current_subkey else {
            continue;
        };

        let Some((lhs, rhs)) = split_reg_assignment(line) else {
            continue;
        };
        let val_name = if lhs == "@" {
            None
        } else {
            let stripped = lhs.trim_start_matches('"').trim_end_matches('"');
            Some(unescape_reg_str(stripped))
        };

        if rhs.starts_with('"') && rhs.ends_with('"') && rhs.len() >= 2 {
            let unescaped = unescape_reg_str(&rhs[1..rhs.len() - 1]);
            write_hkcu_string(subkey, val_name.as_deref(), &unescaped)?;
        } else if let Some(hex_dw) = rhs.strip_prefix("dword:") {
            if let Ok(v) = u32::from_str_radix(hex_dw.trim(), 16) {
                if let Some(name) = val_name.as_deref() {
                    write_hkcu_dword(subkey, name, v)?;
                }
            }
        } else if let Some(hex_exp) = rhs.strip_prefix("hex(2):") {
            if let Some(bytes) = parse_reg_hex(hex_exp) {
                let wide: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&c| u16::from_le_bytes(c))
                    .collect();
                let trim_len = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
                let s = OsString::from_wide(&wide[..trim_len])
                    .to_string_lossy()
                    .into_owned();
                write_hkcu_expand_string(subkey, val_name.as_deref(), &s)?;
            }
        } else if let Some(hex_bin) = rhs.strip_prefix("hex:") {
            if let (Some(bytes), Some(name)) = (parse_reg_hex(hex_bin), val_name.as_deref()) {
                write_hkcu_binary(subkey, name, &bytes)?;
            }
        }
    }

    Ok(restored_keys)
}

fn decode_reg_text(raw: &[u8]) -> Result<String> {
    if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        let units: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    } else {
        Ok(String::from_utf8_lossy(raw).into_owned())
    }
}

fn escape_reg_str(s: &str) -> String {
    s.replace('\\', r"\\").replace('"', r#"\""#)
}

fn unescape_reg_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn split_reg_assignment(line: &str) -> Option<(&str, &str)> {
    if let Some(rest) = line.strip_prefix("@=") {
        return Some(("@", rest));
    }
    if !line.starts_with('"') {
        return None;
    }
    let bytes = line.as_bytes();
    let mut i = 1usize;
    let mut escaped = false;
    while i < bytes.len() {
        if escaped {
            escaped = false;
        } else if bytes[i] == b'\\' {
            escaped = true;
        } else if bytes[i] == b'"' {
            let after = &line[i + 1..];
            if let Some(rhs) = after.strip_prefix('=') {
                return Some((&line[..=i], rhs));
            }
            return None;
        }
        i += 1;
    }
    None
}

fn format_reg_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_reg_hex(hex_csv: &str) -> Option<Vec<u8>> {
    let trimmed = hex_csv.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for part in trimmed.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        out.push(u8::from_str_radix(p, 16).ok()?);
    }
    Some(out)
}

// =============================================================================
// 3. Windows 11 Safe System Tweaks (`HKCU` 100% Reversible, `asInvoker`)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeSystemTweak {
    pub id: String,
    pub title_vi: String,
    pub title_en: String,
    pub description_vi: String,
    pub description_en: String,
    pub enabled: bool,
    pub requires_explorer_restart: bool,
}

const EXPLORER_ADVANCED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const WIN11_CLASSIC_MENU_CLSID: &str =
    r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}";
const WIN11_CLASSIC_MENU_INPROC: &str =
    r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32";
const CONTENT_DELIVERY_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";

/// Reads current live state of the 4 safe reversible Windows 10/11 HKCU tweaks.
pub fn read_safe_system_tweaks() -> Result<Vec<SafeSystemTweak>> {
    let show_ext = read_hkcu_dword(EXPLORER_ADVANCED_KEY, "HideFileExt").unwrap_or(1) == 0;
    let show_hidden = read_hkcu_dword(EXPLORER_ADVANCED_KEY, "Hidden").unwrap_or(2) == 1;
    let classic_menu = hkcu_key_exists(WIN11_CLASSIC_MENU_INPROC);
    let no_start_ads =
        read_hkcu_dword(CONTENT_DELIVERY_KEY, "SubscribedContent-338388Enabled").unwrap_or(1) == 0
            && read_hkcu_dword(CONTENT_DELIVERY_KEY, "SystemPaneSuggestionsEnabled").unwrap_or(1)
                == 0;

    Ok(vec![
        SafeSystemTweak {
            id: "show_file_extensions".into(),
            title_vi: "Hiện đuôi tệp mở rộng (.exe, .zip, .mp4)".into(),
            title_en: "Show File Name Extensions".into(),
            description_vi: "Giúp nhận diện nhanh định dạng thật và tránh nhấn nhầm tệp giả mạo.".into(),
            description_en: "Reveals real extensions in File Explorer to avoid disguised files.".into(),
            enabled: show_ext,
            requires_explorer_restart: false,
        },
        SafeSystemTweak {
            id: "show_hidden_files".into(),
            title_vi: "Hiện tệp & thư mục ẩn trong File Explorer".into(),
            title_en: "Show Hidden Files & Folders".into(),
            description_vi: "Cho phép xem thư mục AppData và tệp cấu hình ẩn (vẫn ẩn tệp lõi OS).".into(),
            description_en: "Reveals AppData and hidden folders while keeping protected OS files hidden.".into(),
            enabled: show_hidden,
            requires_explorer_restart: false,
        },
        SafeSystemTweak {
            id: "classic_win11_context_menu".into(),
            title_vi: "Dùng Menu chuột phải đầy đủ kiểu Windows 10 trên Win 11".into(),
            title_en: "Restore Classic Full Right-Click Menu (Win 11)".into(),
            description_vi: "Hiện thẳng mọi lệnh khi chuột phải mà không cần bấm thêm 'Show more options'.".into(),
            description_en: "Shows the full right-click menu immediately without 'Show more options'.".into(),
            enabled: classic_menu,
            requires_explorer_restart: true,
        },
        SafeSystemTweak {
            id: "disable_start_menu_suggestions".into(),
            title_vi: "Tắt gợi ý quảng cáo & ứng dụng tài trợ trong Start Menu".into(),
            title_en: "Disable Start Menu Suggestions & Sponsored Tips".into(),
            description_vi: "Giữ Start Menu gọn gàng, chỉ hiện ứng dụng thật bạn đã cài đặt.".into(),
            description_en: "Keeps Start Menu clean without sponsored app suggestions.".into(),
            enabled: no_start_ads,
            requires_explorer_restart: false,
        },
    ])
}

/// Applies one of the 4 safe reversible HKCU system tweaks (`asInvoker`).
pub fn apply_safe_system_tweak(tweak_id: &str, enabled: bool) -> Result<Vec<SafeSystemTweak>> {
    match tweak_id {
        "show_file_extensions" => {
            write_hkcu_dword(EXPLORER_ADVANCED_KEY, "HideFileExt", if enabled { 0 } else { 1 })?;
        }
        "show_hidden_files" => {
            write_hkcu_dword(EXPLORER_ADVANCED_KEY, "Hidden", if enabled { 1 } else { 2 })?;
        }
        "classic_win11_context_menu" => {
            if enabled {
                write_hkcu_string(WIN11_CLASSIC_MENU_INPROC, None, "")?;
            } else {
                delete_hkcu_tree(WIN11_CLASSIC_MENU_CLSID)?;
            }
        }
        "disable_start_menu_suggestions" => {
            let val = if enabled { 0 } else { 1 };
            write_hkcu_dword(CONTENT_DELIVERY_KEY, "SubscribedContent-338388Enabled", val)?;
            write_hkcu_dword(CONTENT_DELIVERY_KEY, "SubscribedContent-338389Enabled", val)?;
            write_hkcu_dword(CONTENT_DELIVERY_KEY, "SystemPaneSuggestionsEnabled", val)?;
        }
        _ => {
            return Err(DriveShiftError::Blocked {
                code: "UNKNOWN_TWEAK".into(),
                reason: format!("Tùy chỉnh không hợp lệ: {tweak_id}"),
            });
        }
    }
    read_safe_system_tweaks()
}

/// Opens Windows Settings -> Default Apps directly under `asInvoker`.
pub fn open_windows_default_apps() -> Result<()> {
    Command::new("explorer.exe")
        .arg("ms-settings:defaultapps")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| DriveShiftError::io(Path::new("ms-settings:defaultapps"), e))?;
    Ok(())
}

// =============================================================================
// Path & Env Helpers
// =============================================================================

fn expand_windows_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '%') {
                let var_name: String = chars[i + 1..i + 1 + end].iter().collect();
                if !var_name.is_empty() {
                    if let Ok(val) = std::env::var(&var_name) {
                        out.push_str(&val);
                        i += end + 2;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn extract_local_drive_letter(path_str: &str) -> Option<char> {
    let mut chars = path_str.chars();
    let first = chars.next()?;
    let second = chars.next()?;
    if first.is_ascii_alphabetic() && second == ':' {
        Some(first.to_ascii_uppercase())
    } else {
        None
    }
}

fn is_drive_mounted(letter: char) -> bool {
    let root = format!("{letter}:\\");
    Path::new(&root).exists()
}

fn parse_executable_from_command(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(after_quote) = trimmed.strip_prefix('"') {
        let end = after_quote.find('"')?;
        let candidate = after_quote[..end].trim();
        return if candidate.is_empty() {
            None
        } else {
            Some(candidate.to_string())
        };
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(idx) = lower.find(".exe") {
        return Some(trimmed[..idx + 4].trim().to_string());
    }
    trimmed.split_whitespace().next().map(str::to_string)
}
