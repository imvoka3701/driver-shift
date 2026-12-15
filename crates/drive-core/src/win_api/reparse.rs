use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileW, FILE_ATTRIBUTE_REPARSE_POINT, WIN32_FIND_DATAW,
};

use crate::error::{DriveShiftError, Result};
use crate::win_api::extended_path::to_extended_path;
use crate::win_api::to_wide_null;

pub const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
pub const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;
pub const IO_REPARSE_TAG_APPEXECLINK: u32 = 0x8000_001B;
pub const IO_REPARSE_TAG_ONEDRIVE: u32 = 0x8000_0021;
pub const IO_REPARSE_TAG_PROJFS: u32 = 0x9000_001C;
pub const IO_REPARSE_TAG_CLOUD_BASE: u32 = 0x9000_001A;
pub const IO_REPARSE_TAG_CLOUD_MASK: u32 = 0xFFFF_0FFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReparseKind {
    None,
    Junction,
    Symlink,
    CloudPlaceholder(u32),
    AppExecLink,
    Other(u32),
}

/// Returns true if the Win32 reparse tag belongs to OneDrive / Windows Cloud Filter / ProjFS.
pub fn is_cloud_placeholder_tag(tag: u32) -> bool {
    (tag & IO_REPARSE_TAG_CLOUD_MASK) == IO_REPARSE_TAG_CLOUD_BASE
        || tag == IO_REPARSE_TAG_ONEDRIVE
        || tag == IO_REPARSE_TAG_PROJFS
}

/// Classifies a Win32 reparse tag (`dwReserved0` from `WIN32_FIND_DATAW`).
pub fn classify_reparse_tag(tag: u32) -> ReparseKind {
    if tag == IO_REPARSE_TAG_MOUNT_POINT {
        ReparseKind::Junction
    } else if tag == IO_REPARSE_TAG_SYMLINK {
        ReparseKind::Symlink
    } else if tag == IO_REPARSE_TAG_APPEXECLINK {
        ReparseKind::AppExecLink
    } else if is_cloud_placeholder_tag(tag) {
        ReparseKind::CloudPlaceholder(tag)
    } else {
        ReparseKind::Other(tag)
    }
}

/// Inspects a path WITHOUT following reparse points and classifies its exact Win32 reparse tag.
pub fn inspect_reparse_point(path: &Path) -> Result<ReparseKind> {
    let ext = to_extended_path(path);
    let ext_s = ext.to_string_lossy();
    // FindFirstFileW cannot match a trailing backslash (except drive root)
    let query = ext_s.trim_end_matches('\\');
    if query.ends_with(':') {
        return Ok(ReparseKind::None);
    }

    let wide = to_wide_null(query);
    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe { FindFirstFileW(PCWSTR(wide.as_ptr()), &mut data) }.map_err(|e| {
        DriveShiftError::Win32 {
            operation: format!("FindFirstFileW({})", path.display()),
            code: e.code().0 as u32,
            message: e.message(),
        }
    })?;
    unsafe {
        let _ = FindClose(handle);
    }

    if (data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0) == 0 {
        return Ok(ReparseKind::None);
    }

    Ok(classify_reparse_tag(data.dwReserved0))
}
