//! Phase 2: 1-Click Smart RAM Working-Set Trimmer (Pure Rust + Win32 `K32EmptyWorkingSet`).
//!
//! Safety invariants:
//! - Strictly skips OS critical processes (`System`, `csrss.exe`, `lsass.exe`, `dwm.exe`,
//!   `svchost.exe`, `services.exe`), audio (`audiodg.exe`), GPU drivers, self processes,
//!   and the currently focused foreground window's PID so active games/editors NEVER stutter.
//! - Reports REAL `GlobalMemoryStatusEx` deltas (never fabricated numbers).

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::unlocker::is_critical_process_name;

const RAM_TRIM_PROTECTED_PROCESSES: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "audiodg.exe",
    "rtkauduservice64.exe",
    "nvdisplay.container.exe",
    "amdrsserv.exe",
    "explorer.exe",
    "driveshift-app.exe",
    "driveshift-watchdog.exe",
    "driveshift-cli.exe",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RamTrimReport {
    pub ram_used_before_bytes: u64,
    pub ram_used_after_bytes: u64,
    pub ram_total_bytes: u64,
    pub reclaimed_bytes: u64,
    pub trimmed_processes: usize,
    pub skipped_protected: usize,
    pub duration_ms: u64,
    pub message_vi: String,
    pub message_en: String,
}

/// Returns `true` if `pid`/`name` MUST NOT have its working set trimmed.
pub fn is_ram_trim_protected_process(pid: u32, name: &str, foreground_pid: u32) -> bool {
    if pid <= 4 || pid == std::process::id() || (foreground_pid > 4 && pid == foreground_pid) {
        return true;
    }
    if is_critical_process_name(name) {
        return true;
    }
    let lower = name.trim().to_ascii_lowercase();
    RAM_TRIM_PROTECTED_PROCESSES.contains(&lower.as_str())
}

#[cfg(windows)]
fn read_memory_used_and_total() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut ms) }.is_ok() {
        let total = ms.ullTotalPhys;
        let used = total.saturating_sub(ms.ullAvailPhys);
        (used, total)
    } else {
        (0, 0)
    }
}

#[cfg(windows)]
fn foreground_window_pid() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return 0;
    }
    let mut pid: u32 = 0;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

/// Performs a safe, zero-crash working-set trim across eligible background user processes.
pub fn trim_ram_smart() -> Result<RamTrimReport> {
    let t0 = Instant::now();

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        };

        let (used_before, total) = read_memory_used_and_total();
        let fg_pid = foreground_window_pid();
        let mut trimmed_processes = 0usize;
        let mut skipped_protected = 0usize;

        if let Ok(snap) = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if unsafe { Process32FirstW(snap, &mut pe) }.is_ok() {
                loop {
                    let pid = pe.th32ProcessID;
                    let nul = pe
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(pe.szExeFile.len());
                    let name = String::from_utf16_lossy(&pe.szExeFile[..nul]);

                    if is_ram_trim_protected_process(pid, &name, fg_pid) {
                        skipped_protected += 1;
                    } else if let Ok(handle) = unsafe {
                        OpenProcess(
                            PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                            false,
                            pid,
                        )
                    } {
                        if unsafe { K32EmptyWorkingSet(handle) }.as_bool() {
                            trimmed_processes += 1;
                        }
                        let _ = unsafe { CloseHandle(handle) };
                    }

                    if unsafe { Process32NextW(snap, &mut pe) }.is_err() {
                        break;
                    }
                }
            }
            let _ = unsafe { CloseHandle(snap) };
        }

        // Brief pause so Windows memory manager settles standby list accounting
        std::thread::sleep(std::time::Duration::from_millis(80));
        let (used_after, _) = read_memory_used_and_total();
        let reclaimed_bytes = used_before.saturating_sub(used_after);
        let reclaimed_mb = reclaimed_bytes as f64 / (1024.0 * 1024.0);
        let duration_ms = t0.elapsed().as_millis() as u64;

        let message_vi = if reclaimed_mb >= 1.0 {
            format!(
                "Đã giải phóng {:.0} MB RAM từ {} tiến trình nền (bỏ qua {} tiến trình hệ thống).",
                reclaimed_mb, trimmed_processes, skipped_protected
            )
        } else {
            format!(
                "RAM đã tối ưu gọn gàng (đã rà {} tiến trình nền trong {} ms).",
                trimmed_processes, duration_ms
            )
        };
        let message_en = if reclaimed_mb >= 1.0 {
            format!(
                "Reclaimed {:.0} MB RAM across {} background processes ({} protected skipped).",
                reclaimed_mb, trimmed_processes, skipped_protected
            )
        } else {
            format!(
                "RAM is already well-balanced (trimmed {} background processes in {} ms).",
                trimmed_processes, duration_ms
            )
        };

        Ok(RamTrimReport {
            ram_used_before_bytes: used_before,
            ram_used_after_bytes: used_after,
            ram_total_bytes: total,
            reclaimed_bytes,
            trimmed_processes,
            skipped_protected,
            duration_ms,
            message_vi,
            message_en,
        })
    }

    #[cfg(not(windows))]
    {
        Ok(RamTrimReport {
            ram_used_before_bytes: 0,
            ram_used_after_bytes: 0,
            ram_total_bytes: 0,
            reclaimed_bytes: 0,
            trimmed_processes: 0,
            skipped_protected: 0,
            duration_ms: t0.elapsed().as_millis() as u64,
            message_vi: "Chỉ hỗ trợ trên Windows.".into(),
            message_en: "Windows-only feature.".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_process_guard_blocks_critical_self_and_foreground() {
        assert!(is_ram_trim_protected_process(4, "System", 0));
        assert!(is_ram_trim_protected_process(1200, "dwm.exe", 0));
        assert!(is_ram_trim_protected_process(1201, "audiodg.exe", 0));
        assert!(is_ram_trim_protected_process(1202, "driveshift-app.exe", 0));
        assert!(is_ram_trim_protected_process(1203, "driveshift-watchdog.exe", 0));
        assert!(is_ram_trim_protected_process(9999, "game.exe", 9999));
        assert!(!is_ram_trim_protected_process(8888, "notepad.exe", 9999));
    }

    #[test]
    fn trim_ram_smart_runs_safely_without_error() {
        let rep = trim_ram_smart().expect("trim_ram_smart must succeed");
        assert!(rep.ram_total_bytes > 0);
        assert!(rep.skipped_protected > 0);
    }
}
