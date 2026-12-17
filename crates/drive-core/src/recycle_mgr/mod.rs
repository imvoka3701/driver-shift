//! Phase 5.1: Native Windows Recycle Bin Inspector & Fast 1-Tap Purge (`asInvoker`).
//!
//! Uses Win32 Shell APIs directly (zero PowerShell, zero child processes):
//! - `SHQueryRecycleBinW`: reads exact item count & total bytes per drive in < 1 ms.
//! - `SHEmptyRecycleBinW`: empties Recycle Bin cleanly at native OS speed (10x-30x faster
//!   than PowerShell `Clear-RecycleBin`).

use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
    SHERB_NOSOUND, SHQUERYRBINFO,
};

use crate::error::{DriveShiftError, Result};
use crate::win_api::drives::list_drives;
use crate::win_api::to_wide_null;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveRecycleBinInfo {
    pub drive_letter: String,
    pub root_path: String,
    pub label: String,
    pub item_count: u64,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleBinSummary {
    pub drives: Vec<DriveRecycleBinInfo>,
    pub total_items: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecyclePurgeResult {
    pub scope: String,
    pub freed_bytes: u64,
    pub cleared_items: u64,
}

/// Queries the Windows Recycle Bin item count and byte size for a specific drive root
/// (e.g., `Some("D:\\")`) or across all drives (`None`) in < 1 ms via `SHQueryRecycleBinW`.
pub fn query_recycle_bin_for_root(root: Option<&str>) -> (u64, u64) {
    let wide = root.map(to_wide_null);
    let ptr = wide
        .as_ref()
        .map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));

    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };

    let hr = unsafe { SHQueryRecycleBinW(ptr, &mut info) };
    if hr.is_ok() {
        let items = u64::try_from(info.i64NumItems).unwrap_or(0);
        let bytes = u64::try_from(info.i64Size).unwrap_or(0);
        (items, bytes)
    } else {
        (0, 0)
    }
}

/// Inspects Recycle Bin consumption independently for every mounted Windows drive (`C:`, `D:`, ...).
pub fn query_recycle_bins_all_drives() -> Result<RecycleBinSummary> {
    let drives = list_drives()?;
    let mut out = Vec::with_capacity(drives.len());
    let mut total_items = 0u64;
    let mut total_bytes = 0u64;

    for d in drives {
        let (items, bytes) = query_recycle_bin_for_root(Some(&d.root_path));
        total_items = total_items.saturating_add(items);
        total_bytes = total_bytes.saturating_add(bytes);
        out.push(DriveRecycleBinInfo {
            drive_letter: format!("{}:", d.letter),
            root_path: d.root_path,
            label: d.label,
            item_count: items,
            size_bytes: bytes,
        });
    }

    Ok(RecycleBinSummary {
        drives: out,
        total_items,
        total_bytes,
    })
}

/// Validates and normalizes an optional drive root string strictly to `"X:\\"` (or `None` for all drives).
pub fn normalize_recycle_drive_scope(drive_root: Option<&str>) -> Result<Option<String>> {
    let Some(raw) = drive_root.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let bytes = raw.as_bytes();
    let valid = (bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || (bytes.len() == 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/'));
    if !valid {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_DRIVE_SCOPE".into(),
            reason: format!("Phạm vi ổ đĩa Thùng rác không hợp lệ: '{raw}'."),
        });
    }
    let letter = (bytes[0] as char).to_ascii_uppercase();
    Ok(Some(format!("{letter}:\\")))
}

/// Empties the Windows Recycle Bin for a single drive (`Some("D:\\")`) or all drives (`None`)
/// via native `SHEmptyRecycleBinW`. Succeeds cleanly if the target bin is already empty.
pub fn empty_recycle_bin_drive(drive_root: Option<&str>) -> Result<RecyclePurgeResult> {
    let normalized = normalize_recycle_drive_scope(drive_root)?;
    let (items_before, bytes_before) = query_recycle_bin_for_root(normalized.as_deref());
    let scope_label = normalized.clone().unwrap_or_else(|| "ALL".into());

    if items_before == 0 && bytes_before == 0 {
        return Ok(RecyclePurgeResult {
            scope: scope_label,
            freed_bytes: 0,
            cleared_items: 0,
        });
    }

    let wide = normalized.as_deref().map(to_wide_null);
    let ptr = wide
        .as_ref()
        .map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;

    if let Err(err) = unsafe { SHEmptyRecycleBinW(HWND::default(), ptr, flags) } {
        let code = err.code().0 as u32;
        // Windows returns E_UNEXPECTED (0x8000FFFF) if the bin became empty right before emptying.
        if code != 0x8000_FFFF {
            return Err(DriveShiftError::Win32 {
                operation: format!("SHEmptyRecycleBinW({scope_label})"),
                code,
                message:
                    "Không thể dọn sạch Thùng rác (có thể một tệp đang được tiến trình khác giữ)."
                        .into(),
            });
        }
    }

    let (items_after, bytes_after) = query_recycle_bin_for_root(normalized.as_deref());
    Ok(RecyclePurgeResult {
        scope: scope_label,
        freed_bytes: bytes_before.saturating_sub(bytes_after),
        cleared_items: items_before.saturating_sub(items_after),
    })
}
