use std::path::{Path, PathBuf};

/// Converts a Windows path into an extended-length `\\?\` path so Win32 APIs
/// work reliably beyond `MAX_PATH` (260 characters).
pub fn to_extended_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\?\") || raw.starts_with(r"\\.\") {
        return PathBuf::from(raw.as_ref());
    }

    let normalized = raw.replace('/', "\\");
    let trimmed = trim_trailing_slashes(&normalized);

    if let Some(unc_rest) = trimmed.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{unc_rest}"))
    } else if is_drive_absolute(trimmed) {
        PathBuf::from(format!(r"\\?\{trimmed}"))
    } else {
        // Fallback: resolve relative path against current dir if possible
        if let Ok(abs) = std::env::current_dir().map(|cwd| cwd.join(trimmed)) {
            let abs_s = abs.to_string_lossy().replace('/', "\\");
            let abs_t = trim_trailing_slashes(&abs_s);
            if is_drive_absolute(abs_t) {
                return PathBuf::from(format!(r"\\?\{abs_t}"));
            }
        }
        PathBuf::from(trimmed)
    }
}

/// Strips `\\?\` or `\\?\UNC\` prefix for user-facing display and storage.
pub fn strip_extended_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Normalizes a Windows path for case-insensitive equality and prefix checks.
pub fn normalize_for_compare(path: &Path) -> String {
    let stripped = strip_extended_prefix(path);
    let replaced = stripped.to_string_lossy().replace('/', "\\");
    let trimmed = trim_trailing_slashes(&replaced);
    trimmed.to_ascii_lowercase()
}

/// Extracts uppercase drive root like `"C:\\"` if the path starts with a drive letter.
pub fn extract_drive_root(path: &Path) -> Option<String> {
    let stripped = strip_extended_prefix(path);
    let s = stripped.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let letter = (bytes[0] as char).to_ascii_uppercase();
        Some(format!("{letter}:\\"))
    } else {
        None
    }
}

/// Extracts uppercase single drive letter like `"C"`.
pub fn extract_drive_letter(path: &Path) -> Option<String> {
    extract_drive_root(path).map(|r| r[..1].to_string())
}

/// Returns true if two paths live on the same Windows drive letter.
pub fn is_same_volume(a: &Path, b: &Path) -> bool {
    match (extract_drive_letter(a), extract_drive_letter(b)) {
        (Some(da), Some(db)) => da.eq_ignore_ascii_case(&db),
        _ => false,
    }
}

/// Returns true if `child` is identical to `parent` or strictly nested inside `parent`,
/// respecting directory separator boundaries (`C:\App` is NOT a parent of `C:\AppData`).
pub fn is_same_or_subpath(parent: &Path, child: &Path) -> bool {
    let p = normalize_for_compare(parent);
    let c = normalize_for_compare(child);
    if p == c {
        return true;
    }
    if p.ends_with('\\') {
        c.starts_with(&p)
    } else {
        c.starts_with(&p) && c.as_bytes().get(p.len()) == Some(&b'\\')
    }
}

fn is_drive_absolute(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

fn trim_trailing_slashes(s: &str) -> &str {
    // Preserve drive root like "C:\"
    if s.len() == 3 && is_drive_absolute(s) {
        return s;
    }
    let trimmed = s.trim_end_matches('\\');
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        // Restore trailing slash for drive root ("C:" -> "C:\")
        &s[..3.min(s.len())]
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_and_strip_roundtrip() {
        let p = Path::new(r"C:\Users\Test\My Folder\");
        let ext = to_extended_path(p);
        assert_eq!(ext.to_string_lossy(), r"\\?\C:\Users\Test\My Folder");
        assert_eq!(
            strip_extended_prefix(&ext).to_string_lossy(),
            r"C:\Users\Test\My Folder"
        );
    }

    #[test]
    fn subpath_boundary_is_exact() {
        assert!(is_same_or_subpath(
            Path::new(r"C:\App"),
            Path::new(r"C:\App\Sub")
        ));
        assert!(!is_same_or_subpath(
            Path::new(r"C:\App"),
            Path::new(r"C:\AppData")
        ));
        assert!(is_same_or_subpath(
            Path::new(r"C:\"),
            Path::new(r"C:\Windows")
        ));
    }
}
