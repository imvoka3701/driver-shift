//! P0.10 Net-Safety WinINET System Proxy manager with Independent Watchdog Enforcement,
//! Fsync Write-Ahead Log (`proxy_pending.json`), Pre-Enable CONNECT Health Probe,
//! Structured Audit Log (`proxy_audit.log`), Login Boot-Check, and `rescue.bat` Deployment.
//!
//! Enforces permanent laws L33–L44:
//! - L33: REFUSES to set `ProxyEnable=1` unless independent `driveshift-watchdog.exe` is running
//!   OUTSIDE this app's process tree and actively ticking (`"REFUSED: no watchdog"`).
//! - L34: Writes + fsyncs (`sync_all`) 4 original WinINET values + timestamp + PID to WAL BEFORE set.
//! - L35: Verifies proxy port is actively LISTENing and answers `CONNECT health.driveshift.internal:443`
//!   BEFORE touching WinINET.
//! - L36/L37: App writes 5s heartbeats; watchdog checks app PID (1s), heartbeat (15s timeout),
//!   and proxy CONNECT dead-man switch (every 5s, 3 consecutive failures) -> immediate restore.
//! - L38/L39/L43: Login `--boot-check` restores any stranded WAL immediately on login without user
//!   opening app and WITHOUT ever auto-starting proxy at Windows boot.
//! - L40: Every proxy state transition prints to terminal AND fsync-appends to `proxy_audit.log`.
//! - L41: Supports isolated HKCU test subkey (`DRIVESHIFT_WININET_REG_SUBKEY=Software\DriveShift\...`)
//!   so automated unit/integration tests NEVER touch the user's real WinINET registry.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use drive_core::antiads::local_proxy::{DEFAULT_LOCAL_PROXY_PORT, LOCAL_PROXY_HEALTH_HOST};
use serde::{Deserialize, Serialize};

use super::dns_control::write_json_atomic;
use super::win_ffi::{is_pid_alive, utc_now_rfc3339};

pub const PROXY_WAL_FILENAME: &str = "proxy_pending.json";
pub const WATCHDOG_STATE_FILENAME: &str = "watchdog_state.json";
pub const APP_HEARTBEAT_FILENAME: &str = "app_heartbeat.json";
pub const PROXY_AUDIT_LOG_FILENAME: &str = "proxy_audit.log";
pub const WATCHDOG_EXE_NAME: &str = "driveshift-watchdog.exe";
pub const WATCHDOG_RUN_VALUE_NAME: &str = "DriveShiftProxyWatchdog";
pub const WATCHDOG_MAX_TICK_STALE_MS: u64 = 8_000;
pub const APP_HEARTBEAT_TIMEOUT_MS: u64 = 15_000;
pub const ENV_WININET_REG_SUBKEY: &str = "DRIVESHIFT_WININET_REG_SUBKEY";
pub const ENV_DISABLE_WATCHDOG_LAUNCH: &str = "DRIVESHIFT_DISABLE_WATCHDOG_LAUNCH";
pub const ENV_WATCHDOG_EXE_OVERRIDE: &str = "DRIVESHIFT_WATCHDOG_EXE";

#[allow(dead_code)]
pub const DRIVESHIFT_PROXY_OVERRIDE: &str =
    "localhost;127.*;10.*;172.16.*;192.168.*;*.local;<local>";

/// Embedded G6 zero-admin emergency network rescue script (`rescue.bat`).
pub const RESCUE_BAT_CONTENT: &str = r#"@echo off
setlocal EnableExtensions
title DriveShift Emergency Network Rescue (Zero-Admin)
echo ========================================================================
echo   DRIVESHIFT EMERGENCY NETWORK RESCUE (G6 - ZERO ADMIN REQUIRED)
echo ========================================================================
echo.

echo [1/5] Stopping any stuck DriveShift processes...
taskkill /F /IM driveshift-app.exe >nul 2>&1
taskkill /F /IM driveshift-watchdog.exe >nul 2>&1

echo [2/5] Reading current WinINET proxy values (BEFORE)...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'; $i=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; Write-Host ('BEFORE: ProxyEnable=' + $i.ProxyEnable + ' | ProxyServer=' + $i.ProxyServer + ' | ProxyOverride=' + $i.ProxyOverride + ' | AutoConfigURL=' + $i.AutoConfigURL)"

echo [3/5] Restoring original Windows proxy settings & refreshing WinINET...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ErrorActionPreference='Continue'; $p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'; $wal=Join-Path $env:APPDATA 'DriveShift\antiads\proxy_pending.json'; $log=Join-Path $env:APPDATA 'DriveShift\antiads\proxy_audit.log'; $before=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; if (Test-Path $wal) { try { $j=Get-Content $wal -Raw | ConvertFrom-Json; $o=$j.original; Set-ItemProperty -Path $p -Name ProxyEnable -Type DWord -Value ([int]$o.proxy_enable); if ($o.proxy_server) { Set-ItemProperty -Path $p -Name ProxyServer -Value ([string]$o.proxy_server) } else { Remove-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue }; if ($o.proxy_override) { Set-ItemProperty -Path $p -Name ProxyOverride -Value ([string]$o.proxy_override) } else { Remove-ItemProperty -Path $p -Name ProxyOverride -ErrorAction SilentlyContinue }; if ($o.auto_config_url) { Set-ItemProperty -Path $p -Name AutoConfigURL -Value ([string]$o.auto_config_url) } else { Remove-ItemProperty -Path $p -Name AutoConfigURL -ErrorAction SilentlyContinue }; Remove-Item $wal -Force -ErrorAction SilentlyContinue; Write-Host 'WAL_RESTORE=OK' } catch { Set-ItemProperty -Path $p -Name ProxyEnable -Type DWord -Value 0; Remove-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue; Remove-Item $wal -Force -ErrorAction SilentlyContinue; Write-Host 'WAL_FALLBACK_RESET=OK' } } else { Set-ItemProperty -Path $p -Name ProxyEnable -Type DWord -Value 0; if ($before.ProxyServer -like '127.0.0.1:*') { Remove-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue }; Write-Host 'DIRECT_RESET=OK' }; Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class DsWinInet { [DllImport(\"wininet.dll\", SetLastError=true)] public static extern bool InternetSetOption(IntPtr h, int opt, IntPtr buf, int len); }'; [void][DsWinInet]::InternetSetOption([IntPtr]::Zero, 39, [IntPtr]::Zero, 0); [void][DsWinInet]::InternetSetOption([IntPtr]::Zero, 37, [IntPtr]::Zero, 0); $after=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; $ts=(Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ'); $line=\"$ts | RESCUE_BAT | PID=$PID | BEFORE=[ProxyEnable=$($before.ProxyEnable) ProxyServer=$($before.ProxyServer) ProxyOverride=$($before.ProxyOverride) AutoConfigURL=$($before.AutoConfigURL)] | AFTER=[ProxyEnable=$($after.ProxyEnable) ProxyServer=$($after.ProxyServer) ProxyOverride=$($after.ProxyOverride) AutoConfigURL=$($after.AutoConfigURL)] | manual_rescue_bat\"; $dir=Split-Path $log; if (!(Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }; Add-Content -Path $log -Value $line -Encoding UTF8; Write-Host $line"

echo [4/5] Verifying restored WinINET proxy values (AFTER)...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'; $i=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; Write-Host ('AFTER:  ProxyEnable=' + $i.ProxyEnable + ' | ProxyServer=' + $i.ProxyServer + ' | ProxyOverride=' + $i.ProxyOverride + ' | AutoConfigURL=' + $i.AutoConfigURL)"

echo [5/5] Testing live internet connectivity (https://www.google.com)...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "try { $r=Invoke-WebRequest -Uri 'https://www.google.com' -Method Head -TimeoutSec 8 -UseBasicParsing; Write-Host ('CONNECTIVITY_TEST=OK HTTP_' + $r.StatusCode) } catch { Write-Host ('CONNECTIVITY_TEST=WARN ' + $_.Exception.Message) }"

echo.
echo ========================================================================
echo   DONE: Windows proxy has been restored. Your internet is back online.
echo ========================================================================
if /I not "%~1"=="--no-pause" pause
exit /b 0
"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WinInetProxySnapshot {
    pub proxy_enable: u32,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub auto_config_url: Option<String>,
    pub captured_at: String,
}

impl WinInetProxySnapshot {
    pub fn format_four_values(&self) -> String {
        format!(
            "ProxyEnable={} ProxyServer={} ProxyOverride={} AutoConfigURL={}",
            self.proxy_enable,
            self.proxy_server.as_deref().unwrap_or("<unset>"),
            self.proxy_override.as_deref().unwrap_or("<unset>"),
            self.auto_config_url.as_deref().unwrap_or("<unset>"),
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyPendingWal {
    pub schema_version: u32,
    pub pid: u32,
    #[serde(default)]
    pub watchdog_pid: u32,
    #[serde(default = "default_proxy_port")]
    pub proxy_port: u16,
    pub applied_proxy_server: String,
    pub original: WinInetProxySnapshot,
    #[serde(default = "default_wal_active")]
    pub active: bool,
    pub written_at: String,
}

fn default_proxy_port() -> u16 {
    DEFAULT_LOCAL_PROXY_PORT
}

fn default_wal_active() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchdogState {
    pub schema_version: u32,
    pub watchdog_pid: u32,
    pub parent_pid: u32,
    pub monitored_app_pid: u32,
    pub proxy_port: u16,
    pub started_at: String,
    pub last_tick_epoch_ms: u64,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppHeartbeat {
    pub pid: u32,
    pub proxy_port: u16,
    pub ts_epoch_ms: u64,
    pub written_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProxyApplyStatus {
    Applied,
    AlreadyApplied,
    UnsupportedPlatform,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyRecoveryInfo {
    pub wal_found: bool,
    pub wal_pid: u32,
    pub recovered: bool,
    pub wal_deleted: bool,
    pub detail: String,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn proxy_wal_path(state_root: &Path) -> PathBuf {
    state_root.join(PROXY_WAL_FILENAME)
}

pub fn watchdog_state_path(state_root: &Path) -> PathBuf {
    state_root.join(WATCHDOG_STATE_FILENAME)
}

pub fn app_heartbeat_path(state_root: &Path) -> PathBuf {
    state_root.join(APP_HEARTBEAT_FILENAME)
}

pub fn proxy_audit_log_path(state_root: &Path) -> PathBuf {
    state_root.join(PROXY_AUDIT_LOG_FILENAME)
}

/// Returns `Some(subkey)` ONLY when running under an explicit isolated test subkey
/// (`DRIVESHIFT_WININET_REG_SUBKEY=Software\DriveShift\...`) so L41 is never violated on host.
pub fn isolated_test_reg_subkey() -> Option<String> {
    std::env::var(ENV_WININET_REG_SUBKEY)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("Software\\DriveShift\\"))
}

/// P0.10 L40: Mandatory structured audit record printed to terminal AND fsync-appended to `proxy_audit.log`.
pub fn log_proxy_audit(
    state_root: &Path,
    action: &str,
    pid: u32,
    before: &WinInetProxySnapshot,
    after: &WinInetProxySnapshot,
    detail: &str,
) {
    let ts = utc_now_rfc3339();
    let line = format!(
        "{ts} | {action} | PID={pid} | BEFORE=[{}] | AFTER=[{}] | {detail}",
        before.format_four_values(),
        after.format_four_values(),
    );
    eprintln!("{line}");
    let log_path = proxy_audit_log_path(state_root);
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "{line}");
        let _ = f.sync_all();
    }
}

/// P0.10 L35 / L36: Active loopback TCP LISTEN + `CONNECT health.driveshift.internal:443` health check.
/// Returns `Ok(())` ONLY if the local proxy accepts TCP AND replies `HTTP/1.1 200` + `X-DriveShift-Health: ok`.
pub fn probe_local_proxy_health(port: u16) -> Result<(), String> {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|e| format!("TCP connect 127.0.0.1:{port} failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let req = format!(
        "CONNECT {LOCAL_PROXY_HEALTH_HOST}:443 HTTP/1.1\r\nHost: {LOCAL_PROXY_HEALTH_HOST}:443\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("CONNECT health write failed: {e}"))?;
    let mut buf = [0u8; 512];
    let n = stream
        .read(&mut buf)
        .map_err(|e| format!("CONNECT health read failed: {e}"))?;
    if n == 0 {
        return Err("CONNECT health returned EOF".into());
    }
    let text = String::from_utf8_lossy(&buf[..n]);
    let lower = text.to_ascii_lowercase();
    let first_line = text.lines().next().unwrap_or("").trim();
    if first_line.starts_with("HTTP/1.1 200") && lower.contains("x-driveshift-health: ok") {
        Ok(())
    } else {
        Err(format!("Unexpected health probe reply: `{first_line}`"))
    }
}

/// Writes app heartbeat atomically + `sync_all()` (P0.10 L37).
pub fn write_app_heartbeat(state_root: &Path, pid: u32, proxy_port: u16) -> Result<(), String> {
    let hb = AppHeartbeat {
        pid,
        proxy_port,
        ts_epoch_ms: now_epoch_ms(),
        written_at: utc_now_rfc3339(),
    };
    write_json_atomic(&app_heartbeat_path(state_root), &hb)
}

fn read_json_with_retry<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    for attempt in 0..3 {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(val) = serde_json::from_str::<T>(raw.trim_start_matches('\u{feff}')) {
                return Some(val);
            }
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    None
}

pub fn read_app_heartbeat(state_root: &Path) -> Option<AppHeartbeat> {
    read_json_with_retry(&app_heartbeat_path(state_root))
}

pub fn write_watchdog_state(state_root: &Path, st: &WatchdogState) -> Result<(), String> {
    write_json_atomic(&watchdog_state_path(state_root), st)
}

pub fn read_watchdog_state(state_root: &Path) -> Option<WatchdogState> {
    read_json_with_retry(&watchdog_state_path(state_root))
}

pub fn read_proxy_wal(state_root: &Path) -> Option<ProxyPendingWal> {
    read_json_with_retry(&proxy_wal_path(state_root))
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use windows::core::{w, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Networking::WinInet::{
        InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD,
        REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const DEFAULT_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

    fn effective_subkey() -> (String, bool) {
        if let Some(iso) = isolated_test_reg_subkey() {
            (iso, true)
        } else {
            (DEFAULT_SUBKEY.to_string(), false)
        }
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read_dword(hkey: HKEY, name: PCWSTR) -> Option<u32> {
        let mut val: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut rtype = REG_VALUE_TYPE(0);
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                name,
                None,
                Some(&mut rtype),
                Some(&mut val as *mut u32 as *mut u8),
                Some(&mut size),
            )
        };
        if status.is_ok() && rtype == REG_DWORD {
            Some(val)
        } else {
            None
        }
    }

    fn read_string(hkey: HKEY, name: PCWSTR) -> Option<String> {
        let mut size: u32 = 0;
        let mut rtype = REG_VALUE_TYPE(0);
        let st1 = unsafe { RegQueryValueExW(hkey, name, None, Some(&mut rtype), None, Some(&mut size)) };
        if st1.is_err() || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let st2 = unsafe {
            RegQueryValueExW(
                hkey,
                name,
                None,
                Some(&mut rtype),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            )
        };
        if st2.is_err() {
            return None;
        }
        let u16s: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let trimmed = u16s.split(|&c| c == 0).next().unwrap_or(&[]);
        let s = String::from_utf16_lossy(trimmed);
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    fn write_dword(hkey: HKEY, name: PCWSTR, value: u32) -> Result<(), String> {
        let bytes = value.to_le_bytes();
        let status = unsafe { RegSetValueExW(hkey, name, 0, REG_DWORD, Some(&bytes)) };
        if status.is_ok() {
            Ok(())
        } else {
            Err(format!("RegSetValueExW DWORD failed: {:?}", status))
        }
    }

    fn write_string(hkey: HKEY, name: PCWSTR, value: &str) -> Result<(), String> {
        let wide = to_wide_null(value);
        let bytes =
            unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
        let status = unsafe { RegSetValueExW(hkey, name, 0, REG_SZ, Some(bytes)) };
        if status.is_ok() {
            Ok(())
        } else {
            Err(format!("RegSetValueExW SZ failed: {:?}", status))
        }
    }

    fn delete_value_if_exists(hkey: HKEY, name: PCWSTR) {
        let _ = unsafe { RegDeleteValueW(hkey, name) };
    }

    pub fn notify_wininet_proxy_changed() {
        unsafe {
            let _ = InternetSetOptionW(None, INTERNET_OPTION_SETTINGS_CHANGED, None, 0);
            let _ = InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0);
        }
    }

    pub fn read_current_snapshot() -> Result<WinInetProxySnapshot, String> {
        let (subkey_str, is_iso) = effective_subkey();
        let subkey_w = to_wide_null(&subkey_str);
        let mut hkey = HKEY::default();
        let st = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if st.is_err() {
            if is_iso {
                // Isolated test subkey not created yet -> clean default snapshot
                return Ok(WinInetProxySnapshot {
                    proxy_enable: 0,
                    proxy_server: None,
                    proxy_override: None,
                    auto_config_url: None,
                    captured_at: utc_now_rfc3339(),
                });
            }
            return Err(format!("RegOpenKeyExW({subkey_str}) failed: {:?}", st));
        }
        let snap = WinInetProxySnapshot {
            proxy_enable: read_dword(hkey, w!("ProxyEnable")).unwrap_or(0),
            proxy_server: read_string(hkey, w!("ProxyServer")),
            proxy_override: read_string(hkey, w!("ProxyOverride")),
            auto_config_url: read_string(hkey, w!("AutoConfigURL")),
            captured_at: utc_now_rfc3339(),
        };
        let _ = unsafe { RegCloseKey(hkey) };
        Ok(snap)
    }

    pub fn write_snapshot(snap: &WinInetProxySnapshot) -> Result<(), String> {
        let (subkey_str, is_iso) = effective_subkey();
        let subkey_w = to_wide_null(&subkey_str);
        let mut hkey = HKEY::default();
        let st = if is_iso {
            unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(subkey_w.as_ptr()),
                    0,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE | KEY_READ,
                    None,
                    &mut hkey,
                    None,
                )
            }
        } else {
            unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(subkey_w.as_ptr()),
                    0,
                    KEY_SET_VALUE,
                    &mut hkey,
                )
            }
        };
        if st.is_err() {
            return Err(format!("RegOpen/Create({subkey_str}) failed: {:?}", st));
        }
        let res = (|| -> Result<(), String> {
            write_dword(hkey, w!("ProxyEnable"), snap.proxy_enable)?;
            match &snap.proxy_server {
                Some(s) => write_string(hkey, w!("ProxyServer"), s)?,
                None => delete_value_if_exists(hkey, w!("ProxyServer")),
            }
            match &snap.proxy_override {
                Some(s) => write_string(hkey, w!("ProxyOverride"), s)?,
                None => delete_value_if_exists(hkey, w!("ProxyOverride")),
            }
            match &snap.auto_config_url {
                Some(s) => write_string(hkey, w!("AutoConfigURL"), s)?,
                None => delete_value_if_exists(hkey, w!("AutoConfigURL")),
            }
            Ok(())
        })();
        let _ = unsafe { RegCloseKey(hkey) };
        if res.is_ok() && !is_iso {
            notify_wininet_proxy_changed();
        }
        res
    }

    pub fn process_image_basename(pid: u32) -> Option<String> {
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
            .is_ok()
        };
        let _ = unsafe { CloseHandle(handle) };
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
    }

    pub fn process_parent_pid(pid: u32) -> Option<u32> {
        let snap: HANDLE = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
            loop {
                if entry.th32ProcessID == pid {
                    found = Some(entry.th32ParentProcessID);
                    break;
                }
                if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                    break;
                }
            }
        }
        let _ = unsafe { CloseHandle(snap) };
        found
    }

    pub fn register_boot_check_run_key(cmd_line: &str) -> Result<(), String> {
        let mut hkey = HKEY::default();
        let st = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_SET_VALUE, &mut hkey) };
        if st.is_err() {
            return Err(format!("RegOpenKeyExW(Run) failed: {:?}", st));
        }
        let name_w = to_wide_null(WATCHDOG_RUN_VALUE_NAME);
        let res = write_string(hkey, PCWSTR(name_w.as_ptr()), cmd_line);
        let _ = unsafe { RegCloseKey(hkey) };
        res
    }

    pub fn unregister_boot_check_run_key() {
        let mut hkey = HKEY::default();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_SET_VALUE, &mut hkey) }.is_ok()
        {
            let name_w = to_wide_null(WATCHDOG_RUN_VALUE_NAME);
            delete_value_if_exists(hkey, PCWSTR(name_w.as_ptr()));
            let _ = unsafe { RegCloseKey(hkey) };
        }
    }
}

/// Reads current WinINET user proxy settings (read-only; respects L41 isolated test subkey).
pub fn read_current_wininet_proxy() -> Result<WinInetProxySnapshot, String> {
    #[cfg(windows)]
    {
        win_impl::read_current_snapshot()
    }
    #[cfg(not(windows))]
    {
        Ok(WinInetProxySnapshot {
            proxy_enable: 0,
            proxy_server: None,
            proxy_override: None,
            auto_config_url: None,
            captured_at: utc_now_rfc3339(),
        })
    }
}

/// Low-level WinINET snapshot write (exposed for watchdog + isolated tests).
pub fn write_wininet_proxy_snapshot(snap: &WinInetProxySnapshot) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_impl::write_snapshot(snap)
    }
    #[cfg(not(windows))]
    {
        let _ = snap;
        Ok(())
    }
}

/// Returns parent PID of `pid` on Windows (used to enforce L33 process-tree independence).
pub fn get_parent_pid(pid: u32) -> Option<u32> {
    #[cfg(windows)]
    {
        win_impl::process_parent_pid(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// Locates `driveshift-watchdog.exe` beside current executable or via test override env var.
pub fn find_watchdog_exe() -> Option<PathBuf> {
    if let Ok(ov) = std::env::var(ENV_WATCHDOG_EXE_OVERRIDE) {
        let p = PathBuf::from(ov.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let cur = std::env::current_exe().ok()?;
    let mut dir = cur.parent()?;
    for _ in 0..5 {
        let candidate = dir.join(WATCHDOG_EXE_NAME);
        if candidate.is_file() {
            return Some(candidate);
        }
        dir = match dir.parent() {
            Some(p) => p,
            None => break,
        };
    }
    None
}

/// P0.10 L33 / G5: Verifies that an INDEPENDENT `driveshift-watchdog.exe` process is running
/// OUTSIDE the current process tree and actively ticking (`watchdog_state.json`).
pub fn verify_independent_watchdog_running(state_root: &Path) -> Result<WatchdogState, String> {
    let Some(ws) = read_watchdog_state(state_root) else {
        return Err("REFUSED: no watchdog (watchdog_state.json missing)".into());
    };
    let my_pid = std::process::id();
    if !ws.active || ws.watchdog_pid == 0 || ws.watchdog_pid == my_pid {
        return Err("REFUSED: no watchdog (invalid watchdog pid)".into());
    }
    if !is_pid_alive(ws.watchdog_pid) {
        return Err(format!(
            "REFUSED: no watchdog (pid {} is not alive)",
            ws.watchdog_pid
        ));
    }
    #[cfg(windows)]
    {
        match win_impl::process_image_basename(ws.watchdog_pid) {
            Some(ref name) if name == WATCHDOG_EXE_NAME => {}
            other => {
                return Err(format!(
                    "REFUSED: no watchdog (pid {} image mismatch: {:?})",
                    ws.watchdog_pid, other
                ));
            }
        }
        // L33: Watchdog MUST NOT be a direct child of the app process!
        if win_impl::process_parent_pid(ws.watchdog_pid) == Some(my_pid) {
            return Err(format!(
                "REFUSED: no watchdog (pid {} is inside app process tree)",
                ws.watchdog_pid
            ));
        }
    }
    let age_ms = now_epoch_ms().saturating_sub(ws.last_tick_epoch_ms);
    if age_ms > WATCHDOG_MAX_TICK_STALE_MS {
        return Err(format!(
            "REFUSED: no watchdog (last tick stale by {}ms)",
            age_ms
        ));
    }
    Ok(ws)
}

/// Ensures independent `driveshift-watchdog.exe` is running outside this process tree and prints its PID (L33).
/// If `DRIVESHIFT_DISABLE_WATCHDOG_LAUNCH=1` is set (G5 test) or launch fails, returns `Err("REFUSED: no watchdog")`.
pub fn ensure_independent_watchdog_started(
    state_root: &Path,
    app_pid: u32,
    proxy_port: u16,
) -> Result<WatchdogState, String> {
    if let Ok(ws) = verify_independent_watchdog_running(state_root) {
        if ws.monitored_app_pid == app_pid && ws.proxy_port == proxy_port {
            println!("WATCHDOG_PID={}", ws.watchdog_pid);
            return Ok(ws);
        }
    }

    let disable_launch = std::env::var(ENV_DISABLE_WATCHDOG_LAUNCH)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if disable_launch {
        let msg = "REFUSED: no watchdog";
        println!("{msg}");
        eprintln!("{msg}");
        return Err(msg.into());
    }

    let Some(wd_exe) = find_watchdog_exe() else {
        let msg = "REFUSED: no watchdog";
        println!("{msg}");
        eprintln!("{msg}");
        return Err(format!("{msg} ({WATCHDOG_EXE_NAME} binary not found)"));
    };

    let _ = fs::create_dir_all(state_root);
    let mut cmd = std::process::Command::new(&wd_exe);
    cmd.args([
        "--spawn-detached",
        "--state-dir",
        &state_root.to_string_lossy(),
        "--app-pid",
        &app_pid.to_string(),
        "--proxy-port",
        &proxy_port.to_string(),
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let status = cmd.status().map_err(|e| {
        let msg = format!("REFUSED: no watchdog (spawn trampoline failed: {e})");
        println!("REFUSED: no watchdog");
        eprintln!("{msg}");
        msg
    })?;
    if !status.success() {
        let msg = format!("REFUSED: no watchdog (trampoline exit {:?})", status.code());
        println!("REFUSED: no watchdog");
        eprintln!("{msg}");
        return Err(msg);
    }

    // Wait up to 5s for independent daemon to write fresh watchdog_state.json and verify PID
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if let Ok(ws) = verify_independent_watchdog_running(state_root) {
            if ws.monitored_app_pid == app_pid && ws.proxy_port == proxy_port {
                println!("WATCHDOG_PID={}", ws.watchdog_pid);
                eprintln!(
                    "WATCHDOG_VERIFIED: independent PID={} (parent_pid={}, app_pid={}, port={})",
                    ws.watchdog_pid, ws.parent_pid, app_pid, proxy_port
                );
                return Ok(ws);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    println!("REFUSED: no watchdog");
    eprintln!("REFUSED: no watchdog (timed out verifying independent watchdog PID)");
    Err("REFUSED: no watchdog".into())
}

/// P0.10 L38 / L39 / L43: Registers `--boot-check` at Windows user login so any proxy stranded by
/// reboot/power-loss is restored immediately at login WITHOUT auto-starting proxy and WITHOUT needing app open.
pub fn register_watchdog_boot_restore(state_root: &Path) -> Result<(), String> {
    if isolated_test_reg_subkey().is_some() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let Some(wd_exe) = find_watchdog_exe() else {
            return Err(format!("{WATCHDOG_EXE_NAME} not found for boot-check registration"));
        };
        let cmd = format!(
            "\"{}\" --boot-check --state-dir \"{}\"",
            wd_exe.display(),
            state_root.display()
        );
        win_impl::register_boot_check_run_key(&cmd)
    }
    #[cfg(not(windows))]
    {
        let _ = state_root;
        Ok(())
    }
}

pub fn unregister_watchdog_boot_restore() {
    if isolated_test_reg_subkey().is_some() {
        return;
    }
    #[cfg(windows)]
    {
        win_impl::unregister_boot_check_run_key();
    }
}

/// P0.10 G6: Ensures zero-admin `rescue.bat` exists in BOTH exe/install dir (if writable) and user Desktop.
pub fn deploy_rescue_bat() -> Vec<PathBuf> {
    let mut deployed = Vec::new();
    if isolated_test_reg_subkey().is_some() {
        return deployed;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("rescue.bat");
            if fs::write(&p, RESCUE_BAT_CONTENT).is_ok() {
                deployed.push(p);
            }
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let desktop = PathBuf::from(profile).join("Desktop");
        if desktop.is_dir() {
            let p = desktop.join("rescue.bat");
            if fs::write(&p, RESCUE_BAT_CONTENT).is_ok() {
                deployed.push(p);
            }
        }
    }
    deployed
}

/// P0.10 L33 + L34 + L35 + L40:
/// Strictly refuses to enable WinINET proxy unless ALL 3 preconditions succeed:
/// 1. Independent `driveshift-watchdog.exe` is alive outside app's process tree (L33 / G5).
/// 2. Local proxy port is LISTENing and passes `CONNECT health.driveshift.internal:443` (L35).
/// 3. 4 original WinINET values + timestamp + PID are fsync'd to `proxy_pending.json` WAL (L34).
pub fn apply_local_proxy_with_wal(
    state_root: &Path,
    proxy_port: u16,
    pid: u32,
) -> Result<ProxyApplyStatus, String> {
    #[cfg(not(windows))]
    {
        let _ = (state_root, proxy_port, pid);
        return Ok(ProxyApplyStatus::UnsupportedPlatform);
    }

    #[cfg(windows)]
    {
        let current = win_impl::read_current_snapshot()?;

        // Gate 1 (L33 / G5): Independent watchdog MUST already be running!
        let ws = match verify_independent_watchdog_running(state_root) {
            Ok(w) => w,
            Err(reason) => {
                println!("REFUSED: no watchdog");
                log_proxy_audit(
                    state_root,
                    "REFUSED_NO_WATCHDOG",
                    pid,
                    &current,
                    &current,
                    &reason,
                );
                return Err("REFUSED: no watchdog".into());
            }
        };

        // Gate 2 (L35): Local proxy port MUST be listening & answer CONNECT health probe!
        if let Err(err) = probe_local_proxy_health(proxy_port) {
            log_proxy_audit(
                state_root,
                "REFUSED_PROXY_NOT_HEALTHY",
                pid,
                &current,
                &current,
                &err,
            );
            return Err(format!("REFUSED: proxy not healthy ({err})"));
        }

        let target_server = format!("127.0.0.1:{proxy_port}");
        let wal_file = proxy_wal_path(state_root);

        // Idempotency check
        if current.proxy_enable == 1
            && current.proxy_server.as_deref() == Some(target_server.as_str())
            && wal_file.is_file()
        {
            return Ok(ProxyApplyStatus::AlreadyApplied);
        }

        // Preserve original snapshot if WAL already exists (avoid recording our own loopback!)
        let original = if wal_file.is_file() {
            fs::read_to_string(&wal_file)
                .ok()
                .and_then(|s| serde_json::from_str::<ProxyPendingWal>(s.trim_start_matches('\u{feff}')).ok())
                .map(|w| w.original)
                .unwrap_or_else(|| sanitize_original_snapshot(current.clone()))
        } else {
            sanitize_original_snapshot(current.clone())
        };

        // Gate 3 (L34): Write WAL with fsync (`sync_all`) BEFORE touching WinINET!
        let desired_override = build_effective_proxy_override(original.proxy_override.as_deref());
        let wal = ProxyPendingWal {
            schema_version: 2,
            pid,
            watchdog_pid: ws.watchdog_pid,
            proxy_port,
            applied_proxy_server: target_server.clone(),
            original,
            active: true,
            written_at: utc_now_rfc3339(),
        };
        if let Err(e) = write_json_atomic(&wal_file, &wal) {
            log_proxy_audit(
                state_root,
                "REFUSED_WAL_WRITE_FAILED",
                pid,
                &current,
                &current,
                &e,
            );
            return Err(format!("REFUSED: WAL fsync failed ({e})"));
        }

        // Write initial fresh heartbeat immediately alongside WAL
        let _ = write_app_heartbeat(state_root, pid, proxy_port);

        let desired = WinInetProxySnapshot {
            proxy_enable: 1,
            proxy_server: Some(target_server),
            proxy_override: Some(desired_override),
            auto_config_url: None,
            captured_at: utc_now_rfc3339(),
        };
        win_impl::write_snapshot(&desired)?;
        let after = win_impl::read_current_snapshot().unwrap_or(desired);
        log_proxy_audit(
            state_root,
            "ENABLE_PROXY",
            pid,
            &current,
            &after,
            &format!("watchdog_pid={} port={proxy_port}", ws.watchdog_pid),
        );
        Ok(ProxyApplyStatus::Applied)
    }
}

/// Builds the active `ProxyOverride` string, preserving any existing user bypass entries
/// while ALWAYS guaranteeing `;<local>` and loopback/LAN entries are present (P0.8 Item 2.4).
pub fn build_effective_proxy_override(existing: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    for base in ["localhost", "127.*", "10.*", "172.16.*", "192.168.*", "*.local"] {
        parts.push(base.to_string());
    }
    if let Some(raw) = existing {
        for tok in raw.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if tok.eq_ignore_ascii_case("<local>") {
                continue;
            }
            if !parts.iter().any(|p| p.eq_ignore_ascii_case(tok)) {
                parts.push(tok.to_string());
            }
        }
    }
    parts.push("<local>".to_string());
    parts.join(";")
}

/// Ensures we never record our own loopback proxy (`127.0.0.1:*`) as the user's "original" proxy.
fn sanitize_original_snapshot(mut snap: WinInetProxySnapshot) -> WinInetProxySnapshot {
    if let Some(ref srv) = snap.proxy_server {
        if srv.starts_with("127.0.0.1:") {
            snap.proxy_enable = 0;
            snap.proxy_server = None;
        }
    }
    snap
}

/// Restores WinINET System Proxy from `proxy_pending.json` WAL with explicit L40 audit action & detail.
pub fn restore_proxy_from_wal_with_reason(
    state_root: &Path,
    action: &str,
    detail: &str,
) -> Result<bool, String> {
    #[cfg(not(windows))]
    {
        let _ = (state_root, action, detail);
        return Ok(false);
    }

    #[cfg(windows)]
    {
        let wal_file = proxy_wal_path(state_root);
        let before = win_impl::read_current_snapshot()?;
        let actor_pid = std::process::id();

        if wal_file.is_file() {
            let raw = fs::read_to_string(&wal_file)
                .map_err(|e| format!("Read proxy WAL failed: {e}"))?;
            let wal: ProxyPendingWal = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
                .map_err(|e| format!("Parse proxy WAL failed: {e}"))?;
            win_impl::write_snapshot(&wal.original)?;
            let _ = fs::remove_file(&wal_file);
            let after = win_impl::read_current_snapshot().unwrap_or(wal.original);
            log_proxy_audit(state_root, action, actor_pid, &before, &after, detail);
            return Ok(true);
        }

        // Safety fallback: even without WAL, if Windows proxy is stuck on DriveShift's loopback port, clean it!
        if before.proxy_enable == 1
            && before
                .proxy_server
                .as_deref()
                .map(|s| s == format!("127.0.0.1:{DEFAULT_LOCAL_PROXY_PORT}"))
                .unwrap_or(false)
        {
            let clean = WinInetProxySnapshot {
                proxy_enable: 0,
                proxy_server: None,
                proxy_override: before.proxy_override.clone(),
                auto_config_url: before.auto_config_url.clone(),
                captured_at: utc_now_rfc3339(),
            };
            win_impl::write_snapshot(&clean)?;
            let after = win_impl::read_current_snapshot().unwrap_or(clean);
            log_proxy_audit(
                state_root,
                action,
                actor_pid,
                &before,
                &after,
                &format!("{detail} (fallback_no_wal)"),
            );
            return Ok(true);
        }
        Ok(false)
    }
}

/// Restores WinINET System Proxy from `proxy_pending.json` WAL and deletes the WAL cleanly.
pub fn restore_proxy_from_wal(state_root: &Path) -> Result<bool, String> {
    restore_proxy_from_wal_with_reason(state_root, "DISABLE_OR_RESTORE_PROXY", "restore_proxy_from_wal")
}

/// Startup crash-recovery hook called in `AntiAdsManager::init_with_startup_recovery()`:
/// secondary belt-and-suspenders guard in addition to the independent `driveshift-watchdog.exe`!
pub fn recover_orphaned_proxy_wal_on_startup(state_root: &Path) -> ProxyRecoveryInfo {
    let wal_file = proxy_wal_path(state_root);
    if !wal_file.is_file() {
        return ProxyRecoveryInfo {
            wal_found: false,
            wal_pid: 0,
            recovered: false,
            wal_deleted: false,
            detail: "No pending proxy WAL found".into(),
        };
    }

    let wal = match fs::read_to_string(&wal_file)
        .ok()
        .and_then(|s| serde_json::from_str::<ProxyPendingWal>(s.trim_start_matches('\u{feff}')).ok())
    {
        Some(w) => w,
        None => {
            let _ = fs::remove_file(&wal_file);
            return ProxyRecoveryInfo {
                wal_found: true,
                wal_pid: 0,
                recovered: false,
                wal_deleted: true,
                detail: "Removed corrupt proxy WAL".into(),
            };
        }
    };

    let current_pid = std::process::id();
    if wal.pid != 0 && wal.pid != current_pid && is_pid_alive(wal.pid) {
        return ProxyRecoveryInfo {
            wal_found: true,
            wal_pid: wal.pid,
            recovered: false,
            wal_deleted: false,
            detail: format!("Proxy WAL belongs to live PID {}", wal.pid),
        };
    }

    match restore_proxy_from_wal_with_reason(
        state_root,
        "RESTORE_STARTUP_WAL_FALLBACK",
        &format!("orphaned wal pid={}", wal.pid),
    ) {
        Ok(restored) => ProxyRecoveryInfo {
            wal_found: true,
            wal_pid: wal.pid,
            recovered: restored,
            wal_deleted: !wal_file.exists(),
            detail: format!(
                "Khôi phục tự động System Proxy Windows từ phiên bị ngắt đột ngột (PID {})",
                wal.pid
            ),
        },
        Err(err) => ProxyRecoveryInfo {
            wal_found: true,
            wal_pid: wal.pid,
            recovered: false,
            wal_deleted: false,
            detail: format!("Proxy WAL recovery error: {err}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_override_always_contains_semicolon_local_and_preserves_custom_entries() {
        let ov_default = build_effective_proxy_override(None);
        assert!(ov_default.contains(";<local>"), "got: {ov_default}");

        let ov_custom = build_effective_proxy_override(Some("corp.internal;10.*;*.intranet"));
        assert!(ov_custom.contains(";<local>"), "got: {ov_custom}");
        assert!(ov_custom.contains("corp.internal"));
        assert!(ov_custom.contains("*.intranet"));
    }

    #[test]
    fn proxy_wal_roundtrips_all_four_wininet_values() {
        let snap = WinInetProxySnapshot {
            proxy_enable: 0,
            proxy_server: Some("10.0.0.5:8080".into()),
            proxy_override: Some("intranet.local;<local>".into()),
            auto_config_url: Some("http://pac.corp.local/proxy.pac".into()),
            captured_at: "2026-12-19T05:00:00Z".into(),
        };
        let wal = ProxyPendingWal {
            schema_version: 2,
            pid: 999999,
            watchdog_pid: 888888,
            proxy_port: 49217,
            applied_proxy_server: "127.0.0.1:49217".into(),
            original: snap.clone(),
            active: true,
            written_at: "2026-12-19T05:00:01Z".into(),
        };
        let json = serde_json::to_string(&wal).unwrap();
        let parsed: ProxyPendingWal = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.original, snap);
        assert_eq!(parsed.watchdog_pid, 888888);
        assert!(parsed.active);
    }
}
