//! Per-user (`HKCU`) Windows Explorer folder right-click context menu integration (`asInvoker`).

use std::path::Path;

use crate::error::Result;
use crate::win_api::registry::{
    delete_hkcu_tree, hkcu_key_exists, read_hkcu_string, write_hkcu_string,
};

pub const DEFAULT_CONTEXT_MENU_KEY: &str = r"Software\Classes\Directory\shell\DriveShift";

/// Returns `true` if the per-user Explorer right-click menu entry is currently registered.
pub fn is_explorer_context_menu_enabled() -> bool {
    is_context_menu_enabled_at(DEFAULT_CONTEXT_MENU_KEY)
}

pub fn is_context_menu_enabled_at(base_key: &str) -> bool {
    let cmd_key = format!(r"{base_key}\command");
    hkcu_key_exists(base_key) && read_hkcu_string(&cmd_key, None).is_some()
}

/// Returns `true` if `exe_path` resides in an ephemeral location (`Downloads` or `Temp`),
/// where enabling the Explorer Context Menu from a portable binary might break if moved later.
pub fn is_ephemeral_exe_path(exe_path: &Path) -> bool {
    let lower = exe_path.to_string_lossy().to_ascii_lowercase();
    lower.contains(r"\downloads\") || lower.contains(r"\temp\") || lower.contains(r"\tmp\")
}

/// Enables or disables the per-user Explorer right-click context menu entry for folders.
/// Works strictly under standard user (`asInvoker`) without Administrator UAC.
pub fn set_explorer_context_menu(enabled: bool, exe_path: &Path, label: &str) -> Result<()> {
    set_context_menu_at(DEFAULT_CONTEXT_MENU_KEY, enabled, exe_path, label)
}

pub fn set_context_menu_at(
    base_key: &str,
    enabled: bool,
    exe_path: &Path,
    label: &str,
) -> Result<()> {
    if !enabled {
        return delete_hkcu_tree(base_key);
    }

    let exe_str = exe_path.to_string_lossy();
    let icon_val = format!(r#""{exe_str}",0"#);
    let command_val = format!(r#""{exe_str}" --shift "%1""#);
    let cmd_key = format!(r"{base_key}\command");

    write_hkcu_string(base_key, None, label)?;
    write_hkcu_string(base_key, Some("Icon"), &icon_val)?;
    write_hkcu_string(&cmd_key, None, &command_val)?;
    Ok(())
}
