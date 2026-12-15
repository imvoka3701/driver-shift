use std::ffi::c_void;
use std::fs::File;
use std::mem::size_of;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FileEndOfFileInfo, GetFileAttributesW, MoveFileExW, SetFileAttributesW,
    SetFileInformationByHandle, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FILE_END_OF_FILE_INFO,
    FILE_FLAGS_AND_ATTRIBUTES, INVALID_FILE_ATTRIBUTES, MOVEFILE_WRITE_THROUGH,
};
use windows::Win32::System::Ioctl::FSCTL_SET_SPARSE;
use windows::Win32::System::IO::DeviceIoControl;

use crate::error::{DriveShiftError, Result};
use crate::win_api::extended_path::to_extended_path;
use crate::win_api::to_wide_null;

pub const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x0200;

/// Number of 100-nanosecond intervals between 1601-01-01 (Win32 FILETIME) and 1970-01-01 (Unix).
const WINDOWS_TO_UNIX_EPOCH_100NS: u64 = 116_444_736_000_000_000;

/// Converts a Win32 `FILETIME` (`dwLowDateTime`, `dwHighDateTime`) directly into Unix epoch nanoseconds
/// with full 100ns NTFS precision.
pub fn filetime_to_unix_nanos(low: u32, high: u32) -> i64 {
    let ticks = ((high as u64) << 32) | (low as u64);
    let unix_100ns = ticks.saturating_sub(WINDOWS_TO_UNIX_EPOCH_100NS);
    unix_100ns.saturating_mul(100).min(i64::MAX as u64) as i64
}

/// Reads raw Win32 file attributes without following reparse points.
pub fn get_file_attributes(path: &Path) -> Result<u32> {
    let ext = to_extended_path(path);
    let wide = to_wide_null(&ext);
    let attrs = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return Err(DriveShiftError::io(
            path,
            std::io::Error::last_os_error(),
        ));
    }
    Ok(attrs)
}

/// Applies Win32 file attributes (such as `HIDDEN`, `SYSTEM`, `READONLY`) using extended path.
pub fn set_file_attributes(path: &Path, attrs: u32) -> Result<()> {
    let ext = to_extended_path(path);
    let wide = to_wide_null(&ext);
    unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(attrs)) }.map_err(
        |e| DriveShiftError::Win32 {
            operation: format!("SetFileAttributesW({})", path.display()),
            code: e.code().0 as u32,
            message: e.message(),
        },
    )
}

/// Preserves user-relevant attributes (`HIDDEN`, `SYSTEM`, `READONLY`) from source to destination.
pub fn apply_preserved_attributes(path: &Path, source_attrs: u32) -> Result<()> {
    let mask = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0 | FILE_ATTRIBUTE_READONLY.0;
    let desired = source_attrs & mask;
    if desired == 0 {
        return Ok(());
    }
    let current = get_file_attributes(path).unwrap_or(0);
    set_file_attributes(path, current | desired)
}

/// Removes `FILE_ATTRIBUTE_READONLY` from a single path if present.
pub fn clear_readonly(path: &Path) -> Result<()> {
    if let Ok(attrs) = get_file_attributes(path) {
        if (attrs & FILE_ATTRIBUTE_READONLY.0) != 0 {
            let new_attrs = attrs & !FILE_ATTRIBUTE_READONLY.0;
            let _ = set_file_attributes(path, new_attrs);
        }
    }
    Ok(())
}

/// Marks a newly created destination file as NTFS Sparse (`FSCTL_SET_SPARSE`).
/// Returns `true` if the target volume supports sparse files (NTFS/ReFS), `false` otherwise (exFAT/FAT32).
pub fn set_file_sparse(file: &File) -> bool {
    let handle = HANDLE(file.as_raw_handle());
    let mut bytes_returned: u32 = 0;
    unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_SPARSE,
            None,
            0,
            None,
            0,
            Some(&mut bytes_returned),
            None,
        )
    }
    .is_ok()
}

/// Retries a transient Windows I/O operation (OS error 5 ACCESS_DENIED / 32 SHARING_VIOLATION / 145 DIR_NOT_EMPTY)
/// with bounded exponential backoff to survive brief Windows Defender / Search Indexer scans.
pub fn retry_transient_io<T, F>(mut op: F) -> std::io::Result<T>
where
    F: FnMut() -> std::io::Result<T>,
{
    const BACKOFF_MS: &[u64] = &[30, 70, 150, 300];
    let mut attempt = 0usize;
    loop {
        match op() {
            Ok(val) => return Ok(val),
            Err(err) => {
                let is_transient = matches!(err.raw_os_error(), Some(5) | Some(32) | Some(33) | Some(145));
                if is_transient && attempt < BACKOFF_MS.len() {
                    std::thread::sleep(Duration::from_millis(BACKOFF_MS[attempt]));
                    attempt += 1;
                } else {
                    return Err(err);
                }
            }
        }
    }
}

/// Safely removes a file or directory tree on Windows:
/// - Strips `FILE_ATTRIBUTE_READONLY` (critical for `.git/objects` and `desktop.ini`).
/// - NEVER traverses inside nested NTFS junctions or symlinks (removes only the link itself).
/// - Uses extended-length `\\?\` paths so paths > 260 characters delete cleanly.
/// - Tolerates brief antivirus/indexer transient locks via bounded backoff.
pub fn remove_tree_safe(path: &Path) -> Result<()> {
    let ext = to_extended_path(path);
    if !ext.exists() && std::fs::symlink_metadata(&ext).is_err() {
        return Ok(());
    }
    remove_node_recursive(&ext)
}

fn remove_node_recursive(ext_path: &Path) -> Result<()> {
    let attrs = get_file_attributes(ext_path)?;
    let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
    let is_dir = (attrs & 0x10) != 0; // FILE_ATTRIBUTE_DIRECTORY

    if (attrs & FILE_ATTRIBUTE_READONLY.0) != 0 {
        let _ = set_file_attributes(ext_path, attrs & !FILE_ATTRIBUTE_READONLY.0);
    }

    if is_reparse {
        if is_dir {
            retry_transient_io(|| std::fs::remove_dir(ext_path))
                .map_err(|e| DriveShiftError::io(ext_path, e))?;
        } else {
            retry_transient_io(|| std::fs::remove_file(ext_path))
                .map_err(|e| DriveShiftError::io(ext_path, e))?;
        }
        return Ok(());
    }

    if is_dir {
        let entries = std::fs::read_dir(ext_path).map_err(|e| DriveShiftError::io(ext_path, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| DriveShiftError::io(ext_path, e))?;
            remove_node_recursive(&entry.path())?;
        }
        retry_transient_io(|| std::fs::remove_dir(ext_path))
            .map_err(|e| DriveShiftError::io(ext_path, e))?;
    } else {
        retry_transient_io(|| std::fs::remove_file(ext_path))
            .map_err(|e| DriveShiftError::io(ext_path, e))?;
    }
    Ok(())
}

/// Removes all children inside a directory while keeping the directory itself intact
/// (used after `SHSetKnownFolderPath` so Explorer doesn't fail with Access Denied on the root).
pub fn clean_directory_contents_safe(dir: &Path) -> Result<()> {
    let ext = to_extended_path(dir);
    if !ext.exists() {
        return Ok(());
    }
    let entries = std::fs::read_dir(&ext).map_err(|e| DriveShiftError::io(&ext, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| DriveShiftError::io(&ext, e))?;
        remove_node_recursive(&entry.path())?;
    }
    Ok(())
}

/// Pre-allocates file size on NTFS to reduce fragmentation for large non-sparse files (>= 64 MB).
pub fn preallocate_file(file: &File, size_bytes: u64) {
    if size_bytes < 64 * 1024 * 1024 {
        return;
    }
    let handle = HANDLE(file.as_raw_handle());
    let info = FILE_END_OF_FILE_INFO {
        EndOfFile: size_bytes as i64,
    };
    unsafe {
        let _ = SetFileInformationByHandle(
            handle,
            FileEndOfFileInfo,
            &info as *const _ as *const c_void,
            size_of::<FILE_END_OF_FILE_INFO>() as u32,
        );
    }
}

/// Preserves Unix-epoch modification timestamp (with full sub-second NTFS precision) on `path`.
pub fn preserve_mtime_nanos(path: &Path, mtime_nanos: i64) {
    if mtime_nanos <= 0 {
        return;
    }
    let ext = to_extended_path(path);
    if let Ok(file) = File::options().write(true).open(&ext) {
        let ts = UNIX_EPOCH + Duration::from_nanos(mtime_nanos as u64);
        let _ = file.set_modified(ts);
    }
}

/// Extracts Unix-epoch modification timestamp in nanoseconds from `SystemTime`
/// (preserves full 100ns NTFS resolution up to year 2262).
pub fn system_time_to_unix_nanos(st: SystemTime) -> i64 {
    st.duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

/// Performs an atomic same-volume rename via `MoveFileExW` using extended paths,
/// with brief retry backoff against transient Explorer/Defender handle spikes.
pub fn atomic_rename(from: &Path, to: &Path) -> Result<()> {
    let ext_from = to_extended_path(from);
    let ext_to = to_extended_path(to);
    let w_from = to_wide_null(&ext_from);
    let w_to = to_wide_null(&ext_to);

    const BACKOFF_MS: &[u64] = &[40, 80, 160];
    let mut attempt = 0usize;
    loop {
        match unsafe {
            MoveFileExW(
                PCWSTR(w_from.as_ptr()),
                PCWSTR(w_to.as_ptr()),
                MOVEFILE_WRITE_THROUGH,
            )
        } {
            Ok(()) => return Ok(()),
            Err(e) => {
                let win32_code = (e.code().0 as u32) & 0xFFFF;
                let is_transient = win32_code == 5 || win32_code == 32;
                if is_transient && attempt < BACKOFF_MS.len() {
                    std::thread::sleep(Duration::from_millis(BACKOFF_MS[attempt]));
                    attempt += 1;
                } else {
                    return Err(DriveShiftError::Win32 {
                        operation: format!(
                            "MoveFileExW('{}' -> '{}')",
                            from.display(),
                            to.display()
                        ),
                        code: e.code().0 as u32,
                        message: e.message(),
                    });
                }
            }
        }
    }
}
