use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Videos, SHChangeNotify, SHGetKnownFolderPath, SHSetKnownFolderPath, KNOWN_FOLDER_FLAG,
    SHCNE_UPDATEDIR, SHCNF_PATHW,
};

use crate::error::{DriveShiftError, Result};
use crate::win_api::extended_path::{
    is_same_or_subpath, normalize_for_compare, strip_extended_prefix,
};
use crate::win_api::to_wide_null;

#[derive(Debug, Clone)]
pub struct KnownFolderInfo {
    pub name: &'static str,
    pub guid_str: &'static str,
    pub guid: GUID,
    pub current_path: PathBuf,
}

const SUPPORTED_FOLDERS: &[(&str, &str, GUID)] = &[
    (
        "Downloads",
        "374DE290-123F-4565-9164-39C4925E467B",
        FOLDERID_Downloads,
    ),
    (
        "Documents",
        "FDD39AD0-238F-46AF-ADB4-6C85480369C7",
        FOLDERID_Documents,
    ),
    (
        "Desktop",
        "B4BFCC3A-DB2C-424C-B029-7FE99A87C641",
        FOLDERID_Desktop,
    ),
    (
        "Videos",
        "18989B1D-99B5-455B-841C-AB7C74E4DDFC",
        FOLDERID_Videos,
    ),
    (
        "Pictures",
        "33E28130-4E1E-4676-835A-98395C3BC3BB",
        FOLDERID_Pictures,
    ),
    (
        "Music",
        "4BD8D571-6D19-48D3-BE97-422220080E43",
        FOLDERID_Music,
    ),
];

/// Resolves the live Windows path for a supported Known Folder GUID.
pub fn get_known_folder_path(guid: &GUID) -> Result<PathBuf> {
    let pwstr = unsafe { SHGetKnownFolderPath(guid, KNOWN_FOLDER_FLAG(0), HANDLE::default()) }
        .map_err(|e| DriveShiftError::Win32 {
            operation: "SHGetKnownFolderPath".into(),
            code: e.code().0 as u32,
            message: e.message(),
        })?;

    let path_str = unsafe { pwstr.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(pwstr.0 as *const c_void)) };
    Ok(PathBuf::from(path_str))
}

/// Checks if `path` exactly matches one of the 6 supported Windows Known Folders.
pub fn detect_known_folder(path: &Path) -> Option<KnownFolderInfo> {
    let needle = normalize_for_compare(path);
    for &(name, guid_str, guid) in SUPPORTED_FOLDERS {
        if let Ok(current_path) = get_known_folder_path(&guid) {
            if normalize_for_compare(&current_path) == needle {
                return Some(KnownFolderInfo {
                    name,
                    guid_str,
                    guid,
                    current_path,
                });
            }
        }
    }
    None
}

/// Looks up a supported Known Folder GUID by its canonical string representation.
pub fn guid_from_str(guid_str: &str) -> Option<GUID> {
    let clean = guid_str.trim().trim_matches(|c| c == '{' || c == '}');
    SUPPORTED_FOLDERS
        .iter()
        .find(|&&(_, s, _)| s.eq_ignore_ascii_case(clean))
        .map(|&(_, _, g)| g)
}

/// Redirects a Windows Known Folder to `new_target` via `SHSetKnownFolderPath`
/// and notifies Windows Explorer so Quick Access / navigation pane refreshes immediately.
pub fn set_known_folder_path(guid_str: &str, new_target: &Path) -> Result<()> {
    let guid = guid_from_str(guid_str)
        .ok_or_else(|| DriveShiftError::NotFound(format!("Unsupported KnownFolder GUID: {guid_str}")))?;

    let clean_target = strip_extended_prefix(new_target);
    if !clean_target.exists() {
        std::fs::create_dir_all(&clean_target)
            .map_err(|e| DriveShiftError::io(&clean_target, e))?;
    }

    let target_wide = to_wide_null(&clean_target);
    unsafe {
        SHSetKnownFolderPath(
            &guid,
            0,
            HANDLE::default(),
            PCWSTR(target_wide.as_ptr()),
        )
    }
    .map_err(|e| DriveShiftError::Win32 {
        operation: format!("SHSetKnownFolderPath({guid_str})"),
        code: e.code().0 as u32,
        message: e.message(),
    })?;

    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEDIR,
            SHCNF_PATHW,
            Some(target_wide.as_ptr() as *const c_void),
            None,
        );
    }
    Ok(())
}

/// Returns `true` if `path` resides inside a OneDrive sync root (OneDrive KFM / Consumer / Commercial).
pub fn is_under_onedrive(path: &Path) -> bool {
    for env_var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Ok(root) = std::env::var(env_var) {
            if !root.trim().is_empty() && is_same_or_subpath(Path::new(&root), path) {
                return true;
            }
        }
    }
    let norm = normalize_for_compare(path);
    norm.contains(r"\onedrive\") || norm.ends_with(r"\onedrive") || norm.contains(r"\onedrive - ")
}
