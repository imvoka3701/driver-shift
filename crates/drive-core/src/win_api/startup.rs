//! Per-user (`HKCU`) Windows Startup integration (`asInvoker`, Zero Admin).
//!
//! Registers or removes `"<DriveShift.exe>" --minimized` under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\DriveShift` so the 24/7 Storage Guardian
//! launches silently into the Windows System Tray on user login. Blocks registration from
//! ephemeral `Downloads` / `Temp` paths so a portable download never leaves a broken Run entry.

use std::path::Path;

use crate::error::{DriveShiftError, Result};
use crate::win_api::context_menu::is_ephemeral_exe_path;
use crate::win_api::registry::{delete_hkcu_value, read_hkcu_string, write_hkcu_string};

pub const DEFAULT_STARTUP_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const DEFAULT_STARTUP_VALUE_NAME: &str = "DriveShift";

/// Returns `true` if DriveShift is currently registered to start minimized with Windows for the current user.
pub fn is_windows_startup_enabled() -> bool {
    is_windows_startup_enabled_at(DEFAULT_STARTUP_RUN_KEY, DEFAULT_STARTUP_VALUE_NAME)
}

pub fn is_windows_startup_enabled_at(subkey: &str, value_name: &str) -> bool {
    read_hkcu_string(subkey, Some(value_name))
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

/// Enables or disables starting DriveShift minimized to the Windows System Tray on user login.
pub fn set_windows_startup(enabled: bool, exe_path: &Path) -> Result<()> {
    set_windows_startup_at(
        DEFAULT_STARTUP_RUN_KEY,
        DEFAULT_STARTUP_VALUE_NAME,
        enabled,
        exe_path,
    )
}

pub fn set_windows_startup_at(
    subkey: &str,
    value_name: &str,
    enabled: bool,
    exe_path: &Path,
) -> Result<()> {
    if !enabled {
        return delete_hkcu_value(subkey, value_name);
    }

    if is_ephemeral_exe_path(exe_path) {
        return Err(DriveShiftError::Blocked {
            code: "STARTUP_EPHEMERAL_EXE".into(),
            reason: "Không thể bật tự khởi động khi ứng dụng đang chạy từ thư mục Temp/Downloads — hãy cài đặt cố định trước.".into(),
        });
    }

    let exe_str = exe_path.to_string_lossy();
    let command_val = format!(r#""{exe_str}" --minimized"#);
    write_hkcu_string(subkey, Some(value_name), &command_val)
}
