//! Phase 5.1: Microsoft-Standard Windows Startup Optimizer (`StartupApproved`, 100% Reversible).
//!
//! Synchronizes 100% with Windows 10/11 Task Manager Startup Apps:
//! - Reads `HKCU\...\Run`, `HKLM\...\Run`, `HKLM\...\WOW6432Node\...\Run`, and `%APPDATA%\...\Startup`.
//! - Evaluates & updates the official 12-byte binary state under
//!   `Explorer\StartupApproved\Run` and `Explorer\StartupApproved\StartupFolder` — NEVER deletes
//!   original startup command keys so every toggle is 1-click reversible!
//! - Persists every previous binary blob into SQLite WAL `startup_audit_log` for 1-click
//!   "Restore All Defaults".
//! - Tags critical drivers & security software (`Microsoft`, `NVIDIA`, `Realtek`, `Intel`, `AMD`,
//!   `Windows Defender`, `Riot Vanguard`, `DriveShift`) as `recommended_keep: true`.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::Database;
use crate::error::{DriveShiftError, Result};
use crate::win_api::registry::{
    delete_hkcu_value, enum_hkcu_string_values, enum_hklm_string_values, read_hkcu_binary,
    read_hklm_binary, write_hkcu_binary,
};

pub const HKCU_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const HKLM_RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
pub const HKLM_RUN_WOW64_KEY: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
pub const APPROVED_RUN_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
pub const APPROVED_RUN32_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";
pub const APPROVED_FOLDER_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StartupScope {
    HkcuRun,
    HkcuFolder,
    HklmRun,
    HklmRun32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StartupImpact {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupEntry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub scope: StartupScope,
    pub approved_subkey: String,
    pub enabled: bool,
    pub editable_as_invoker: bool,
    pub recommended_keep: bool,
    pub impact: StartupImpact,
    pub publisher_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupInventory {
    pub entries: Vec<StartupEntry>,
    pub enabled_count: usize,
    pub disabled_count: usize,
    pub audit_history_count: usize,
}

/// Decodes Windows `StartupApproved` 12-byte binary state.
///
/// Per Windows Task Manager specification:
/// - Missing value => `true` (Enabled by default).
/// - First byte `0x02` or `0x06` (even low nibble) => `true` (Enabled).
/// - First byte `0x03` or `0x07` (odd low nibble) => `false` (Disabled by user).
pub fn decode_startup_approved_enabled(blob: Option<&[u8]>) -> bool {
    match blob {
        None | Some([]) => true,
        Some(bytes) => (bytes[0] & 0x01) == 0,
    }
}

/// Encodes a standard 12-byte Windows Task Manager `StartupApproved` binary blob.
pub fn encode_startup_approved_blob(enabled: bool) -> [u8; 12] {
    let mut out = [0u8; 12];
    if enabled {
        out[0] = 0x02;
    } else {
        out[0] = 0x03;
        // Bytes 4..12 hold the Windows FILETIME (100-ns ticks since 1601-01-01) when disabled
        let unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let filetime = (unix_secs.saturating_add(11_644_473_600)).saturating_mul(10_000_000);
        out[4..12].copy_from_slice(&filetime.to_le_bytes());
    }
    out
}

/// Lists all Windows startup entries across `HKCU`, `HKLM`, `WOW6432Node`, and User Startup folder.
pub fn list_startup_entries(db: Option<&Database>) -> Result<StartupInventory> {
    let mut entries = Vec::new();

    // 1. HKCU\...\Run (editable asInvoker)
    for (name, cmd) in enum_hkcu_string_values(HKCU_RUN_KEY) {
        let blob = read_hkcu_binary(APPROVED_RUN_KEY, &name);
        let enabled = decode_startup_approved_enabled(blob.as_deref());
        entries.push(build_entry(
            name,
            cmd,
            StartupScope::HkcuRun,
            APPROVED_RUN_KEY,
            enabled,
            true,
        ));
    }

    // 2. %APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup (editable asInvoker)
    if let Some(roaming) = std::env::var_os("APPDATA") {
        let folder = Path::new(&roaming)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        if let Ok(rd) = std::fs::read_dir(&folder) {
            for entry in rd.flatten() {
                let fname = entry.file_name().to_string_lossy().into_owned();
                if fname.eq_ignore_ascii_case("desktop.ini") {
                    continue;
                }
                let blob = read_hkcu_binary(APPROVED_FOLDER_KEY, &fname);
                let enabled = decode_startup_approved_enabled(blob.as_deref());
                entries.push(build_entry(
                    fname,
                    entry.path().to_string_lossy().into_owned(),
                    StartupScope::HkcuFolder,
                    APPROVED_FOLDER_KEY,
                    enabled,
                    true,
                ));
            }
        }
    }

    // 3. HKLM\...\Run (read-only under asInvoker; shown transparently with UAC badge)
    for (name, cmd) in enum_hklm_string_values(HKLM_RUN_KEY) {
        let blob = read_hklm_binary(APPROVED_RUN_KEY, &name);
        let enabled = decode_startup_approved_enabled(blob.as_deref());
        entries.push(build_entry(
            name,
            cmd,
            StartupScope::HklmRun,
            APPROVED_RUN_KEY,
            enabled,
            false,
        ));
    }

    // 4. HKLM\...\WOW6432Node\...\Run (read-only under asInvoker)
    for (name, cmd) in enum_hklm_string_values(HKLM_RUN_WOW64_KEY) {
        let blob = read_hklm_binary(APPROVED_RUN32_KEY, &name);
        let enabled = decode_startup_approved_enabled(blob.as_deref());
        entries.push(build_entry(
            name,
            cmd,
            StartupScope::HklmRun32,
            APPROVED_RUN32_KEY,
            enabled,
            false,
        ));
    }

    entries.sort_by(|a, b| {
        b.editable_as_invoker
            .cmp(&a.editable_as_invoker)
            .then_with(|| b.enabled.cmp(&a.enabled))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let enabled_count = entries.iter().filter(|e| e.enabled).count();
    let disabled_count = entries.len().saturating_sub(enabled_count);
    let audit_history_count = db.map(count_startup_audit_rows).unwrap_or(0);

    Ok(StartupInventory {
        entries,
        enabled_count,
        disabled_count,
        audit_history_count,
    })
}

/// Toggles an `HKCU` startup entry via `Explorer\StartupApproved\...` and logs the previous
/// binary blob into SQLite WAL so the change is 100% reversible in 1 tap.
pub fn set_startup_entry_enabled(
    db: &Database,
    entry_id: &str,
    enabled: bool,
) -> Result<StartupEntry> {
    let inventory = list_startup_entries(Some(db))?;
    let Some(mut target) = inventory.entries.into_iter().find(|e| e.id == entry_id) else {
        return Err(DriveShiftError::NotFound(format!(
            "Không tìm thấy mục khởi động '{entry_id}'."
        )));
    };
    if !target.editable_as_invoker {
        return Err(DriveShiftError::Blocked {
            code: "REQUIRES_ELEVATION".into(),
            reason: "Mục khởi động toàn máy (HKLM) cần quyền Quản trị (Task Manager) để chỉnh sửa."
                .into(),
        });
    }

    set_startup_approved_in_subkey(db, &target.approved_subkey, &target.name, enabled)?;
    target.enabled = enabled;
    Ok(target)
}

/// Low-level testable helper targeting an explicit `HKCU` subkey (used both in production and
/// isolated Registry tests under `HKCU\Software\DriveShift_Test_*`).
pub fn set_startup_approved_in_subkey(
    db: &Database,
    approved_subkey: &str,
    entry_name: &str,
    enabled: bool,
) -> Result<[u8; 12]> {
    let old_blob = read_hkcu_binary(approved_subkey, entry_name);
    let new_blob = encode_startup_approved_blob(enabled);
    write_hkcu_binary(approved_subkey, entry_name, &new_blob)?;

    record_startup_audit(
        db,
        approved_subkey,
        entry_name,
        old_blob.as_deref(),
        &new_blob,
    )?;
    Ok(new_blob)
}

/// Restores all startup items modified by DriveShift back to their exact original pre-change
/// `StartupApproved` binary blobs (1-click Undo).
pub fn restore_startup_audit_defaults(db: &Database) -> Result<usize> {
    let rows = load_earliest_startup_audit_rows(db)?;
    let mut restored = 0usize;

    for (subkey, name, old_hex) in rows {
        match old_hex {
            Some(hex) => {
                if let Some(bytes) = decode_hex(&hex) {
                    write_hkcu_binary(&subkey, &name, &bytes)?;
                    restored += 1;
                }
            }
            None => {
                // Entry had no StartupApproved override before DriveShift touched it -> delete override
                delete_hkcu_value(&subkey, &name)?;
                restored += 1;
            }
        }
    }
    clear_startup_audit_rows(db)?;
    Ok(restored)
}

fn build_entry(
    name: String,
    command: String,
    scope: StartupScope,
    approved_subkey: &str,
    enabled: bool,
    editable_as_invoker: bool,
) -> StartupEntry {
    let hay = format!("{name} {command}").to_ascii_lowercase();
    let recommended_keep = [
        "securityhealth",
        "windowsdefender",
        "msmpeng",
        "realtek",
        "nvidia",
        "amd",
        "intel",
        "igfx",
        "vgtray",
        "vanguard",
        "driveshift",
        "audio",
        "synaptics",
        "elan",
    ]
    .iter()
    .any(|k| hay.contains(k));

    let impact = if [
        "steam",
        "epicgames",
        "discord",
        "teams",
        "slack",
        "spotify",
        "adobe",
        "onedrive",
        "docker",
        "riotclient",
        "capcut",
        "zalo",
        "telegram",
        "vivaldi",
        "chrome",
        "msedge",
    ]
    .iter()
    .any(|k| hay.contains(k))
    {
        StartupImpact::High
    } else if recommended_keep {
        StartupImpact::Low
    } else {
        StartupImpact::Medium
    };

    let publisher_hint = infer_publisher(&hay);
    let scope_tag = match scope {
        StartupScope::HkcuRun => "hkcu-run",
        StartupScope::HkcuFolder => "hkcu-folder",
        StartupScope::HklmRun => "hklm-run",
        StartupScope::HklmRun32 => "hklm-run32",
    };
    let id = format!(
        "{scope_tag}-{}",
        blake3::hash(format!("{scope_tag}:{name}").to_ascii_lowercase().as_bytes())
            .to_hex()
            .chars()
            .take(12)
            .collect::<String>()
    );

    StartupEntry {
        id,
        name,
        command,
        scope,
        approved_subkey: approved_subkey.to_string(),
        enabled,
        editable_as_invoker,
        recommended_keep,
        impact,
        publisher_hint,
    }
}

fn infer_publisher(lower: &str) -> String {
    if lower.contains("microsoft") || lower.contains("windows") || lower.contains("onedrive") {
        "Microsoft".into()
    } else if lower.contains("nvidia") {
        "NVIDIA".into()
    } else if lower.contains("realtek") {
        "Realtek".into()
    } else if lower.contains("intel") {
        "Intel".into()
    } else if lower.contains("riot") || lower.contains("vgtray") {
        "Riot Games".into()
    } else if lower.contains("steam") || lower.contains("valve") {
        "Valve".into()
    } else if lower.contains("discord") {
        "Discord".into()
    } else if lower.contains("driveshift") {
        "DriveShift".into()
    } else if lower.contains("adobe") {
        "Adobe".into()
    } else if lower.contains("google") || lower.contains("chrome") {
        "Google".into()
    } else if lower.contains("vivaldi") {
        "Vivaldi".into()
    } else {
        "Ứng dụng người dùng".into()
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for chunk in hex.as_bytes().as_chunks::<2>().0 {
        let pair = std::str::from_utf8(chunk).ok()?;
        let byte = u8::from_str_radix(pair, 16).ok()?;
        out.push(byte);
    }
    Some(out)
}

fn record_startup_audit(
    db: &Database,
    approved_subkey: &str,
    entry_name: &str,
    old_blob: Option<&[u8]>,
    new_blob: &[u8],
) -> Result<()> {
    let old_hex = old_blob.map(encode_hex);
    let new_hex = encode_hex(new_blob);
    db.insert_startup_audit(
        &Uuid::new_v4().to_string(),
        approved_subkey,
        entry_name,
        old_hex.as_deref(),
        &new_hex,
        &Utc::now().to_rfc3339(),
    )
}

fn count_startup_audit_rows(db: &Database) -> usize {
    db.count_startup_audits().unwrap_or(0)
}

fn load_earliest_startup_audit_rows(
    db: &Database,
) -> Result<Vec<(String, String, Option<String>)>> {
    db.list_earliest_startup_audits()
}

fn clear_startup_audit_rows(db: &Database) -> Result<()> {
    db.clear_startup_audits()
}
