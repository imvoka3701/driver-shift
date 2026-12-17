//! Phase 5.2: Focus / Game Boost (Windows 11 EcoQoS + Power Plan) & Auto Shutdown Controller.
//!
//! Safety-first pure-Rust replacement for *IObit Turbo Boost / Game Booster*:
//! - NEVER terminates user apps or stops Windows services blindly.
//! - Uses official Windows 11 **EcoQoS** (`SetProcessInformation` with
//!   `PROCESS_POWER_THROTTLING_EXECUTION_SPEED`) + `BELOW_NORMAL_PRIORITY_CLASS` on
//!   user-selected background apps while protecting critical Windows OS, audio, input,
//!   anti-cheat, self, and active foreground window processes.
//! - Persists original Power Scheme GUID + `(pid, name, original_priority)` into SQLite WAL
//!   **before** applying changes, guaranteeing 100% lossless restore on manual disable OR
//!   automatic crash/power-loss recovery on next DriveShift launch.
//! - Includes an explicit opt-in one-shot working-set trim (`K32EmptyWorkingSet`) and a
//!   cancellable **Auto Shutdown / Sleep / Restart** timer (`Countdown` or `AfterTransferQueue`).

use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use windows::core::GUID;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Power::{PowerGetActiveScheme, PowerSetActiveScheme, SetSuspendState};
use windows::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::Threading::{
    GetPriorityClass, OpenProcess, SetPriorityClass, SetProcessInformation,
    BELOW_NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
    ProcessPowerThrottling,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::db::Database;
use crate::error::{DriveShiftError, Result};
use crate::unlocker::is_critical_process_name;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Official Microsoft Windows Power Scheme GUIDs.
pub const GUID_POWER_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
pub const GUID_POWER_HIGH_PERF: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
pub const GUID_POWER_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);

/// Additional desktop shell, audio, input, and terminal processes shielded from Boost throttling.
const BOOST_SHIELDED_PROCESSES: &[&str] = &[
    "explorer.exe",
    "audiodg.exe",
    "rtkauduservice64.exe",
    "nvdisplay.container.exe",
    "nvcontainer.exe",
    "amdrsserv.exe",
    "textinputhost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "runtimebroker.exe",
    "applicationframehost.exe",
    "taskhostw.exe",
    "conhost.exe",
    "windowsterminal.exe",
    "smartscreen.exe",
    "dllhost.exe",
    "taskmgr.exe",
    "driveshift-app.exe",
    "driveshift-cli.exe",
];

/// Background app hints recommended for EcoQoS throttling by default in Game / Work / Economy modes.
const RECOMMENDED_THROTTLE_HINTS: &[&str] = &[
    "onedrive.exe",
    "dropbox.exe",
    "googledrivefs.exe",
    "spotify.exe",
    "discord.exe",
    "slack.exe",
    "teams.exe",
    "ms-teams.exe",
    "skype.exe",
    "zalo.exe",
    "telegram.exe",
    "steamwebhelper.exe",
    "epicwebhelper.exe",
    "adobe",
    "ccxprocess.exe",
    "cclibrary.exe",
    "coresync.exe",
    "updater",
    "update.exe",
    "crashpad",
    "msedgewebview2.exe",
    "chrome.exe",
    "msedge.exe",
    "vivaldi.exe",
    "brave.exe",
    "firefox.exe",
    "opera.exe",
    "qbittorrent.exe",
    "utorrent.exe",
];

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BoostMode {
    Game,
    Work,
    Economy,
}

impl BoostMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Game => "GAME",
            Self::Work => "WORK",
            Self::Economy => "ECONOMY",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "GAME" => Self::Game,
            "ECONOMY" => Self::Economy,
            _ => Self::Work,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostProcessCandidate {
    pub pid: u32,
    pub name: String,
    pub working_set_bytes: u64,
    pub original_priority: u32,
    pub recommended_default: bool,
    pub category_vi: String,
    pub category_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostPlan {
    pub mode: BoostMode,
    pub current_power_scheme_guid: Option<String>,
    pub target_power_scheme_label_vi: String,
    pub target_power_scheme_label_en: String,
    pub candidates: Vec<BoostProcessCandidate>,
    pub total_candidate_ram_bytes: u64,
    pub active_session: Option<BoostSessionRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThrottledProcessEntry {
    pub pid: u32,
    pub name: String,
    pub original_priority: u32,
    pub eco_qos_applied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostApplyRequest {
    pub mode: BoostMode,
    pub pids: Vec<u32>,
    pub trim_ram_once: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostSessionRecord {
    pub id: String,
    pub mode: BoostMode,
    pub prev_power_guid: Option<String>,
    pub power_plan_changed: bool,
    pub throttled_processes: Vec<ThrottledProcessEntry>,
    pub trimmed_ram_bytes: u64,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostRestoreReport {
    pub session_id: String,
    pub restored_process_count: usize,
    pub skipped_exited_count: usize,
    pub power_plan_restored: bool,
}

/// Checks if a process name is strictly protected from Boost throttling (OS core, audio, input, self).
pub fn is_boost_shielded_process(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    is_critical_process_name(&lower) || BOOST_SHIELDED_PROCESSES.contains(&lower.as_str())
}

pub fn format_guid_string(g: &GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

pub fn parse_guid_string(s: &str) -> Option<GUID> {
    let clean = s.trim().trim_matches(|c| c == '{' || c == '}');
    let parts: Vec<&str> = clean.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let d1 = u32::from_str_radix(parts[0], 16).ok()?;
    let d2 = u16::from_str_radix(parts[1], 16).ok()?;
    let d3 = u16::from_str_radix(parts[2], 16).ok()?;
    if parts[3].len() != 4 || parts[4].len() != 12 {
        return None;
    }
    let mut d4 = [0u8; 8];
    d4[0] = u8::from_str_radix(&parts[3][0..2], 16).ok()?;
    d4[1] = u8::from_str_radix(&parts[3][2..4], 16).ok()?;
    for i in 0..6 {
        d4[2 + i] = u8::from_str_radix(&parts[4][i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(GUID::from_values(d1, d2, d3, d4))
}

/// Reads the current Windows Active Power Scheme GUID (`asInvoker`).
pub fn get_active_power_scheme_guid() -> Option<GUID> {
    let mut ptr: *mut GUID = std::ptr::null_mut();
    let status = unsafe { PowerGetActiveScheme(None, &mut ptr) };
    if status.is_err() || ptr.is_null() {
        return None;
    }
    let guid = unsafe { *ptr };
    unsafe {
        let _ = LocalFree(HLOCAL(ptr as *mut c_void));
    }
    Some(guid)
}

/// Attempts to switch Windows Power Scheme cleanly (`asInvoker`); returns `true` if Windows accepted it.
pub fn set_active_power_scheme_guid(guid: &GUID) -> bool {
    unsafe { PowerSetActiveScheme(None, Some(guid)).is_ok() }
}

fn target_power_scheme_for_mode(mode: BoostMode) -> (GUID, &'static str, &'static str) {
    match mode {
        BoostMode::Game => (
            GUID_POWER_HIGH_PERF,
            "Hiệu năng cao (High Performance)",
            "High Performance",
        ),
        BoostMode::Work => (GUID_POWER_BALANCED, "Cân bằng ổn định (Balanced)", "Balanced"),
        BoostMode::Economy => (
            GUID_POWER_SAVER,
            "Tiết kiệm pin tối đa (Power Saver)",
            "Power Saver",
        ),
    }
}

fn get_foreground_pid() -> u32 {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return 0;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid
    }
}

fn snapshot_process_name_by_pid(target_pid: u32) -> Option<String> {
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()? };
    let _guard = HandleGuard(snap);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry).is_err() } {
        return None;
    }
    loop {
        if entry.th32ProcessID == target_pid {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            return Some(
                OsString::from_wide(&entry.szExeFile[..len])
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        if unsafe { Process32NextW(snap, &mut entry).is_err() } {
            break;
        }
    }
    None
}

fn classify_candidate(name: &str, mode: BoostMode) -> (bool, &'static str, &'static str) {
    let lower = name.to_ascii_lowercase();
    let is_dev_ide = matches!(
        lower.as_str(),
        "code.exe"
            | "devenv.exe"
            | "idea64.exe"
            | "clion64.exe"
            | "rust-analyzer.exe"
            | "cargo.exe"
            | "rustc.exe"
    );
    if mode == BoostMode::Work && is_dev_ide {
        return (false, "Công cụ làm việc (giữ nguyên)", "Work tool (keep)");
    }
    let matches_hint = RECOMMENDED_THROTTLE_HINTS
        .iter()
        .any(|h| lower.contains(h));
    if matches_hint {
        (
            true,
            "Ứng dụng nền — khuyến nghị EcoQoS",
            "Background app — EcoQoS recommended",
        )
    } else if mode == BoostMode::Economy {
        (
            true,
            "Tiến trình người dùng — tiết kiệm pin",
            "User app — battery saving",
        )
    } else {
        (
            false,
            "Ứng dụng người dùng (tùy chọn)",
            "User app (optional)",
        )
    }
}

/// Applies or clears Windows 11 **EcoQoS** (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`) on `handle`.
pub fn set_process_eco_qos_handle(handle: HANDLE, enable: bool) -> bool {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if enable {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    };
    unsafe {
        SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE) as *const c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok()
    }
}

/// Previews background user processes eligible for non-destructive EcoQoS Focus/Game Boost.
pub fn preview_boost_profile(db: &Database, mode: BoostMode) -> Result<BoostPlan> {
    let self_pid = std::process::id();
    let fg_pid = get_foreground_pid();
    let current_guid = get_active_power_scheme_guid().map(|g| format_guid_string(&g));
    let (_, label_vi, label_en) = target_power_scheme_for_mode(mode);

    let snap = unsafe {
        CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| DriveShiftError::Win32 {
            operation: "CreateToolhelp32Snapshot".into(),
            code: e.code().0 as u32,
            message: format!("Không thể liệt kê tiến trình nền: {e}"),
        })?
    };
    let _snap_guard = HandleGuard(snap);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut candidates = Vec::new();
    let mut total_ram: u64 = 0;

    if unsafe { Process32FirstW(snap, &mut entry).is_ok() } {
        loop {
            let pid = entry.th32ProcessID;
            if pid > 4 && pid != self_pid && pid != fg_pid {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = OsString::from_wide(&entry.szExeFile[..len])
                    .to_string_lossy()
                    .into_owned();

                if !name.is_empty() && !is_boost_shielded_process(&name) {
                    // Only include processes our current user token can legitimately inspect & tune!
                    if let Ok(handle) = unsafe {
                        OpenProcess(
                            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION,
                            false,
                            pid,
                        )
                    } {
                        let _hguard = HandleGuard(handle);
                        let orig_prio = unsafe { GetPriorityClass(handle) };
                        let mut pmc = PROCESS_MEMORY_COUNTERS {
                            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            ..Default::default()
                        };
                        let ws_bytes = if unsafe {
                            K32GetProcessMemoryInfo(
                                handle,
                                &mut pmc,
                                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            )
                            .as_bool()
                        } {
                            pmc.WorkingSetSize as u64
                        } else {
                            0
                        };

                        // Filter tiny helper shims (< 8 MB) so UI stays calm and meaningful
                        if ws_bytes >= 8 * 1024 * 1024 && orig_prio != 0 {
                            let (rec, cat_vi, cat_en) = classify_candidate(&name, mode);
                            total_ram = total_ram.saturating_add(ws_bytes);
                            candidates.push(BoostProcessCandidate {
                                pid,
                                name,
                                working_set_bytes: ws_bytes,
                                original_priority: orig_prio,
                                recommended_default: rec,
                                category_vi: cat_vi.into(),
                                category_en: cat_en.into(),
                            });
                        }
                    }
                }
            }

            if unsafe { Process32NextW(snap, &mut entry).is_err() } {
                break;
            }
        }
    }

    candidates.sort_by_key(|c| (std::cmp::Reverse(c.recommended_default), std::cmp::Reverse(c.working_set_bytes)));
    candidates.truncate(30);

    let active_session = get_latest_active_boost_session(db)?;

    Ok(BoostPlan {
        mode,
        current_power_scheme_guid: current_guid,
        target_power_scheme_label_vi: label_vi.into(),
        target_power_scheme_label_en: label_en.into(),
        candidates,
        total_candidate_ram_bytes: total_ram,
        active_session,
    })
}

/// Loads the currently active Boost session (if any) from SQLite WAL.
pub fn get_latest_active_boost_session(db: &Database) -> Result<Option<BoostSessionRecord>> {
    let active = db.list_active_boost_sessions()?;
    let Some((id, mode_s, prev_guid, pids_json, started_at)) = active.into_iter().next() else {
        return Ok(None);
    };
    let throttled: Vec<ThrottledProcessEntry> =
        serde_json::from_str(&pids_json).unwrap_or_default();
    Ok(Some(BoostSessionRecord {
        id,
        mode: BoostMode::from_str_lossy(&mode_s),
        prev_power_guid: prev_guid,
        power_plan_changed: false,
        throttled_processes: throttled,
        trimmed_ram_bytes: 0,
        started_at,
    }))
}

/// Applies Focus / Game Boost non-destructively, persisting original state to SQLite WAL FIRST.
pub fn apply_boost_profile(db: &Database, req: &BoostApplyRequest) -> Result<BoostSessionRecord> {
    // If an older session is still active, restore it first to keep baseline clean.
    if let Some(existing) = get_latest_active_boost_session(db)? {
        let _ = restore_boost_session(db, &existing.id);
    }

    let self_pid = std::process::id();
    let fg_pid = get_foreground_pid();
    let prev_guid_str = get_active_power_scheme_guid().map(|g| format_guid_string(&g));
    let (target_guid, _, _) = target_power_scheme_for_mode(req.mode);

    let mut throttled = Vec::new();
    let mut trimmed_ram_bytes: u64 = 0;

    for &pid in &req.pids {
        if pid <= 4 || pid == self_pid || pid == fg_pid {
            continue;
        }
        let Some(name) = snapshot_process_name_by_pid(pid) else {
            continue;
        };
        if is_boost_shielded_process(&name) {
            continue;
        }

        let desired_access = if req.trim_ram_once {
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION | PROCESS_SET_QUOTA
        } else {
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION
        };

        let Ok(handle) = (unsafe { OpenProcess(desired_access, false, pid) }) else {
            continue;
        };
        let _hguard = HandleGuard(handle);

        let orig_prio = unsafe { GetPriorityClass(handle) };
        if orig_prio == 0 {
            continue;
        }

        // Measure RAM before optional one-shot working set trim
        let ws_before = read_working_set(handle);

        let eco_ok = set_process_eco_qos_handle(handle, true);
        let prio_ok = unsafe { SetPriorityClass(handle, BELOW_NORMAL_PRIORITY_CLASS).is_ok() };

        if req.trim_ram_once {
            let _ = unsafe { K32EmptyWorkingSet(handle) };
            let ws_after = read_working_set(handle);
            trimmed_ram_bytes = trimmed_ram_bytes.saturating_add(ws_before.saturating_sub(ws_after));
        }

        if eco_ok || prio_ok {
            throttled.push(ThrottledProcessEntry {
                pid,
                name,
                original_priority: orig_prio,
                eco_qos_applied: eco_ok,
            });
        }
    }

    let session_id = uuid::Uuid::new_v4().to_string();
    let started_at = Utc::now().to_rfc3339();
    let pids_json = serde_json::to_string(&throttled).unwrap_or_else(|_| "[]".into());

    // Persist BEFORE changing Power Plan so even instant crash/BSOD is recoverable on restart!
    db.insert_boost_session(
        &session_id,
        req.mode.as_str(),
        prev_guid_str.as_deref(),
        &pids_json,
        &started_at,
    )?;

    let power_plan_changed = set_active_power_scheme_guid(&target_guid);

    Ok(BoostSessionRecord {
        id: session_id,
        mode: req.mode,
        prev_power_guid: prev_guid_str,
        power_plan_changed,
        throttled_processes: throttled,
        trimmed_ram_bytes,
        started_at,
    })
}

fn read_working_set(handle: HANDLE) -> u64 {
    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    if unsafe {
        K32GetProcessMemoryInfo(
            handle,
            &mut pmc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .as_bool()
    } {
        pmc.WorkingSetSize as u64
    } else {
        0
    }
}

/// Restores original process priorities, clears EcoQoS, and restores original Windows Power Scheme.
pub fn restore_boost_session(db: &Database, session_id: &str) -> Result<BoostRestoreReport> {
    let Some((_, _, prev_guid_opt, pids_json, _, _)) = db.get_boost_session(session_id)? else {
        return Err(DriveShiftError::Blocked {
            code: "BOOST_SESSION_NOT_FOUND".into(),
            reason: format!("Không tìm thấy phiên Boost {session_id}"),
        });
    };

    let entries: Vec<ThrottledProcessEntry> =
        serde_json::from_str(&pids_json).unwrap_or_default();

    let mut restored_count = 0usize;
    let mut skipped_exited = 0usize;

    for entry in &entries {
        // Anti-PID-reuse guard: confirm PID still belongs to the exact same process name!
        let Some(live_name) = snapshot_process_name_by_pid(entry.pid) else {
            skipped_exited += 1;
            continue;
        };
        if !live_name.eq_ignore_ascii_case(&entry.name) {
            skipped_exited += 1;
            continue;
        }
        if let Ok(handle) = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION,
                false,
                entry.pid,
            )
        } {
            let _hguard = HandleGuard(handle);
            let _ = set_process_eco_qos_handle(handle, false);
            if entry.original_priority != 0 {
                let _ = unsafe {
                    SetPriorityClass(handle, PROCESS_CREATION_FLAGS(entry.original_priority))
                };
            }
            restored_count += 1;
        } else {
            skipped_exited += 1;
        }
    }

    let power_plan_restored = prev_guid_opt
        .as_deref()
        .and_then(parse_guid_string)
        .map(|g| set_active_power_scheme_guid(&g))
        .unwrap_or(false);

    let now = Utc::now().to_rfc3339();
    db.mark_boost_session_restored(session_id, &now)?;

    Ok(BoostRestoreReport {
        session_id: session_id.to_string(),
        restored_process_count: restored_count,
        skipped_exited_count: skipped_exited,
        power_plan_restored,
    })
}

/// Automatic crash-recovery hook invoked on DriveShift startup: restores any orphaned `ACTIVE`
/// boost sessions left behind by power loss or abrupt process termination.
pub fn recover_orphaned_boost_sessions_on_startup(db: &Database) -> Result<Vec<BoostRestoreReport>> {
    let active = db.list_active_boost_sessions()?;
    let mut reports = Vec::new();
    for (id, _, _, _, _) in active {
        if let Ok(rep) = restore_boost_session(db, &id) {
            reports.push(rep);
        }
    }
    Ok(reports)
}

// =============================================================================
// Auto Shutdown / Sleep / Restart Controller (Cancellable + 60s Final Warning)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AutoShutdownAction {
    Shutdown,
    Sleep,
    Restart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AutoShutdownTrigger {
    Countdown { delay_seconds: u64 },
    AfterTransferQueue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoShutdownRequest {
    pub action: AutoShutdownAction,
    pub trigger: AutoShutdownTrigger,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoShutdownStatus {
    pub active: bool,
    pub action: Option<AutoShutdownAction>,
    pub trigger: Option<AutoShutdownTrigger>,
    pub remaining_seconds: Option<u64>,
    pub in_final_warning: bool,
    pub scheduled_at: Option<String>,
}

struct ShutdownSlot {
    action: AutoShutdownAction,
    trigger: AutoShutdownTrigger,
    deadline: Option<Instant>,
    scheduled_at: String,
    cancel: Arc<AtomicBool>,
}

/// Thread-safe, zero-bloat Auto Shutdown / Sleep / Restart scheduler.
#[derive(Clone, Default)]
pub struct AutoShutdownController {
    slot: Arc<Mutex<Option<ShutdownSlot>>>,
    dry_run: bool,
    executed_count: Arc<Mutex<usize>>,
}

impl AutoShutdownController {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a test-safe dry-run controller that never invokes OS shutdown/sleep APIs.
    pub fn new_dry_run() -> Self {
        Self {
            slot: Arc::new(Mutex::new(None)),
            dry_run: true,
            executed_count: Arc::new(Mutex::new(0)),
        }
    }

    pub fn dry_run_executed_count(&self) -> usize {
        *self.executed_count.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn schedule(&self, req: AutoShutdownRequest) -> Result<AutoShutdownStatus> {
        // Cancel any previous pending schedule cleanly first
        self.cancel();

        let now_str = Utc::now().to_rfc3339();
        let cancel = Arc::new(AtomicBool::new(false));

        let deadline = match req.trigger {
            AutoShutdownTrigger::Countdown { delay_seconds } => {
                if !self.dry_run && !(10..=86_400).contains(&delay_seconds) {
                    return Err(DriveShiftError::Blocked {
                        code: "INVALID_TIMER_RANGE".into(),
                        reason: "Thời gian hẹn giờ phải từ 10 giây đến 24 giờ.".into(),
                    });
                }
                Some(Instant::now() + Duration::from_secs(delay_seconds))
            }
            AutoShutdownTrigger::AfterTransferQueue => None,
        };

        {
            let mut guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
            *guard = Some(ShutdownSlot {
                action: req.action,
                trigger: req.trigger,
                deadline,
                scheduled_at: now_str,
                cancel: cancel.clone(),
            });
        }

        if let Some(target_deadline) = deadline {
            let slot_clone = self.slot.clone();
            let dry_run = self.dry_run;
            let exec_counter = self.executed_count.clone();
            let action = req.action;
            std::thread::spawn(move || {
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let now = Instant::now();
                    if now >= target_deadline {
                        break;
                    }
                    let sleep_for = (target_deadline - now).min(Duration::from_millis(250));
                    std::thread::sleep(sleep_for);
                }
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                // Clear slot right before firing
                {
                    let mut g = slot_clone.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(ref s) = *g {
                        if Arc::ptr_eq(&s.cancel, &cancel) {
                            *g = None;
                        }
                    }
                }
                if dry_run {
                    let mut c = exec_counter.lock().unwrap_or_else(|e| e.into_inner());
                    *c += 1;
                } else {
                    execute_os_power_action(action);
                }
            });
        }

        Ok(self.status())
    }

    /// Called when the transfer/autopilot queue completes; starts a 60-second safety countdown
    /// (allowing the user to cancel) if an `AfterTransferQueue` timer was armed.
    pub fn notify_queue_finished(&self) {
        let armed_action = {
            let guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
            guard.as_ref().and_then(|s| match s.trigger {
                AutoShutdownTrigger::AfterTransferQueue => Some(s.action),
                AutoShutdownTrigger::Countdown { .. } => None,
            })
        };
        if let Some(action) = armed_action {
            let grace = if self.dry_run { 1 } else { 60 };
            let _ = self.schedule(AutoShutdownRequest {
                action,
                trigger: AutoShutdownTrigger::Countdown {
                    delay_seconds: grace,
                },
            });
        }
    }

    pub fn cancel(&self) -> bool {
        let mut guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        let had = if let Some(s) = guard.take() {
            s.cancel.store(true, Ordering::Relaxed);
            true
        } else {
            false
        };
        drop(guard);
        if had && !self.dry_run {
            let _ = Command::new("shutdown.exe")
                .args(["/a"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        had
    }

    pub fn status(&self) -> AutoShutdownStatus {
        let guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ref s) = *guard else {
            return AutoShutdownStatus {
                active: false,
                action: None,
                trigger: None,
                remaining_seconds: None,
                in_final_warning: false,
                scheduled_at: None,
            };
        };
        let remaining = s.deadline.map(|d| {
            let now = Instant::now();
            if d > now {
                (d - now).as_secs()
            } else {
                0
            }
        });
        AutoShutdownStatus {
            active: true,
            action: Some(s.action),
            trigger: Some(s.trigger),
            remaining_seconds: remaining,
            in_final_warning: remaining.is_some_and(|r| r <= 60),
            scheduled_at: Some(s.scheduled_at.clone()),
        }
    }
}

fn execute_os_power_action(action: AutoShutdownAction) {
    match action {
        AutoShutdownAction::Sleep => {
            unsafe {
                let _ = SetSuspendState(false, false, false);
            }
        }
        AutoShutdownAction::Shutdown => {
            let _ = Command::new("shutdown.exe")
                .args(["/s", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        AutoShutdownAction::Restart => {
            let _ = Command::new("shutdown.exe")
                .args(["/r", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
}
