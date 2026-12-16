use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW,
    GetVolumeInformationW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR,
    IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY,
};
use windows::Win32::System::IO::DeviceIoControl;

use crate::error::{DriveShiftError, Result};
use crate::models::{DriveInfo, DriveKind};
use crate::win_api::extended_path::extract_drive_letter;
use crate::win_api::to_wide_null;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;

/// Lists all accessible fixed, removable, and network Windows drives.
pub fn list_drives() -> Result<Vec<DriveInfo>> {
    let system_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .trim_end_matches(':')
        .to_ascii_uppercase();

    let mut buf = vec![0u16; 512];
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    if len == 0 {
        return Err(DriveShiftError::Other(
            "GetLogicalDriveStringsW returned 0".into(),
        ));
    }

    let mut drives = Vec::new();
    let slice = &buf[..len.min(buf.len())];
    for chunk in slice.split(|&c| c == 0) {
        if chunk.is_empty() {
            continue;
        }
        let root_str = String::from_utf16_lossy(chunk);
        let drive_type = unsafe { GetDriveTypeW(PCWSTR(to_wide_null(&root_str).as_ptr())) };
        if drive_type != DRIVE_FIXED && drive_type != DRIVE_REMOVABLE && drive_type != DRIVE_REMOTE
        {
            continue;
        }
        if let Ok(info) = query_drive_root(&root_str, drive_type, &system_drive) {
            drives.push(info);
        }
    }
    Ok(drives)
}

/// Queries drive information for the volume containing `path`.
pub fn get_drive_info_for_path(path: &Path) -> Result<DriveInfo> {
    let letter = extract_drive_letter(path).ok_or_else(|| {
        DriveShiftError::Other(format!(
            "Cannot determine drive letter for '{}'",
            path.display()
        ))
    })?;
    let root = format!("{letter}:\\");
    let system_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .trim_end_matches(':')
        .to_ascii_uppercase();
    let drive_type = unsafe { GetDriveTypeW(PCWSTR(to_wide_null(&root).as_ptr())) };
    query_drive_root(&root, drive_type, &system_drive)
}

/// Returns optimal file-copy worker concurrency based on drive media type.
pub fn recommended_worker_threads(kind: DriveKind) -> usize {
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    match kind {
        DriveKind::Ssd => cpus.clamp(4, 12),
        DriveKind::Hdd | DriveKind::Removable => 2,
        DriveKind::Network => 4,
        DriveKind::Unknown => cpus.clamp(2, 6),
    }
}

/// Picks the best available secondary NTFS/ReFS vault root on this machine without ever
/// hardcoding `D:\DriveShift_Vault` (prefers fixed non-system NTFS drives with the most
/// free space, then removable NTFS drives, or returns `None` on single-drive `C:`-only PCs).
pub fn resolve_default_vault_root() -> Option<String> {
    let drives = list_drives().ok()?;
    let mut candidates: Vec<&DriveInfo> = drives
        .iter()
        .filter(|d| !d.is_system_drive && d.supports_junction && d.drive_kind != DriveKind::Network)
        .collect();
    // Prefer fixed drives over removable drives, then most free bytes
    candidates.sort_by(|a, b| {
        let a_fixed = a.drive_kind != DriveKind::Removable;
        let b_fixed = b.drive_kind != DriveKind::Removable;
        b_fixed
            .cmp(&a_fixed)
            .then_with(|| b.free_bytes.cmp(&a.free_bytes))
    });
    candidates
        .first()
        .map(|d| format!(r"{}:\DriveShift_Vault", d.letter))
}

/// Returns `true` if the machine has at least one accessible non-system NTFS/ReFS volume.
pub fn has_secondary_ntfs_drive() -> bool {
    resolve_default_vault_root().is_some()
}

fn query_drive_root(root_str: &str, drive_type: u32, system_drive: &str) -> Result<DriveInfo> {
    let root_wide = to_wide_null(root_str);
    let mut vol_name = vec![0u16; 261];
    let mut fs_name = vec![0u16; 64];
    let mut vol_serial: u32 = 0;

    let vol_ok = unsafe {
        GetVolumeInformationW(
            PCWSTR(root_wide.as_ptr()),
            Some(&mut vol_name),
            Some(&mut vol_serial),
            None,
            None,
            Some(&mut fs_name),
        )
    };
    if let Err(e) = vol_ok {
        return Err(DriveShiftError::Win32 {
            operation: format!("GetVolumeInformationW({root_str})"),
            code: e.code().0 as u32,
            message: e.message(),
        });
    }

    let mut free_available: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut _total_free: u64 = 0;
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(root_wide.as_ptr()),
            Some(&mut free_available),
            Some(&mut total_bytes),
            Some(&mut _total_free),
        )
    }
    .map_err(|e| DriveShiftError::Win32 {
        operation: format!("GetDiskFreeSpaceExW({root_str})"),
        code: e.code().0 as u32,
        message: e.message(),
    })?;

    let label = utf16_z_to_string(&vol_name);
    let file_system = utf16_z_to_string(&fs_name);
    let letter = root_str.chars().next().unwrap_or('C').to_ascii_uppercase().to_string();
    let drive_kind = detect_drive_kind(&letter, drive_type);
    let supports_junction =
        file_system.eq_ignore_ascii_case("NTFS") || file_system.eq_ignore_ascii_case("ReFS");

    Ok(DriveInfo {
        is_system_drive: letter.eq_ignore_ascii_case(system_drive),
        letter,
        root_path: root_str.to_string(),
        label,
        file_system,
        total_bytes,
        free_bytes: free_available,
        drive_kind,
        supports_junction,
        volume_serial: vol_serial,
    })
}

/// Detects SSD vs HDD using `IOCTL_STORAGE_QUERY_PROPERTY` (`StorageDeviceSeekPenaltyProperty`).
///
/// Crucially opens the volume with `dwDesiredAccess = 0` (metadata-only) so it succeeds
/// under standard `asInvoker` privileges without UAC!
fn detect_drive_kind(letter: &str, drive_type: u32) -> DriveKind {
    if drive_type == DRIVE_REMOVABLE {
        return DriveKind::Removable;
    }
    if drive_type == DRIVE_REMOTE {
        return DriveKind::Network;
    }

    let device_path = format!(r"\\.\{letter}:");
    let wide = to_wide_null(&device_path);
    let handle = match unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            0, // Metadata-only access: works under asInvoker without Administrator!
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            Default::default(),
            None,
        )
    } {
        Ok(h) if h != INVALID_HANDLE_VALUE => h,
        _ => return DriveKind::Unknown,
    };

    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut desc = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut bytes_returned: u32 = 0;

    let ioctl_res = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&query as *const _ as *const c_void),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(&mut desc as *mut _ as *mut c_void),
            size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }

    if ioctl_res.is_ok() && bytes_returned as usize >= size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() {
        if desc.IncursSeekPenalty.as_bool() {
            DriveKind::Hdd
        } else {
            DriveKind::Ssd
        }
    } else {
        DriveKind::Unknown
    }
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}
