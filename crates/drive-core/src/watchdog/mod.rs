//! Post-Move App Launch & Crash Watchdog (`asInvoker`, Zero Admin).
//!
//! After relocating an application folder via NTFS Junction, lets users launch the moved app
//! directly through its original path and monitors it for up to 15 seconds (process exit code +
//! Windows Application Event Log `Event ID 1000/1001`). If a crash is detected, the UI can
//! immediately surface a 1-click Atomic Rollback back to C:.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::win_api::extended_path::strip_extended_prefix;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WatchdogStatus {
    /// Application launched and ran stably through the watch window (or exited cleanly with code 0).
    Healthy,
    /// Application exited abruptly with a non-zero / NTSTATUS crash code or logged an Event 1000/1001 crash.
    CrashDetected,
    /// No launchable application `.exe` was found inside the relocated folder (e.g. data/cache folder).
    NoExecutableFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchdogReport {
    pub status: WatchdogStatus,
    pub exe_path: Option<String>,
    pub exit_code: Option<i32>,
    pub watched_ms: u64,
    pub event_log_excerpt: Option<String>,
    pub message_vi: String,
    pub message_en: String,
}

/// Finds the most likely primary application executable inside `folder` (up to 2 levels deep),
/// ignoring uninstallers, updaters, crash reporters, and redistributable installers.
pub fn discover_launchable_exe(folder: &Path) -> Option<PathBuf> {
    let clean = strip_extended_prefix(folder);
    if !clean.is_dir() {
        return None;
    }

    let folder_name_lower = clean
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let mut candidates: Vec<(i32, u64, PathBuf)> = Vec::new();
    collect_exe_candidates(&clean, 0, &folder_name_lower, &mut candidates);

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    candidates.into_iter().next().map(|(_, _, p)| p)
}

fn collect_exe_candidates(
    dir: &Path,
    depth: usize,
    folder_hint: &str,
    out: &mut Vec<(i32, u64, PathBuf)>,
) {
    if depth > 2 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() {
            let is_exe = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("exe"))
                .unwrap_or(false);
            if !is_exe {
                continue;
            }
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if is_ignored_helper_exe(&stem) {
                continue;
            }
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let mut score = if depth == 0 { 20 } else { 10 - (depth as i32 * 3) };
            if !folder_hint.is_empty() && (stem == folder_hint || stem.contains(folder_hint)) {
                score += 40;
            }
            out.push((score, size, p));
        } else if p.is_dir() && depth < 2 {
            collect_exe_candidates(&p, depth + 1, folder_hint, out);
        }
    }
}

fn is_ignored_helper_exe(stem: &str) -> bool {
    const BLOCKED_SUBSTRINGS: &[&str] = &[
        "unins",
        "uninstall",
        "update",
        "updater",
        "crashpad",
        "crashreport",
        "reporter",
        "setup",
        "install",
        "redist",
        "vcredist",
        "dxsetup",
        "helper",
        "elevat",
        "squirrel",
    ];
    BLOCKED_SUBSTRINGS.iter().any(|b| stem.contains(b))
}

/// Launches `exe_path` and monitors it for `watch_seconds` (clamped 1..=15s) to verify the
/// relocated application starts cleanly without crashing.
pub fn launch_and_watch_exe(exe_path: &Path, watch_seconds: u64) -> Result<WatchdogReport> {
    launch_and_watch_command(exe_path, &[], watch_seconds)
}

/// Launches `exe_path` with optional `args` and monitors exit code + Windows Event Log 1000/1001.
pub fn launch_and_watch_command(
    exe_path: &Path,
    args: &[&str],
    watch_seconds: u64,
) -> Result<WatchdogReport> {
    let clean = strip_extended_prefix(exe_path);
    if !clean.is_file() {
        return Err(DriveShiftError::NotFound(clean.to_string_lossy().into_owned()));
    }

    let watch_dur = Duration::from_secs(watch_seconds.clamp(1, 15));
    let exe_name = clean
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut cmd = Command::new(&clean);
    if !args.is_empty() {
        cmd.args(args);
    }
    if let Some(parent) = clean.parent() {
        cmd.current_dir(parent);
    }
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| DriveShiftError::io(&clean, e))?;

    let started = Instant::now();
    let mut early_exit_code: Option<i32> = None;

    while started.elapsed() < watch_dur {
        match child.try_wait() {
            Ok(Some(status)) => {
                early_exit_code = status.code();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(120)),
            Err(_) => break,
        }
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let event_excerpt = query_recent_crash_event(&exe_name);

    // Non-zero exit code (especially Windows NTSTATUS crash codes) OR Event ID 1000/1001 entry
    let crashed = matches!(early_exit_code, Some(code) if code != 0) || event_excerpt.is_some();

    if crashed {
        return Ok(WatchdogReport {
            status: WatchdogStatus::CrashDetected,
            exe_path: Some(clean.to_string_lossy().into_owned()),
            exit_code: early_exit_code,
            watched_ms: elapsed_ms,
            event_log_excerpt: event_excerpt,
            message_vi: format!(
                "Phát hiện bất thường khi mở {exe_name} (mã thoát {:?}). Khuyến nghị bấm Hoàn tác về ổ gốc.",
                early_exit_code
            ),
            message_en: format!(
                "Crash or abnormal exit detected for {exe_name} (exit code {:?}). One-click rollback recommended.",
                early_exit_code
            ),
        });
    }

    Ok(WatchdogReport {
        status: WatchdogStatus::Healthy,
        exe_path: Some(clean.to_string_lossy().into_owned()),
        exit_code: early_exit_code,
        watched_ms: elapsed_ms,
        event_log_excerpt: None,
        message_vi: format!(
            "{exe_name} khởi chạy và hoạt động ổn định qua bài kiểm tra {} giây.",
            watch_dur.as_secs()
        ),
        message_en: format!(
            "{exe_name} launched and ran stably through the {}s health check.",
            watch_dur.as_secs()
        ),
    })
}

/// Checks Windows Application Event Log for `Event ID 1000` (Application Error) or `1001` (WER)
/// mentioning `exe_name` within the last 30 seconds. Fails silently if `wevtutil` is unavailable.
#[cfg(windows)]
fn query_recent_crash_event(exe_name: &str) -> Option<String> {
    if exe_name.is_empty() {
        return None;
    }
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new("wevtutil")
        .args([
            "qe",
            "Application",
            "/q:*[System[(EventID=1000 or EventID=1001) and TimeCreated[timediff(@SystemTime) <= 30000]]]",
            "/c:5",
            "/rd:true",
            "/f:text",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let needle = exe_name.to_ascii_lowercase();
    if text.to_ascii_lowercase().contains(&needle) {
        let preview: String = text.lines().take(6).collect::<Vec<_>>().join(" | ");
        Some(preview)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn query_recent_crash_event(_exe_name: &str) -> Option<String> {
    None
}
