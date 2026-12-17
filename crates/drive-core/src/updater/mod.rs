//! Phase 5.3B: Zero-Server Software Updater via Microsoft `winget` (`asInvoker`, Zero Injection).
//!
//! Replaces *IObit Software Updater Pro* safely without any third-party download server:
//! - Detects `winget.exe` presence gracefully (never crashes if App Installer is missing).
//! - Parses `winget upgrade --include-unknown` output cleanly across English/Unicode/truncated tables.
//! - Enforces a strict **Command Injection Red-Team Validator** (`^[A-Za-z0-9._-]+$`, no leading `-`,
//!   no shell metacharacters, no whitespace) BEFORE every `winget.exe` execution, spawning `winget`
//!   directly via Win32 `CreateProcessW` (NEVER via `cmd.exe /C`).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WingetPackageUpdate {
    pub name: String,
    pub id: String,
    pub current_version: String,
    pub available_version: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoftwareUpdateReport {
    pub winget_available: bool,
    pub winget_path: Option<String>,
    pub packages: Vec<WingetPackageUpdate>,
    pub note_vi: String,
    pub note_en: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WingetUpgradeOutcome {
    pub package_id: String,
    pub succeeded: bool,
    pub exit_code: Option<i32>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoftwareUpdateExecution {
    pub upgraded_count: usize,
    pub failed_count: usize,
    pub cancelled: bool,
    pub outcomes: Vec<WingetUpgradeOutcome>,
    pub duration_ms: u64,
}

/// Strict Red-Team validator for `winget` package IDs (`^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$`).
/// Rejects ALL shell metacharacters (`&`, `|`, `;`, `"`, `'`, `` ` ``, `$`, whitespace),
/// option injection (leading `-`), and path traversal (`..`).
pub fn validate_winget_package_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 128 {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_WINGET_ID".into(),
            reason: "Mã gói winget không hợp lệ (rỗng hoặc quá dài).".into(),
        });
    }
    if id.starts_with('-') || id.contains("..") {
        return Err(DriveShiftError::Blocked {
            code: "WINGET_ID_INJECTION_BLOCKED".into(),
            reason: format!("Từ chối mã gói winget nghi vấn tiêm tham số: {id}"),
        });
    }
    let valid_chars = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if !valid_chars {
        return Err(DriveShiftError::Blocked {
            code: "WINGET_ID_INJECTION_BLOCKED".into(),
            reason: format!("Từ chối mã gói winget chứa ký tự cấm: {id}"),
        });
    }
    Ok(())
}

/// Collects valid `package_id`s from a `SoftwareUpdateReport` for zero-trust catalog signing.
pub fn collect_winget_catalog_ids(report: &SoftwareUpdateReport) -> Vec<String> {
    report.packages.iter().map(|p| p.id.clone()).collect()
}

/// Locates `winget.exe` on Windows 10/11 cleanly without spawning a shell.
pub fn find_winget_executable() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let candidate = PathBuf::from(local)
            .join("Microsoft")
            .join("WindowsApps")
            .join("winget.exe");
        if candidate.exists() {
            return Some(candidate);
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let candidate = dir.join("winget.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Queries Microsoft `winget` for available software updates (`asInvoker`, read-only).
pub fn check_winget_updates(cancel: &Arc<AtomicBool>) -> Result<SoftwareUpdateReport> {
    let started = Instant::now();
    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    let Some(winget_exe) = find_winget_executable() else {
        return Ok(SoftwareUpdateReport {
            winget_available: false,
            winget_path: None,
            packages: Vec::new(),
            note_vi: "Máy chưa cài Windows App Installer (winget). Bạn có thể cài miễn phí từ Microsoft Store.".into(),
            note_en: "Windows App Installer (winget) is not installed. Install it free from Microsoft Store.".into(),
            duration_ms: started.elapsed().as_millis() as u64,
        });
    };

    let output = Command::new(&winget_exe)
        .args([
            "upgrade",
            "--include-unknown",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| DriveShiftError::io(&winget_exe, e))?;

    if cancel.load(Ordering::Relaxed) {
        return Err(DriveShiftError::Cancelled);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let packages = parse_winget_upgrade_output(&stdout);

    let count = packages.len();
    Ok(SoftwareUpdateReport {
        winget_available: true,
        winget_path: Some(winget_exe.to_string_lossy().into_owned()),
        packages,
        note_vi: if count > 0 {
            format!("Tìm thấy {count} ứng dụng có bản cập nhật chính hãng qua Microsoft winget.")
        } else {
            "Tất cả ứng dụng hỗ trợ winget trên máy đều đã ở phiên bản mới nhất.".into()
        },
        note_en: if count > 0 {
            format!("Found {count} app update(s) available via official Microsoft winget.")
        } else {
            "All winget-tracked apps on your PC are up to date.".into()
        },
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Battle-hardened `winget upgrade` table parser supporting English, Unicode app names,
/// carriage-return spinner lines, and truncated (`…`) column cells.
pub fn parse_winget_upgrade_output(raw: &str) -> Vec<WingetPackageUpdate> {
    // Clean carriage-return spinner artifacts: keep only the final segment after `\r` on each line
    let cleaned_lines: Vec<String> = raw
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| {
            line.rsplit('\r')
                .next()
                .unwrap_or(line)
                .trim_end()
                .to_string()
        })
        .collect();

    // Locate the dashed divider line (`----------`) right below the header line
    let Some(sep_idx) = cleaned_lines.iter().position(|line| {
        let t = line.trim();
        t.len() >= 15 && t.chars().all(|c| c == '-')
    }) else {
        return Vec::new();
    };
    if sep_idx == 0 {
        return Vec::new();
    }

    let header_line = &cleaned_lines[sep_idx - 1];
    let col_starts = detect_winget_columns(header_line);

    let mut out = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for line in &cleaned_lines[sep_idx + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Stop at summary footer lines ("3 upgrades available.", "The following packages...", etc.)
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("upgrade") && lower.contains("available")
            || lower.starts_with("the following packages")
            || lower.contains("bản nâng cấp")
            || lower.ends_with("installed.")
        {
            break;
        }

        let parsed_opt = if let Some(ref cols) = col_starts {
            slice_row_by_char_columns(line, cols)
        } else {
            parse_row_whitespace_fallback(trimmed)
        };

        let Some((name, id, current_version, available_version, source)) = parsed_opt else {
            continue;
        };

        // Strip trailing ellipsis from truncated winget IDs? Never guess a truncated ID — skip unsafe truncated IDs!
        if id.contains('…') || validate_winget_package_id(&id).is_err() {
            continue;
        }
        if available_version.is_empty()
            || available_version.eq_ignore_ascii_case(&current_version)
            || !seen_ids.insert(id.to_ascii_lowercase())
        {
            continue;
        }

        out.push(WingetPackageUpdate {
            name,
            id,
            current_version,
            available_version,
            source,
        });
    }

    out
}

struct WingetColumns {
    id_col: usize,
    ver_col: usize,
    avail_col: usize,
    src_col: Option<usize>,
}

fn detect_winget_columns(header: &str) -> Option<WingetColumns> {
    let chars: Vec<char> = header.chars().collect();
    let mut tokens: Vec<(usize, String)> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        tokens.push((start, word));
    }
    if tokens.len() < 4 {
        return None;
    }
    Some(WingetColumns {
        id_col: tokens[1].0,
        ver_col: tokens[2].0,
        avail_col: tokens[3].0,
        src_col: tokens.get(4).map(|t| t.0),
    })
}

fn slice_chars(chars: &[char], start: usize, end: Option<usize>) -> String {
    if start >= chars.len() {
        return String::new();
    }
    let e = end.map_or(chars.len(), |v| v.min(chars.len()));
    if e <= start {
        return String::new();
    }
    chars[start..e].iter().collect::<String>().trim().to_string()
}

fn slice_row_by_char_columns(
    line: &str,
    cols: &WingetColumns,
) -> Option<(String, String, String, String, String)> {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= cols.avail_col {
        return parse_row_whitespace_fallback(line.trim());
    }

    // Because wide Unicode characters (or slightly shifted columns) can shift a column by 1-2 chars,
    // slice cleanly and fall back to right-aligned token parsing if ID contains spaces.
    let name = slice_chars(&chars, 0, Some(cols.id_col));
    let id = slice_chars(&chars, cols.id_col, Some(cols.ver_col));
    let ver = slice_chars(&chars, cols.ver_col, Some(cols.avail_col));
    let avail = slice_chars(&chars, cols.avail_col, cols.src_col);
    let src = cols
        .src_col
        .map(|sc| slice_chars(&chars, sc, None))
        .unwrap_or_else(|| "winget".into());

    if !name.is_empty() && !id.is_empty() && !id.contains(' ') && !avail.is_empty() {
        return Some((
            name,
            id,
            ver,
            avail,
            if src.is_empty() { "winget".into() } else { src },
        ));
    }
    parse_row_whitespace_fallback(line.trim())
}

fn parse_row_whitespace_fallback(
    trimmed: &str,
) -> Option<(String, String, String, String, String)> {
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    // Common tail patterns:
    //   [...Name..., Id, Version, Available, winget]
    //   [...Name..., Id, <, Version, Available, winget]
    let last = *parts.last()?;
    let (has_source, tail_end) = if last.eq_ignore_ascii_case("winget")
        || last.eq_ignore_ascii_case("msstore")
    {
        (true, parts.len() - 1)
    } else {
        (false, parts.len())
    };
    if tail_end < 3 {
        return None;
    }
    let avail = parts[tail_end - 1].to_string();
    let (ver, id_idx) = if tail_end >= 4 && parts[tail_end - 3] == "<" {
        (format!("< {}", parts[tail_end - 2]), tail_end - 4)
    } else {
        (parts[tail_end - 2].to_string(), tail_end - 3)
    };
    let id = parts[id_idx].to_string();
    let name = parts[..id_idx].join(" ");
    if name.is_empty() || id.is_empty() {
        return None;
    }
    let source = if has_source {
        last.to_string()
    } else {
        "winget".into()
    };
    Some((name, id, ver, avail, source))
}

/// Upgrades selected packages sequentially through official `winget.exe` (NEVER `cmd.exe`),
/// validating every package ID against Command Injection BEFORE launching any process!
pub fn run_winget_upgrades(
    package_ids: &[String],
    cancel: &Arc<AtomicBool>,
) -> Result<SoftwareUpdateExecution> {
    let started = Instant::now();
    if package_ids.is_empty() {
        return Err(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn ứng dụng nào để cập nhật.".into(),
        });
    }

    // Fail-fast Red-Team validation across ALL IDs BEFORE executing anything!
    for id in package_ids {
        validate_winget_package_id(id)?;
    }

    let Some(winget_exe) = find_winget_executable() else {
        return Err(DriveShiftError::Blocked {
            code: "WINGET_NOT_FOUND".into(),
            reason: "Không tìm thấy winget.exe trên máy.".into(),
        });
    };

    let mut outcomes = Vec::with_capacity(package_ids.len());
    let mut upgraded_count = 0usize;
    let mut failed_count = 0usize;
    let mut cancelled = false;

    for id in package_ids {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let res = Command::new(&winget_exe)
            .args([
                "upgrade",
                "--id",
                id,
                "--exact",
                "--silent",
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--disable-interactivity",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match res {
            Ok(out) => {
                let ok = out.status.success();
                if ok {
                    upgraded_count += 1;
                } else {
                    failed_count += 1;
                }
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let msg = if ok {
                    format!("Đã cập nhật thành công {id}")
                } else if !stderr.is_empty() {
                    stderr
                } else {
                    format!("winget trả mã lỗi {:?}", out.status.code())
                };
                outcomes.push(WingetUpgradeOutcome {
                    package_id: id.clone(),
                    succeeded: ok,
                    exit_code: out.status.code(),
                    message: msg,
                });
            }
            Err(e) => {
                failed_count += 1;
                outcomes.push(WingetUpgradeOutcome {
                    package_id: id.clone(),
                    succeeded: false,
                    exit_code: None,
                    message: format!("Không thể chạy winget cho {id}: {e}"),
                });
            }
        }
    }

    Ok(SoftwareUpdateExecution {
        upgraded_count,
        failed_count,
        cancelled,
        outcomes,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Validates a file path for unit-test clarity without spawning external tools.
pub fn is_winget_binary_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("winget.exe"))
}
