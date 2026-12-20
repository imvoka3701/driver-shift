//! Authenticated loopback IPC bridge hosted inside the live `driveshift-app.exe` Tauri process.
//!
//! Why this exists:
//! - `drive_core::security::harden_process_startup()` strictly strips WebView2 remote-debugging
//!   flags (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`) so external processes cannot hijack WebView2.
//! - Both Phase G live-app verification AND Phase P1 Native Messaging (`--antiads-native-host`)
//!   need a secure, authenticated channel to invoke `AntiAdsManager` inside the live running
//!   `driveshift-app.exe` GUI process (`AppState` + `AppHandle`).
//!
//! Security:
//! - Binds strictly to `127.0.0.1:0` (ephemeral loopback port, zero network exposure).
//! - Requires a per-process 256-bit random hex token (`ipc_session.json` inside user-private
//!   `%APPDATA%\DriveShift\antiads\`).
//! - Rejects unknown ops and forbids arbitrary file writes (path traversal impossible).

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use drive_core::antiads::config::resolve_antiads_dir;
use drive_core::network_dns::{is_antiads_owning_dns, DnsPreset, DNS_OWNED_BY_ANTIADS_CODE};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tracing::{info, warn};

use crate::state::AppState;

use super::dns_control::write_json_atomic;
use super::win_ffi::utc_now_rfc3339;
use super::{AntiAdsDisableOptions, AntiAdsEnableOptions, ExtensionHeartbeatInfo};

pub const IPC_SESSION_FILENAME: &str = "ipc_session.json";
const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_CONCURRENT_IPC_CLIENTS: usize = 32;
const IPC_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Constant-time byte comparison to prevent timing side-channel leaks on the 256-bit IPC token.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcSessionInfo {
    pub pid: u32,
    pub exe_path: String,
    pub addr: String,
    pub token: String,
    pub started_at: String,
}

#[derive(Debug, Deserialize)]
struct IpcRequest {
    token: String,
    op: String,
    #[serde(default)]
    payload: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct IpcResponse {
    ok: bool,
    pid: u32,
    exe_path: String,
    timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<serde_json::Value>,
}

pub fn ipc_session_path() -> PathBuf {
    resolve_antiads_dir().join(IPC_SESSION_FILENAME)
}

/// Spawns the authenticated loopback IPC server inside the live Tauri app's async runtime.
pub fn start_ipc_bridge(app: AppHandle) {
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let session_path = ipc_session_path();
    let exe_path = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let pid = std::process::id();

    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind("127.0.0.1:0").await {
            Ok(l) => l,
            Err(e) => {
                warn!("antiads IPC bridge failed to bind 127.0.0.1:0: {e}");
                return;
            }
        };
        let Ok(local_addr) = listener.local_addr() else {
            return;
        };

        let info = IpcSessionInfo {
            pid,
            exe_path: exe_path.clone(),
            addr: local_addr.to_string(),
            token: token.clone(),
            started_at: utc_now_rfc3339(),
        };
        if let Err(e) = write_json_atomic(&session_path, &info) {
            warn!("antiads IPC bridge failed writing {}: {e}", session_path.display());
            return;
        }
        info!(addr = %local_addr, pid = pid, "antiads live-app IPC bridge listening");
        let conn_slots = Arc::new(Semaphore::new(MAX_CONCURRENT_IPC_CLIENTS));

        loop {
            match listener.accept().await {
                Ok((stream, _peer)) => {
                    let Ok(permit) = conn_slots.clone().try_acquire_owned() else {
                        warn!("antiads IPC bridge rejected connection (max {MAX_CONCURRENT_IPC_CLIENTS} active)");
                        drop(stream);
                        continue;
                    };
                    let app_clone = app.clone();
                    let tok = token.clone();
                    let exe = exe_path.clone();
                    tauri::async_runtime::spawn(async move {
                        let _permit = permit;
                        handle_client(stream, app_clone, tok, pid, exe).await;
                    });
                }
                Err(e) => {
                    warn!("antiads IPC bridge accept error: {e}");
                    break;
                }
            }
        }
        let _ = fs::remove_file(&session_path);
    });
}

async fn read_bounded_line<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut raw = Vec::new();
    let limit = (max_bytes + 1) as u64;
    let n = reader.take(limit).read_until(b'\n', &mut raw).await?;
    if n == 0 {
        return Ok(None);
    }
    if raw.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "IPC line exceeded MAX_LINE_BYTES",
        ));
    }
    String::from_utf8(raw)
        .map(Some)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

async fn handle_client(
    stream: TcpStream,
    app: AppHandle,
    expected_token: String,
    pid: u32,
    exe_path: String,
) {
    let (reader, mut writer) = stream.into_split();
    let mut buf_reader = BufReader::new(reader);

    loop {
        let line_opt = match tokio::time::timeout(
            IPC_READ_TIMEOUT,
            read_bounded_line(&mut buf_reader, MAX_LINE_BYTES),
        )
        .await
        {
            Ok(Ok(Some(l))) => l,
            Ok(Ok(None)) | Ok(Err(_)) | Err(_) => break,
        };
        let trimmed = line_opt.trim();
        if trimmed.is_empty() {
            continue;
        }

        let resp = match serde_json::from_str::<IpcRequest>(trimmed) {
            Err(e) => err_resp(pid, &exe_path, "INVALID_JSON", &e.to_string()),
            Ok(req) if !constant_time_eq(req.token.as_bytes(), expected_token.as_bytes()) => {
                err_resp(pid, &exe_path, "UNAUTHORIZED", "Invalid IPC session token")
            }
            Ok(req) => dispatch_op(&app, &req.op, req.payload, pid, &exe_path).await,
        };

        if let Ok(mut out) = serde_json::to_vec(&resp) {
            out.push(b'\n');
            if writer.write_all(&out).await.is_err() {
                break;
            }
            let _ = writer.flush().await;
        }
    }
}

async fn dispatch_op(
    app: &AppHandle,
    op: &str,
    payload: serde_json::Value,
    pid: u32,
    exe_path: &str,
) -> IpcResponse {
    let state = app.state::<AppState>();
    match op {
        "ping" => ok_resp(
            pid,
            exe_path,
            serde_json::json!({
                "app": env!("CARGO_PKG_VERSION"),
                "pid": pid,
                "exe_path": exe_path,
                "status": state.antiads.status().await,
            }),
        ),
        "antiads_status" => ok_resp(
            pid,
            exe_path,
            serde_json::to_value(state.antiads.status().await).unwrap_or(serde_json::Value::Null),
        ),
        "antiads_inventory" => ok_resp(
            pid,
            exe_path,
            serde_json::to_value(state.antiads.inventory().await)
                .unwrap_or(serde_json::Value::Null),
        ),
        "antiads_diag" => ok_resp(
            pid,
            exe_path,
            serde_json::to_value(state.antiads.diag().await).unwrap_or(serde_json::Value::Null),
        ),
        "antiads_enable" => {
            let opts: AntiAdsEnableOptions = payload
                .get("options")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            match state.antiads.enable(opts, Some(app)).await {
                Ok(res) => ok_resp(
                    pid,
                    exe_path,
                    serde_json::to_value(res).unwrap_or(serde_json::Value::Null),
                ),
                Err(e) => err_resp(pid, exe_path, &e.code, &e.message),
            }
        }
        "antiads_disable" => {
            let opts: AntiAdsDisableOptions = payload
                .get("options")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            match state.antiads.disable(opts, Some(app)).await {
                Ok(res) => ok_resp(
                    pid,
                    exe_path,
                    serde_json::to_value(res).unwrap_or(serde_json::Value::Null),
                ),
                Err(e) => err_resp(pid, exe_path, &e.code, &e.message),
            }
        }
        "antiads_recover_dns" => {
            let allow_uac = payload
                .get("allowUac")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match state.antiads.recover_dns_now(allow_uac, Some(app)).await {
                Ok(res) => ok_resp(
                    pid,
                    exe_path,
                    serde_json::to_value(res).unwrap_or(serde_json::Value::Null),
                ),
                Err(e) => err_resp(pid, exe_path, &e.code, &e.message),
            }
        }
        "antiads_extension_heartbeat" => {
            let hb: ExtensionHeartbeatInfo = match serde_json::from_value(payload) {
                Ok(h) => h,
                Err(e) => {
                    return err_resp(
                        pid,
                        exe_path,
                        "INVALID_HEARTBEAT_PAYLOAD",
                        &e.to_string(),
                    );
                }
            };
            let status = state.antiads.record_extension_heartbeat(hb, Some(app)).await;
            ok_resp(
                pid,
                exe_path,
                serde_json::to_value(status).unwrap_or(serde_json::Value::Null),
            )
        }
        "antiads_get_lists_meta" => ok_resp(
            pid,
            exe_path,
            serde_json::to_value(state.antiads.get_lists_meta().await)
                .unwrap_or(serde_json::Value::Null),
        ),
        "antiads_update_lists_now" => match state.antiads.update_lists_now(Some(app)).await {
            Ok(res) => ok_resp(
                pid,
                exe_path,
                serde_json::to_value(res).unwrap_or(serde_json::Value::Null),
            ),
            Err(e) => err_resp(pid, exe_path, &e.code, &e.message),
        },
        "antiads_launch_clean_media" => {
            let platform = payload
                .get("platform")
                .and_then(|v| v.as_str())
                .unwrap_or("spotify");
            let launch = payload
                .get("launch")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let create_shortcut = payload
                .get("createShortcut")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match state
                .antiads
                .launch_clean_media_app(platform, launch, create_shortcut)
            {
                Ok(res) => ok_resp(
                    pid,
                    exe_path,
                    serde_json::to_value(res).unwrap_or(serde_json::Value::Null),
                ),
                Err(e) => err_resp(pid, exe_path, &e.code, &e.message),
            }
        }
        "apply_clean_dns_preset" => {
            // Exact same D1 / G2 arbitration path as Tauri invoke_handler!
            if is_antiads_owning_dns() {
                return err_resp(
                    pid,
                    exe_path,
                    DNS_OWNED_BY_ANTIADS_CODE,
                    "DNS đang do Anti-Ads quản",
                );
            }
            let adapter = payload
                .get("adapterName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let preset: DnsPreset = match payload
                .get("preset")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
            {
                Some(p) => p,
                None => return err_resp(pid, exe_path, "INVALID_PRESET", "Missing or invalid preset"),
            };
            match crate::commands::apply_clean_dns_preset(adapter, preset).await {
                Ok(res) => ok_resp(
                    pid,
                    exe_path,
                    serde_json::to_value(res).unwrap_or(serde_json::Value::Null),
                ),
                Err(e) => err_resp(pid, exe_path, &e.code, &e.message),
            }
        }
        _ => err_resp(pid, exe_path, "UNKNOWN_OP", &format!("Unknown op: {op}")),
    }
}

fn ok_resp(pid: u32, exe_path: &str, value: serde_json::Value) -> IpcResponse {
    IpcResponse {
        ok: true,
        pid,
        exe_path: exe_path.to_string(),
        timestamp: utc_now_rfc3339(),
        value: Some(value),
        error: None,
    }
}

fn err_resp(pid: u32, exe_path: &str, code: &str, message: &str) -> IpcResponse {
    IpcResponse {
        ok: false,
        pid,
        exe_path: exe_path.to_string(),
        timestamp: utc_now_rfc3339(),
        value: None,
        error: Some(serde_json::json!({
            "code": code,
            "message": message,
            "lockingProcesses": null
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn constant_time_eq_validates_tokens_strictly() {
        assert!(constant_time_eq(b"abcdef123456", b"abcdef123456"));
        assert!(!constant_time_eq(b"abcdef123456", b"abcdef123457"));
        assert!(!constant_time_eq(b"short", b"longer_token"));
        assert!(constant_time_eq(b"", b""));
    }

    #[tokio::test]
    async fn bounded_line_reader_rejects_oversized_payload_before_oom() {
        let mut ok_reader = BufReader::new(Cursor::new(b"{\"op\":\"ping\"}\n".to_vec()));
        let line = read_bounded_line(&mut ok_reader, 64).await.unwrap().unwrap();
        assert_eq!(line.trim(), r#"{"op":"ping"}"#);

        // Unbounded payload without newline exceeding cap must fail cleanly with InvalidData.
        let huge = vec![b'A'; 128];
        let mut bad_reader = BufReader::new(Cursor::new(huge));
        let err = read_bounded_line(&mut bad_reader, 64).await.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }
}
