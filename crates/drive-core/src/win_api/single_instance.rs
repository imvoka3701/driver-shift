//! Pure-Win32 Single-Instance guard + Named Pipe IPC for Windows Explorer `--shift` forwarding.
//!
//! Ensures only one DriveShift window runs per user session:
//! - Primary instance acquires a per-user Named Mutex (`Local\DriveShift_SingleInstance_*`) and
//!   hosts a Named Pipe (`\\.\pipe\DriveShift_Instance_*`) that forwards incoming `--shift` folder
//!   paths straight into the live window and brings it to the foreground.
//! - Secondary instance detects `ERROR_ALREADY_EXISTS`, writes its `--shift` arguments to the
//!   existing pipe in < 5ms, and exits cleanly so zero duplicate windows spawn.

use std::ffi::c_void;
use std::io::{Read, Write};
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_ALREADY_EXISTS, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_INBOUND,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};

use crate::error::{DriveShiftError, Result};
use crate::security::validate_path_security;
use crate::win_api::to_wide_null;

const MAX_IPC_PAYLOAD_BYTES: usize = 64 * 1024;
const MAX_IPC_PATHS_PER_BATCH: usize = 64;

/// Wrapper ensuring an OS handle is closed on drop and can move safely to the listener thread.
struct OwnedHandle(HANDLE);

unsafe impl Send for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Result of attempting to claim the single-instance lock at application startup.
pub enum InstanceAcquisition {
    /// This process is the primary running instance. Keep the guard alive or call `start_listener`.
    Primary(SingleInstanceGuard),
    /// Another DriveShift instance is already running; arguments were forwarded to it.
    ForwardedToExisting,
}

/// Holds the active per-user single-instance Named Mutex and initial Named Pipe handle.
pub struct SingleInstanceGuard {
    _mutex: OwnedHandle,
    pipe_name: String,
    initial_pipe: Option<OwnedHandle>,
}

/// Computes deterministic per-user Win32 mutex and named pipe names (ASCII-safe for Unicode users).
pub fn default_instance_names() -> (String, String) {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "default".into());
    let hash = blake3::hash(user.to_lowercase().as_bytes()).to_hex();
    let suffix = &hash[..16];
    (
        format!(r"Local\DriveShift_SingleInstance_v2_{suffix}"),
        format!(r"\\.\pipe\DriveShift_SingleInstance_v2_{suffix}"),
    )
}

/// Acquires the default per-user DriveShift single-instance guard, or forwards `shift_paths`
/// to the already-running primary instance.
pub fn acquire_single_instance(shift_paths: &[String]) -> Result<InstanceAcquisition> {
    let (mutex_name, pipe_name) = default_instance_names();
    acquire_single_instance_at(&mutex_name, &pipe_name, shift_paths)
}

/// Acquires an isolated single-instance guard at custom `(mutex_name, pipe_name)` (used by tests).
pub fn acquire_single_instance_at(
    mutex_name: &str,
    pipe_name: &str,
    shift_paths: &[String],
) -> Result<InstanceAcquisition> {
    let wide_mutex = to_wide_null(mutex_name);
    let handle = unsafe { CreateMutexW(None, false, PCWSTR::from_raw(wide_mutex.as_ptr())) }
        .map_err(|_| {
            let code = unsafe { GetLastError().0 };
            DriveShiftError::Win32 {
                operation: "CreateMutexW(SingleInstance)".into(),
                code,
                message: "Không thể khởi tạo khóa phiên chạy duy nhất".into(),
            }
        })?;
    let last_err = unsafe { GetLastError() };
    let owned_mutex = OwnedHandle(handle);

    if last_err == ERROR_ALREADY_EXISTS {
        drop(owned_mutex);
        // Best-effort forward to the live primary instance (even empty vec focuses the window).
        let _ = send_shift_paths_to_pipe(pipe_name, shift_paths, Duration::from_millis(1200));
        return Ok(InstanceAcquisition::ForwardedToExisting);
    }

    // Create the first listening pipe instance immediately before returning so secondary
    // invocations arriving right after startup never miss the pipe.
    let initial_pipe = create_inbound_pipe(pipe_name)?;
    Ok(InstanceAcquisition::Primary(SingleInstanceGuard {
        _mutex: owned_mutex,
        pipe_name: pipe_name.to_string(),
        initial_pipe: Some(initial_pipe),
    }))
}

impl SingleInstanceGuard {
    /// Spawns a lightweight background thread that receives forwarded `--shift` path batches
    /// from secondary DriveShift launches until `shutdown` is set to `true`.
    pub fn start_listener<F>(mut self, shutdown: Arc<AtomicBool>, on_paths: F)
    where
        F: Fn(Vec<String>) + Send + 'static,
    {
        let pipe_name = self.pipe_name.clone();
        let mut current_pipe = self.initial_pipe.take();
        // Move the mutex handle into the listener thread so the mutex stays owned for the full
        // process lifetime (until shutdown or process exit).
        let _keep_mutex_alive = self._mutex;

        std::thread::Builder::new()
            .name("driveshift-ipc-listener".into())
            .spawn(move || {
                let _mutex_holder = _keep_mutex_alive;
                while !shutdown.load(Ordering::Acquire) {
                    let pipe = match current_pipe.take() {
                        Some(p) => p,
                        None => match create_inbound_pipe(&pipe_name) {
                            Ok(p) => p,
                            Err(_) => {
                                std::thread::sleep(Duration::from_millis(150));
                                continue;
                            }
                        },
                    };

                    let connected = unsafe { ConnectNamedPipe(pipe.0, None) };
                    let ok = match connected {
                        Ok(()) => true,
                        Err(e) => {
                            let code = e.code();
                            code == ERROR_PIPE_CONNECTED.to_hresult()
                                || code == ERROR_NO_DATA.to_hresult()
                        }
                    };

                    if ok {
                        if shutdown.load(Ordering::Acquire) {
                            unsafe {
                                let _ = DisconnectNamedPipe(pipe.0);
                            }
                            break;
                        }
                        if let Some(paths) = read_pipe_payload(pipe.0) {
                            on_paths(paths);
                        }
                        unsafe {
                            let _ = DisconnectNamedPipe(pipe.0);
                        }
                    }
                    // `pipe` drops here and is recreated cleanly on the next loop iteration.
                }
            })
            .ok();
    }
}

/// Sends a JSON batch of `--shift` paths to a running primary instance via its Named Pipe.
pub fn send_shift_paths_to_pipe(
    pipe_name: &str,
    paths: &[String],
    timeout: Duration,
) -> Result<()> {
    let payload = serde_json::to_vec(paths)
        .map_err(|e| DriveShiftError::Other(format!("Lỗi mã hóa JSON IPC: {e}")))?;
    let wide_pipe = to_wide_null(pipe_name);
    let deadline = Instant::now() + timeout;

    loop {
        let res = unsafe {
            CreateFileW(
                PCWSTR::from_raw(wide_pipe.as_ptr()),
                FILE_GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        };

        match res {
            Ok(handle) if handle != INVALID_HANDLE_VALUE => {
                let mut file = unsafe {
                    use std::os::windows::io::FromRawHandle;
                    std::fs::File::from_raw_handle(handle.0)
                };
                file.write_all(&payload)
                    .map_err(|e| DriveShiftError::io(Path::new(pipe_name), e))?;
                file.flush()
                    .map_err(|e| DriveShiftError::io(Path::new(pipe_name), e))?;
                return Ok(());
            }
            Err(e) => {
                let code = e.code();
                if Instant::now() >= deadline {
                    return Err(DriveShiftError::Win32 {
                        operation: "CreateFileW(SingleInstancePipe)".into(),
                        code: code.0 as u32,
                        message: "Không thể kết nối tới phiên DriveShift đang chạy".into(),
                    });
                }
                if code == ERROR_PIPE_BUSY.to_hresult() {
                    unsafe {
                        let _ = WaitNamedPipeW(PCWSTR::from_raw(wide_pipe.as_ptr()), 150);
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
            Ok(_) => {
                if Instant::now() >= deadline {
                    return Err(DriveShiftError::Other(
                        "Invalid pipe handle returned by CreateFileW".into(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

/// Wakes a blocking `ConnectNamedPipe` loop during test teardown by opening & closing the pipe.
pub fn wake_pipe_for_shutdown(pipe_name: &str) {
    let _ = send_shift_paths_to_pipe(pipe_name, &[], Duration::from_millis(200));
}

/// Builds a Win32 `SECURITY_DESCRIPTOR` restricted strictly to the current Windows user's SID
/// (`D:(A;;GA;;;{USER_SID})`), preventing any other local account or remote SMB client from
/// connecting to DriveShift's `--shift` IPC Named Pipe.
struct UserOnlySecurityDescriptor(PSECURITY_DESCRIPTOR);

impl Drop for UserOnlySecurityDescriptor {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = LocalFree(HLOCAL(self.0 .0));
            }
        }
    }
}

fn current_user_sid_string() -> Option<String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let _token_guard = OwnedHandle(token);

    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut c_void),
            needed,
            &mut needed,
        )
    }
    .ok()?;

    let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
    let mut sid_pwstr = PWSTR::null();
    unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr) }.ok()?;
    if sid_pwstr.is_null() {
        return None;
    }
    let sid = unsafe { sid_pwstr.to_string().ok() };
    unsafe {
        let _ = LocalFree(HLOCAL(sid_pwstr.0 as *mut c_void));
    }
    sid
}

fn build_user_only_sd() -> Option<UserOnlySecurityDescriptor> {
    let sid = current_user_sid_string()?;
    let sddl = format!("D:(A;;GA;;;{sid})");
    let wide_sddl = to_wide_null(&sddl);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR::from_raw(wide_sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .ok()?;
    if sd.0.is_null() {
        return None;
    }
    Some(UserOnlySecurityDescriptor(sd))
}

fn create_inbound_pipe(pipe_name: &str) -> Result<OwnedHandle> {
    let wide = to_wide_null(pipe_name);
    let sd_holder = build_user_only_sd();
    let sa = sd_holder.as_ref().map(|sd| SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0 .0,
        bInheritHandle: false.into(),
    });
    let sa_ptr = sa.as_ref().map(|s| s as *const SECURITY_ATTRIBUTES);

    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR::from_raw(wide.as_ptr()),
            PIPE_ACCESS_INBOUND,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            MAX_IPC_PAYLOAD_BYTES as u32,
            MAX_IPC_PAYLOAD_BYTES as u32,
            0,
            sa_ptr,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        let code = unsafe { GetLastError().0 };
        return Err(DriveShiftError::Win32 {
            operation: "CreateNamedPipeW".into(),
            code,
            message: format!("Không thể tạo Named Pipe {pipe_name}"),
        });
    }
    Ok(OwnedHandle(handle))
}

/// Sanitizes an incoming `--shift` IPC batch by enforcing size caps and rejecting adversarial
/// paths (UNC shares, BiDi spoofing, control chars, Win32 device namespaces, DOS reserved names).
pub fn sanitize_ipc_shift_paths(paths: Vec<String>) -> Vec<String> {
    paths
        .into_iter()
        .take(MAX_IPC_PATHS_PER_BATCH)
        .filter(|p| {
            let t = p.trim();
            !t.is_empty() && validate_path_security(Path::new(t)).is_ok()
        })
        .collect()
}

fn read_pipe_payload(handle: HANDLE) -> Option<Vec<String>> {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let mut bytes_read = 0u32;
        let ok = unsafe { ReadFile(handle, Some(&mut buf), Some(&mut bytes_read), None) };
        if ok.is_err() || bytes_read == 0 {
            break;
        }
        let take = (bytes_read as usize).min(MAX_IPC_PAYLOAD_BYTES.saturating_sub(data.len()));
        data.extend_from_slice(&buf[..take]);
        if data.len() >= MAX_IPC_PAYLOAD_BYTES {
            break;
        }
    }
    if data.is_empty() {
        return Some(Vec::new());
    }
    // Use standard Read/serde cleanly
    let mut cursor = std::io::Cursor::new(data);
    let mut raw = Vec::new();
    let _ = cursor.read_to_end(&mut raw);
    serde_json::from_slice::<Vec<String>>(&raw)
        .ok()
        .map(sanitize_ipc_shift_paths)
}
