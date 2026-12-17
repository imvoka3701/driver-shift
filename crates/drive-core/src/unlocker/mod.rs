//! Phase 5.1: Pure-Rust Safe File & Folder Unlocker (`asInvoker`, Zero Kernel Driver, Zero BSOD).
//!
//! Replaces *IObit Unlocker* safely without loading risky `.sys` kernel handle-closing drivers:
//! - Combines Win32 Restart Manager (`RmStartSession`/`RmGetList`) with running executable subpath
//!   inspection to pinpoint every process holding a file or directory lock.
//! - Hard-blocks termination of critical Windows OS & kernel anti-cheat processes (`csrss.exe`,
//!   `lsass.exe`, `winlogon.exe`, `dwm.exe`, `MsMpEng.exe`, `vgc.exe`, etc.) even against forged IPC.
//! - Provides a dedicated safe `RestartExplorer` flow when `explorer.exe` holds a folder handle.
//! - Supports optional post-unlock `UnlockAndRecycle` (`FOF_ALLOWUNDO`, Anti-TOCTOU + Red-Block
//!   verified) and `UnlockAndRename` (strict single-segment filename validation).

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::models::{CloseOutcome, CloseResult};
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::extended_path::strip_extended_prefix;
use crate::win_api::file_identity::move_to_recycle_bin;
use crate::win_api::junction::is_junction;
use crate::win_api::locks::{
    close_locking_processes, find_locking_processes, find_locks_for_single_file,
};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};
use crate::xray::classify_xray_protection;

/// Critical Windows & security processes that MUST NEVER be force-terminated by DriveShift.
const CRITICAL_SYSTEM_PROCESSES: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "lsm.exe",
    "winlogon.exe",
    "dwm.exe",
    "svchost.exe",
    "msmpeng.exe",
    "mpdefendercoreservice.exe",
    "securityhealthservice.exe",
    "vgc.exe",
    "vgtray.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "ctfmon.exe",
    "driveshift-app.exe",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepLockProcess {
    pub pid: u32,
    pub name: String,
    pub executable_path: Option<String>,
    pub locked_file: Option<String>,
    pub is_critical_system: bool,
    pub is_explorer: bool,
    pub can_terminate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockInspectionReport {
    pub target_path: String,
    pub is_dir: bool,
    pub is_protected_path: bool,
    pub protection_reason: Option<String>,
    pub locking_processes: Vec<DeepLockProcess>,
    pub has_explorer_lock: bool,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UnlockActionMode {
    GracefulClose,
    ForceTerminate,
    RestartExplorer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UnlockFollowup {
    UnlockOnly,
    UnlockAndRecycle,
    UnlockAndRename { new_name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockRequest {
    pub target_path: String,
    pub pids: Vec<u32>,
    pub mode: UnlockActionMode,
    pub followup: UnlockFollowup,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockResult {
    pub target_path: String,
    pub close_results: Vec<CloseResult>,
    pub blocked_critical_pids: Vec<u32>,
    pub explorer_restarted: bool,
    pub remaining_locks: usize,
    pub followup_applied: bool,
    pub followup_message_vi: String,
    pub followup_message_en: String,
}

/// Returns `true` if the executable name belongs to a critical Windows OS or security process.
pub fn is_critical_process_name(name_or_exe: &str) -> bool {
    let base = Path::new(name_or_exe)
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| name_or_exe.to_ascii_lowercase());
    CRITICAL_SYSTEM_PROCESSES.contains(&base.as_str())
}

/// Inspects all processes locking `target_path` (single file or directory tree), tagging
/// critical system processes (non-terminable) and File Explorer (`explorer.exe`).
pub fn inspect_file_locks_deep(target_path: &Path) -> Result<LockInspectionReport> {
    let started = Instant::now();
    let clean = strip_extended_prefix(target_path);
    if let Err(v) = validate_path_security(&clean) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    if !clean.exists() {
        return Err(DriveShiftError::NotFound(
            clean.to_string_lossy().into_owned(),
        ));
    }

    let is_dir = clean.is_dir();
    let protection_reason = classify_xray_protection(&clean, is_dir, false, false);
    let raw_locks = if is_dir {
        find_locking_processes(&clean)?
    } else {
        find_locks_for_single_file(&clean)?
    };

    let mut deep: Vec<DeepLockProcess> = raw_locks
        .into_iter()
        .map(|p| {
            let exe_or_name = p.executable_path.as_deref().unwrap_or(&p.name);
            let is_crit = p.pid <= 4
                || p.pid == std::process::id()
                || is_critical_process_name(&p.name)
                || is_critical_process_name(exe_or_name);
            let is_exp = Path::new(exe_or_name)
                .file_name()
                .map(|n| n.to_string_lossy().eq_ignore_ascii_case("explorer.exe"))
                .unwrap_or(false)
                || p.name.eq_ignore_ascii_case("explorer.exe");

            DeepLockProcess {
                pid: p.pid,
                name: p.name,
                executable_path: p.executable_path,
                locked_file: p.locked_file,
                is_critical_system: is_crit,
                is_explorer: is_exp,
                can_terminate: !is_crit && !is_exp,
            }
        })
        .collect();

    deep.sort_by(|a, b| {
        a.is_critical_system
            .cmp(&b.is_critical_system)
            .then_with(|| a.name.cmp(&b.name))
    });

    let has_explorer_lock = deep.iter().any(|p| p.is_explorer);

    Ok(LockInspectionReport {
        target_path: clean.to_string_lossy().into_owned(),
        is_dir,
        is_protected_path: protection_reason.is_some(),
        protection_reason,
        locking_processes: deep,
        has_explorer_lock,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Executes a verified unlock operation with critical-process Red-Block protection and
/// optional safe Recycle Bin / Rename follow-up.
pub fn execute_file_unlock(req: &UnlockRequest) -> Result<UnlockResult> {
    let clean = strip_extended_prefix(Path::new(req.target_path.trim()));
    if let Err(v) = validate_path_security(&clean) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    if !clean.exists() {
        return Err(DriveShiftError::NotFound(
            clean.to_string_lossy().into_owned(),
        ));
    }

    // Re-inspect live locks to verify PIDs against critical-system Red-Block Shield
    let live = inspect_file_locks_deep(&clean)?;
    let mut safe_pids = Vec::new();
    let mut blocked_critical_pids = Vec::new();
    let mut explorer_pids = Vec::new();

    for &pid in &req.pids {
        if pid <= 4 || pid == std::process::id() {
            blocked_critical_pids.push(pid);
            continue;
        }
        if let Some(info) = live.locking_processes.iter().find(|p| p.pid == pid) {
            if info.is_critical_system {
                blocked_critical_pids.push(pid);
            } else if info.is_explorer {
                explorer_pids.push(pid);
            } else {
                safe_pids.push(pid);
            }
        } else {
            // PID not in live list: still verify image name before touching it
            if let Some(img) = query_pid_image_name(pid) {
                if is_critical_process_name(&img) {
                    blocked_critical_pids.push(pid);
                    continue;
                }
                if Path::new(&img)
                    .file_name()
                    .map(|n| n.to_string_lossy().eq_ignore_ascii_case("explorer.exe"))
                    .unwrap_or(false)
                {
                    explorer_pids.push(pid);
                    continue;
                }
            }
            safe_pids.push(pid);
        }
    }

    let mut close_results = Vec::new();
    for &bpid in &blocked_critical_pids {
        close_results.push(CloseResult {
            pid: bpid,
            outcome: CloseOutcome::AccessDenied,
            message: "Tiến trình hệ thống lõi Windows — khóa cứng không cho phép chấm dứt.".into(),
        });
    }

    let mut explorer_restarted = false;
    match req.mode {
        UnlockActionMode::GracefulClose => {
            if !safe_pids.is_empty() {
                close_results.extend(close_locking_processes(&safe_pids, false, 3500));
            }
        }
        UnlockActionMode::ForceTerminate => {
            if !safe_pids.is_empty() {
                close_results.extend(close_locking_processes(&safe_pids, true, 1500));
            }
        }
        UnlockActionMode::RestartExplorer => {
            if !explorer_pids.is_empty() {
                close_results.extend(close_locking_processes(&explorer_pids, true, 1500));
                std::thread::sleep(Duration::from_millis(350));
                let _ = Command::new(r"C:\Windows\explorer.exe").spawn();
                explorer_restarted = true;
            }
        }
    }

    // Brief settle pause for OS handle table release
    std::thread::sleep(Duration::from_millis(200));
    let remaining_locks = inspect_file_locks_deep(&clean)
        .map(|r| r.locking_processes.len())
        .unwrap_or(0);

    let (followup_applied, followup_message_vi, followup_message_en) =
        apply_unlock_followup(&clean, &req.followup, remaining_locks)?;

    Ok(UnlockResult {
        target_path: clean.to_string_lossy().into_owned(),
        close_results,
        blocked_critical_pids,
        explorer_restarted,
        remaining_locks,
        followup_applied,
        followup_message_vi,
        followup_message_en,
    })
}

fn apply_unlock_followup(
    clean: &Path,
    followup: &UnlockFollowup,
    remaining_locks: usize,
) -> Result<(bool, String, String)> {
    match followup {
        UnlockFollowup::UnlockOnly => {
            if remaining_locks == 0 {
                Ok((
                    true,
                    "Đã giải phóng toàn bộ khóa tệp thành công.".into(),
                    "All file locks released cleanly.".into(),
                ))
            } else {
                Ok((
                    false,
                    format!("Vẫn còn {remaining_locks} tiến trình đang giữ khóa — cân nhắc Đóng cưỡng bức."),
                    format!("{remaining_locks} process(es) still holding locks — consider Force Close."),
                ))
            }
        }
        UnlockFollowup::UnlockAndRecycle => {
            if let Some(reason) = classify_xray_protection(clean, clean.is_dir(), false, false) {
                return Err(DriveShiftError::Blocked {
                    code: "PROTECTED_PATH".into(),
                    reason,
                });
            }
            if is_junction(clean)
                || !matches!(inspect_reparse_point(clean), Ok(ReparseKind::None))
            {
                return Err(DriveShiftError::Blocked {
                    code: "REPARSE_BLOCKED".into(),
                    reason: "Không cho phép xóa liên kết NTFS Junction qua File Unlocker.".into(),
                });
            }
            verify_handle_path_unchanged(clean, clean, false)?;
            move_to_recycle_bin(clean)?;
            Ok((
                true,
                "Đã mở khóa và chuyển an toàn vào Thùng rác Windows.".into(),
                "Unlocked and moved safely to Windows Recycle Bin.".into(),
            ))
        }
        UnlockFollowup::UnlockAndRename { new_name } => {
            let trimmed = new_name.trim();
            if trimmed.is_empty()
                || trimmed.contains('\\')
                || trimmed.contains('/')
                || trimmed.contains(':')
                || trimmed == "."
                || trimmed == ".."
            {
                return Err(DriveShiftError::Blocked {
                    code: "INVALID_RENAME_NAME".into(),
                    reason: "Tên mới không được chứa ký tự đường dẫn (\\ / :) hoặc rỗng.".into(),
                });
            }
            let Some(parent) = clean.parent() else {
                return Err(DriveShiftError::Blocked {
                    code: "PROTECTED_ROOT".into(),
                    reason: "Không thể đổi tên ổ đĩa gốc.".into(),
                });
            };
            let dest = parent.join(trimmed);
            if let Err(v) = validate_path_security(&dest) {
                return Err(DriveShiftError::Blocked {
                    code: v.code().into(),
                    reason: v.message_vi().into(),
                });
            }
            if dest.exists() {
                return Err(DriveShiftError::TargetExists { path: dest });
            }
            verify_handle_path_unchanged(clean, clean, false)?;
            std::fs::rename(clean, &dest).map_err(|e| DriveShiftError::io(clean, e))?;
            Ok((
                true,
                format!("Đã mở khóa và đổi tên thành '{trimmed}'."),
                format!("Unlocked and renamed to '{trimmed}'."),
            ))
        }
    }
}

fn query_pid_image_name(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut len)
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(h);
    }
    if ok && len > 0 {
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    } else {
        None
    }
}
