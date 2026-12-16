pub mod context_menu;
pub mod drives;
pub mod extended_path;
pub mod file_identity;
pub mod fs_ops;
pub mod junction;
pub mod known_folder;
pub mod locks;
pub mod notify;
pub mod registry;
pub mod reparse;
pub mod single_instance;
pub mod startup;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

/// Encodes an OS string as a null-terminated UTF-16 vector for Win32 wide APIs.
pub fn to_wide_null(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}
