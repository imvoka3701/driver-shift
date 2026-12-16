//! Post-Move App Launch & Win32 Job-Object Process-Tree Crash Watchdog (`asInvoker`, Zero Admin).
//!
//! After relocating an application or game folder, launches the executable inside a **Win32 Job
//! Object** (`CreateJobObjectW` + `AssignProcessToJobObject`) so DriveShift monitors **the entire
//! descendant process tree** (catching crashes in Electron renderers/workers, Steam/Riot launcher
//! child binaries, and stub-spawned executables even when the launcher parent exits with code `0`).
//! Combines per-process kernel exit codes (`GetExitCodeProcess`) with Windows Application Event Log
//! (`Event ID 1000/1001`) checks across every process name observed in the Job Object.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::win_api::extended_path::strip_extended_prefix;
use crate::win_api::to_wide_null;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WatchdogStatus {
    /// Application and all spawned child processes ran stably (or exited cleanly with code 0).
    Healthy,
    /// Parent OR a spawned child process exited with a non-zero crash code or logged Event 1000/1001.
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
    #[serde(default)]
    pub tracked_process_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crashed_process_name: Option<String>,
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

/// Launches `exe_path` inside a Win32 Job Object and monitors its full process tree for
/// `watch_seconds` (clamped 1..=15s).
pub fn launch_and_watch_exe(exe_path: &Path, watch_seconds: u64) -> Result<WatchdogReport> {
    launch_and_watch_command(exe_path, &[], watch_seconds)
}

/// Launches `exe_path` with optional `args` inside a Win32 Job Object and monitors exit codes of
/// the parent + EVERY spawned descendant process, plus Windows Event Log `1000/1001`.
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

    #[cfg(windows)]
    {
        watch_with_job_object(&clean, &exe_name, args, watch_dur)
    }

    #[cfg(not(windows))]
    {
        let _ = (args, watch_dur);
        Ok(WatchdogReport {
            status: WatchdogStatus::Healthy,
            exe_path: Some(clean.to_string_lossy().into_owned()),
            exit_code: Some(0),
            watched_ms: 0,
            event_log_excerpt: None,
            tracked_process_count: 1,
            crashed_process_name: None,
            message_vi: format!("{exe_name} hoạt động ổn định."),
            message_en: format!("{exe_name} ran stably."),
        })
    }
}

#[cfg(windows)]
fn watch_with_job_object(
    clean: &Path,
    exe_name: &str,
    args: &[&str],
    watch_dur: Duration,
) -> Result<WatchdogReport> {
    use std::ffi::c_void;

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicProcessIdList,
        QueryInformationJobObject,
    };
    use windows::Win32::System::Threading::{
        CreateProcessW, GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, ResumeThread,
        CREATE_NO_WINDOW, CREATE_SUSPENDED, PROCESS_INFORMATION, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
    };

    const STILL_ACTIVE: u32 = 259;

    struct OwnedHandle(HANDLE);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    struct TrackedProcess {
        handle: OwnedHandle,
        name: String,
        exit_code: Option<u32>,
    }

    #[repr(C)]
    struct JobProcessIdListBuf {
        number_of_assigned_processes: u32,
        number_of_process_ids_in_list: u32,
        process_id_list: [usize; 64],
    }

    fn query_job_pids(job: HANDLE) -> Vec<u32> {
        let mut buf = JobProcessIdListBuf {
            number_of_assigned_processes: 0,
            number_of_process_ids_in_list: 0,
            process_id_list: [0; 64],
        };
        let mut ret_len = 0u32;
        let ok = unsafe {
            QueryInformationJobObject(
                job,
                JobObjectBasicProcessIdList,
                &mut buf as *mut _ as *mut c_void,
                std::mem::size_of::<JobProcessIdListBuf>() as u32,
                Some(&mut ret_len),
            )
        }
        .is_ok();
        if !ok {
            return Vec::new();
        }
        let count = (buf.number_of_process_ids_in_list as usize).min(buf.process_id_list.len());
        buf.process_id_list[..count]
            .iter()
            .map(|&pid| pid as u32)
            .collect()
    }

    fn query_proc_basename(handle: HANDLE, fallback: &str) -> String {
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        }
        .is_ok();
        if ok && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            Path::new(&full)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| fallback.to_string())
        } else {
            fallback.to_string()
        }
    }

    fn build_windows_cmdline(exe: &Path, args: &[&str]) -> String {
        let mut cmd = format!("\"{}\"", exe.to_string_lossy());
        for arg in args {
            cmd.push(' ');
            if arg.is_empty() || arg.contains([' ', '\t']) {
                if arg.starts_with('"') && arg.ends_with('"') {
                    cmd.push_str(arg);
                } else {
                    cmd.push('"');
                    cmd.push_str(arg);
                    cmd.push('"');
                }
            } else {
                cmd.push_str(arg);
            }
        }
        cmd
    }

    // 1. Create Job Object BEFORE spawning (without KILL_ON_JOB_CLOSE so healthy user apps keep running!)
    let job_handle = unsafe { CreateJobObjectW(None, None) }.ok().map(OwnedHandle);

    // 2. Spawn process SUSPENDED so AssignProcessToJobObject runs before instruction 0 (ZERO race!)
    let app_wide = to_wide_null(clean.as_os_str());
    let mut cmdline_wide = to_wide_null(build_windows_cmdline(clean, args));
    let cwd_wide = clean.parent().map(|p| to_wide_null(p.as_os_str()));
    let cwd_ptr = cwd_wide
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR::from_raw(v.as_ptr()));

    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    let is_console_helper = exe_name.eq_ignore_ascii_case("cmd.exe")
        || exe_name.eq_ignore_ascii_case("powershell.exe");
    let flags = if is_console_helper {
        CREATE_SUSPENDED | CREATE_NO_WINDOW
    } else {
        CREATE_SUSPENDED
    };

    unsafe {
        CreateProcessW(
            PCWSTR::from_raw(app_wide.as_ptr()),
            PWSTR::from_raw(cmdline_wide.as_mut_ptr()),
            None,
            None,
            false,
            flags,
            None,
            cwd_ptr,
            &si,
            &mut pi,
        )
    }
    .map_err(|e| DriveShiftError::Win32 {
        operation: format!("CreateProcessW({})", clean.display()),
        code: e.code().0 as u32,
        message: e.message(),
    })?;

    let root_pid = pi.dwProcessId;
    let root_proc = OwnedHandle(pi.hProcess);
    let root_thread = OwnedHandle(pi.hThread);

    // 3. Assign root process to Job Object BEFORE resuming its main thread!
    let job_assigned = if let Some(ref jh) = job_handle {
        unsafe { AssignProcessToJobObject(jh.0, root_proc.0) }.is_ok()
    } else {
        false
    };

    // 4. Resume main thread now that the entire future process tree is bound to the Job Object!
    unsafe {
        let _ = ResumeThread(root_thread.0);
    }
    drop(root_thread);

    let mut tracked: HashMap<u32, TrackedProcess> = HashMap::new();
    let mut observed_names: HashSet<String> = HashSet::new();
    observed_names.insert(exe_name.to_string());

    let root_name = query_proc_basename(root_proc.0, exe_name);
    observed_names.insert(root_name.clone());
    tracked.insert(
        root_pid,
        TrackedProcess {
            handle: root_proc,
            name: root_name,
            exit_code: None,
        },
    );

    let started = Instant::now();
    let mut crashed_code: Option<i32> = None;
    let mut crashed_name: Option<String> = None;

    while started.elapsed() < watch_dur {
        // 1. Discover every descendant process currently inside the Job Object
        let active_pids = if job_assigned {
            job_handle
                .as_ref()
                .map(|j| query_job_pids(j.0))
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        for pid in &active_pids {
            if !tracked.contains_key(pid) {
                if let Ok(h) =
                    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, *pid) }
                {
                    let name = query_proc_basename(h, &format!("pid-{pid}"));
                    observed_names.insert(name.clone());
                    tracked.insert(
                        *pid,
                        TrackedProcess {
                            handle: OwnedHandle(h),
                            name,
                            exit_code: None,
                        },
                    );
                }
            }
        }

        // 2. Poll EVERY tracked process handle (root + all children) so a child crashing AFTER
        //    its parent launcher exited with code 0 is STILL caught with its exact exit code!
        for proc in tracked.values_mut() {
            if proc.exit_code.is_some() {
                continue;
            }
            let mut code = STILL_ACTIVE;
            if unsafe { GetExitCodeProcess(proc.handle.0, &mut code) }.is_ok()
                && code != STILL_ACTIVE
            {
                proc.exit_code = Some(code);
                if code != 0 {
                    crashed_code = Some(code as i32);
                    crashed_name = Some(proc.name.clone());
                }
            }
        }

        if crashed_code.is_some() {
            break;
        }

        // 3. Exit watch loop early ONLY if ALL tracked processes have exited cleanly with 0
        //    AND no active descendant remains in the Job Object!
        let all_tracked_exited = !tracked.is_empty()
            && tracked.values().all(|p| p.exit_code.is_some());
        if all_tracked_exited && active_pids.is_empty() {
            break;
        }

        std::thread::sleep(Duration::from_millis(40));
    }

    // Final sweep on any tracked handles right at window close
    if crashed_code.is_none() {
        for proc in tracked.values_mut() {
            if proc.exit_code.is_none() {
                let mut code = STILL_ACTIVE;
                if unsafe { GetExitCodeProcess(proc.handle.0, &mut code) }.is_ok()
                    && code != STILL_ACTIVE
                {
                    proc.exit_code = Some(code);
                    if code != 0 {
                        crashed_code = Some(code as i32);
                        crashed_name = Some(proc.name.clone());
                    }
                }
            }
        }
    }

    let root_exit_code = tracked
        .get(&root_pid)
        .and_then(|p| p.exit_code)
        .map(|c| c as i32);
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let tracked_count = tracked.len().max(1);
    let names_vec: Vec<String> = observed_names.into_iter().collect();
    let event_excerpt = query_recent_crash_event_for_any(&names_vec);
    let final_exit = crashed_code.or(root_exit_code);
    let crashed = matches!(final_exit, Some(code) if code != 0) || event_excerpt.is_some();

    if crashed {
        let culprit = crashed_name
            .clone()
            .unwrap_or_else(|| exe_name.to_string());
        return Ok(WatchdogReport {
            status: WatchdogStatus::CrashDetected,
            exe_path: Some(clean.to_string_lossy().into_owned()),
            exit_code: final_exit,
            watched_ms: elapsed_ms,
            event_log_excerpt: event_excerpt,
            tracked_process_count: tracked_count,
            crashed_process_name: Some(culprit.clone()),
            message_vi: format!(
                "Phát hiện lỗi bất thường ở tiến trình {culprit} (mã thoát {:?}, theo dõi {tracked_count} tiến trình). Khuyến nghị bấm Hoàn tác.",
                final_exit
            ),
            message_en: format!(
                "Abnormal exit detected in process {culprit} (exit code {:?}, watched {tracked_count} process(es)). One-click rollback recommended.",
                final_exit
            ),
        });
    }

    Ok(WatchdogReport {
        status: WatchdogStatus::Healthy,
        exe_path: Some(clean.to_string_lossy().into_owned()),
        exit_code: final_exit,
        watched_ms: elapsed_ms,
        event_log_excerpt: None,
        tracked_process_count: tracked_count,
        crashed_process_name: None,
        message_vi: format!(
            "{exe_name} và cây tiến trình ({tracked_count} tiến trình) chạy ổn định qua bài kiểm tra {} giây.",
            watch_dur.as_secs()
        ),
        message_en: format!(
            "{exe_name} and process tree ({tracked_count} process(es)) ran stably through the {}s health check.",
            watch_dur.as_secs()
        ),
    })
}

/// Checks Windows Application Event Log for `Event ID 1000` (Application Error) or `1001` (WER)
/// mentioning any process name in `exe_names` within the last 30 seconds.
#[cfg(windows)]
fn query_recent_crash_event_for_any(exe_names: &[String]) -> Option<String> {
    if exe_names.is_empty() {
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
    let lower = text.to_ascii_lowercase();
    let matched = exe_names
        .iter()
        .any(|n| !n.is_empty() && lower.contains(&n.to_ascii_lowercase()));
    if matched {
        let preview: String = text.lines().take(6).collect::<Vec<_>>().join(" | ");
        Some(preview)
    } else {
        None
    }
}
