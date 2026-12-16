//! Internal Runtime Security & Anti-Bypass Core (`drive-core::security`).
//!
//! Defense-in-depth primitives protecting DriveShift against IPC spoofing,
//! tampered execution payloads, TOCTOU symlink/junction races, adversarial
//! filenames (BiDi/UNC/Device), and DLL side-loading:
//! 1. `harden_process_startup()`: Locks DLL search order to `System32` and strips
//!    dangerous WebView2 / Chromium remote-debugging environment variables.
//! 2. `validate_path_security()`: Rejects BiDi override spoofing, control chars,
//!    UNC network shares, Win32 device namespaces, and reserved DOS device names.
//! 3. `verify_handle_path_unchanged()`: Handle-based anti-TOCTOU verification using
//!    `FILE_FLAG_OPEN_REPARSE_POINT` + `GetFinalPathNameByHandleW`.
//! 4. `probe_relocation_write_acl()`: Zero-disk-write kernel ACL check verifying
//!    `DELETE` on source and `FILE_ADD_SUBDIRECTORY` on source parent before copying.
//! 5. `ExecutionTokenManager`: Single-use, short-lived keyed-BLAKE3 Dry-Run plan tokens
//!    so destructive IPC commands cannot execute forged or unreviewed payloads.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{DriveShiftError, Result};
use crate::solver::AutopilotPlan;
use crate::win_api::extended_path::{normalize_for_compare, strip_extended_prefix};

const TOKEN_DOMAIN_PLAN: &[u8] = b"DriveShift:v4:ExecPlanToken:v1";
const TOKEN_DOMAIN_ACTION: &[u8] = b"DriveShift:v4:ExecActionToken:v1";
const TOKEN_DOMAIN_CATALOG: &[u8] = b"DriveShift:v4:ExecCatalogToken:v1";
const DEFAULT_TOKEN_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_ACTIVE_TOKENS: usize = 64;

/// Environment variables that attackers or local automation scripts can abuse to
/// attach DevTools / CDP (`--remote-debugging-port`) or inject arbitrary code into WebView2.
const BLOCKED_DEBUG_ENV_VARS: &[&str] = &[
    "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
    "WEBVIEW2_RELEASE_CHANNEL_PREFERENCE",
    "ELECTRON_RUN_AS_NODE",
    "NODE_OPTIONS",
];

/// Hardens the current Windows process immediately at `main()` startup before Tauri/WebView2
/// initializes:
/// - Restricts Win32 DLL loading strictly to `%SystemRoot%\System32` (`LOAD_LIBRARY_SEARCH_SYSTEM32`)
///   to neutralize DLL side-loading / API hooking from the current working directory.
/// - Strips WebView2 remote-debugging / code-injection environment variables.
pub fn harden_process_startup() {
    for var in BLOCKED_DEBUG_ENV_VARS {
        if std::env::var_os(var).is_some() {
            std::env::remove_var(var);
        }
    }

    #[cfg(windows)]
    {
        use windows::Win32::System::LibraryLoader::{
            SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
        };
        unsafe {
            let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        }
    }
}

/// Specific class of adversarial path violation detected by `validate_path_security`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PathSecurityViolation {
    ControlCharacter,
    BidiOverrideSpoof,
    UncNetworkPath,
    Win32DeviceNamespace,
    ReservedDosDeviceName,
}

impl PathSecurityViolation {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ControlCharacter => "PATH_CONTROL_CHAR",
            Self::BidiOverrideSpoof => "PATH_BIDI_SPOOF",
            Self::UncNetworkPath => "PATH_UNC_BLOCKED",
            Self::Win32DeviceNamespace => "PATH_DEVICE_NAMESPACE",
            Self::ReservedDosDeviceName => "PATH_DOS_DEVICE_NAME",
        }
    }

    pub fn message_vi(&self) -> &'static str {
        match self {
            Self::ControlCharacter => "Đường dẫn chứa ký tự điều khiển không hợp lệ.",
            Self::BidiOverrideSpoof => {
                "Đường dẫn chứa ký tự đảo chiều Unicode (BiDi Override) có nguy cơ giả mạo phần mở rộng."
            }
            Self::UncNetworkPath => {
                "Không cho phép đường dẫn mạng UNC (\\\\server\\share) để tránh rò rỉ xác thực hoặc dữ liệu."
            }
            Self::Win32DeviceNamespace => {
                "Không cho phép đường dẫn thiết bị mức nhân Windows (\\\\.\\ hoặc \\\\?\\GLOBALROOT)."
            }
            Self::ReservedDosDeviceName => {
                "Đường dẫn chứa tên thiết bị hệ thống dành riêng (CON, PRN, AUX, NUL, COM/LPT)."
            }
        }
    }
}

/// Validates a path string against common Windows security & bypass vectors:
/// - Control characters (`< 0x20`, `\0`)
/// - Unicode BiDi spoofing overrides (`U+202A..=U+202E`, `U+2066..=U+2069`, `U+200E`, `U+200F`)
/// - Remote UNC shares (`\\server\share`, `//server/share`, `\\?\UNC\...`)
/// - Win32 device namespaces (`\\.\...`, `\\?\GLOBALROOT\...`, `\\?\Volume{...}` when raw device)
/// - Reserved DOS device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1..COM9`, `LPT1..LPT9`)
pub fn validate_path_security(path: &Path) -> std::result::Result<(), PathSecurityViolation> {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();

    for ch in trimmed.chars() {
        let cp = ch as u32;
        if cp < 0x20 || cp == 0x7F {
            return Err(PathSecurityViolation::ControlCharacter);
        }
        if matches!(
            cp,
            0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
        ) {
            return Err(PathSecurityViolation::BidiOverrideSpoof);
        }
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with(r"\\.\")
        || lower.starts_with("//./")
        || lower.starts_with(r"\\?\globalroot")
        || lower.starts_with(r"\??\")
    {
        return Err(PathSecurityViolation::Win32DeviceNamespace);
    }

    if lower.starts_with(r"\\?\unc\")
        || lower.starts_with("//")
        || (lower.starts_with(r"\\") && !lower.starts_with(r"\\?\"))
    {
        return Err(PathSecurityViolation::UncNetworkPath);
    }

    // Check every path component for reserved DOS device names (e.g. "CON", "NUL.txt", "COM1")
    let clean = strip_extended_prefix(path);
    for comp in clean.components() {
        if let Component::Normal(os_part) = comp {
            let part = os_part.to_string_lossy();
            let base = part
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end_matches([' ', '.'])
                .to_ascii_uppercase();
            if is_reserved_dos_name(&base) {
                return Err(PathSecurityViolation::ReservedDosDeviceName);
            }
        }
    }

    Ok(())
}

fn is_reserved_dos_name(upper: &str) -> bool {
    matches!(
        upper,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Handle-level Anti-TOCTOU check: opens `path` WITHOUT following reparse points
/// (`FILE_FLAG_OPEN_REPARSE_POINT`), verifies it is not an unexpected reparse point
/// (unless `allow_reparse` is true), and checks `GetFinalPathNameByHandleW` still
/// resolves to `expected_path`.
#[cfg(windows)]
pub fn verify_handle_path_unchanged(
    path: &Path,
    expected_path: &Path,
    allow_reparse: bool,
) -> Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, GetFinalPathNameByHandleW,
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING, VOLUME_NAME_DOS,
    };

    use crate::win_api::extended_path::to_extended_path;
    use crate::win_api::to_wide_null;

    let ext = to_extended_path(path);
    let wide = to_wide_null(ext.as_os_str());
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            0, // Metadata-only handle
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
    }
    .map_err(|e| DriveShiftError::Win32 {
        operation: format!("verify_handle_path_unchanged({})", path.display()),
        code: e.code().0 as u32,
        message: "Không thể xác minh toàn vẹn đường dẫn trên hệ thống tệp".into(),
    })?;

    if handle == INVALID_HANDLE_VALUE {
        return Err(DriveShiftError::NotFound(path.to_string_lossy().into_owned()));
    }

    let check_res = (|| -> Result<()> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(handle, &mut info) }.map_err(|e| {
            DriveShiftError::Win32 {
                operation: "GetFileInformationByHandle".into(),
                code: e.code().0 as u32,
                message: e.message(),
            }
        })?;

        if !allow_reparse && (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
            return Err(DriveShiftError::Blocked {
                code: "TOCTOU_REPARSE_DETECTED".into(),
                reason: format!(
                    "Phát hiện đường dẫn '{}' đã bị thay thế bằng liên kết Reparse Point ngoài ý muốn.",
                    path.display()
                ),
            });
        }

        let mut buf = vec![0u16; 1024];
        let len = unsafe { GetFinalPathNameByHandleW(handle, &mut buf, VOLUME_NAME_DOS) } as usize;
        if len == 0 || len >= buf.len() {
            return Err(DriveShiftError::Other(
                "GetFinalPathNameByHandleW failed during TOCTOU check".into(),
            ));
        }
        let resolved = String::from_utf16_lossy(&buf[..len]);
        let resolved_norm = normalize_for_compare(Path::new(&resolved));
        let expected_norm = normalize_for_compare(expected_path);
        if resolved_norm != expected_norm {
            return Err(DriveShiftError::Blocked {
                code: "TOCTOU_PATH_MISMATCH".into(),
                reason: format!(
                    "Đường dẫn thực tế ('{}') không còn khớp với đường dẫn đã duyệt ('{}').",
                    resolved,
                    expected_path.display()
                ),
            });
        }
        Ok(())
    })();

    unsafe {
        let _ = CloseHandle(handle);
    }
    check_res
}

#[cfg(not(windows))]
pub fn verify_handle_path_unchanged(
    _path: &Path,
    _expected_path: &Path,
    _allow_reparse: bool,
) -> Result<()> {
    Ok(())
}

/// Zero-disk-write Pre-Flight ACL Write Probe:
/// Checks directly with the Windows kernel whether the current `asInvoker` user token holds:
/// 1. `DELETE` permission on `source` (required to atomically rename `source -> ._driveshift_bak`)
/// 2. `FILE_ADD_SUBDIRECTORY` (`0x0004`) on `source.parent()` (required to create the replacement
///    NTFS Junction or backup directory in place)
///
/// Never creates or modifies any file on disk. Prevents wasting 15 minutes copying a 50 GB
/// `C:\Program Files` game only to fail with `Access Denied` during the final atomic swap!
#[cfg(windows)]
pub fn probe_relocation_write_acl(source: &Path) -> std::result::Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, DELETE, FILE_ADD_SUBDIRECTORY, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };

    use crate::win_api::extended_path::to_extended_path;
    use crate::win_api::to_wide_null;

    let clean = strip_extended_prefix(source);
    let ext_src = to_extended_path(&clean);
    let wide_src = to_wide_null(ext_src.as_os_str());

    // 1. Probe DELETE permission on source itself
    match unsafe {
        CreateFileW(
            PCWSTR(wide_src.as_ptr()),
            DELETE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
    } {
        Ok(h) if h != INVALID_HANDLE_VALUE => unsafe {
            let _ = CloseHandle(h);
        },
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            return Err(format!(
                "Tài khoản hiện tại không có quyền đổi tên/di chuyển '{}' (Access Denied — thường gặp trong Program Files).",
                clean.display()
            ));
        }
        // Sharing violation or transient lock is handled later by LockResolveModal, not an ACL block.
        _ => {}
    }

    // 2. Probe FILE_ADD_SUBDIRECTORY permission on source's parent folder
    if let Some(parent) = clean.parent() {
        let ext_parent = to_extended_path(parent);
        let wide_parent = to_wide_null(ext_parent.as_os_str());
        match unsafe {
            CreateFileW(
                PCWSTR(wide_parent.as_ptr()),
                FILE_ADD_SUBDIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        } {
            Ok(h) if h != INVALID_HANDLE_VALUE => unsafe {
                let _ = CloseHandle(h);
            },
            Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                return Err(format!(
                    "Không có quyền tạo liên kết NTFS Junction trong thư mục cha '{}' (Access Denied).",
                    parent.display()
                ));
            }
            _ => {}
        }
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn probe_relocation_write_acl(_source: &Path) -> std::result::Result<(), String> {
    Ok(())
}

/// Token issued by Rust backend after computing a Dry-Run `AutopilotPlan` or preview action.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssuedExecutionToken {
    pub token: String,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone)]
struct StoredGrant {
    scope_id: String,
    payload_digest: [u8; 32],
    expected_mac: [u8; 32],
    expires_at: Instant,
    /// Optional normalized path allowlist for catalog-subset tokens (X-Ray, Photo Dedup, Leftovers).
    allowed_paths: Option<HashSet<String>>,
}

/// Process-local, in-memory Zero-Trust manager issuing single-use keyed-BLAKE3 Dry-Run tokens.
///
/// The signing key is freshly derived at process start from OS CSPRNG entropy (`Uuid::new_v4`,
/// backed by Win32 `BCryptGenRandom`) and NEVER written to disk or exposed to WebView2.
pub struct ExecutionTokenManager {
    key: [u8; 32],
    ttl: Duration,
    grants: Mutex<HashMap<String, StoredGrant>>,
}

impl Default for ExecutionTokenManager {
    fn default() -> Self {
        Self::new(DEFAULT_TOKEN_TTL)
    }
}

impl ExecutionTokenManager {
    pub fn new(ttl: Duration) -> Self {
        // Derive 256-bit ephemeral signing key from 256 bits of OS CSPRNG entropy + process salt.
        let mut seed = [0u8; 44];
        seed[..16].copy_from_slice(Uuid::new_v4().as_bytes());
        seed[16..32].copy_from_slice(Uuid::new_v4().as_bytes());
        seed[32..36].copy_from_slice(&std::process::id().to_le_bytes());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        seed[36..44].copy_from_slice(&nanos.to_le_bytes());

        let key = blake3::derive_key("DriveShift v4 Ephemeral IPC Execution Key", &seed);
        Self {
            key,
            ttl,
            grants: Mutex::new(HashMap::new()),
        }
    }

    /// Issues a single-use signed execution token bound to the immutable catalog of `plan`.
    ///
    /// Users remain free to check/uncheck individual steps in the UI (`selected_step_ids`),
    /// while any tampered path, swapped target drive, or fabricated step injected via IPC
    /// fails signature verification in Rust immediately.
    pub fn issue_plan_token(&self, plan: &AutopilotPlan) -> IssuedExecutionToken {
        let digest = canonical_plan_digest(plan);
        self.issue_internal(TOKEN_DOMAIN_PLAN, &plan.id, digest)
    }

    /// Verifies and atomically consumes a single-use token for `plan` + `selected_step_ids`.
    pub fn verify_and_consume_plan_token(
        &self,
        token: &str,
        plan: &AutopilotPlan,
        selected_step_ids: &[String],
    ) -> Result<()> {
        // Ensure every requested step ID actually belongs to the signed plan catalog.
        for sid in selected_step_ids {
            if !plan.steps.iter().any(|s| s.id == *sid) {
                return Err(DriveShiftError::Blocked {
                    code: "INVALID_PLAN_STEP_ID".into(),
                    reason: format!("Bước thực thi '{sid}' không nằm trong kế hoạch đã duyệt."),
                });
            }
        }
        let digest = canonical_plan_digest(plan);
        self.verify_and_consume_internal(TOKEN_DOMAIN_PLAN, token, &plan.id, digest)
    }

    /// Issues a single-use signed token for arbitrary reviewed preview actions (e.g. cache clean,
    /// duplicate resolution, leftover cleanup, LZX compression).
    pub fn issue_action_token(&self, action: &str, items: &[String]) -> IssuedExecutionToken {
        let digest = canonical_action_digest(action, items);
        self.issue_internal(TOKEN_DOMAIN_ACTION, action, digest)
    }

    /// Verifies and atomically consumes a single-use action token.
    pub fn verify_and_consume_action_token(
        &self,
        token: &str,
        action: &str,
        items: &[String],
    ) -> Result<()> {
        let digest = canonical_action_digest(action, items);
        self.verify_and_consume_internal(TOKEN_DOMAIN_ACTION, token, action, digest)
    }

    /// Issues a signed catalog token allowing the user to select any non-empty subset of
    /// `allowed_paths` discovered during a Rust read-only scan (e.g. File X-Ray, Photo Dedup,
    /// Orphaned Leftovers). Unlike single-use exact tokens, executing a subset keeps the remaining
    /// scanned items reusable until TTL expires, while blocking ANY path outside the Rust catalog!
    pub fn issue_catalog_token(
        &self,
        action: &str,
        allowed_paths: &[String],
    ) -> IssuedExecutionToken {
        let normalized: HashSet<String> = allowed_paths
            .iter()
            .map(|p| normalize_for_compare(Path::new(p)))
            .collect();
        let mut sorted_norm: Vec<String> = normalized.iter().cloned().collect();
        sorted_norm.sort();
        let digest = canonical_action_digest(action, &sorted_norm);
        self.issue_internal_with_allowlist(TOKEN_DOMAIN_CATALOG, action, digest, Some(normalized))
    }

    /// Verifies that `token` is valid & unexpired for `action`, and that EVERY path in
    /// `selected_paths` was explicitly present in the Rust-scanned catalog (and removes consumed
    /// paths from the allowlist so the same path cannot be replayed twice).
    pub fn verify_catalog_subset_token(
        &self,
        token: &str,
        action: &str,
        selected_paths: &[String],
    ) -> Result<()> {
        if selected_paths.is_empty() {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_EMPTY_SELECTION".into(),
                reason: "Chưa chọn mục nào để thực thi.".into(),
            });
        }
        let Some((nonce, provided_hex)) = token.trim().split_once('.') else {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_INVALID".into(),
                reason: "Thiếu hoặc sai định dạng mã xác thực phiên quét từ lõi Rust.".into(),
            });
        };
        let Ok(provided_hash) = blake3::Hash::from_hex(provided_hex) else {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_INVALID".into(),
                reason: "Chữ ký mã xác thực phiên quét không hợp lệ.".into(),
            });
        };

        let mut guard = self.grants.lock().expect("token manager mutex poisoned");
        let now = Instant::now();
        let Some(grant) = guard.get_mut(nonce) else {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_REPLAY_OR_UNKNOWN".into(),
                reason: "Mã xác thực phiên quét không tồn tại hoặc đã hết hạn. Hãy quét lại."
                    .into(),
            });
        };

        if grant.expires_at <= now {
            guard.remove(nonce);
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_EXPIRED".into(),
                reason: "Phiên quét đã hết hiệu lực. Vui lòng quét lại.".into(),
            });
        }

        let recomputed_mac =
            self.compute_mac(TOKEN_DOMAIN_CATALOG, action, &grant.payload_digest, nonce);
        let stored_hash = blake3::Hash::from(grant.expected_mac);
        let recomputed_hash = blake3::Hash::from(recomputed_mac);
        if grant.scope_id != action
            || provided_hash != stored_hash
            || provided_hash != recomputed_hash
        {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_TAMPERED".into(),
                reason: "Mã xác thực phiên quét không khớp chữ ký lõi Rust.".into(),
            });
        }

        let Some(ref mut allowlist) = grant.allowed_paths else {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_INVALID".into(),
                reason: "Loại mã xác thực không hỗ trợ duyệt danh mục.".into(),
            });
        };

        let normalized_req: Vec<String> = selected_paths
            .iter()
            .map(|p| normalize_for_compare(Path::new(p)))
            .collect();

        for (raw, norm) in selected_paths.iter().zip(normalized_req.iter()) {
            if !allowlist.contains(norm) {
                return Err(DriveShiftError::Blocked {
                    code: "EXEC_PATH_NOT_IN_SCAN_CATALOG".into(),
                    reason: format!(
                        "Đường dẫn '{raw}' không nằm trong danh sách an toàn đã được lõi Rust quét & duyệt."
                    ),
                });
            }
        }

        // Remove consumed paths to prevent duplicate replay on the same target
        for norm in &normalized_req {
            allowlist.remove(norm);
        }
        Ok(())
    }

    fn issue_internal(
        &self,
        domain: &[u8],
        scope_id: &str,
        payload_digest: [u8; 32],
    ) -> IssuedExecutionToken {
        self.issue_internal_with_allowlist(domain, scope_id, payload_digest, None)
    }

    fn issue_internal_with_allowlist(
        &self,
        domain: &[u8],
        scope_id: &str,
        payload_digest: [u8; 32],
        allowed_paths: Option<HashSet<String>>,
    ) -> IssuedExecutionToken {
        let nonce = Uuid::new_v4().simple().to_string();
        let expires_at = Instant::now() + self.ttl;
        let mac = self.compute_mac(domain, scope_id, &payload_digest, &nonce);
        let mac_hex = blake3::Hash::from(mac).to_hex();
        let token = format!("{nonce}.{mac_hex}");

        let mut guard = self.grants.lock().expect("token manager mutex poisoned");
        let now = Instant::now();
        guard.retain(|_, g| g.expires_at > now);
        if guard.len() >= MAX_ACTIVE_TOKENS {
            // Evict the soonest-expiring grant
            if let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, g)| g.expires_at)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest_key);
            }
        }
        guard.insert(
            nonce,
            StoredGrant {
                scope_id: scope_id.to_string(),
                payload_digest,
                expected_mac: mac,
                expires_at,
                allowed_paths,
            },
        );

        IssuedExecutionToken {
            token,
            expires_in_secs: self.ttl.as_secs(),
        }
    }

    fn verify_and_consume_internal(
        &self,
        domain: &[u8],
        token: &str,
        scope_id: &str,
        payload_digest: [u8; 32],
    ) -> Result<()> {
        let Some((nonce, provided_hex)) = token.trim().split_once('.') else {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_INVALID".into(),
                reason: "Thiếu hoặc sai định dạng mã xác thực Dry-Run từ lõi Rust.".into(),
            });
        };

        let Ok(provided_hash) = blake3::Hash::from_hex(provided_hex) else {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_INVALID".into(),
                reason: "Chữ ký mã xác thực Dry-Run không hợp lệ.".into(),
            });
        };

        let mut guard = self.grants.lock().expect("token manager mutex poisoned");
        let now = Instant::now();
        let Some(grant) = guard.remove(nonce) else {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_REPLAY_OR_UNKNOWN".into(),
                reason:
                    "Mã xác thực Dry-Run không tồn tại hoặc đã được sử dụng. Hãy tính lại kế hoạch."
                        .into(),
            });
        };

        if grant.expires_at <= now {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_EXPIRED".into(),
                reason: "Kế hoạch Dry-Run đã hết hiệu lực. Vui lòng bấm Tính lại kế hoạch.".into(),
            });
        }

        let recomputed_mac = self.compute_mac(domain, scope_id, &payload_digest, nonce);
        // Constant-time comparisons via `blake3::Hash::eq`
        let stored_hash = blake3::Hash::from(grant.expected_mac);
        let recomputed_hash = blake3::Hash::from(recomputed_mac);
        let digest_ok = blake3::Hash::from(grant.payload_digest) == blake3::Hash::from(payload_digest);

        if grant.scope_id != scope_id
            || !digest_ok
            || provided_hash != stored_hash
            || provided_hash != recomputed_hash
        {
            return Err(DriveShiftError::Blocked {
                code: "EXEC_TOKEN_TAMPERED".into(),
                reason: "Phát hiện dữ liệu thực thi bị thay đổi khác với bản Dry-Run đã duyệt."
                    .into(),
            });
        }

        Ok(())
    }

    fn compute_mac(
        &self,
        domain: &[u8],
        scope_id: &str,
        payload_digest: &[u8; 32],
        nonce: &str,
    ) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new_keyed(&self.key);
        hasher.update(domain);
        hasher.update(b"\0");
        hasher.update(scope_id.as_bytes());
        hasher.update(b"\0");
        hasher.update(payload_digest);
        hasher.update(b"\0");
        hasher.update(nonce.as_bytes());
        *hasher.finalize().as_bytes()
    }
}

/// Computes an immutable canonical BLAKE3 digest of an `AutopilotPlan` catalog
/// (excluding only the UI-toggleable `selected` boolean so users can pick subsets).
pub fn canonical_plan_digest(plan: &AutopilotPlan) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"AutopilotPlan:v1\0");
    hasher.update(plan.id.as_bytes());
    hasher.update(b"\0");
    hasher.update(plan.source_drive.as_bytes());
    hasher.update(b"\0");
    hasher.update(plan.target_vault_root.as_bytes());
    hasher.update(b"\0");
    hasher.update(&(plan.steps.len() as u64).to_le_bytes());

    for step in &plan.steps {
        hasher.update(b"\x1f");
        hasher.update(step.id.as_bytes());
        hasher.update(b"\0");
        hasher.update(step.path.as_bytes());
        hasher.update(b"\0");
        hasher.update(&step.reclaimable_bytes.to_le_bytes());
        hasher.update(&[step.safety_score]);
        let kind_json = serde_json::to_string(&step.kind).unwrap_or_default();
        hasher.update(kind_json.as_bytes());
    }
    *hasher.finalize().as_bytes()
}

fn canonical_action_digest(action: &str, items: &[String]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"ActionPayload:v1\0");
    hasher.update(action.as_bytes());
    hasher.update(b"\0");
    hasher.update(&(items.len() as u64).to_le_bytes());
    for item in items {
        hasher.update(b"\x1f");
        hasher.update(item.as_bytes());
    }
    *hasher.finalize().as_bytes()
}

// ============================================================================
// Phase 4: Windows DPAPI Sealed Integrity Key & Keyed-BLAKE3 MAC Verification
// ============================================================================

/// Machine+User-scoped 256-bit keyed-BLAKE3 integrity key sealed at rest via Win32 DPAPI
/// (`CryptProtectData` / `CryptUnprotectData`, strictly bound to the current Windows user account).
///
/// Protects `.driveshift-vault.json` manifests and critical SQLite `relocated_items` records
/// against silent external tampering without hardcoding any secret in the binary.
#[derive(Clone)]
pub struct DpapiIntegrityKey {
    key: [u8; 32],
}

impl DpapiIntegrityKey {
    /// Loads (or generates & seals with DPAPI) the integrity key at `key_path`.
    pub fn load_or_create(key_path: &Path) -> Result<Self> {
        if key_path.is_file() {
            let sealed = std::fs::read(key_path).map_err(|e| DriveShiftError::io(key_path, e))?;
            let raw = dpapi_unseal(&sealed)?;
            if raw.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&raw);
                return Ok(Self { key });
            }
        }

        // Generate 256 bits of OS CSPRNG entropy and seal with current-user DPAPI
        let mut seed = [0u8; 32];
        seed[..16].copy_from_slice(Uuid::new_v4().as_bytes());
        seed[16..32].copy_from_slice(Uuid::new_v4().as_bytes());
        let key = blake3::derive_key("DriveShift v4 DPAPI Storage Integrity Key", &seed);
        let sealed = dpapi_seal(&key)?;

        if let Some(parent) = key_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
        }
        let tmp_path = key_path.with_extension(format!(
            "tmp_{}",
            &Uuid::new_v4().simple().to_string()[..8]
        ));
        std::fs::write(&tmp_path, &sealed).map_err(|e| DriveShiftError::io(&tmp_path, e))?;
        if key_path.exists() {
            let _ = std::fs::remove_file(key_path);
        }
        std::fs::rename(&tmp_path, key_path).map_err(|e| DriveShiftError::io(key_path, e))?;

        Ok(Self { key })
    }

    /// Loads or initializes the default current-user DPAPI integrity key in `%LOCALAPPDATA%\DriveShift`.
    pub fn default_for_current_user() -> Result<Self> {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let key_path = base.join("DriveShift").join(".integrity.dpapi");
        Self::load_or_create(&key_path)
    }

    /// Computes a domain-separated keyed-BLAKE3 hex MAC over `payload`.
    pub fn sign_mac(&self, domain: &[u8], payload: &[u8]) -> String {
        let mut hasher = blake3::Hasher::new_keyed(&self.key);
        hasher.update(domain);
        hasher.update(b"\0");
        hasher.update(payload);
        hasher.finalize().to_hex().to_string()
    }

    /// Constant-time keyed-BLAKE3 MAC verification over `payload`.
    pub fn verify_mac(&self, domain: &[u8], payload: &[u8], expected_hex: &str) -> bool {
        let Ok(expected) = blake3::Hash::from_hex(expected_hex.trim()) else {
            return false;
        };
        let mut hasher = blake3::Hasher::new_keyed(&self.key);
        hasher.update(domain);
        hasher.update(b"\0");
        hasher.update(payload);
        hasher.finalize() == expected
    }
}

const DPAPI_ENTROPY: &[u8] = b"DriveShift:v4:DPAPI:Entropy:2026";

/// Seals `plaintext` using Win32 DPAPI (`CryptProtectData`, current user scope, silent no-UI).
#[cfg(windows)]
pub fn dpapi_seal(plaintext: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_buf = plaintext.to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: in_buf.len() as u32,
        pbData: in_buf.as_mut_ptr(),
    };
    let mut ent_buf = DPAPI_ENTROPY.to_vec();
    let ent_blob = CRYPT_INTEGER_BLOB {
        cbData: ent_buf.len() as u32,
        pbData: ent_buf.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            windows::core::PCWSTR::null(),
            Some(&ent_blob),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if let Err(e) = ok {
        return Err(DriveShiftError::Win32 {
            operation: "CryptProtectData".into(),
            code: e.code().0 as u32,
            message: "Không thể niêm phong khóa bảo vệ DPAPI Windows.".into(),
        });
    }

    let out = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut _));
        vec
    };
    Ok(out)
}

/// Unseals `ciphertext` previously protected by `dpapi_seal` under the same Windows user account.
#[cfg(windows)]
pub fn dpapi_unseal(ciphertext: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_buf = ciphertext.to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: in_buf.len() as u32,
        pbData: in_buf.as_mut_ptr(),
    };
    let mut ent_buf = DPAPI_ENTROPY.to_vec();
    let ent_blob = CRYPT_INTEGER_BLOB {
        cbData: ent_buf.len() as u32,
        pbData: ent_buf.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            Some(&ent_blob),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if let Err(e) = ok {
        return Err(DriveShiftError::Win32 {
            operation: "CryptUnprotectData".into(),
            code: e.code().0 as u32,
            message: "Không thể giải mã khóa bảo vệ DPAPI Windows (dữ liệu có thể đã bị sửa).".into(),
        });
    }

    let out = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut _));
        vec
    };
    Ok(out)
}
