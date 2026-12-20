//! B5-P1 — DriveShift Anti-Ads Native Messaging Host (`com.driveshift.antiads`).
//!
//! Runs inside the SAME `driveshift-app.exe` binary (dispatched early in `maybe_handle_cli_mode()`
//! BEFORE single-instance lock, SQLite state, or Tauri WebView creation) whenever invoked with:
//!   - `--antiads-native-host`
//!   - `chrome-extension://<allowed_id>/` (Chrome/Edge native messaging spawn convention)
//!   - `antiads@driveshift.app` (Firefox native messaging spawn convention)
//!
//! Protocol & Safety Invariants:
//! - F3 / 8.2: 4-byte native-endian (little-endian on x86_64 Windows) length prefix + UTF-8 JSON
//!   over strictly BINARY stdio (`_setmode(_O_BINARY)` on Windows). ZERO log lines on stdout!
//! - D5 / F2 / 8.3: Every outgoing host->browser frame is strictly `<= 1,048,576` bytes (1 MB).
//!   `inventory.get` paginates `<= 200` items/page with `cursor` / `next_cursor` ending in `null`.
//! - 8.5: Rotating file log ONLY (`%LOCALAPPDATA%\DriveShift\logs\antiads-nm-host.log`); clean
//!   exit 0 on stdin EOF or truncated input frame (no panic, no hang when browser closes).
//! - P1.4: Validates `chrome-extension://` argv origin against `ALLOWED_CHROMIUM_ORIGINS` and
//!   exposes ZERO arbitrary file-write operations (path traversal impossible).

use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

use drive_core::antiads::config::resolve_antiads_dir;
use drive_core::antiads::core_engine::compute_list_cache_key;
use drive_core::antiads::dns_sinkhole::inspect_doh_bypass_risks;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::dns_control::write_json_atomic;
use super::ipc_bridge::{ipc_session_path, IpcSessionInfo};
use super::win_ffi::utc_now_rfc3339;

pub const NATIVE_HOST_NAME: &str = "com.driveshift.antiads";
pub const FIREFOX_GECKO_ID: &str = "antiads@driveshift.app";

/// F5: Supports multiple origins so a future Chrome Web Store / Edge Add-ons ID can be appended
/// alongside the pinned unpacked ID (`lnnfahpphmneplcmmkjemehbikbpdjgk`) without breaking existing installs.
pub const ALLOWED_CHROMIUM_ORIGINS: &[&str] = &[
    "chrome-extension://lnnfahpphmneplcmmkjemehbikbpdjgk/",
];

pub const MAX_OUTGOING_FRAME_BYTES: usize = 1_048_576; // 1 MiB hard cap (Chrome host->browser limit)
pub const MAX_INCOMING_FRAME_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_INVENTORY_PAGE_SIZE: usize = 200;
pub const MAX_YT_RULES_OVERRIDE_BYTES: usize = 64 * 1024;
const LOG_ROTATE_BYTES: u64 = 1_048_576;

/// Risk #2 (F5 Store Continuity): Strictly validates a 32-character Chromium extension ID (`[a-p]{32}`).
/// Prevents wildcards, URLs, or arbitrary origins from ever entering `allowed_origins`.
pub fn is_valid_chromium_extension_id(id: &str) -> bool {
    let trimmed = id.trim();
    trimmed.len() == 32 && trimmed.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Normalizes either a bare 32-char ID or `chrome-extension://<id>/` into canonical origin form.
pub fn normalize_chromium_origin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let id = trimmed
        .strip_prefix("chrome-extension://")
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    if !is_valid_chromium_extension_id(id) {
        return Err(format!(
            "Invalid Chromium extension ID '{raw}' (must be exactly 32 lowercase [a-p] chars)"
        ));
    }
    Ok(format!("chrome-extension://{id}/"))
}

/// Loads pinned origin + any validated Store IDs (Chrome Web Store / Edge Add-ons) persisted in
/// `<nm_dir>/extra_origins.json` so a single signed binary supports unpacked + CWS + Edge Add-ons IDs.
pub fn load_allowed_chromium_origins_in(nm_dir: &Path) -> Vec<String> {
    let mut origins: Vec<String> = ALLOWED_CHROMIUM_ORIGINS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let extra_path = nm_dir.join("extra_origins.json");
    if let Ok(raw) = fs::read_to_string(&extra_path) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(raw.trim_start_matches('\u{feff}')) {
            for item in list {
                if let Ok(norm) = normalize_chromium_origin(&item) {
                    if !origins.iter().any(|o| o.eq_ignore_ascii_case(&norm)) {
                        origins.push(norm);
                    }
                }
            }
        }
    }
    origins
}

pub fn load_allowed_chromium_origins() -> Vec<String> {
    load_allowed_chromium_origins_in(&nm_manifest_dir())
}

pub const REG_KEY_CHROME: &str =
    r"HKCU\Software\Google\Chrome\NativeMessagingHosts\com.driveshift.antiads";
pub const REG_KEY_EDGE: &str =
    r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\com.driveshift.antiads";
pub const REG_KEY_FIREFOX: &str =
    r"HKCU\Software\Mozilla\NativeMessagingHosts\com.driveshift.antiads";

#[cfg(windows)]
extern "C" {
    fn _setmode(fd: i32, mode: i32) -> i32;
}

/// Forces C runtime stdin (fd 0) and stdout (fd 1) into binary mode (`_O_BINARY = 0x8000`) on Windows
/// so `\n` is NEVER translated to `\r\n`, preventing length-prefix corruption (F3 / 8.2).
pub fn ensure_stdio_binary_mode() {
    #[cfg(windows)]
    unsafe {
        const O_BINARY: i32 = 0x8000;
        let _ = _setmode(0, O_BINARY);
        let _ = _setmode(1, O_BINARY);
    }
}

/// Detects whether CLI arguments indicate Native Messaging host invocation.
pub fn is_native_host_invocation(args: &[String]) -> bool {
    args.iter().any(|a| {
        a == "--antiads-native-host"
            || a.starts_with("chrome-extension://")
            || a == FIREFOX_GECKO_ID
    })
}

/// P1.4 + Risk #2 (F5): Validates any `chrome-extension://` caller origin argument against
/// pinned + validated extra Store origins (`ALLOWED_CHROMIUM_ORIGINS` + `extra_origins.json`).
pub fn validate_caller_origin_with(
    args: &[String],
    allowed_origins: &[String],
) -> Result<Option<String>, String> {
    for arg in args {
        if arg.starts_with("chrome-extension://") {
            let normalized = normalize_chromium_origin(arg)?;
            if allowed_origins
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(&normalized))
            {
                return Ok(Some(normalized));
            }
            return Err(format!("Origin not in whitelist: {normalized}"));
        }
    }
    Ok(None)
}

pub fn validate_caller_origin(args: &[String]) -> Result<Option<String>, String> {
    let allowed = load_allowed_chromium_origins();
    validate_caller_origin_with(args, &allowed)
}

pub fn nm_manifest_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("DriveShift")
                .join("antiads")
                .join("nm");
        }
    }
    resolve_antiads_dir().join("nm")
}

pub fn nm_log_path() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("DriveShift")
                .join("logs")
                .join("antiads-nm-host.log");
        }
    }
    resolve_antiads_dir()
        .join("logs")
        .join("antiads-nm-host.log")
}

fn canonical_lists_dir_local() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            let local_dir = PathBuf::from(trimmed)
                .join("DriveShift")
                .join("antiads")
                .join("lists");
            if local_dir.join("antiads-domain-blocklist.txt").is_file() {
                return local_dir;
            }
        }
    }
    // Phase 3: Fresh-PC MSI install fallback — check bundled resources alongside driveshift-app.exe.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            for cand in [
                parent.join("resources").join("antiads").join("lists"),
                parent.join("antiads").join("lists"),
            ] {
                if cand.join("antiads-domain-blocklist.txt").is_file() {
                    return cand;
                }
            }
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("DriveShift")
                .join("antiads")
                .join("lists");
        }
    }
    resolve_antiads_dir().join("lists")
}

fn log_nm(level: &str, msg: &str) {
    let path = nm_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() >= LOG_ROTATE_BYTES {
            let rotated = path.with_extension("log.1");
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(&path, &rotated);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            f,
            "[{}] [pid={}] [{}] {}",
            utc_now_rfc3339(),
            std::process::id(),
            level,
            msg
        );
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameRead {
    Message(Vec<u8>),
    Eof,
    Truncated(String),
    TooLarge(usize),
}

/// Reads one Native Messaging binary frame (4-byte native-endian length + UTF-8 JSON bytes).
pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<FrameRead> {
    let mut header = [0u8; 4];
    let mut read_hdr = 0usize;
    while read_hdr < 4 {
        match reader.read(&mut header[read_hdr..]) {
            Ok(0) => {
                if read_hdr == 0 {
                    return Ok(FrameRead::Eof);
                }
                return Ok(FrameRead::Truncated(format!(
                    "truncated 4-byte length header ({read_hdr}/4 bytes)"
                )));
            }
            Ok(n) => read_hdr += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }

    let len = u32::from_ne_bytes(header) as usize;
    if len == 0 {
        return Ok(FrameRead::Truncated("zero-length frame".into()));
    }
    if len > MAX_INCOMING_FRAME_BYTES {
        return Ok(FrameRead::TooLarge(len));
    }

    let mut payload = vec![0u8; len];
    let mut read_body = 0usize;
    while read_body < len {
        match reader.read(&mut payload[read_body..]) {
            Ok(0) => {
                return Ok(FrameRead::Truncated(format!(
                    "truncated payload ({read_body}/{len} bytes)"
                )));
            }
            Ok(n) => read_body += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }

    Ok(FrameRead::Message(payload))
}

/// Writes one Native Messaging binary frame while strictly enforcing `<= 1 MB` (`MAX_OUTGOING_FRAME_BYTES`).
/// Returns the exact payload byte count written (excluding 4-byte header).
pub fn write_frame<W: Write>(writer: &mut W, value: &Value) -> io::Result<usize> {
    let mut bytes = serde_json::to_vec(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;

    if bytes.len() > MAX_OUTGOING_FRAME_BYTES {
        let attempted = bytes.len();
        log_nm(
            "WARN",
            &format!(
                "outgoing frame exceeded 1 MB cap ({attempted} > {MAX_OUTGOING_FRAME_BYTES}); clamping to FRAME_TOO_LARGE"
            ),
        );
        let err_val = json!({
            "v": 1,
            "ok": false,
            "error": "FRAME_TOO_LARGE",
            "attempted_bytes": attempted,
            "limit_bytes": MAX_OUTGOING_FRAME_BYTES
        });
        bytes = serde_json::to_vec(&err_val)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    }

    let len_u32 = u32::try_from(bytes.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "frame length overflow"))?;
    writer.write_all(&len_u32.to_ne_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()?;
    Ok(bytes.len())
}

#[derive(Debug, Deserialize)]
struct NmRequest {
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    op: Option<String>,
    #[serde(default)]
    cmd: Option<String>,
    #[serde(default)]
    cursor: Option<usize>,
    #[serde(default)]
    page: Option<usize>,
    #[serde(default)]
    page_size: Option<usize>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    on: Option<bool>,
    #[serde(default)]
    layer: Option<String>,
    #[serde(default)]
    echo: Option<String>,
    #[serde(default)]
    apply_system_dns: Option<bool>,
    #[serde(default)]
    allow_uac: Option<bool>,
    #[serde(default)]
    telemetry: Option<Value>,
}

/// Live session state kept across requests for a single native-host process lifetime.
pub struct NmHostSession {
    cached_domains: Option<Vec<String>>,
    lists_dir: PathBuf,
    ipc_session_file: PathBuf,
    caller_origin: Option<String>,
    max_frame_bytes_sent: usize,
}

impl Default for NmHostSession {
    fn default() -> Self {
        Self::new(canonical_lists_dir_local(), ipc_session_path())
    }
}

impl NmHostSession {
    pub fn new(lists_dir: PathBuf, ipc_session_file: PathBuf) -> Self {
        Self {
            cached_domains: None,
            lists_dir,
            ipc_session_file,
            caller_origin: None,
            max_frame_bytes_sent: 0,
        }
    }

    pub fn with_caller_origin(mut self, origin: Option<String>) -> Self {
        self.caller_origin = origin;
        self
    }

    fn load_domains(&mut self) -> &[String] {
        if self.cached_domains.is_none() {
            let p = self.lists_dir.join("antiads-domain-blocklist.txt");
            let list = match fs::read_to_string(&p) {
                Ok(text) => text
                    .trim_start_matches('\u{feff}')
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('!'))
                    .map(|l| l.trim_end_matches('.').to_string())
                    .collect(),
                Err(_) => Vec::new(),
            };
            self.cached_domains = Some(list);
        }
        self.cached_domains.as_deref().unwrap_or(&[])
    }

    fn query_live_app(&self, op: &str, payload: Value) -> Option<Value> {
        let raw = fs::read_to_string(&self.ipc_session_file).ok()?;
        let info: IpcSessionInfo = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
        let mut stream = TcpStream::connect(&info.addr).ok()?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

        let req = json!({
            "token": info.token,
            "op": op,
            "payload": payload,
        });
        let mut req_bytes = serde_json::to_vec(&req).ok()?;
        req_bytes.push(b'\n');
        stream.write_all(&req_bytes).ok()?;
        stream.flush().ok()?;

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 {
            return None;
        }
        serde_json::from_str::<Value>(line.trim()).ok()
    }

    pub fn handle_raw_json(&mut self, payload: &[u8]) -> Value {
        let text = match std::str::from_utf8(payload) {
            Ok(s) => s,
            Err(e) => {
                return json!({
                    "v": 1,
                    "ok": false,
                    "error": "INVALID_UTF8",
                    "detail": e.to_string(),
                });
            }
        };

        let req: NmRequest = match serde_json::from_str(text) {
            Ok(r) => r,
            Err(e) => {
                return json!({
                    "v": 1,
                    "ok": false,
                    "error": "INVALID_JSON",
                    "detail": e.to_string(),
                });
            }
        };

        let command = req
            .op
            .as_deref()
            .or(req.cmd.as_deref())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        let mut resp = match command.as_str() {
            "ping" => self.handle_ping(&req),
            "status" => self.handle_status(),
            "extension.heartbeat" | "heartbeat" => self.handle_extension_heartbeat(&req),
            "inventory.get" | "inventory" => self.handle_inventory(&req),
            "master.set" => self.handle_master_set(&req),
            "layer.set" | "toggle" => self.handle_layer_set(&req),
            "list_sync" => self.handle_list_sync(),
            "yt_rules.get" => self.handle_yt_rules_get(),
            _ => json!({
                "v": 1,
                "ok": false,
                "error": "UNKNOWN_COMMAND",
                "command": command,
            }),
        };

        if let Some(id) = req.id {
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("id".into(), id);
            }
        }
        resp
    }

    fn build_sanitized_heartbeat_payload(&self, tel: &Value) -> Value {
        let clamp_str = |key: &str, max_len: usize, fallback: &str| -> String {
            tel.get(key)
                .and_then(|v| v.as_str())
                .map(|s| s.trim().chars().take(max_len).collect::<String>())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| fallback.to_string())
        };
        let get_usize = |key: &str| -> usize {
            tel.get(key)
                .and_then(|v| v.as_u64())
                .map(|n| n.min(10_000_000) as usize)
                .unwrap_or(0)
        };
        let raw_ext_id = clamp_str("extension_id", 64, "");
        let ext_id = if is_valid_chromium_extension_id(&raw_ext_id)
            || raw_ext_id.eq_ignore_ascii_case(FIREFOX_GECKO_ID)
        {
            raw_ext_id
        } else if let Some(ref orig) = self.caller_origin {
            orig.strip_prefix("chrome-extension://")
                .unwrap_or(orig)
                .trim_end_matches('/')
                .to_string()
        } else {
            "lnnfahpphmneplcmmkjemehbikbpdjgk".to_string()
        };
        let origin = self
            .caller_origin
            .clone()
            .unwrap_or_else(|| {
                if ext_id.eq_ignore_ascii_case(FIREFOX_GECKO_ID) {
                    FIREFOX_GECKO_ID.to_string()
                } else {
                    format!("chrome-extension://{ext_id}/")
                }
            });

        json!({
            "connected": true,
            "extension_id": ext_id,
            "origin": origin,
            "extension_version": clamp_str("extension_version", 32, "0.1.0"),
            "enabled": tel.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false),
            "rules_loaded": get_usize("rules_loaded"),
            "rules_planned": get_usize("rules_planned"),
            "enabled_rulesets_count": get_usize("enabled_rulesets_count"),
            "total_rulesets_count": get_usize("total_rulesets_count"),
            "quota_available": get_usize("quota_available"),
            "quota_shortfall": get_usize("quota_shortfall"),
            "cosmetic_domains_count": get_usize("cosmetic_domains_count"),
            "cosmetic_selectors_total": get_usize("cosmetic_selectors_total"),
            "yt_hook_loaded": tel.get("yt_hook_loaded").and_then(|v| v.as_bool()).unwrap_or(false),
            "registered_scripts_count": get_usize("registered_scripts_count"),
            "host_pid": std::process::id(),
            "browser_hint": clamp_str("browser_hint", 96, "Chromium"),
            "last_seen_at": utc_now_rfc3339(),
        })
    }

    fn handle_extension_heartbeat(&self, req: &NmRequest) -> Value {
        let Some(tel) = req.telemetry.as_ref().filter(|v| v.is_object()) else {
            return json!({
                "v": 1,
                "ok": false,
                "error": "MISSING_TELEMETRY_OBJECT",
            });
        };
        let hb_payload = self.build_sanitized_heartbeat_payload(tel);
        let app_resp = self.query_live_app("antiads_extension_heartbeat", hb_payload.clone());
        match app_resp {
            Some(r) if r.get("ok").and_then(|v| v.as_bool()) == Some(true) => json!({
                "v": 1,
                "ok": true,
                "app_connected": true,
                "host_pid": std::process::id(),
                "heartbeat": hb_payload,
                "status": r.get("value").cloned().unwrap_or(Value::Null),
            }),
            Some(r) => json!({
                "v": 1,
                "ok": false,
                "app_connected": true,
                "host_pid": std::process::id(),
                "error": r.get("error").cloned().unwrap_or_else(|| json!("HEARTBEAT_IPC_ERROR")),
            }),
            None => json!({
                "v": 1,
                "ok": true,
                "app_connected": false,
                "host_pid": std::process::id(),
                "heartbeat": hb_payload,
            }),
        }
    }

    fn handle_ping(&self, req: &NmRequest) -> Value {
        if let Some(tel) = req.telemetry.as_ref().filter(|v| v.is_object()) {
            let hb_payload = self.build_sanitized_heartbeat_payload(tel);
            let _ = self.query_live_app("antiads_extension_heartbeat", hb_payload);
        }
        let app_resp = self.query_live_app("ping", json!({}));
        let app_connected = app_resp
            .as_ref()
            .and_then(|v| v.get("ok"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let app_pid = app_resp.as_ref().and_then(|v| v.get("pid")).cloned();
        let status_val = app_resp
            .as_ref()
            .and_then(|v| v.get("value"))
            .and_then(|v| v.get("status"))
            .cloned();
        let layers = status_val
            .as_ref()
            .map(|st| {
                json!({
                    "master": st.get("master").cloned().unwrap_or(Value::Null),
                    "a": st.get("layer_a").cloned().unwrap_or(Value::Null),
                    "b": st.get("layer_b").cloned().unwrap_or(Value::Null),
                    "c": st.get("layer_c").cloned().unwrap_or(Value::Null),
                    "d": st.get("layer_d").cloned().unwrap_or(Value::Null),
                })
            })
            .unwrap_or_else(|| {
                json!({
                    "master": "OFF",
                    "a": "OFF",
                    "b": "OFF",
                    "c": "OFF",
                    "d": "OFF",
                })
            });

        let mut out = json!({
            "v": 1,
            "ok": true,
            "pong": true,
            "app": env!("CARGO_PKG_VERSION"),
            "version": env!("CARGO_PKG_VERSION"),
            "pid": std::process::id(),
            "app_connected": app_connected,
            "app_pid": app_pid.unwrap_or(Value::Null),
            "layers": layers,
        });
        if let Some(echo) = &req.echo {
            if let Some(obj) = out.as_object_mut() {
                obj.insert("echo".into(), Value::String(echo.clone()));
            }
        }
        out
    }

    fn handle_status(&self) -> Value {
        let doh = inspect_doh_bypass_risks();
        if let Some(resp) = self.query_live_app("antiads_status", json!({})) {
            if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let status_val = resp.get("value").cloned().unwrap_or(Value::Null);
                let warp_active = status_val
                    .get("warp_detected")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                return json!({
                    "v": 1,
                    "ok": true,
                    "app_connected": true,
                    "host_pid": std::process::id(),
                    "status": status_val,
                    "doh_bypass": doh,
                    "effective_protection": {
                        "browser_layer_cd_bypasses_doh_and_warp": true,
                        "os_layer_b_bypassed_by_warp": warp_active,
                        "os_layer_b_bypassed_by_browser_doh": doh.bypass_detected,
                        "note": "Extension DNR + yt-hook (Layer C/D) runs inside the browser BEFORE DoH/WARP and remains effective for YouTube & web even when OS Layer B is bypassed."
                    }
                });
            }
        }
        json!({
            "v": 1,
            "ok": true,
            "app_connected": false,
            "host_pid": std::process::id(),
            "doh_bypass": doh,
            "effective_protection": {
                "browser_layer_cd_bypasses_doh_and_warp": true,
                "os_layer_b_bypassed_by_warp": false,
                "os_layer_b_bypassed_by_browser_doh": doh.bypass_detected,
                "note": "Extension DNR + yt-hook (Layer C/D) runs inside the browser BEFORE DoH/WARP and remains effective for YouTube & web even when OS Layer B is bypassed."
            },
            "status": {
                "master": "OFF",
                "layer_a": "OFF",
                "layer_b": "OFF",
                "layer_c": "OFF",
                "layer_d": "OFF",
                "dns_owner": "SYSTEM",
                "reason_code": "APP_NOT_RUNNING",
                "detail": "DriveShift desktop app is not currently running",
            }
        })
    }

    fn handle_inventory(&mut self, req: &NmRequest) -> Value {
        let requested_page_size = req.page_size.unwrap_or(MAX_INVENTORY_PAGE_SIZE);
        let clamped = requested_page_size > MAX_INVENTORY_PAGE_SIZE || requested_page_size == 0;
        let page_size = requested_page_size.clamp(1, MAX_INVENTORY_PAGE_SIZE);

        let cursor = match (req.cursor, req.page) {
            (Some(c), _) => c,
            (None, Some(p)) => p.saturating_mul(page_size),
            (None, None) => 0,
        };

        let summary = if cursor == 0 {
            self.query_live_app("antiads_inventory", json!({}))
                .and_then(|r| {
                    if r.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                        r.get("value").cloned()
                    } else {
                        None
                    }
                })
        } else {
            None
        };

        let domains = self.load_domains();
        let total_items = domains.len();
        let start = cursor.min(total_items);
        let end = start.saturating_add(page_size).min(total_items);
        let next_cursor = if end < total_items { Some(end) } else { None };

        let items: Vec<Value> = domains[start..end]
            .iter()
            .enumerate()
            .map(|(offset, dom)| {
                json!({
                    "i": start + offset,
                    "k": "layer_b_domain",
                    "d": dom,
                })
            })
            .collect();

        let mut out = json!({
            "v": 1,
            "ok": true,
            "host_pid": std::process::id(),
            "cursor": start,
            "next_cursor": next_cursor,
            "page_size": page_size,
            "clamped": clamped,
            "total_items": total_items,
            "count": items.len(),
            "items": items,
        });
        if let Some(sum) = summary {
            if let Some(obj) = out.as_object_mut() {
                obj.insert("summary".into(), sum);
            }
        }
        out
    }

    fn handle_master_set(&self, req: &NmRequest) -> Value {
        let Some(enabled) = req.enabled.or(req.on) else {
            return json!({
                "v": 1,
                "ok": false,
                "error": "MISSING_ENABLED_BOOL",
            });
        };

        let apply_sys = req.apply_system_dns.unwrap_or(false);
        let allow_uac = req.allow_uac.unwrap_or(false);

        let app_resp = if enabled {
            self.query_live_app(
                "antiads_enable",
                json!({
                    "options": {
                        "enableLayerA": true,
                        "enableLayerB": true,
                        "applySystemDns": apply_sys,
                        "allowUac": allow_uac,
                    }
                }),
            )
        } else {
            self.query_live_app(
                "antiads_disable",
                json!({
                    "options": {
                        "allowUac": allow_uac,
                    }
                }),
            )
        };

        match app_resp {
            Some(r) if r.get("ok").and_then(|v| v.as_bool()) == Some(true) => json!({
                "v": 1,
                "ok": true,
                "enabled": enabled,
                "app_connected": true,
                "host_pid": std::process::id(),
                "app_pid": r.get("pid").cloned().unwrap_or(Value::Null),
                "status": r.get("value").and_then(|v| v.get("status")).cloned().unwrap_or(Value::Null),
            }),
            Some(r) => json!({
                "v": 1,
                "ok": false,
                "enabled": enabled,
                "app_connected": true,
                "error": r.get("error").cloned().unwrap_or_else(|| json!("APP_IPC_ERROR")),
            }),
            None => json!({
                "v": 1,
                "ok": false,
                "enabled": enabled,
                "app_connected": false,
                "error": "APP_NOT_RUNNING",
            }),
        }
    }

    fn handle_layer_set(&self, req: &NmRequest) -> Value {
        let layer = req
            .layer
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let Some(enabled) = req.enabled.or(req.on) else {
            return json!({
                "v": 1,
                "ok": false,
                "error": "MISSING_ENABLED_BOOL",
            });
        };
        if !matches!(layer.as_str(), "a" | "b" | "c" | "d") {
            return json!({
                "v": 1,
                "ok": false,
                "error": "INVALID_LAYER",
                "layer": layer,
            });
        }

        if matches!(layer.as_str(), "c" | "d") {
            return json!({
                "v": 1,
                "ok": true,
                "layer": layer,
                "enabled": enabled,
                "extension_managed": true,
                "host_pid": std::process::id(),
            });
        }

        // Preserve sibling desktop layer (A or B) from current live status.
        let cur_status = self.query_live_app("antiads_status", json!({}));
        let Some(cur_ok) = cur_status.filter(|r| r.get("ok").and_then(|v| v.as_bool()) == Some(true)) else {
            return json!({
                "v": 1,
                "ok": false,
                "layer": layer,
                "enabled": enabled,
                "app_connected": false,
                "error": "APP_NOT_RUNNING",
            });
        };

        let st = cur_ok.get("value").unwrap_or(&Value::Null);
        let is_active = |k: &str| {
            matches!(
                st.get(k).and_then(|v| v.as_str()),
                Some("ON" | "DEGRADED" | "STARTING")
            )
        };
        let mut next_a = is_active("layer_a");
        let mut next_b = is_active("layer_b");
        if layer == "a" {
            next_a = enabled;
        } else {
            next_b = enabled;
        }

        let res = if !next_a && !next_b {
            self.query_live_app("antiads_disable", json!({ "options": { "allowUac": false } }))
        } else {
            self.query_live_app(
                "antiads_enable",
                json!({
                    "options": {
                        "enableLayerA": next_a,
                        "enableLayerB": next_b,
                        "applySystemDns": req.apply_system_dns.unwrap_or(false),
                        "allowUac": req.allow_uac.unwrap_or(false),
                    }
                }),
            )
        };

        match res {
            Some(r) if r.get("ok").and_then(|v| v.as_bool()) == Some(true) => json!({
                "v": 1,
                "ok": true,
                "layer": layer,
                "enabled": enabled,
                "app_connected": true,
                "host_pid": std::process::id(),
                "status": r.get("value").and_then(|v| v.get("status")).cloned().unwrap_or(Value::Null),
            }),
            Some(r) => json!({
                "v": 1,
                "ok": false,
                "layer": layer,
                "enabled": enabled,
                "error": r.get("error").cloned().unwrap_or_else(|| json!("APP_IPC_ERROR")),
            }),
            None => json!({
                "v": 1,
                "ok": false,
                "layer": layer,
                "enabled": enabled,
                "error": "APP_NOT_RUNNING",
            }),
        }
    }

    fn handle_list_sync(&self) -> Value {
        let inspect = |filename: &str| -> Value {
            let p = self.lists_dir.join(filename);
            match fs::read_to_string(&p) {
                Ok(text) => {
                    let lines = text.lines().count();
                    let bytes = text.len();
                    let hash = compute_list_cache_key(&text, &[]);
                    json!({
                        "present": true,
                        "lines": lines,
                        "bytes": bytes,
                        "sha256": hash,
                    })
                }
                Err(_) => json!({ "present": false }),
            }
        };

        json!({
            "v": 1,
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "layer_a": inspect("merged_real_lists.txt"),
            "layer_b": inspect("antiads-domain-blocklist.txt"),
        })
    }

    /// Risk #1 Mitigation: Serves strictly declarative, schema-filtered YouTube JSON override keys
    /// from `<lists_dir>/yt-rules-override.json` (<= 64 KB, ZERO remote JS / ZERO arbitrary paths).
    fn handle_yt_rules_get(&self) -> Value {
        let path = self.lists_dir.join("yt-rules-override.json");
        let meta = match fs::metadata(&path) {
            Ok(m) if m.is_file() => m,
            _ => {
                return json!({
                    "v": 1,
                    "ok": true,
                    "present": false,
                    "rules": {},
                });
            }
        };
        if meta.len() as usize > MAX_YT_RULES_OVERRIDE_BYTES {
            return json!({
                "v": 1,
                "ok": false,
                "error": "YT_RULES_OVERRIDE_TOO_LARGE",
                "bytes": meta.len(),
                "limit_bytes": MAX_YT_RULES_OVERRIDE_BYTES,
            });
        }
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                return json!({
                    "v": 1,
                    "ok": false,
                    "error": "YT_RULES_READ_ERROR",
                    "detail": e.to_string(),
                });
            }
        };
        let parsed: Value = match serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
            Ok(v) if v.is_object() => v,
            _ => {
                return json!({
                    "v": 1,
                    "ok": false,
                    "error": "YT_RULES_INVALID_JSON",
                });
            }
        };

        let filter_idents = |key: &str, cap: usize| -> Vec<String> {
            parsed
                .get(key)
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| item.as_str())
                        .filter(|s| {
                            (2..=80).contains(&s.len())
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                        })
                        .take(cap)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };

        let version = parsed
            .get("version")
            .and_then(|v| v.as_str())
            .map(|s| s.chars().take(64).collect::<String>());

        json!({
            "v": 1,
            "ok": true,
            "present": true,
            "rules": {
                "version": version,
                "extraPlayerAdKeys": filter_idents("extraPlayerAdKeys", 64),
                "extraNextAdKeys": filter_idents("extraNextAdKeys", 64),
                "extraFeedAdWrapperKeys": filter_idents("extraFeedAdWrapperKeys", 128),
                "extraEnforcementKeys": filter_idents("extraEnforcementKeys", 32),
            }
        })
    }

    pub fn run_loop<R: Read, W: Write>(&mut self, reader: &mut R, writer: &mut W) -> i32 {
        loop {
            match read_frame(reader) {
                Ok(FrameRead::Eof) => {
                    log_nm(
                        "INFO",
                        &format!(
                            "stdin EOF — exiting cleanly (max_frame_bytes_sent={})",
                            self.max_frame_bytes_sent
                        ),
                    );
                    return 0;
                }
                Ok(FrameRead::Truncated(reason)) => {
                    log_nm(
                        "WARN",
                        &format!("truncated/incomplete input frame ({reason}) — exiting cleanly without crash"),
                    );
                    return 0;
                }
                Ok(FrameRead::TooLarge(len)) => {
                    log_nm("WARN", &format!("incoming frame too large ({len} bytes)"));
                    let err = json!({
                        "v": 1,
                        "ok": false,
                        "error": "INCOMING_FRAME_TOO_LARGE",
                        "length": len,
                        "limit_bytes": MAX_INCOMING_FRAME_BYTES,
                    });
                    let _ = write_frame(writer, &err);
                    return 0;
                }
                Ok(FrameRead::Message(payload)) => {
                    let resp = self.handle_raw_json(&payload);
                    match write_frame(writer, &resp) {
                        Ok(written) => {
                            if written > self.max_frame_bytes_sent {
                                self.max_frame_bytes_sent = written;
                            }
                        }
                        Err(e) => {
                            log_nm("WARN", &format!("stdout write error (browser closed?): {e}"));
                            return 0;
                        }
                    }
                }
                Err(e) => {
                    log_nm("WARN", &format!("stdin read error: {e}"));
                    return 0;
                }
            }
        }
    }
}

/// Entrypoint called from `maybe_handle_cli_mode()` for stdio Native Messaging host sessions.
pub fn run_stdio_host(args: &[String]) -> i32 {
    ensure_stdio_binary_mode();
    let validated_origin = match validate_caller_origin(args) {
        Ok(origin) => {
            log_nm(
                "INFO",
                &format!(
                    "native host started (origin={:?}, args_count={})",
                    origin,
                    args.len()
                ),
            );
            origin
        }
        Err(reason) => {
            log_nm("ERROR", &format!("rejected caller origin: {reason}"));
            return 1;
        }
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut session = NmHostSession::default().with_caller_origin(validated_origin);
    session.run_loop(&mut reader, &mut writer)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NmInstallReport {
    pub host_name: String,
    pub host_exe: String,
    pub manifest_dir: String,
    pub chromium_manifest: String,
    pub firefox_manifest: String,
    pub registry_keys: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub allowed_extensions: Vec<String>,
}

/// Writes Chromium + Firefox native messaging manifests under `%LOCALAPPDATA%\DriveShift\antiads\nm\`
/// and registers the 3 HKCU registry keys (Chrome, Edge, Firefox — zero admin required, F4 / 8.1).
/// Supports optional extra Store extension IDs (`extra_origins`) so Chrome Web Store & Edge Add-ons
/// builds share the exact same signed desktop binary seamlessly (F5 / Risk #2).
pub fn install_native_messaging_host_with_extra_origins(
    host_exe: &Path,
    extra_ids_or_origins: &[String],
) -> Result<NmInstallReport, String> {
    let dir = nm_manifest_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed creating manifest dir {}: {e}", dir.display()))?;

    let mut extra_norm: Vec<String> = Vec::new();
    for raw in extra_ids_or_origins {
        let norm = normalize_chromium_origin(raw)?;
        if !extra_norm.iter().any(|x| x.eq_ignore_ascii_case(&norm)) {
            extra_norm.push(norm);
        }
    }
    if !extra_norm.is_empty() {
        let extra_path = dir.join("extra_origins.json");
        let mut merged_extra = load_allowed_chromium_origins_in(&dir)
            .into_iter()
            .filter(|o| !ALLOWED_CHROMIUM_ORIGINS.iter().any(|p| p.eq_ignore_ascii_case(o)))
            .collect::<Vec<_>>();
        for o in extra_norm {
            if !merged_extra.iter().any(|x| x.eq_ignore_ascii_case(&o)) {
                merged_extra.push(o);
            }
        }
        write_json_atomic(&extra_path, &merged_extra)
            .map_err(|e| format!("Failed writing {}: {e}", extra_path.display()))?;
    }

    let exe_str = host_exe.display().to_string();
    let chromium_path = dir.join("com.driveshift.antiads.chromium.json");
    let firefox_path = dir.join("com.driveshift.antiads.firefox.json");

    let allowed_origins = load_allowed_chromium_origins_in(&dir);
    let allowed_extensions = vec![FIREFOX_GECKO_ID.to_string()];

    let chromium_manifest = json!({
        "name": NATIVE_HOST_NAME,
        "description": "DriveShift Anti-Ads Native Messaging Host",
        "path": exe_str,
        "type": "stdio",
        "allowed_origins": allowed_origins,
    });
    let firefox_manifest = json!({
        "name": NATIVE_HOST_NAME,
        "description": "DriveShift Anti-Ads Native Messaging Host",
        "path": exe_str,
        "type": "stdio",
        "allowed_extensions": allowed_extensions,
    });

    write_json_atomic(&chromium_path, &chromium_manifest)
        .map_err(|e| format!("Failed writing {}: {e}", chromium_path.display()))?;
    write_json_atomic(&firefox_path, &firefox_manifest)
        .map_err(|e| format!("Failed writing {}: {e}", firefox_path.display()))?;

    #[cfg(windows)]
    {
        let reg_pairs = [
            (REG_KEY_CHROME, chromium_path.display().to_string()),
            (REG_KEY_EDGE, chromium_path.display().to_string()),
            (REG_KEY_FIREFOX, firefox_path.display().to_string()),
        ];
        for (key, val) in reg_pairs {
            let status = Command::new("reg.exe")
                .args(["add", key, "/ve", "/t", "REG_SZ", "/d", &val, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed invoking reg.exe for {key}: {e}"))?;
            if !status.status.success() {
                return Err(format!(
                    "reg.exe add failed for {key}: {}",
                    String::from_utf8_lossy(&status.stderr)
                ));
            }
        }
    }

    Ok(NmInstallReport {
        host_name: NATIVE_HOST_NAME.to_string(),
        host_exe: exe_str,
        manifest_dir: dir.display().to_string(),
        chromium_manifest: chromium_path.display().to_string(),
        firefox_manifest: firefox_path.display().to_string(),
        registry_keys: vec![
            REG_KEY_CHROME.to_string(),
            REG_KEY_EDGE.to_string(),
            REG_KEY_FIREFOX.to_string(),
        ],
        allowed_origins,
        allowed_extensions,
    })
}

/// Phase 2 (1a): Zero-admin, idempotent startup auto-registration of the HKCU Native Messaging Host
/// for `current_exe()`. Preserves any validated Store IDs in `extra_origins.json`.
/// Fast-paths in <1 ms when both manifests already match `current_exe()` and all 3 HKCU keys exist.
pub fn ensure_native_messaging_registered_for_current_exe() -> Result<bool, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Failed resolving current_exe for native messaging: {e}"))?;
    let dir = nm_manifest_dir();
    if is_nm_already_registered_for(&dir, &exe) {
        return Ok(false);
    }
    install_native_messaging_host_with_extra_origins(&exe, &[])?;
    Ok(true)
}

fn manifest_points_to_exe(manifest_path: &Path, exe: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return false;
    };
    v.get("path")
        .and_then(|p| p.as_str())
        .is_some_and(|p| p.eq_ignore_ascii_case(&exe.display().to_string()))
}

fn is_nm_already_registered_for(dir: &Path, exe: &Path) -> bool {
    let chromium = dir.join("com.driveshift.antiads.chromium.json");
    let firefox = dir.join("com.driveshift.antiads.firefox.json");
    if !manifest_points_to_exe(&chromium, exe) || !manifest_points_to_exe(&firefox, exe) {
        return false;
    }
    #[cfg(windows)]
    {
        for key in [REG_KEY_CHROME, REG_KEY_EDGE, REG_KEY_FIREFOX] {
            let ok = Command::new("reg.exe")
                .args(["query", key, "/ve"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if !ok {
                return false;
            }
        }
    }
    true
}

/// Removes all 3 HKCU native messaging registry keys + `%LOCALAPPDATA%\DriveShift\antiads\nm\` manifests (P1.3 / P5.2).
pub fn uninstall_native_messaging_host() -> Result<(), String> {
    #[cfg(windows)]
    {
        for key in [REG_KEY_CHROME, REG_KEY_EDGE, REG_KEY_FIREFOX] {
            let _ = Command::new("reg.exe")
                .args(["delete", key, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
    let dir = nm_manifest_dir();
    if dir.exists() {
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("Failed removing {}: {e}", dir.display()))?;
    }
    Ok(())
}

/// P5.2 full uninstall cleanup report returned by `--antiads-uninstall-cleanup`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallCleanupReport {
    pub ok: bool,
    pub action: String,
    pub registry_keys_deleted: Vec<String>,
    pub removed_paths: Vec<String>,
    pub missing_paths: Vec<String>,
    pub shortcuts_removed: Vec<String>,
    pub errors: Vec<String>,
    pub extension_auto_uninstall_supported: bool,
    pub manual_extension_removal_guide: Vec<String>,
}

/// P5.2: Full Anti-Ads uninstall cleanup invoked by WiX MSI CustomAction (`--antiads-uninstall-cleanup`):
/// removes HKCU native host registry keys (Chrome/Edge/Firefox), manifest JSON files,
/// ruleset caches & local lists, leftover WAL/IPC files, and DriveShift tray/startup shortcuts.
/// Browser extensions cannot be removed by MSI; returns explicit manual removal instructions.
pub fn uninstall_antiads_artifacts() -> UninstallCleanupReport {
    let local_driveshift = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| PathBuf::from(s).join("DriveShift"))
        .unwrap_or_else(|| resolve_antiads_dir().parent().unwrap_or_else(|| Path::new(".")).to_path_buf());

    let roaming_antiads = resolve_antiads_dir();
    let roaming_driveshift = roaming_antiads
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| roaming_antiads.clone());

    let startup_dir = std::env::var("APPDATA")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| {
            PathBuf::from(s)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
        });

    uninstall_antiads_artifacts_in(
        &local_driveshift,
        &roaming_driveshift,
        startup_dir.as_deref(),
        true,
    )
}

pub fn uninstall_antiads_artifacts_in(
    local_driveshift_dir: &Path,
    roaming_driveshift_dir: &Path,
    startup_dir: Option<&Path>,
    remove_registry: bool,
) -> UninstallCleanupReport {
    let mut registry_keys_deleted = Vec::new();
    let mut removed_paths = Vec::new();
    let mut missing_paths = Vec::new();
    let mut shortcuts_removed = Vec::new();
    let mut errors = Vec::new();

    if remove_registry {
        #[cfg(windows)]
        {
            for key in [REG_KEY_CHROME, REG_KEY_EDGE, REG_KEY_FIREFOX] {
                match Command::new("reg.exe")
                    .args(["delete", key, "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                {
                    Ok(_) => registry_keys_deleted.push(key.to_string()),
                    Err(e) => errors.push(format!("reg delete {key}: {e}")),
                }
            }
        }
    }

    let dirs_to_remove = [
        local_driveshift_dir.join("antiads").join("nm"),
        local_driveshift_dir.join("antiads").join("lists"),
        roaming_driveshift_dir.join("antiads").join("cache"),
        roaming_driveshift_dir.join("antiads").join("lists"),
    ];
    for dir in &dirs_to_remove {
        if dir.exists() {
            match fs::remove_dir_all(dir) {
                Ok(()) => removed_paths.push(dir.display().to_string()),
                Err(e) => errors.push(format!("remove_dir_all {}: {e}", dir.display())),
            }
        } else {
            missing_paths.push(dir.display().to_string());
        }
    }

    let files_to_remove = [
        roaming_driveshift_dir.join("antiads").join("dns_pending.json"),
        roaming_driveshift_dir.join("antiads").join("ipc_session.json"),
        roaming_driveshift_dir.join("antiads").join("dns_apply_result.json"),
        roaming_driveshift_dir.join("antiads").join("dns_apply_payload.json"),
        local_driveshift_dir.join("logs").join("antiads-nm-host.log"),
        local_driveshift_dir.join("logs").join("antiads-nm-host.log.1"),
    ];
    for file in &files_to_remove {
        if file.is_file() {
            match fs::remove_file(file) {
                Ok(()) => removed_paths.push(file.display().to_string()),
                Err(e) => errors.push(format!("remove_file {}: {e}", file.display())),
            }
        } else {
            missing_paths.push(file.display().to_string());
        }
    }

    // Best-effort removal of empty `antiads` parent folders without touching unrelated data.
    for maybe_empty in [
        local_driveshift_dir.join("antiads"),
        roaming_driveshift_dir.join("antiads"),
    ] {
        let _ = fs::remove_dir(&maybe_empty);
    }

    // Remove DriveShift tray/startup shortcut(s) if present in user Startup folder.
    if let Some(sdir) = startup_dir {
        if let Ok(entries) = fs::read_dir(sdir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if fname.starts_with("driveshift") && fname.ends_with(".lnk") && path.is_file() {
                    match fs::remove_file(&path) {
                        Ok(()) => shortcuts_removed.push(path.display().to_string()),
                        Err(e) => errors.push(format!("remove shortcut {}: {e}", path.display())),
                    }
                }
            }
        }
    }

    UninstallCleanupReport {
        ok: errors.is_empty(),
        action: "antiads_uninstall_cleanup".to_string(),
        registry_keys_deleted,
        removed_paths,
        missing_paths,
        shortcuts_removed,
        errors,
        extension_auto_uninstall_supported: false,
        manual_extension_removal_guide: vec![
            "Browser extensions cannot be automatically removed by the Windows MSI uninstaller (P5.2).".into(),
            "Chrome: open chrome://extensions -> locate 'DriveShift Anti-Ads' (ID: lnnfahpphmneplcmmkjemehbikbpdjgk) -> click Remove.".into(),
            "Edge: open edge://extensions -> locate 'DriveShift Anti-Ads' (ID: lnnfahpphmneplcmmkjemehbikbpdjgk) -> click Remove.".into(),
            "Firefox: open about:addons -> Extensions -> locate 'DriveShift Anti-Ads' (antiads@driveshift.app) -> click Remove.".into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn encode_frame_raw(val: &Value) -> Vec<u8> {
        let mut buf = Vec::new();
        write_frame(&mut buf, val).unwrap();
        buf
    }

    #[test]
    fn nm_binary_framing_roundtrips_newlines_and_multibyte_utf8_without_crlf_corruption() {
        let payload = "Xin chào Tiếng Việt 🛡️\nline2\r\nline3\n日本語🚀";
        let req = json!({ "v": 1, "id": 1, "op": "ping", "echo": payload });
        let input_bytes = encode_frame_raw(&req);

        // Verify exact 4-byte little-endian header length equals raw UTF-8 JSON byte count.
        let hdr_len = u32::from_ne_bytes([
            input_bytes[0],
            input_bytes[1],
            input_bytes[2],
            input_bytes[3],
        ]) as usize;
        assert_eq!(hdr_len, input_bytes.len() - 4);

        let mut reader = Cursor::new(input_bytes);
        let mut writer = Vec::new();
        let tmp = std::env::temp_dir().join(format!(
            "ds_nm_utf8_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        let mut session = NmHostSession::new(tmp.clone(), tmp.join("no_ipc.json"));
        let exit_code = session.run_loop(&mut reader, &mut writer);
        assert_eq!(exit_code, 0);

        let mut out_reader = Cursor::new(writer);
        let FrameRead::Message(resp_bytes) = read_frame(&mut out_reader).unwrap() else {
            panic!("expected reply frame");
        };
        let resp: Value = serde_json::from_slice(&resp_bytes).unwrap();
        assert_eq!(resp["ok"], true);
        assert_eq!(resp["pong"], true);
        assert_eq!(resp["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(resp["echo"], payload);
        assert_eq!(read_frame(&mut out_reader).unwrap(), FrameRead::Eof);
    }

    #[test]
    fn nm_enforces_1mb_hard_cap_on_outgoing_frames() {
        let huge = "A".repeat(MAX_OUTGOING_FRAME_BYTES + 1024);
        let mut out = Vec::new();
        let written = write_frame(&mut out, &json!({ "blob": huge })).unwrap();
        assert!(written <= MAX_OUTGOING_FRAME_BYTES);

        let mut reader = Cursor::new(out);
        let FrameRead::Message(bytes) = read_frame(&mut reader).unwrap() else {
            panic!("expected error frame");
        };
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["error"], "FRAME_TOO_LARGE");
        assert!(v["attempted_bytes"].as_u64().unwrap() > MAX_OUTGOING_FRAME_BYTES as u64);
    }

    #[test]
    fn nm_inventory_pagination_clamps_200_and_terminates_with_null_next_cursor() {
        let tmp = std::env::temp_dir().join(format!(
            "ds_nm_page_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&tmp).unwrap();
        let mut blocklist = String::new();
        for i in 0..450 {
            blocklist.push_str(&format!("ad-{i:04}.example.test.\n"));
        }
        fs::write(tmp.join("antiads-domain-blocklist.txt"), &blocklist).unwrap();

        let mut session = NmHostSession::new(tmp.clone(), tmp.join("no_ipc.json"));
        let mut cursor = Some(0usize);
        let mut pages = 0usize;
        let mut collected = 0usize;
        let mut max_bytes = 0usize;

        while let Some(c) = cursor {
            // Request an oversized page_size=999 on page 0 to prove server clamps to <= 200.
            let req = json!({ "v": 1, "op": "inventory.get", "cursor": c, "page_size": 999 });
            let mut in_buf = Cursor::new(encode_frame_raw(&req));
            let mut out_buf = Vec::new();
            assert_eq!(session.run_loop(&mut in_buf, &mut out_buf), 0);

            let mut rd = Cursor::new(out_buf);
            let FrameRead::Message(bytes) = read_frame(&mut rd).unwrap() else {
                panic!("missing page reply");
            };
            assert!(bytes.len() <= MAX_OUTGOING_FRAME_BYTES);
            max_bytes = max_bytes.max(bytes.len());
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(v["ok"], true);
            assert_eq!(v["page_size"], 200);
            assert_eq!(v["clamped"], true);
            assert_eq!(v["total_items"], 450);
            let count = v["items"].as_array().unwrap().len();
            assert!(count <= 200);
            collected += count;
            pages += 1;
            cursor = v["next_cursor"].as_u64().map(|n| n as usize);
        }

        assert_eq!(pages, 3); // 200 + 200 + 50
        assert_eq!(collected, 450);
        assert!(max_bytes < 64 * 1024);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn nm_survives_truncated_frame_and_rejects_unknown_commands_and_foreign_origins() {
        // 1. Truncated payload (claims 100 bytes, only 10 present) -> clean exit 0, no panic!
        let mut trunc = Vec::new();
        trunc.extend_from_slice(&100u32.to_ne_bytes());
        trunc.extend_from_slice(b"{\"op\":\"pin");
        let mut rd = Cursor::new(trunc);
        let mut wr = Vec::new();
        let tmp = std::env::temp_dir().join("ds_nm_trunc_test");
        let mut session = NmHostSession::new(tmp.clone(), tmp.join("no_ipc.json"));
        assert_eq!(session.run_loop(&mut rd, &mut wr), 0);
        assert!(wr.is_empty());

        // 2. Unknown / path-traversal command -> UNKNOWN_COMMAND, stays alive for next ping!
        let mut seq = encode_frame_raw(&json!({ "op": "write_file", "path": "../../evil.txt" }));
        seq.extend_from_slice(&encode_frame_raw(&json!({ "op": "ping" })));
        let mut rd2 = Cursor::new(seq);
        let mut wr2 = Vec::new();
        assert_eq!(session.run_loop(&mut rd2, &mut wr2), 0);

        let mut out_rd = Cursor::new(wr2);
        let FrameRead::Message(b1) = read_frame(&mut out_rd).unwrap() else { panic!() };
        let v1: Value = serde_json::from_slice(&b1).unwrap();
        assert_eq!(v1["ok"], false);
        assert_eq!(v1["error"], "UNKNOWN_COMMAND");

        let FrameRead::Message(b2) = read_frame(&mut out_rd).unwrap() else { panic!() };
        let v2: Value = serde_json::from_slice(&b2).unwrap();
        assert_eq!(v2["ok"], true);
        assert_eq!(v2["pong"], true);

        // 3. Origin whitelist enforcement (P1.4)
        assert!(validate_caller_origin(&[
            "chrome-extension://lnnfahpphmneplcmmkjemehbikbpdjgk/".into()
        ])
        .is_ok());
        assert!(validate_caller_origin(&[
            "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/".into()
        ])
        .is_err());
    }

    #[test]
    fn nm_uninstall_cleanup_removes_manifests_cache_wal_and_shortcuts_without_touching_foreign_files() {
        let base = std::env::temp_dir().join(format!(
            "ds_p5_uninstall_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        let local_ds = base.join("Local").join("DriveShift");
        let roaming_ds = base.join("Roaming").join("DriveShift");
        let startup = base.join("Startup");

        fs::create_dir_all(local_ds.join("antiads").join("nm")).unwrap();
        fs::create_dir_all(local_ds.join("antiads").join("lists")).unwrap();
        fs::create_dir_all(local_ds.join("logs")).unwrap();
        fs::create_dir_all(roaming_ds.join("antiads").join("cache")).unwrap();
        fs::create_dir_all(&startup).unwrap();

        fs::write(
            local_ds.join("antiads").join("nm").join("com.driveshift.antiads.chromium.json"),
            "{}",
        )
        .unwrap();
        fs::write(
            local_ds.join("antiads").join("lists").join("antiads-domain-blocklist.txt"),
            "ad.test.\n",
        )
        .unwrap();
        fs::write(local_ds.join("logs").join("antiads-nm-host.log"), "log\n").unwrap();
        fs::write(roaming_ds.join("antiads").join("cache").join("engine.bin"), b"bin").unwrap();
        fs::write(roaming_ds.join("antiads").join("dns_pending.json"), "{}").unwrap();
        fs::write(roaming_ds.join("antiads").join("ipc_session.json"), "{}").unwrap();
        fs::write(startup.join("DriveShift Tray.lnk"), b"lnk").unwrap();
        fs::write(startup.join("OtherApp.lnk"), b"keep").unwrap();

        let rep = uninstall_antiads_artifacts_in(&local_ds, &roaming_ds, Some(&startup), false);
        assert!(rep.ok, "errors: {:?}", rep.errors);
        assert!(!rep.extension_auto_uninstall_supported);
        assert!(rep.manual_extension_removal_guide.len() >= 4);
        assert!(!local_ds.join("antiads").join("nm").exists());
        assert!(!local_ds.join("antiads").join("lists").exists());
        assert!(!roaming_ds.join("antiads").join("cache").exists());
        assert!(!roaming_ds.join("antiads").join("dns_pending.json").exists());
        assert!(!roaming_ds.join("antiads").join("ipc_session.json").exists());
        assert!(!startup.join("DriveShift Tray.lnk").exists());
        assert!(startup.join("OtherApp.lnk").is_file(), "foreign shortcut must stay untouched");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn nm_extra_origins_accepts_valid_store_ids_and_rejects_wildcards_or_invalid_ids() {
        let tmp = std::env::temp_dir().join(format!(
            "ds_nm_extra_origins_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&tmp).unwrap();

        assert!(is_valid_chromium_extension_id("lnnfahpphmneplcmmkjemehbikbpdjgk"));
        assert!(!is_valid_chromium_extension_id("*"));
        assert!(!is_valid_chromium_extension_id("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")); // z outside [a-p]
        assert!(normalize_chromium_origin("chrome-extension://*/").is_err());

        let cws_id = "abcdefghijklmnopabcdefghijklmnop";
        let edge_id = "ponmlkjihgfedcbaponmlkjihgfedcba";
        fs::write(
            tmp.join("extra_origins.json"),
            serde_json::to_string(&vec![cws_id, edge_id, "invalid_wildcard_*"]).unwrap(),
        )
        .unwrap();

        let origins = load_allowed_chromium_origins_in(&tmp);
        assert_eq!(origins.len(), 3); // pinned + CWS + Edge (invalid dropped!)
        assert!(validate_caller_origin_with(&[format!("chrome-extension://{cws_id}/")], &origins).is_ok());
        assert!(validate_caller_origin_with(&[format!("chrome-extension://{edge_id}/")], &origins).is_ok());
        assert!(validate_caller_origin_with(&["chrome-extension://bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/".into()], &origins).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn nm_yt_rules_get_returns_declarative_json_and_clamps_oversized_file() {
        let tmp = std::env::temp_dir().join(format!(
            "ds_nm_ytrules_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&tmp).unwrap();
        let mut session = NmHostSession::new(tmp.clone(), tmp.join("no_ipc.json"));

        // 1. Absent file -> present=false, ok=true
        let v_empty = session.handle_raw_json(br#"{"v":1,"op":"yt_rules.get"}"#);
        assert_eq!(v_empty["ok"], true);
        assert_eq!(v_empty["present"], false);

        // 2. Valid declarative override -> sanitizes invalid tokens, keeps clean identifiers
        fs::write(
            tmp.join("yt-rules-override.json"),
            r#"{"version":"2026.12.18","extraPlayerAdKeys":["adBreakSlotsV2","bad<script>"],"extraEnforcementKeys":["enfV2"]}"#,
        )
        .unwrap();
        let v_ok = session.handle_raw_json(br#"{"v":1,"op":"yt_rules.get"}"#);
        assert_eq!(v_ok["ok"], true);
        assert_eq!(v_ok["present"], true);
        assert_eq!(v_ok["rules"]["version"], "2026.12.18");
        assert_eq!(v_ok["rules"]["extraPlayerAdKeys"], json!(["adBreakSlotsV2"]));
        assert_eq!(v_ok["rules"]["extraEnforcementKeys"], json!(["enfV2"]));

        // 3. Oversized (> 64 KB) file -> rejected cleanly
        fs::write(tmp.join("yt-rules-override.json"), "A".repeat(MAX_YT_RULES_OVERRIDE_BYTES + 16)).unwrap();
        let v_big = session.handle_raw_json(br#"{"v":1,"op":"yt_rules.get"}"#);
        assert_eq!(v_big["ok"], false);
        assert_eq!(v_big["error"], "YT_RULES_OVERRIDE_TOO_LARGE");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn nm_status_exposes_doh_bypass_and_effective_protection_matrix() {
        let tmp = std::env::temp_dir().join("ds_nm_doh_status_test");
        let mut session = NmHostSession::new(tmp.clone(), tmp.join("no_ipc.json"));
        let v = session.handle_raw_json(br#"{"v":1,"op":"status"}"#);
        assert_eq!(v["ok"], true);
        assert!(v["doh_bypass"].is_object());
        assert_eq!(
            v["effective_protection"]["browser_layer_cd_bypasses_doh_and_warp"],
            true
        );
        assert!(v["effective_protection"]["os_layer_b_bypassed_by_browser_doh"].is_boolean());
    }

    #[test]
    fn nm_manifest_points_to_exe_detects_drift_and_match() {
        let tmp = std::env::temp_dir().join(format!(
            "ds_nm_idemp_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&tmp).unwrap();
        let man = tmp.join("com.driveshift.antiads.chromium.json");
        let exe = PathBuf::from(r"C:\Program Files\DriveShift\driveshift-app.exe");
        assert!(!manifest_points_to_exe(&man, &exe));
        fs::write(&man, json!({ "path": exe.display().to_string() }).to_string()).unwrap();
        assert!(manifest_points_to_exe(&man, &exe));
        assert!(!manifest_points_to_exe(&man, Path::new(r"D:\Other\driveshift-app.exe")));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn nm_extension_heartbeat_sanitizes_and_validates_payload() {
        let tmp = std::env::temp_dir().join("ds_nm_hb_unit");
        let mut session = NmHostSession::new(tmp.clone(), tmp.join("no_ipc.json"))
            .with_caller_origin(Some(
                "chrome-extension://lnnfahpphmneplcmmkjemehbikbpdjgk/".into(),
            ));

        // Missing telemetry object -> clean error
        let v_missing = session.handle_raw_json(br#"{"v":1,"op":"extension.heartbeat"}"#);
        assert_eq!(v_missing["ok"], false);
        assert_eq!(v_missing["error"], "MISSING_TELEMETRY_OBJECT");

        // Spoofed extension_id -> replaced by validated caller_origin; huge counts clamped
        let v_ok = session.handle_raw_json(
            br#"{"v":1,"op":"extension.heartbeat","telemetry":{"extension_id":"../evil","extension_version":"0.1.0","enabled":true,"rules_loaded":135370,"rules_planned":135370,"enabled_rulesets_count":10,"total_rulesets_count":10,"quota_available":194630,"quota_shortfall":0,"cosmetic_domains_count":19000,"cosmetic_selectors_total":42000,"yt_hook_loaded":true,"registered_scripts_count":4,"browser_hint":"Edge/159"}}"#,
        );
        assert_eq!(v_ok["ok"], true);
        assert_eq!(v_ok["app_connected"], false);
        assert_eq!(
            v_ok["heartbeat"]["extension_id"],
            "lnnfahpphmneplcmmkjemehbikbpdjgk"
        );
        assert_eq!(
            v_ok["heartbeat"]["origin"],
            "chrome-extension://lnnfahpphmneplcmmkjemehbikbpdjgk/"
        );
        assert_eq!(v_ok["heartbeat"]["rules_loaded"], 135370);
        assert_eq!(v_ok["heartbeat"]["yt_hook_loaded"], true);
    }
}
