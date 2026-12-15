//! Win32 file identity (NTFS volume serial + file index), atomic-safe NTFS hardlinks,
//! and Windows Recycle Bin deletion (`SHFileOperationW` with `FOF_ALLOWUNDO`).

use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, CreateHardLinkW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_NORMAL, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::UI::Shell::{
    SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
    SHFILEOPSTRUCTW,
};

use crate::error::{DriveShiftError, Result};
use crate::win_api::extended_path::{strip_extended_prefix, to_extended_path};
use crate::win_api::to_wide_null;

/// Unique NTFS physical file identity on Windows. Two paths with the exact same
/// `(volume_serial, file_index)` are already hardlinks pointing to the identical data on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub volume_serial: u32,
    pub file_index: u64,
    pub link_count: u32,
}

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Queries the NTFS physical file identity (`dwVolumeSerialNumber`, `nFileIndexHigh/Low`, `nNumberOfLinks`).
pub fn get_file_identity(path: &Path) -> Result<FileIdentity> {
    let ext = to_extended_path(path);
    let wide = to_wide_null(&ext);
    let handle = unsafe {
        CreateFileW(
            PCWSTR::from_raw(wide.as_ptr()),
            0, // metadata-only handle, never triggers sharing conflicts
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .map_err(|_| {
        let code = unsafe { GetLastError().0 };
        DriveShiftError::Win32 {
            operation: "CreateFileW(get_file_identity)".into(),
            code,
            message: format!("Không thể đọc định danh tệp {}", path.display()),
        }
    })?;

    if handle == INVALID_HANDLE_VALUE {
        let code = unsafe { GetLastError().0 };
        return Err(DriveShiftError::Win32 {
            operation: "CreateFileW(get_file_identity)".into(),
            code,
            message: format!("Handle không hợp lệ cho {}", path.display()),
        });
    }
    let _guard = HandleGuard(handle);

    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(handle, &mut info) }.map_err(|_| {
        let code = unsafe { GetLastError().0 };
        DriveShiftError::Win32 {
            operation: "GetFileInformationByHandle".into(),
            code,
            message: format!("Không thể lấy FileIndex cho {}", path.display()),
        }
    })?;

    let file_index = ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64);
    Ok(FileIdentity {
        volume_serial: info.dwVolumeSerialNumber,
        file_index,
        link_count: info.nNumberOfLinks,
    })
}

/// Creates a Windows NTFS hardlink at `new_link_path` pointing to `existing_file_path`
/// (both paths must reside on the same NTFS volume).
pub fn create_hard_link(new_link_path: &Path, existing_file_path: &Path) -> Result<()> {
    let ext_link = to_extended_path(new_link_path);
    let ext_existing = to_extended_path(existing_file_path);
    let wide_link = to_wide_null(&ext_link);
    let wide_existing = to_wide_null(&ext_existing);

    unsafe {
        CreateHardLinkW(
            PCWSTR::from_raw(wide_link.as_ptr()),
            PCWSTR::from_raw(wide_existing.as_ptr()),
            None,
        )
    }
    .map_err(|_| {
        let code = unsafe { GetLastError().0 };
        DriveShiftError::Win32 {
            operation: "CreateHardLinkW".into(),
            code,
            message: format!(
                "Không thể tạo NTFS Hardlink từ {} -> {}",
                new_link_path.display(),
                existing_file_path.display()
            ),
        }
    })?;
    Ok(())
}

/// Sends a file or directory safely to the Windows Recycle Bin (`SHFileOperationW` + `FOF_ALLOWUNDO`).
/// Never permanently deletes data without Recycle Bin recovery.
pub fn move_to_recycle_bin(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    // SHFileOperationW expects standard Win32 paths (no \\?\ prefix) and double-null termination.
    let clean = strip_extended_prefix(path);
    let mut wide = to_wide_null(&clean);
    wide.push(0); // double null terminator required by pFrom

    let mut op = SHFILEOPSTRUCTW {
        hwnd: Default::default(),
        wFunc: FO_DELETE,
        pFrom: PCWSTR::from_raw(wide.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        fAnyOperationsAborted: Default::default(),
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: PCWSTR::null(),
    };

    let ret = unsafe { SHFileOperationW(&mut op) };
    if ret != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(DriveShiftError::Win32 {
            operation: "SHFileOperationW(RecycleBin)".into(),
            code: ret as u32,
            message: format!("Không thể chuyển {} vào Thùng rác Windows", clean.display()),
        });
    }
    Ok(())
}
