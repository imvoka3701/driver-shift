use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, BOOL, ERROR_MORE_DATA, ERROR_SUCCESS, HWND, LPARAM, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::RestartManager::{
    RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
    RM_PROCESS_INFO,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};

use crate::error::Result;
use crate::models::{CloseOutcome, CloseResult, LockingProcess};
use crate::win_api::extended_path::{is_same_or_subpath, strip_extended_prefix};
use crate::win_api::to_wide_null;

const MAX_RM_FILES: usize = 256;
const HIGH_RISK_EXTENSIONS: &[&str] = &[
    "db", "db-wal", "db-shm", "sqlite", "sqlite3", "ldb", "lock", "lck", "exe", "dll", "log",
    "vhdx", "vhd", "pst", "ost", "pak", "bin",
];

/// Finds processes locking files or executing binaries inside `root_path`.
///
/// Combines:
/// 1. Running process executable path check (finds apps launched from inside `root_path`).
/// 2. Targeted Windows Restart Manager query on high-risk files (avoids passing raw directories
///    or registering tens of thousands of harmless files).
pub fn find_locking_processes(root_path: &Path) -> Result<Vec<LockingProcess>> {
    let clean_root = strip_extended_prefix(root_path);
    let mut found: HashMap<u32, LockingProcess> = HashMap::new();
    let self_pid = std::process::id();

    // 1. Running processes whose executable lives inside root_path
    for proc_info in enumerate_running_processes() {
        if proc_info.pid == self_pid || proc_info.pid <= 4 {
            continue;
        }
        if let Some(ref exe) = proc_info.executable_path {
            if is_same_or_subpath(&clean_root, Path::new(exe)) {
                found.insert(proc_info.pid, proc_info);
            }
        }
    }

    // 2. Targeted Restart Manager check on candidate files
    let candidates = collect_rm_candidate_files(&clean_root, MAX_RM_FILES);
    if !candidates.is_empty() {
        if let Ok(rm_procs) = query_restart_manager(&candidates) {
            for mut p in rm_procs {
                if p.pid == self_pid || p.pid <= 4 {
                    continue;
                }
                if p.executable_path.is_none() {
                    p.executable_path = query_process_image_path(p.pid);
                }
                found.entry(p.pid).or_insert(p);
            }
        }
    }

    let mut list: Vec<LockingProcess> = found.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.pid.cmp(&b.pid)));
    Ok(list)
}

/// Instant Restart Manager lookup for a single specific locked file (e.g., after `ERROR_SHARING_VIOLATION`).
pub fn find_locks_for_single_file(file_path: &Path) -> Result<Vec<LockingProcess>> {
    let clean = strip_extended_prefix(file_path);
    let self_pid = std::process::id();
    let mut procs = query_restart_manager(&[clean])?;
    procs.retain(|p| p.pid != self_pid && p.pid > 4);
    for p in &mut procs {
        if p.executable_path.is_none() {
            p.executable_path = query_process_image_path(p.pid);
        }
        p.locked_file = Some(file_path.to_string_lossy().to_string());
    }
    Ok(procs)
}

/// Attempts to close locking processes gracefully via `WM_CLOSE`, waits up to `grace_timeout_ms`,
/// and reports `StillRunning` if an app minimized to tray (Zalo/Telegram) or is a console app (`node.exe`),
/// unless `force == true` in which case `TerminateProcess` is used after user confirmation.
pub fn close_locking_processes(
    pids: &[u32],
    force: bool,
    grace_timeout_ms: u64,
) -> Vec<CloseResult> {
    let self_pid = std::process::id();
    let mut results = Vec::with_capacity(pids.len());

    for &pid in pids {
        if pid == self_pid || pid <= 4 {
            results.push(CloseResult {
                pid,
                outcome: CloseOutcome::AccessDenied,
                message: "Không được phép đóng tiến trình hệ thống hoặc chính DriveShift".into(),
            });
            continue;
        }

        // Send WM_CLOSE to all top-level windows owned by this PID
        let sent_count = post_wm_close_to_pid(pid);

        // Open process handle to wait for exit
        let wait_handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) };
        let handle = match wait_handle {
            Ok(h) => h,
            Err(_) => {
                // Process may have already exited or access denied
                if query_process_image_path(pid).is_none() {
                    results.push(CloseResult {
                        pid,
                        outcome: CloseOutcome::ClosedGracefully,
                        message: "Tiến trình đã thoát".into(),
                    });
                } else {
                    results.push(CloseResult {
                        pid,
                        outcome: CloseOutcome::AccessDenied,
                        message: "Không đủ quyền thao tác với tiến trình này (có thể đang chạy quyền Admin)".into(),
                    });
                }
                continue;
            }
        };

        let wait_ms = if sent_count > 0 {
            grace_timeout_ms.min(10_000) as u32
        } else {
            // No top-level window (e.g. console app node.exe / background worker)
            100
        };
        let wait_res = unsafe { WaitForSingleObject(handle, wait_ms) };
        unsafe {
            let _ = CloseHandle(handle);
        }

        if wait_res == WAIT_OBJECT_0 {
            results.push(CloseResult {
                pid,
                outcome: CloseOutcome::ClosedGracefully,
                message: "Đã đóng ứng dụng an toàn".into(),
            });
            continue;
        }

        if !force {
            let msg = if sent_count > 0 {
                "Ứng dụng vẫn đang chạy (có thể đã thu nhỏ xuống khay hệ thống). Hãy thoát hoàn toàn từ khay hệ thống hoặc chọn đóng cưỡng bức."
            } else {
                "Tiến trình nền/console không có cửa sổ để đóng mềm. Hãy dừng tác vụ hoặc chọn đóng cưỡng bức."
            };
            results.push(CloseResult {
                pid,
                outcome: CloseOutcome::StillRunning,
                message: msg.into(),
            });
            continue;
        }

        // Forced termination after explicit user confirmation
        match unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) } {
            Ok(term_h) => {
                let term_ok = unsafe { TerminateProcess(term_h, 1) }.is_ok();
                if term_ok {
                    let _ = unsafe { WaitForSingleObject(term_h, 3000) };
                }
                unsafe {
                    let _ = CloseHandle(term_h);
                }
                if term_ok {
                    results.push(CloseResult {
                        pid,
                        outcome: CloseOutcome::Terminated,
                        message: "Đã đóng cưỡng bức tiến trình theo xác nhận của người dùng".into(),
                    });
                } else {
                    results.push(CloseResult {
                        pid,
                        outcome: CloseOutcome::Failed,
                        message: "Không thể kết thúc tiến trình".into(),
                    });
                }
            }
            Err(_) => {
                results.push(CloseResult {
                    pid,
                    outcome: CloseOutcome::AccessDenied,
                    message: "Không đủ quyền kết thúc tiến trình (cần đóng thủ công)".into(),
                });
            }
        }
    }

    results
}

fn collect_rm_candidate_files(root: &Path, limit: usize) -> Vec<PathBuf> {
    use std::collections::VecDeque;

    if root.is_file() {
        return vec![root.to_path_buf()];
    }
    if !root.is_dir() {
        return Vec::new();
    }

    let mut high_priority = Vec::new();
    let mut fallback = Vec::new();
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0));

    // Bounded BFS (max depth 4, max 2,500 entries visited) keeps lock detection < 150ms
    // even on 60,000-file folders like Python venv or Gradle caches!
    let mut visited = 0usize;
    const MAX_VISITED: usize = 2_500;
    const MAX_DEPTH: usize = 4;

    while let Some((dir, depth)) = queue.pop_front() {
        if high_priority.len() >= limit || visited >= MAX_VISITED {
            break;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_VISITED {
                break;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                if depth < MAX_DEPTH {
                    queue.push_back((path, depth + 1));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let is_high = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|ext| HIGH_RISK_EXTENSIONS.iter().any(|h| h.eq_ignore_ascii_case(ext)))
                .unwrap_or(false);

            if is_high {
                high_priority.push(path);
                if high_priority.len() >= limit {
                    break;
                }
            } else if fallback.len() < 48 {
                fallback.push(path);
            }
        }
    }

    if high_priority.is_empty() {
        fallback
    } else {
        high_priority
    }
}

fn query_restart_manager(files: &[PathBuf]) -> Result<Vec<LockingProcess>> {
    if files.is_empty() {
        return Ok(Vec::new());
    }

    let mut session: u32 = 0;
    let mut session_key = vec![0u16; (CCH_RM_SESSION_KEY as usize) + 1];
    let err = unsafe { RmStartSession(&mut session, 0, PWSTR(session_key.as_mut_ptr())) };
    if err != ERROR_SUCCESS {
        return Ok(Vec::new());
    }

    struct SessionGuard(u32);
    impl Drop for SessionGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = RmEndSession(self.0);
            }
        }
    }
    let _guard = SessionGuard(session);

    let wide_buffers: Vec<Vec<u16>> = files.iter().map(to_wide_null).collect();
    let ptrs: Vec<PCWSTR> = wide_buffers.iter().map(|b| PCWSTR(b.as_ptr())).collect();

    let reg_err = unsafe { RmRegisterResources(session, Some(&ptrs), None, None) };
    if reg_err != ERROR_SUCCESS {
        return Ok(Vec::new());
    }

    let mut needed: u32 = 0;
    let mut count: u32 = 0;
    let mut reboot_reasons: u32 = 0;

    let first = unsafe {
        RmGetList(
            session,
            &mut needed,
            &mut count,
            None,
            &mut reboot_reasons,
        )
    };
    if first == ERROR_SUCCESS || needed == 0 {
        return Ok(Vec::new());
    }
    if first != ERROR_MORE_DATA {
        return Ok(Vec::new());
    }

    let mut infos = vec![RM_PROCESS_INFO::default(); (needed as usize) + 8];
    count = infos.len() as u32;
    let second = unsafe {
        RmGetList(
            session,
            &mut needed,
            &mut count,
            Some(infos.as_mut_ptr()),
            &mut reboot_reasons,
        )
    };
    if second != ERROR_SUCCESS {
        return Ok(Vec::new());
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for info in infos.into_iter().take(count as usize) {
        let pid = info.Process.dwProcessId;
        if !seen.insert(pid) {
            continue;
        }
        let name = utf16_slice_to_string(&info.strAppName);
        out.push(LockingProcess {
            pid,
            name: if name.is_empty() {
                format!("PID {pid}")
            } else {
                name
            },
            executable_path: None,
            app_type: format!("{:?}", info.ApplicationType),
            locked_file: None,
        });
    }
    Ok(out)
}

fn enumerate_running_processes() -> Vec<LockingProcess> {
    let snapshot = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
        Ok(h) => h,
        Err(_) => return Vec::new(),
    };

    let mut out = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            let pid = entry.th32ProcessID;
            let name = utf16_slice_to_string(&entry.szExeFile);
            let executable_path = query_process_image_path(pid);
            out.push(LockingProcess {
                pid,
                name,
                executable_path,
                app_type: "RunningExecutable".into(),
                locked_file: None,
            });
            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }

    unsafe {
        let _ = CloseHandle(snapshot);
    }
    out
}

fn query_process_image_path(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(handle);
    }
    if ok && len > 0 {
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    } else {
        None
    }
}

struct EnumCloseCtx {
    target_pid: u32,
    sent: usize,
}

unsafe extern "system" fn enum_windows_close_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumCloseCtx);
    let mut win_pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
    if win_pid == ctx.target_pid
        && PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
    {
        ctx.sent += 1;
    }
    BOOL(1)
}

fn post_wm_close_to_pid(pid: u32) -> usize {
    let mut ctx = EnumCloseCtx {
        target_pid: pid,
        sent: 0,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_close_proc),
            LPARAM(&mut ctx as *mut EnumCloseCtx as isize),
        );
    }
    ctx.sent
}

fn utf16_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}
