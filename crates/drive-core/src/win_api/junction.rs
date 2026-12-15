use std::path::{Path, PathBuf};

use crate::error::{DriveShiftError, Result};
use crate::win_api::extended_path::{
    normalize_for_compare, strip_extended_prefix, to_extended_path,
};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

/// Creates an NTFS Directory Junction at `junction_path` pointing to `target_dir`.
/// Works under standard `asInvoker` user permissions (no Administrator required).
pub fn create_junction(junction_path: &Path, target_dir: &Path) -> Result<()> {
    let clean_target = strip_extended_prefix(target_dir);
    let clean_junction = strip_extended_prefix(junction_path);

    if !clean_target.exists() {
        return Err(DriveShiftError::NotFound(format!(
            "Junction target '{}' does not exist",
            clean_target.display()
        )));
    }

    junction::create(&clean_target, &clean_junction)
        .map_err(|e| DriveShiftError::io(&clean_junction, e))
}

/// Returns `true` if `path` currently exists as an NTFS Directory Junction
/// (works reliably even when the junction target is missing / broken / offline!).
pub fn is_junction(path: &Path) -> bool {
    matches!(inspect_reparse_point(path), Ok(ReparseKind::Junction))
}

/// Reads the resolved target path of an NTFS Directory Junction.
pub fn get_junction_target(junction_path: &Path) -> Result<PathBuf> {
    let clean = strip_extended_prefix(junction_path);
    let raw = junction::get_target(&clean).map_err(|e| DriveShiftError::io(&clean, e))?;
    Ok(strip_extended_prefix(&raw))
}

/// Removes ONLY the junction reparse point itself (never deletes files inside the target!),
/// working cleanly on both healthy and broken/dangling junctions.
pub fn remove_junction(junction_path: &Path) -> Result<()> {
    if !is_junction(junction_path) {
        return Err(DriveShiftError::Other(format!(
            "Refusing remove_junction on non-junction path '{}'",
            junction_path.display()
        )));
    }
    let ext = to_extended_path(junction_path);
    // Win32 RemoveDirectoryW on a directory reparse point atomically deletes only the junction itself.
    std::fs::remove_dir(&ext).map_err(|e| DriveShiftError::io(junction_path, e))
}

/// Verifies that `junction_path` is a valid junction pointing to `expected_target`
/// and that directory enumeration succeeds through the junction.
pub fn verify_junction_and_probe(junction_path: &Path, expected_target: &Path) -> Result<()> {
    if !is_junction(junction_path) {
        return Err(DriveShiftError::VerificationFailed {
            path: junction_path.to_path_buf(),
            reason: "Path is not an NTFS Junction".into(),
        });
    }

    let actual_target = get_junction_target(junction_path)?;
    if normalize_for_compare(&actual_target) != normalize_for_compare(expected_target) {
        return Err(DriveShiftError::VerificationFailed {
            path: junction_path.to_path_buf(),
            reason: format!(
                "Junction points to '{}' instead of expected '{}'",
                actual_target.display(),
                expected_target.display()
            ),
        });
    }

    // Probe actual filesystem traversal through the junction link
    let mut entries =
        std::fs::read_dir(junction_path).map_err(|e| DriveShiftError::io(junction_path, e))?;
    if let Some(first) = entries.next() {
        first.map_err(|e| DriveShiftError::io(junction_path, e))?;
    }
    Ok(())
}
