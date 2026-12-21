//! Phase 5.4: On-Demand Live System Monitor (0% idle CPU), 1-Click EcoQoS Process Throttler,
//! and Pure-Rust `$I*` Recycle Bin Recent Inspector & 1-Click Restorer.
//!
//! Design:
//! - Live metrics (`GetSystemTimes`, `GlobalMemoryStatusEx`, `CreateToolhelp32Snapshot`,
//!   `K32GetProcessMemoryInfo`) run STRICTLY on demand when requested by the UI (zero
//!   background threads, 0% CPU when the user is not viewing the System Health tab).
//! - Pure-Rust Windows 10/11 `$I*` Recycle Bin binary parser supports both Format v1 (fixed
//!   260 UTF-16 chars) and Format v2 (variable-length UTF-16 path) with safe 1-click restore.

pub mod ram_trim;
pub use ram_trim::{trim_ram_smart, RamTrimReport};

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::models::DriveKind;
use crate::security::validate_path_security;
use crate::unlocker::is_critical_process_name;
use crate::win_api::drives::list_drives;

/// Shielded desktop shell / audio / GPU / self processes that must never be EcoQoS-throttled.
const MONITOR_SHIELDED_PROCESSES: &[&str] = &[
    "explorer.exe",
    "audiodg.exe",
    "rtkauduservice64.exe",
    "nvdisplay.container.exe",
    "amdrsserv.exe",
    "textinputhost.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "runtimebroker.exe",
    "taskmgr.exe",
    "driveshift-app.exe",
    "driveshift-cli.exe",
];

static PREV_CPU_TIMES: Mutex<Option<(u64, u64, u64)>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveProcessInfo {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub memory_bytes: u64,
    pub is_protected: bool,
    pub can_ecoqos: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDriveUsage {
    pub letter: String,
    pub label: String,
    pub drive_kind: DriveKind,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSystemSnapshot {
    pub cpu_percent: f32,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub ram_percent: f32,
    pub uptime_secs: u64,
    pub process_count: usize,
    pub top_processes: Vec<LiveProcessInfo>,
    pub drives: Vec<LiveDriveUsage>,
    pub sampled_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EcoQosToggleResult {
    pub pid: u32,
    pub process_name: String,
    pub ecoqos_enabled: bool,
    pub message_vi: String,
    pub message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycledItemSummary {
    pub id: String,
    pub drive_letter: String,
    pub i_file_path: String,
    pub r_file_path: String,
    pub original_path: String,
    pub display_name: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub deleted_at: String,
    pub can_restore: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycledRestoreResult {
    pub original_path: String,
    pub restored: bool,
    pub message_vi: String,
    pub message_en: String,
}

/// Checks if a process is protected from EcoQoS throttling (OS critical, shell, audio, self).
pub fn is_ecoqos_protected_process(pid: u32, name: &str) -> bool {
    if pid <= 4 || pid == std::process::id() {
        return true;
    }
    if is_critical_process_name(name) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    MONITOR_SHIELDED_PROCESSES.iter().any(|&p| p == lower)
}

/// Samples real-time CPU%, RAM, drive usage, uptime, and Top 15 memory-consuming processes
/// on demand (zero persistent background polling threads).
pub fn sample_live_system_metrics() -> Result<LiveSystemSnapshot> {
    let cpu_percent = sample_cpu_percent();
    let (ram_used_bytes, ram_total_bytes, ram_percent) = sample_memory_status();
    let uptime_secs = sample_uptime_secs();
    let (process_count, top_processes) = sample_top_processes(15);

    let drives = list_drives()
        .unwrap_or_default()
        .into_iter()
        .map(|d| {
            let used = d.total_bytes.saturating_sub(d.free_bytes);
            let pct = if d.total_bytes > 0 {
                ((used as f64 / d.total_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32
            } else {
                0.0
            };
            LiveDriveUsage {
                letter: format!("{}:", d.letter),
                label: d.label,
                drive_kind: d.drive_kind,
                total_bytes: d.total_bytes,
                free_bytes: d.free_bytes,
                used_bytes: used,
                used_percent: (pct * 10.0).round() / 10.0,
            }
        })
        .collect();

    Ok(LiveSystemSnapshot {
        cpu_percent: (cpu_percent * 10.0).round() / 10.0,
        ram_used_bytes,
        ram_total_bytes,
        ram_percent: (ram_percent * 10.0).round() / 10.0,
        uptime_secs,
        process_count,
        top_processes,
        drives,
        sampled_at: Utc::now().to_rfc3339(),
    })
}

#[cfg(windows)]
fn read_system_times() -> Option<(u64, u64, u64)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;

    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;

    let to_u64 = |ft: FILETIME| ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    Some((to_u64(idle), to_u64(kernel), to_u64(user)))
}

#[cfg(windows)]
fn sample_cpu_percent() -> f32 {
    let mut guard = PREV_CPU_TIMES.lock().unwrap_or_else(|e| e.into_inner());
    let prev = match *guard {
        Some(p) => p,
        None => {
            let Some(first) = read_system_times() else {
                return 0.0;
            };
            std::thread::sleep(std::time::Duration::from_millis(60));
            first
        }
    };

    let Some(curr) = read_system_times() else {
        return 0.0;
    };
    *guard = Some(curr);

    let idle_delta = curr.0.saturating_sub(prev.0);
    let kernel_delta = curr.1.saturating_sub(prev.1);
    let user_delta = curr.2.saturating_sub(prev.2);
    let total_delta = kernel_delta.saturating_add(user_delta);
    if total_delta == 0 {
        return 0.0;
    }
    let busy = total_delta.saturating_sub(idle_delta);
    ((busy as f64 / total_delta as f64) * 100.0).clamp(0.0, 100.0) as f32
}

#[cfg(not(windows))]
fn sample_cpu_percent() -> f32 {
    0.0
}

#[cfg(windows)]
fn sample_memory_status() -> (u64, u64, f32) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() {
        let total = mem.ullTotalPhys;
        let used = total.saturating_sub(mem.ullAvailPhys);
        let pct = if total > 0 {
            ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            mem.dwMemoryLoad as f32
        };
        (used, total, pct)
    } else {
        (0, 0, 0.0)
    }
}

#[cfg(not(windows))]
fn sample_memory_status() -> (u64, u64, f32) {
    (0, 0, 0.0)
}

#[cfg(windows)]
fn sample_uptime_secs() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount64;
    unsafe { GetTickCount64() / 1000 }
}

#[cfg(not(windows))]
fn sample_uptime_secs() -> u64 {
    0
}

#[cfg(windows)]
fn sample_top_processes(limit: usize) -> (usize, Vec<LiveProcessInfo>) {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return (0, Vec::new());
    };
    if snap == INVALID_HANDLE_VALUE {
        return (0, Vec::new());
    }

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut total_count = 0usize;
    let mut items = Vec::with_capacity(64);

    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            total_count += 1;
            let pid = entry.th32ProcessID;
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);

            if pid > 4 {
                if let Ok(handle) =
                    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
                {
                    let mut pmc = PROCESS_MEMORY_COUNTERS {
                        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                        ..Default::default()
                    };
                    let mem_bytes = if unsafe {
                        K32GetProcessMemoryInfo(
                            handle,
                            &mut pmc,
                            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                        )
                    }
                    .as_bool()
                    {
                        pmc.WorkingSetSize as u64
                    } else {
                        0
                    };

                    let mut path_buf = vec![0u16; 512];
                    let mut path_len = path_buf.len() as u32;
                    let exe_path = if unsafe {
                        QueryFullProcessImageNameW(
                            handle,
                            PROCESS_NAME_WIN32,
                            PWSTR(path_buf.as_mut_ptr()),
                            &mut path_len,
                        )
                    }
                    .is_ok()
                        && path_len > 0
                    {
                        Some(String::from_utf16_lossy(&path_buf[..path_len as usize]))
                    } else {
                        None
                    };

                    unsafe {
                        let _ = CloseHandle(handle);
                    }

                    if mem_bytes > 0 {
                        let is_protected = is_ecoqos_protected_process(pid, &name);
                        items.push(LiveProcessInfo {
                            pid,
                            name,
                            exe_path,
                            memory_bytes: mem_bytes,
                            is_protected,
                            can_ecoqos: !is_protected,
                        });
                    }
                }
            }

            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }

    unsafe {
        let _ = CloseHandle(snap);
    }

    items.sort_by_key(|a| std::cmp::Reverse(a.memory_bytes));
    items.truncate(limit);
    (total_count, items)
}

#[cfg(not(windows))]
fn sample_top_processes(_limit: usize) -> (usize, Vec<LiveProcessInfo>) {
    (0, Vec::new())
}

/// Applies or removes Windows 11 EcoQoS (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`) +
/// `BELOW_NORMAL_PRIORITY_CLASS` for a non-critical user process.
#[cfg(windows)]
pub fn throttle_process_ecoqos(pid: u32, enable: bool) -> Result<EcoQosToggleResult> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, SetPriorityClass, SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, ProcessPowerThrottling,
    };

    if pid <= 4 || pid == std::process::id() {
        return Err(DriveShiftError::Blocked {
            code: "ECOQOS_PROTECTED_PROCESS".into(),
            reason: "Không được hạ mức ưu tiên tiến trình nhân Windows hoặc chính DriveShift."
                .into(),
        });
    }

    // Look up process name to enforce critical-process shield
    let mut process_name = format!("PID {pid}");
    if let Ok(snap) = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
            loop {
                if entry.th32ProcessID == pid {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    process_name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    break;
                }
                if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                    break;
                }
            }
        }
        unsafe {
            let _ = CloseHandle(snap);
        }
    }

    if is_ecoqos_protected_process(pid, &process_name) {
        return Err(DriveShiftError::Blocked {
            code: "ECOQOS_PROTECTED_PROCESS".into(),
            reason: format!(
                "Tiến trình '{process_name}' thuộc nhóm hệ thống/âm thanh/giao diện được bảo vệ tuyệt đối."
            ),
        });
    }

    let handle = unsafe {
        OpenProcess(
            PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        )
    }
    .map_err(|e| DriveShiftError::Win32 {
        operation: format!("OpenProcess(PID {pid})"),
        code: e.code().0 as u32,
        message: "Không có quyền điều chỉnh tiến trình này (có thể đang chạy dưới quyền Quản trị viên hoặc đã thoát)."
            .into(),
    })?;

    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if enable {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    };
    let _ = unsafe {
        SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast::<c_void>(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    };
    let prio = if enable {
        BELOW_NORMAL_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    let prio_res = unsafe { SetPriorityClass(handle, prio) };
    unsafe {
        let _ = CloseHandle(handle);
    }

    prio_res.map_err(|e| DriveShiftError::Win32 {
        operation: format!("SetPriorityClass(PID {pid})"),
        code: e.code().0 as u32,
        message: "Không thể áp dụng chế độ EcoQoS cho tiến trình này.".into(),
    })?;

    Ok(EcoQosToggleResult {
        pid,
        process_name: process_name.clone(),
        ecoqos_enabled: enable,
        message_vi: if enable {
            format!("Đã bật EcoQoS tiết kiệm CPU/pin cho '{process_name}' (PID {pid}).")
        } else {
            format!("Đã khôi phục ưu tiên bình thường cho '{process_name}' (PID {pid}).")
        },
        message_en: if enable {
            format!("Enabled EcoQoS efficiency mode for '{process_name}' (PID {pid}).")
        } else {
            format!("Restored normal priority for '{process_name}' (PID {pid}).")
        },
    })
}

#[cfg(not(windows))]
pub fn throttle_process_ecoqos(pid: u32, enable: bool) -> Result<EcoQosToggleResult> {
    Ok(EcoQosToggleResult {
        pid,
        process_name: format!("PID {pid}"),
        ecoqos_enabled: enable,
        message_vi: "OK".into(),
        message_en: "OK".into(),
    })
}

// =============================================================================
// Pure-Rust `$I*` Recycle Bin Binary Parser & Safe 1-Click Restorer
// =============================================================================

/// Parsed metadata from a Windows Recycle Bin `$I*` binary file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRecycleMetadata {
    pub format_version: u64,
    pub original_size: u64,
    pub deleted_at_rfc3339: String,
    pub original_path: String,
}

/// Parses a Windows Vista/7/8 (`version = 1`) or Windows 10/11 (`version = 2`) Recycle Bin
/// `$I*` binary metadata payload in pure Rust.
pub fn parse_recycle_i_bytes(bytes: &[u8]) -> Result<ParsedRecycleMetadata> {
    if bytes.len() < 28 {
        return Err(DriveShiftError::Other(
            "Tệp metadata Thùng rác ($I) quá ngắn hoặc không hợp lệ.".into(),
        ));
    }

    let version = u64::from_le_bytes(bytes[0..8].try_into().unwrap_or([0u8; 8]));
    let original_size = u64::from_le_bytes(bytes[8..16].try_into().unwrap_or([0u8; 8]));
    let filetime = u64::from_le_bytes(bytes[16..24].try_into().unwrap_or([0u8; 8]));
    let deleted_at_rfc3339 = filetime_to_rfc3339(filetime);

    let utf16_slice: &[u8] = match version {
        1 => {
            // Vista / Win7 / Win8: fixed 260 UTF-16LE chars starting at byte 24
            let end = bytes.len().min(24 + 520);
            &bytes[24..end]
        }
        2 => {
            // Windows 10 / 11: u32 char count at [24..28], UTF-16LE chars starting at 28
            let char_len =
                u32::from_le_bytes(bytes[24..28].try_into().unwrap_or([0u8; 4])) as usize;
            let byte_len = char_len.saturating_mul(2);
            let end = bytes.len().min(28usize.saturating_add(byte_len));
            &bytes[28..end]
        }
        other => {
            return Err(DriveShiftError::Other(format!(
                "Phiên bản tệp metadata Thùng rác ($I) không được hỗ trợ: {other}."
            )));
        }
    };

    let mut units = Vec::with_capacity(utf16_slice.len() / 2);
    for pair in utf16_slice.as_chunks::<2>().0 {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            break;
        }
        units.push(u);
    }

    let original_path = String::from_utf16_lossy(&units).trim().to_string();
    if original_path.is_empty() {
        return Err(DriveShiftError::Other(
            "Không đọc được đường dẫn gốc từ tệp metadata Thùng rác ($I).".into(),
        ));
    }

    Ok(ParsedRecycleMetadata {
        format_version: version,
        original_size,
        deleted_at_rfc3339,
        original_path,
    })
}

fn filetime_to_rfc3339(filetime: u64) -> String {
    // Windows FILETIME epoch = 1601-01-01; Unix epoch = 1970-01-01 (diff = 11644473600 secs)
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    if filetime < EPOCH_DIFF_100NS {
        return Utc::now().to_rfc3339();
    }
    let unix_100ns = filetime - EPOCH_DIFF_100NS;
    let secs = (unix_100ns / 10_000_000) as i64;
    let nanos = ((unix_100ns % 10_000_000) * 100) as u32;
    DateTime::<Utc>::from_timestamp(secs, nanos)
        .unwrap_or_else(Utc::now)
        .to_rfc3339()
}

/// Lists the most recently deleted items in the current user's Windows Recycle Bin across
/// all mounted drives (`limit` defaults to 40, sorted newest-first).
pub fn list_recycle_bin_recent(limit: usize) -> Result<Vec<RecycledItemSummary>> {
    let Some(sid_str) = current_user_sid_string() else {
        return Ok(Vec::new());
    };
    let drives = list_drives().unwrap_or_default();
    let mut items = Vec::new();

    for d in drives {
        let bin_dir = PathBuf::from(format!(r"{}:\$Recycle.Bin\{sid_str}", d.letter));
        let Ok(rd) = std::fs::read_dir(&bin_dir) else {
            continue;
        };

        for entry in rd.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if !fname.starts_with("$I") && !fname.starts_with("$i") {
                continue;
            }
            let i_path = entry.path();
            let r_name = format!("$R{}", &fname[2..]);
            let r_path = bin_dir.join(&r_name);
            let Ok(r_meta) = std::fs::symlink_metadata(&r_path) else {
                continue;
            };

            let Ok(raw) = std::fs::read(&i_path) else {
                continue;
            };
            let Ok(parsed) = parse_recycle_i_bytes(&raw) else {
                continue;
            };

            let display_name = Path::new(&parsed.original_path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| parsed.original_path.clone());

            let dest_exists = std::fs::symlink_metadata(&parsed.original_path).is_ok();
            items.push(RecycledItemSummary {
                id: format!("{}:{}", d.letter, fname),
                drive_letter: format!("{}:", d.letter),
                i_file_path: i_path.to_string_lossy().to_string(),
                r_file_path: r_path.to_string_lossy().to_string(),
                original_path: parsed.original_path,
                display_name,
                size_bytes: if parsed.original_size > 0 {
                    parsed.original_size
                } else {
                    r_meta.len()
                },
                is_dir: r_meta.is_dir(),
                deleted_at: parsed.deleted_at_rfc3339,
                can_restore: !dest_exists,
            });
        }
    }

    items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
    items.truncate(limit.clamp(1, 200));
    Ok(items)
}

/// Restores a deleted item from the current user's Recycle Bin (`$I*` + `$R*` pair)
/// back to its original path without overwriting any existing file/folder.
pub fn restore_recycled_item(i_file_path: &str) -> Result<RecycledRestoreResult> {
    let i_path = PathBuf::from(i_file_path);
    if let Err(v) = validate_path_security(&i_path) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }

    let Some(sid_str) = current_user_sid_string() else {
        return Err(DriveShiftError::Other(
            "Không xác định được SID tài khoản hiện tại.".into(),
        ));
    };

    let norm_lower = i_path.to_string_lossy().to_ascii_lowercase();
    let expected_marker = format!(r"\$recycle.bin\{}\$i", sid_str.to_ascii_lowercase());
    if !norm_lower.contains(&expected_marker) {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_RECYCLE_ITEM".into(),
            reason: "Đường dẫn không nằm trong Thùng rác của người dùng hiện tại.".into(),
        });
    }

    let raw = std::fs::read(&i_path).map_err(|e| DriveShiftError::io(&i_path, e))?;
    let parsed = parse_recycle_i_bytes(&raw)?;
    let orig_path = PathBuf::from(&parsed.original_path);
    if let Err(v) = validate_path_security(&orig_path) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }

    if std::fs::symlink_metadata(&orig_path).is_ok() {
        return Err(DriveShiftError::Blocked {
            code: "RESTORE_TARGET_EXISTS".into(),
            reason: format!(
                "Vị trí gốc '{}' đã có tệp/thư mục trùng tên. Hãy đổi tên mục hiện có trước khi khôi phục để tránh ghi đè.",
                orig_path.display()
            ),
        });
    }

    let fname = i_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if fname.len() < 3 {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_RECYCLE_ITEM".into(),
            reason: "Tên tệp metadata Thùng rác không hợp lệ.".into(),
        });
    }
    let r_path = i_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("$R{}", &fname[2..]));

    if std::fs::symlink_metadata(&r_path).is_err() {
        return Err(DriveShiftError::NotFound(format!(
            "Không tìm thấy dữ liệu gốc tương ứng trong Thùng rác ({}).",
            r_path.display()
        )));
    }

    if let Some(parent) = orig_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
    }
    std::fs::rename(&r_path, &orig_path).map_err(|e| DriveShiftError::io(&orig_path, e))?;
    let _ = std::fs::remove_file(&i_path);

    Ok(RecycledRestoreResult {
        original_path: parsed.original_path.clone(),
        restored: true,
        message_vi: format!("Đã khôi phục thành công về '{}'.", parsed.original_path),
        message_en: format!("Restored successfully to '{}'.", parsed.original_path),
    })
}

#[cfg(windows)]
fn current_user_sid_string() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;

    let mut ret_len = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut ret_len) };
    let mut sid_buf = vec![0u8; ret_len.max(64) as usize];
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(sid_buf.as_mut_ptr().cast()),
            sid_buf.len() as u32,
            &mut ret_len,
        )
    };
    unsafe {
        let _ = CloseHandle(token);
    }
    ok.ok()?;

    let user_sid = unsafe { (*(sid_buf.as_ptr() as *const TOKEN_USER)).User.Sid };
    let mut sid_w = PWSTR::null();
    unsafe { ConvertSidToStringSidW(user_sid, &mut sid_w) }.ok()?;
    let out = unsafe {
        let mut len = 0usize;
        while len < 256 && *sid_w.0.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(sid_w.0, len));
        let _ = LocalFree(HLOCAL(sid_w.0.cast()));
        s
    };
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(not(windows))]
fn current_user_sid_string() -> Option<String> {
    None
}
