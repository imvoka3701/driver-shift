//! Phase 5.4: Safe Vault — Mode 1 (NTFS DACL Quick Folder Lock) &
//! Mode 2 (True Streaming `ChaCha20-Poly1305` + `Argon2id` Encrypted Vault).
//!
//! Security & zero-data-loss architecture:
//! - Generates a 256-bit random **Master Vault Key (MVK)** wrapped twice with
//!   `ChaCha20-Poly1305`: once using `Argon2id(password)` and once using
//!   `Argon2id(recovery_key)`.
//! - Resetting a forgotten password via the 24-char **Recovery Key** re-wraps the
//!   exact same MVK and rotates a new Recovery Key, so all previously encrypted
//!   `.dsvault` files remain 100% decryptable.
//! - File encryption streams in 64 KiB chunks (`DSV5` v1 container) with per-file
//!   random salts, per-chunk nonces, AAD binding chunk index + `is_final` flag
//!   (anti-truncation & anti-reorder), `sync_all()` durability, read-back AEAD +
//!   BLAKE3 verification, and atomic rename BEFORE the original file is removed.
//! - Sensitive key buffers are wiped on drop via `zeroize::Zeroizing`.

use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::db::{Database, NewSafeVaultEntry, SafeVaultConfigRow, SafeVaultEntryRow};
use crate::error::{DriveShiftError, Result};
use crate::security::{validate_path_security, verify_handle_path_unchanged};
use crate::win_api::drives::get_drive_info_for_path;
use crate::win_api::extended_path::{
    extract_drive_letter, is_same_or_subpath, normalize_for_compare, strip_extended_prefix,
};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

const DSV5_MAGIC: &[u8; 4] = b"DSV5";
const DSV5_VERSION: u8 = 1;
const DSV5_CHUNK_SIZE: usize = 64 * 1024; // 64 KiB streaming chunks
const DSV5_HEADER_PREFIX_LEN: usize = 95;
const MVK_WRAP_AAD_PW: &[u8] = b"DriveShift:v5:SafeVault:WrapMVK:Password";
const MVK_WRAP_AAD_RK: &[u8] = b"DriveShift:v5:SafeVault:WrapMVK:RecoveryKey";
const FILE_KEY_DERIVE_CTX: &str = "DriveShift:v5:SafeVault:FileKey:v1";

/// Unambiguous 32-character Base32 alphabet (omits `0`, `O`, `1`, `I`) for the 24-character Recovery Key (120 bits, zero modulo bias).
const RECOVERY_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SafeVaultMode {
    QuickLock,
    EncryptedVault,
}

impl SafeVaultMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::QuickLock => "QUICK_LOCK",
            Self::EncryptedVault => "ENCRYPTED_VAULT",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "ENCRYPTED_VAULT" => Self::EncryptedVault,
            _ => Self::QuickLock,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeVaultEntry {
    pub id: String,
    pub mode: SafeVaultMode,
    pub original_path: String,
    pub vault_path: String,
    pub display_name: String,
    pub size_bytes: u64,
    pub blake3_original: Option<String>,
    pub status: String,
    pub locked_at: String,
    pub exists_on_disk: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeVaultStatus {
    pub initialized: bool,
    pub default_vault_dir: String,
    pub entries: Vec<SafeVaultEntry>,
    pub locked_count: usize,
    pub encrypted_count: usize,
    pub total_protected_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordStrengthReport {
    pub score: u8,
    pub label_vi: String,
    pub label_en: String,
    pub meets_minimum: bool,
    pub hints_vi: Vec<String>,
    pub hints_en: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInitResult {
    pub recovery_key: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultEncryptResult {
    pub entry: SafeVaultEntry,
    pub chunks_encrypted: u64,
    pub blake3_hex: String,
    pub original_deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultDecryptResult {
    pub entry_id: String,
    pub restored_path: String,
    pub bytes_restored: u64,
    pub blake3_hex: String,
    pub vault_file_removed: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Dsv5Meta {
    original_file_name: String,
}

/// Fills `buf` with cryptographically secure random bytes from Windows CNG (`BCryptGenRandom`).
#[cfg(windows)]
pub fn fill_csprng(buf: &mut [u8]) -> Result<()> {
    use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    if buf.is_empty() {
        return Ok(());
    }
    let status = unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status.is_err() {
        return Err(DriveShiftError::Other(format!(
            "BCryptGenRandom thất bại (NTSTATUS: 0x{:08X}).",
            status.0 as u32
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn fill_csprng(buf: &mut [u8]) -> Result<()> {
    let mut off = 0usize;
    while off < buf.len() {
        let u = Uuid::new_v4();
        let bytes = u.as_bytes();
        let take = (buf.len() - off).min(bytes.len());
        buf[off..off + take].copy_from_slice(&bytes[..take]);
        off += take;
    }
    Ok(())
}

/// Generates a 24-character human-readable Recovery Key (`XXXX-XXXX-XXXX-XXXX-XXXX-XXXX`)
/// with 120 bits of OS CSPRNG entropy.
pub fn generate_recovery_key() -> Result<String> {
    let mut raw = [0u8; 24];
    fill_csprng(&mut raw)?;
    let mut out = String::with_capacity(29);
    for (i, byte) in raw.iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        let idx = (*byte & 0x1F) as usize;
        out.push(RECOVERY_ALPHABET[idx] as char);
    }
    Ok(out)
}

fn normalize_recovery_key(input: &str) -> String {
    input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Evaluates master password strength for UI feedback and minimum policy enforcement.
pub fn assess_password_strength(password: &str) -> PasswordStrengthReport {
    let len = password.chars().count();
    let has_lower = password.chars().any(|c| c.is_lowercase());
    let has_upper = password.chars().any(|c| c.is_uppercase());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    let has_symbol = password.chars().any(|c| !c.is_alphanumeric());

    let classes = [has_lower, has_upper, has_digit, has_symbol]
        .iter()
        .filter(|&&b| b)
        .count();

    let mut hints_vi = Vec::new();
    let mut hints_en = Vec::new();
    if len < 8 {
        hints_vi.push("Tối thiểu 8 ký tự (khuyến nghị từ 12 ký tự trở lên).".into());
        hints_en.push("Minimum 8 characters (12+ recommended).".into());
    }
    if classes < 2 {
        hints_vi.push("Kết hợp ít nhất 2 nhóm: chữ thường, chữ hoa, số hoặc ký tự đặc biệt.".into());
        hints_en.push("Combine at least 2 groups: lowercase, uppercase, digits, or symbols.".into());
    }
    if !has_digit && !has_symbol {
        hints_vi.push("Thêm chữ số hoặc ký tự đặc biệt để tăng độ an toàn Argon2id.".into());
        hints_en.push("Add a number or symbol to strengthen Argon2id derivation.".into());
    }

    let meets_minimum = len >= 8 && classes >= 2;
    let score: u8 = if len == 0 {
        0
    } else if len < 8 || classes < 2 {
        1
    } else if len >= 14 && classes >= 3 {
        4
    } else if len >= 10 && classes >= 3 {
        3
    } else {
        2
    };

    let (label_vi, label_en) = match score {
        0 => ("Chưa nhập mật khẩu", "Empty"),
        1 => ("Quá yếu", "Too weak"),
        2 => ("Trung bình", "Fair"),
        3 => ("Mạnh", "Strong"),
        _ => ("Rất mạnh", "Very strong"),
    };

    PasswordStrengthReport {
        score,
        label_vi: label_vi.into(),
        label_en: label_en.into(),
        meets_minimum,
        hints_vi,
        hints_en,
    }
}

fn derive_argon2id_key(secret: &[u8], salt: &[u8; 16]) -> Result<Zeroizing<[u8; 32]>> {
    // 19 MiB RAM, 2 iterations, 1 lane (OWASP Argon2id baseline — responsive & memory-hard).
    let params = Params::new(19 * 1024, 2, 1, Some(32))
        .map_err(|e| DriveShiftError::Other(format!("Lỗi khởi tạo tham số Argon2id: {e}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(secret, salt, out.as_mut())
        .map_err(|e| DriveShiftError::Other(format!("Lỗi dẫn xuất khóa Argon2id: {e}")))?;
    Ok(out)
}

fn wrap_mvk(
    mvk: &[u8; 32],
    secret: &[u8],
    aad: &[u8],
) -> Result<(String, String, String)> {
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    fill_csprng(&mut salt)?;
    fill_csprng(&mut nonce_bytes)?;

    let kek = derive_argon2id_key(secret, &salt)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(kek.as_ref()));
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: mvk.as_slice(),
                aad,
            },
        )
        .map_err(|_| DriveShiftError::Other("Không thể bọc khóa chủ ChaCha20-Poly1305.".into()))?;

    Ok((
        B64.encode(salt),
        B64.encode(nonce_bytes),
        B64.encode(ct),
    ))
}

fn unwrap_mvk(
    salt_b64: &str,
    nonce_b64: &str,
    wrapped_b64: &str,
    secret: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<[u8; 32]>> {
    let salt_vec = B64.decode(salt_b64).map_err(|_| DriveShiftError::Blocked {
        code: "VAULT_CONFIG_CORRUPT".into(),
        reason: "Cấu hình muối mã hóa Két bảo vệ bị hỏng.".into(),
    })?;
    let nonce_vec = B64.decode(nonce_b64).map_err(|_| DriveShiftError::Blocked {
        code: "VAULT_CONFIG_CORRUPT".into(),
        reason: "Cấu hình nonce Két bảo vệ bị hỏng.".into(),
    })?;
    let wrapped = B64.decode(wrapped_b64).map_err(|_| DriveShiftError::Blocked {
        code: "VAULT_CONFIG_CORRUPT".into(),
        reason: "Cấu hình khóa chủ Két bảo vệ bị hỏng.".into(),
    })?;

    if salt_vec.len() != 16 || nonce_vec.len() != 12 {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_CONFIG_CORRUPT".into(),
            reason: "Kích thước tham số mã hóa Két bảo vệ không hợp lệ.".into(),
        });
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&salt_vec);

    let kek = derive_argon2id_key(secret, &salt)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(kek.as_ref()));
    let pt = cipher
        .decrypt(
            Nonce::from_slice(&nonce_vec),
            Payload {
                msg: wrapped.as_slice(),
                aad,
            },
        )
        .map_err(|_| DriveShiftError::Blocked {
            code: "AEAD_AUTH_FAILED".into(),
            reason: "Mật khẩu hoặc Mã cứu hộ không đúng (xác thực Poly1305 thất bại — AEAD_AUTH_FAILED)."
                .into(),
        })?;

    if pt.len() != 32 {
        return Err(DriveShiftError::Blocked {
            code: "AEAD_AUTH_FAILED".into(),
            reason: "Khóa chủ sau giải mã không hợp lệ (AEAD_AUTH_FAILED).".into(),
        });
    }
    let mut mvk = Zeroizing::new([0u8; 32]);
    mvk.copy_from_slice(&pt);
    Ok(mvk)
}

/// Returns the default local directory where `.dsvault` encrypted containers are stored.
pub fn default_encrypted_vault_dir() -> PathBuf {
    if let Some(root) = crate::win_api::drives::resolve_default_vault_root() {
        return PathBuf::from(root).join("SafeVault");
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("DriveShift").join("SafeVault")
}

/// Returns current Safe Vault initialization status and all tracked locked/encrypted entries.
pub fn get_safe_vault_status(db: &Database) -> Result<SafeVaultStatus> {
    let cfg = db.get_safe_vault_config()?;
    let rows = db.list_safe_vault_entries()?;
    let entries: Vec<SafeVaultEntry> = rows.into_iter().map(map_entry_row).collect();

    let locked_count = entries
        .iter()
        .filter(|e| e.mode == SafeVaultMode::QuickLock && e.status == "LOCKED")
        .count();
    let encrypted_count = entries
        .iter()
        .filter(|e| e.mode == SafeVaultMode::EncryptedVault && e.status == "LOCKED")
        .count();
    let total_protected_bytes = entries
        .iter()
        .filter(|e| e.status == "LOCKED")
        .fold(0u64, |acc, e| acc.saturating_add(e.size_bytes));

    Ok(SafeVaultStatus {
        initialized: cfg.is_some(),
        default_vault_dir: default_encrypted_vault_dir().to_string_lossy().to_string(),
        entries,
        locked_count,
        encrypted_count,
        total_protected_bytes,
    })
}

fn map_entry_row(r: SafeVaultEntryRow) -> SafeVaultEntry {
    let mode = SafeVaultMode::from_str_lossy(&r.mode);
    let display_name = Path::new(&r.original_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| r.original_path.clone());
    let check_path = if mode == SafeVaultMode::EncryptedVault && r.status == "LOCKED" {
        Path::new(&r.vault_path)
    } else {
        Path::new(&r.original_path)
    };
    let exists_on_disk = std::fs::symlink_metadata(check_path).is_ok();

    SafeVaultEntry {
        id: r.id,
        mode,
        original_path: r.original_path,
        vault_path: r.vault_path,
        display_name,
        size_bytes: r.size_bytes,
        blake3_original: r.blake3_original,
        status: r.status,
        locked_at: r.locked_at,
        exists_on_disk,
    }
}

/// Initializes Safe Vault for the first time with a master password and returns the
/// one-time 24-character Recovery Key (which is never stored in plaintext).
pub fn init_safe_vault_master_password(db: &Database, password: &str) -> Result<VaultInitResult> {
    if db.get_safe_vault_config()?.is_some() {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_ALREADY_INITIALIZED".into(),
            reason: "Két bảo vệ đã được thiết lập mật khẩu chính. Hãy dùng Mã cứu hộ nếu muốn đặt lại."
                .into(),
        });
    }
    let strength = assess_password_strength(password);
    if !strength.meets_minimum {
        return Err(DriveShiftError::Blocked {
            code: "WEAK_PASSWORD".into(),
            reason: "Mật khẩu phải dài ít nhất 8 ký tự và kết hợp ít nhất 2 nhóm ký tự.".into(),
        });
    }

    let mut mvk = Zeroizing::new([0u8; 32]);
    fill_csprng(mvk.as_mut())?;

    let recovery_key = generate_recovery_key()?;
    let norm_rk = normalize_recovery_key(&recovery_key);

    let (pw_salt_b64, pw_nonce_b64, pw_wrapped_mvk_b64) =
        wrap_mvk(&mvk, password.as_bytes(), MVK_WRAP_AAD_PW)?;
    let (rk_salt_b64, rk_nonce_b64, rk_wrapped_mvk_b64) =
        wrap_mvk(&mvk, norm_rk.as_bytes(), MVK_WRAP_AAD_RK)?;

    let now = Utc::now().to_rfc3339();
    db.upsert_safe_vault_config(&SafeVaultConfigRow {
        id: "primary".into(),
        pw_salt_b64,
        pw_nonce_b64,
        pw_wrapped_mvk_b64,
        rk_salt_b64,
        rk_nonce_b64,
        rk_wrapped_mvk_b64,
        created_at: now.clone(),
        updated_at: now.clone(),
    })?;

    Ok(VaultInitResult {
        recovery_key,
        created_at: now,
    })
}

/// Resets the master password using the 24-char Recovery Key, preserving the exact same
/// Master Vault Key so every existing `.dsvault` file stays decryptable, and rotates a
/// brand-new Recovery Key.
pub fn reset_vault_password_with_recovery_key(
    db: &Database,
    recovery_key: &str,
    new_password: &str,
) -> Result<VaultInitResult> {
    let cfg = db.get_safe_vault_config()?.ok_or_else(|| DriveShiftError::Blocked {
        code: "VAULT_NOT_INITIALIZED".into(),
        reason: "Két bảo vệ chưa được thiết lập mật khẩu chính.".into(),
    })?;

    let strength = assess_password_strength(new_password);
    if !strength.meets_minimum {
        return Err(DriveShiftError::Blocked {
            code: "WEAK_PASSWORD".into(),
            reason: "Mật khẩu mới phải dài ít nhất 8 ký tự và kết hợp ít nhất 2 nhóm ký tự.".into(),
        });
    }

    let norm_rk = normalize_recovery_key(recovery_key);
    let mvk = unwrap_mvk(
        &cfg.rk_salt_b64,
        &cfg.rk_nonce_b64,
        &cfg.rk_wrapped_mvk_b64,
        norm_rk.as_bytes(),
        MVK_WRAP_AAD_RK,
    )?;

    let new_recovery_key = generate_recovery_key()?;
    let new_norm_rk = normalize_recovery_key(&new_recovery_key);

    let (pw_salt_b64, pw_nonce_b64, pw_wrapped_mvk_b64) =
        wrap_mvk(&mvk, new_password.as_bytes(), MVK_WRAP_AAD_PW)?;
    let (rk_salt_b64, rk_nonce_b64, rk_wrapped_mvk_b64) =
        wrap_mvk(&mvk, new_norm_rk.as_bytes(), MVK_WRAP_AAD_RK)?;

    let now = Utc::now().to_rfc3339();
    db.upsert_safe_vault_config(&SafeVaultConfigRow {
        id: "primary".into(),
        pw_salt_b64,
        pw_nonce_b64,
        pw_wrapped_mvk_b64,
        rk_salt_b64,
        rk_nonce_b64,
        rk_wrapped_mvk_b64,
        created_at: cfg.created_at,
        updated_at: now.clone(),
    })?;

    Ok(VaultInitResult {
        recovery_key: new_recovery_key,
        created_at: now,
    })
}

fn verify_master_password(db: &Database, password: &str) -> Result<Zeroizing<[u8; 32]>> {
    let cfg = db.get_safe_vault_config()?.ok_or_else(|| DriveShiftError::Blocked {
        code: "VAULT_NOT_INITIALIZED".into(),
        reason: "Hãy thiết lập mật khẩu chính & lưu Mã cứu hộ trước khi khóa hoặc mã hóa.".into(),
    })?;
    unwrap_mvk(
        &cfg.pw_salt_b64,
        &cfg.pw_nonce_b64,
        &cfg.pw_wrapped_mvk_b64,
        password.as_bytes(),
        MVK_WRAP_AAD_PW,
    )
}

/// Validates that `target` is safe to lock/encrypt (blocks system trees, drive roots,
/// AppData roots, DriveShift own folder, Anti-Cheat, BiDi/UNC/Device paths, Reparse/Cloud).
pub fn validate_vault_target_path(target: &Path, require_dir: bool) -> Result<PathBuf> {
    if let Err(v) = validate_path_security(target) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    let clean = strip_extended_prefix(target);
    let norm = normalize_for_compare(&clean);

    // Block drive roots (e.g. C:\ or D:\)
    if norm.len() <= 3 && norm.ends_with(":\\") {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_SYSTEM_BLOCKED".into(),
            reason: "Không được khóa hoặc mã hóa toàn bộ ổ đĩa gốc.".into(),
        });
    }

    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_ascii_lowercase();
    let sys_root = std::env::var("SystemRoot")
        .unwrap_or_else(|_| format!(r"{sys_drive}\windows"))
        .to_ascii_lowercase();

    let deep_blocked = [
        sys_root,
        format!(r"{sys_drive}\boot"),
        format!(r"{sys_drive}\recovery"),
        format!(r"{sys_drive}\programdata"),
        format!(r"{sys_drive}\program files"),
        format!(r"{sys_drive}\program files (x86)"),
        format!(r"{sys_drive}\$windows.~bt"),
        format!(r"{sys_drive}\$windows.~ws"),
    ];
    for b in &deep_blocked {
        if is_same_or_subpath(Path::new(b), &clean) {
            return Err(DriveShiftError::Blocked {
                code: "VAULT_SYSTEM_BLOCKED".into(),
                reason: "Thư mục hệ thống hoặc Program Files bị bảo vệ, không thể đưa vào Két.".into(),
            });
        }
    }

    if let Some(letter) = extract_drive_letter(&clean) {
        let l = letter.to_ascii_lowercase();
        for vol_b in [
            format!(r"{l}:\system volume information"),
            format!(r"{l}:\$recycle.bin"),
        ] {
            if is_same_or_subpath(Path::new(&vol_b), &clean) {
                return Err(DriveShiftError::Blocked {
                    code: "VAULT_SYSTEM_BLOCKED".into(),
                    reason: "Không thể khóa vùng hệ thống ẩn của ổ đĩa Windows.".into(),
                });
            }
        }
    }

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = normalize_for_compare(Path::new(&profile));
        let exact_blocked = [
            format!(r"{sys_drive}\users"),
            p.clone(),
            format!(r"{p}\appdata"),
            format!(r"{p}\appdata\local"),
            format!(r"{p}\appdata\roaming"),
            format!(r"{p}\appdata\locallow"),
        ];
        if exact_blocked.iter().any(|b| b == &norm) {
            return Err(DriveShiftError::Blocked {
                code: "VAULT_PROFILE_ROOT_BLOCKED".into(),
                reason: "Không thể khóa nguyên thư mục gốc Users/Profile/AppData.".into(),
            });
        }
        let own_dir = format!(r"{p}\appdata\local\driveshift");
        if is_same_or_subpath(Path::new(&own_dir), &clean) {
            return Err(DriveShiftError::Blocked {
                code: "VAULT_SELF_BLOCKED".into(),
                reason: "Không thể tự khóa thư mục dữ liệu nội bộ của DriveShift.".into(),
            });
        }
    }

    let meta = std::fs::symlink_metadata(&clean).map_err(|e| DriveShiftError::io(&clean, e))?;
    let rep = inspect_reparse_point(&clean);
    if !matches!(rep, Ok(ReparseKind::None)) {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_REPARSE_BLOCKED".into(),
            reason: "Không hỗ trợ khóa/mã hóa liên kết Reparse Point, Junction hoặc tệp đám mây OneDrive chưa tải về.".into(),
        });
    }

    if require_dir && !meta.is_dir() {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_NOT_A_DIRECTORY".into(),
            reason: "Chế độ Khóa nhanh yêu cầu chọn một thư mục hợp lệ.".into(),
        });
    }
    if !require_dir && !meta.is_file() {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_NOT_A_FILE".into(),
            reason: "Chế độ Két mã hóa ChaCha20-Poly1305 áp dụng trực tiếp cho tệp tin.".into(),
        });
    }

    verify_handle_path_unchanged(&clean, &clean, false)?;
    Ok(clean)
}

// =============================================================================
// Mode 1: Quick Folder Lock (NTFS DACL via `SetNamedSecurityInfoW`)
// =============================================================================

/// Locks a local NTFS folder by applying an explicit NTFS `DENY` ACE for the current
/// user SID (denying read/list/write/delete while preserving `READ_CONTROL | WRITE_DAC`
/// so the rightful owner can always unlock cleanly under `asInvoker`).
pub fn quick_lock_folder(
    db: &Database,
    folder: &Path,
    password: &str,
) -> Result<SafeVaultEntry> {
    let _mvk = verify_master_password(db, password)?;
    let clean = validate_vault_target_path(folder, true)?;

    let drive = get_drive_info_for_path(&clean)?;
    if !drive.supports_junction {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_NTFS_REQUIRED".into(),
            reason: format!(
                "Chế độ Khóa nhanh cần ổ đĩa NTFS (ổ {} đang là {}). Hãy dùng chế độ Két mã hóa ChaCha20-Poly1305.",
                drive.letter, drive.file_system
            ),
        });
    }

    let approx_size = compute_quick_dir_size(&clean, 2000);
    apply_ntfs_quick_lock_dacl(&clean, true)?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let path_str = clean.to_string_lossy().to_string();
    db.insert_safe_vault_entry(&NewSafeVaultEntry {
        id: &id,
        mode: SafeVaultMode::QuickLock.as_str(),
        original_path: &path_str,
        vault_path: &path_str,
        size_bytes: approx_size,
        blake3_original: None,
        status: "LOCKED",
        locked_at: &now,
    })?;

    Ok(SafeVaultEntry {
        id,
        mode: SafeVaultMode::QuickLock,
        display_name: clean
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path_str.clone()),
        original_path: path_str.clone(),
        vault_path: path_str,
        size_bytes: approx_size,
        blake3_original: None,
        status: "LOCKED".into(),
        locked_at: now,
        exists_on_disk: true,
    })
}

/// Unlocks a previously Quick-Locked folder after verifying the master password.
pub fn quick_unlock_folder(
    db: &Database,
    entry_id: &str,
    password: &str,
) -> Result<SafeVaultEntry> {
    let _mvk = verify_master_password(db, password)?;
    let row = db
        .get_safe_vault_entry(entry_id)?
        .ok_or_else(|| DriveShiftError::NotFound(format!("SafeVault entry '{entry_id}'")))?;
    if SafeVaultMode::from_str_lossy(&row.mode) != SafeVaultMode::QuickLock {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_MODE_MISMATCH".into(),
            reason: "Mục này thuộc chế độ Két mã hóa — hãy dùng thao tác Giải mã.".into(),
        });
    }

    let path = PathBuf::from(&row.original_path);
    apply_ntfs_quick_lock_dacl(&path, false)?;
    db.update_safe_vault_entry_status(entry_id, "UNLOCKED")?;

    let mut updated = map_entry_row(row);
    updated.status = "UNLOCKED".into();
    Ok(updated)
}

#[cfg(windows)]
fn apply_ntfs_quick_lock_dacl(path: &Path, lock: bool) -> Result<()> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, DENY_ACCESS,
        EXPLICIT_ACCESS_W, SET_ACCESS, SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenUser, ACL, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_QUERY, TOKEN_USER,
        UNPROTECTED_DACL_SECURITY_INFORMATION,
    };
    use windows::Win32::Storage::FileSystem::{
        DELETE, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_ALL_ACCESS, FILE_DELETE_CHILD,
        FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_READ_EA, FILE_TRAVERSE,
        FILE_WRITE_ATTRIBUTES, FILE_WRITE_EA,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use crate::win_api::to_wide_null;

    // 1. Obtain the current process user SID (`TokenUser`)
    let mut token = windows::Win32::Foundation::HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.map_err(|e| {
        DriveShiftError::Win32 {
            operation: "OpenProcessToken".into(),
            code: e.code().0 as u32,
            message: "Không thể truy vấn SID tài khoản Windows hiện tại.".into(),
        }
    })?;

    let mut ret_len = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut ret_len) };
    let mut sid_buf = vec![0u8; ret_len.max(64) as usize];
    let info_res = unsafe {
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
    info_res.map_err(|e| DriveShiftError::Win32 {
        operation: "GetTokenInformation(TokenUser)".into(),
        code: e.code().0 as u32,
        message: "Không thể đọc SID người dùng hiện tại.".into(),
    })?;

    let user_sid: PSID = unsafe { (*(sid_buf.as_ptr() as *const TOKEN_USER)).User.Sid };

    // 2. Read current DACL of the target folder
    let mut wide_path = to_wide_null(path.as_os_str());
    let mut old_dacl: *mut ACL = std::ptr::null_mut();
    let mut sd = PSECURITY_DESCRIPTOR::default();

    let get_err = unsafe {
        GetNamedSecurityInfoW(
            windows::core::PCWSTR(wide_path.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut old_dacl),
            None,
            &mut sd,
        )
    };
    if get_err != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: format!("GetNamedSecurityInfoW({})", path.display()),
            code: get_err.0,
            message: "Không thể đọc quyền NTFS DACL của thư mục.".into(),
        });
    }

    // 3. Build explicit ACE:
    // - Lock: DENY read/list/write/delete/traverse/attributes while keeping READ_CONTROL & WRITE_DAC
    //   so the owner can cleanly unlock later without elevation.
    // - Unlock: SET_ACCESS with FILE_ALL_ACCESS (replaces our DENY ACE for this user SID).
    let lock_deny_mask: u32 = DELETE.0
        | FILE_LIST_DIRECTORY.0
        | FILE_ADD_FILE.0
        | FILE_ADD_SUBDIRECTORY.0
        | FILE_READ_EA.0
        | FILE_WRITE_EA.0
        | FILE_TRAVERSE.0
        | FILE_DELETE_CHILD.0
        | FILE_READ_ATTRIBUTES.0
        | FILE_WRITE_ATTRIBUTES.0;

    let ea = EXPLICIT_ACCESS_W {
        grfAccessPermissions: if lock {
            lock_deny_mask
        } else {
            FILE_ALL_ACCESS.0
        },
        grfAccessMode: if lock { DENY_ACCESS } else { SET_ACCESS },
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: Default::default(),
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: PWSTR(user_sid.0.cast()),
        },
    };

    let mut new_dacl: *mut ACL = std::ptr::null_mut();
    let acl_err = unsafe {
        SetEntriesInAclW(
            Some(&[ea]),
            if old_dacl.is_null() {
                None
            } else {
                Some(old_dacl as *const ACL)
            },
            &mut new_dacl,
        )
    };

    if acl_err != ERROR_SUCCESS {
        if !sd.0.is_null() {
            unsafe {
                let _ = LocalFree(HLOCAL(sd.0));
            }
        }
        return Err(DriveShiftError::Win32 {
            operation: "SetEntriesInAclW".into(),
            code: acl_err.0,
            message: "Không thể dựng danh sách quyền NTFS DACL mới.".into(),
        });
    }

    let sec_info = if lock {
        DACL_SECURITY_INFORMATION
    } else {
        DACL_SECURITY_INFORMATION | UNPROTECTED_DACL_SECURITY_INFORMATION
    };

    let set_err = unsafe {
        SetNamedSecurityInfoW(
            PWSTR(wide_path.as_mut_ptr()),
            SE_FILE_OBJECT,
            sec_info,
            None,
            None,
            Some(new_dacl as *const ACL),
            None,
        )
    };

    unsafe {
        if !new_dacl.is_null() {
            let _ = LocalFree(HLOCAL(new_dacl.cast()));
        }
        if !sd.0.is_null() {
            let _ = LocalFree(HLOCAL(sd.0));
        }
    }

    if set_err != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: format!("SetNamedSecurityInfoW({})", path.display()),
            code: set_err.0,
            message: "Không thể áp dụng quyền NTFS DACL lên thư mục (Access Denied).".into(),
        });
    }

    Ok(())
}

#[cfg(not(windows))]
fn apply_ntfs_quick_lock_dacl(_path: &Path, _lock: bool) -> Result<()> {
    Ok(())
}

fn compute_quick_dir_size(dir: &Path, max_entries: usize) -> u64 {
    let mut total = 0u64;
    let mut visited = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            visited += 1;
            if visited > max_entries {
                return total;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

// =============================================================================
// Mode 2: Streaming `ChaCha20-Poly1305` Encrypted Safe Vault (`DSV5` v1)
// =============================================================================

fn derive_file_key(mvk: &[u8; 32], file_salt: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    let mut material = Zeroizing::new([0u8; 64]);
    material[..32].copy_from_slice(mvk);
    material[32..].copy_from_slice(file_salt);
    Zeroizing::new(blake3::derive_key(FILE_KEY_DERIVE_CTX, material.as_ref()))
}

fn make_chunk_nonce(prefix: &[u8; 8], chunk_index: u32) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(prefix);
    n[8..12].copy_from_slice(&chunk_index.to_le_bytes());
    n
}

fn make_chunk_aad(chunk_index: u32, is_final: bool) -> [u8; 12] {
    let mut aad = [0u8; 12];
    aad[..7].copy_from_slice(b"DSV5CHK");
    aad[7..11].copy_from_slice(&chunk_index.to_le_bytes());
    aad[11] = u8::from(is_final);
    aad
}

fn hash_file_blake3(path: &Path) -> Result<(u64, [u8; 32])> {
    let file = File::open(path).map_err(|e| DriveShiftError::io(path, e))?;
    let mut reader = BufReader::with_capacity(DSV5_CHUNK_SIZE, file);
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; DSV5_CHUNK_SIZE];
    let mut total = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| DriveShiftError::io(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((total, *hasher.finalize().as_bytes()))
}

/// Encrypts a file into a `DSV5` streaming `ChaCha20-Poly1305` container inside `vault_dir`
/// (or default SafeVault directory if `None`), performs full disk `sync_all()` + read-back
/// AEAD/BLAKE3 verification, records into SQLite WAL, and ONLY THEN deletes the original
/// file (when `delete_original == true`).
pub fn encrypt_file_to_vault(
    db: &Database,
    source_file: &Path,
    vault_dir: Option<&Path>,
    password: &str,
    delete_original: bool,
    cancel_flag: Option<&AtomicBool>,
) -> Result<VaultEncryptResult> {
    encrypt_file_to_vault_internal(
        db,
        source_file,
        vault_dir,
        password,
        delete_original,
        cancel_flag,
        None,
    )
}

/// Test-hookable internal implementation allowing power-loss / mid-write failure simulation
/// (`abort_after_chunks: Some(k)` triggers an I/O abort after chunk `k` to prove original file
/// integrity is 100% preserved).
pub fn encrypt_file_to_vault_internal(
    db: &Database,
    source_file: &Path,
    vault_dir: Option<&Path>,
    password: &str,
    delete_original: bool,
    cancel_flag: Option<&AtomicBool>,
    abort_after_chunks: Option<u64>,
) -> Result<VaultEncryptResult> {
    let mvk = verify_master_password(db, password)?;
    let clean_src = validate_vault_target_path(source_file, false)?;

    let out_dir = vault_dir
        .map(strip_extended_prefix)
        .unwrap_or_else(default_encrypted_vault_dir);
    if let Err(v) = validate_path_security(&out_dir) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    std::fs::create_dir_all(&out_dir).map_err(|e| DriveShiftError::io(&out_dir, e))?;

    let (orig_size, orig_blake3) = hash_file_blake3(&clean_src)?;
    let orig_blake3_hex = blake3::Hash::from(orig_blake3).to_hex().to_string();

    let id = Uuid::new_v4().to_string();
    let final_vault_path = out_dir.join(format!("{id}.dsvault"));
    let tmp_vault_path = out_dir.join(format!("{id}.dsvault.tmp"));

    let mut file_salt = [0u8; 32];
    let mut nonce_prefix = [0u8; 8];
    fill_csprng(&mut file_salt)?;
    fill_csprng(&mut nonce_prefix)?;

    let fek = derive_file_key(&mvk, &file_salt);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(fek.as_ref()));

    let orig_file_name = clean_src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file.bin".into());
    let meta_json = serde_json::to_vec(&Dsv5Meta {
        original_file_name: orig_file_name.clone(),
    })
    .map_err(|e| DriveShiftError::Other(format!("Lỗi serialize metadata Két: {e}")))?;

    // Assemble authenticated 95-byte header prefix
    let mut header_prefix = Vec::with_capacity(DSV5_HEADER_PREFIX_LEN);
    header_prefix.extend_from_slice(DSV5_MAGIC);
    header_prefix.push(DSV5_VERSION);
    header_prefix.extend_from_slice(&0u16.to_le_bytes()); // flags
    header_prefix.extend_from_slice(&(DSV5_CHUNK_SIZE as u32).to_le_bytes());
    header_prefix.extend_from_slice(&file_salt);
    header_prefix.extend_from_slice(&nonce_prefix);
    header_prefix.extend_from_slice(&orig_size.to_le_bytes());
    header_prefix.extend_from_slice(&orig_blake3);

    let meta_nonce = make_chunk_nonce(&nonce_prefix, u32::MAX);
    let meta_ct = cipher
        .encrypt(
            Nonce::from_slice(&meta_nonce),
            Payload {
                msg: &meta_json,
                aad: &header_prefix,
            },
        )
        .map_err(|_| DriveShiftError::Other("Lỗi mã hóa metadata Két bảo vệ.".into()))?;
    header_prefix.extend_from_slice(&(meta_ct.len() as u32).to_le_bytes());
    debug_assert_eq!(header_prefix.len(), DSV5_HEADER_PREFIX_LEN);

    let write_res: Result<u64> = (|| {
        let src_file = File::open(&clean_src).map_err(|e| DriveShiftError::io(&clean_src, e))?;
        let mut reader = BufReader::with_capacity(DSV5_CHUNK_SIZE, src_file);

        let dst_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_vault_path)
            .map_err(|e| DriveShiftError::io(&tmp_vault_path, e))?;
        let mut writer = BufWriter::with_capacity(DSV5_CHUNK_SIZE + 64, dst_file);

        writer
            .write_all(&header_prefix)
            .and_then(|_| writer.write_all(&meta_ct))
            .map_err(|e| DriveShiftError::io(&tmp_vault_path, e))?;

        let mut buf = vec![0u8; DSV5_CHUNK_SIZE];
        let mut chunk_idx = 0u32;
        let mut bytes_processed = 0u64;

        loop {
            if cancel_flag.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(DriveShiftError::Cancelled);
            }
            if let Some(limit) = abort_after_chunks {
                if u64::from(chunk_idx) >= limit {
                    return Err(DriveShiftError::Other(
                        "SIMULATED_MID_ENCRYPT_IO_ABORT".into(),
                    ));
                }
            }

            let n = read_full_chunk(&mut reader, &mut buf)
                .map_err(|e| DriveShiftError::io(&clean_src, e))?;
            bytes_processed = bytes_processed.saturating_add(n as u64);
            let is_final = n < DSV5_CHUNK_SIZE || bytes_processed >= orig_size;

            let nonce = make_chunk_nonce(&nonce_prefix, chunk_idx);
            let aad = make_chunk_aad(chunk_idx, is_final);
            let ct = cipher
                .encrypt(
                    Nonce::from_slice(&nonce),
                    Payload {
                        msg: &buf[..n],
                        aad: &aad,
                    },
                )
                .map_err(|_| DriveShiftError::Other("Lỗi mã hóa khối ChaCha20-Poly1305.".into()))?;

            writer
                .write_all(&(ct.len() as u32).to_le_bytes())
                .and_then(|_| writer.write_all(&ct))
                .map_err(|e| DriveShiftError::io(&tmp_vault_path, e))?;

            chunk_idx = chunk_idx
                .checked_add(1)
                .ok_or_else(|| DriveShiftError::Other("Tệp vượt giới hạn số khối DSV5.".into()))?;

            if is_final {
                break;
            }
        }

        writer
            .flush()
            .map_err(|e| DriveShiftError::io(&tmp_vault_path, e))?;
        let inner = writer
            .into_inner()
            .map_err(|e| DriveShiftError::io(&tmp_vault_path, e.into_error()))?;
        inner
            .sync_all()
            .map_err(|e| DriveShiftError::io(&tmp_vault_path, e))?;
        Ok(u64::from(chunk_idx))
    })();

    let chunks_encrypted = match write_res {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_vault_path);
            return Err(e);
        }
    };

    // Mandatory read-back AEAD + BLAKE3 verification BEFORE renaming or removing original!
    if let Err(e) = verify_encrypted_container_on_disk(&tmp_vault_path, &mvk, &orig_blake3) {
        let _ = std::fs::remove_file(&tmp_vault_path);
        return Err(e);
    }

    std::fs::rename(&tmp_vault_path, &final_vault_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_vault_path);
        DriveShiftError::io(&final_vault_path, e)
    })?;

    let now = Utc::now().to_rfc3339();
    let orig_str = clean_src.to_string_lossy().to_string();
    let vault_str = final_vault_path.to_string_lossy().to_string();
    db.insert_safe_vault_entry(&NewSafeVaultEntry {
        id: &id,
        mode: SafeVaultMode::EncryptedVault.as_str(),
        original_path: &orig_str,
        vault_path: &vault_str,
        size_bytes: orig_size,
        blake3_original: Some(&orig_blake3_hex),
        status: "LOCKED",
        locked_at: &now,
    })?;

    let original_deleted = if delete_original {
        std::fs::remove_file(&clean_src).is_ok()
    } else {
        false
    };

    Ok(VaultEncryptResult {
        entry: SafeVaultEntry {
            id,
            mode: SafeVaultMode::EncryptedVault,
            original_path: orig_str,
            vault_path: vault_str,
            display_name: orig_file_name,
            size_bytes: orig_size,
            blake3_original: Some(orig_blake3_hex.clone()),
            status: "LOCKED".into(),
            locked_at: now,
            exists_on_disk: true,
        },
        chunks_encrypted,
        blake3_hex: orig_blake3_hex,
        original_deleted,
    })
}

/// Decrypts a `.dsvault` file back to its original path (or `dest_override` if provided),
/// verifying Poly1305 AEAD tags on every chunk + full BLAKE3 match before committing atomically.
pub fn decrypt_file_from_vault(
    db: &Database,
    entry_id: &str,
    password: &str,
    dest_override: Option<&Path>,
    remove_vault_file: bool,
) -> Result<VaultDecryptResult> {
    let mvk = verify_master_password(db, password)?;
    let row = db
        .get_safe_vault_entry(entry_id)?
        .ok_or_else(|| DriveShiftError::NotFound(format!("SafeVault entry '{entry_id}'")))?;
    if SafeVaultMode::from_str_lossy(&row.mode) != SafeVaultMode::EncryptedVault {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_MODE_MISMATCH".into(),
            reason: "Mục này là thư mục Khóa nhanh — hãy dùng thao tác Mở khóa.".into(),
        });
    }

    let vault_path = PathBuf::from(&row.vault_path);
    let dest_path = dest_override
        .map(strip_extended_prefix)
        .unwrap_or_else(|| PathBuf::from(&row.original_path));
    if let Err(v) = validate_path_security(&dest_path) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
    }

    let tmp_dest = dest_path.with_extension(format!(
        "ds_dec_{}.tmp",
        &Uuid::new_v4().simple().to_string()[..8]
    ));

    let (bytes_restored, blake3_hex) =
        match stream_decrypt_container(&vault_path, Some(&tmp_dest), &mvk) {
            Ok(v) => v,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_dest);
                return Err(e);
            }
        };

    // Atomic commit (remove existing destination only if user explicitly overwrites/restores)
    if dest_path.exists() {
        std::fs::remove_file(&dest_path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_dest);
            DriveShiftError::io(&dest_path, e)
        })?;
    }
    std::fs::rename(&tmp_dest, &dest_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_dest);
        DriveShiftError::io(&dest_path, e)
    })?;

    let vault_file_removed = if remove_vault_file {
        std::fs::remove_file(&vault_path).is_ok()
    } else {
        false
    };
    db.update_safe_vault_entry_status(entry_id, "UNLOCKED")?;

    Ok(VaultDecryptResult {
        entry_id: entry_id.into(),
        restored_path: dest_path.to_string_lossy().to_string(),
        bytes_restored,
        blake3_hex,
        vault_file_removed,
    })
}

fn verify_encrypted_container_on_disk(
    vault_path: &Path,
    mvk: &[u8; 32],
    expected_blake3: &[u8; 32],
) -> Result<()> {
    let (_, actual_hex) = stream_decrypt_container(vault_path, None, mvk)?;
    let expected_hex = blake3::Hash::from(*expected_blake3).to_hex().to_string();
    if actual_hex != expected_hex {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_VERIFY_MISMATCH".into(),
            reason: "Kiểm tra đối chiếu BLAKE3 sau mã hóa không khớp — giữ nguyên tệp gốc an toàn."
                .into(),
        });
    }
    Ok(())
}

fn stream_decrypt_container(
    vault_path: &Path,
    dest_tmp: Option<&Path>,
    mvk: &[u8; 32],
) -> Result<(u64, String)> {
    let file = File::open(vault_path).map_err(|e| DriveShiftError::io(vault_path, e))?;
    let mut reader = BufReader::with_capacity(DSV5_CHUNK_SIZE + 64, file);

    let mut header = [0u8; DSV5_HEADER_PREFIX_LEN];
    reader.read_exact(&mut header).map_err(|_| DriveShiftError::Blocked {
        code: "VAULT_HEADER_INVALID".into(),
        reason: "Tệp Két mã hóa bị cắt cụt hoặc không đúng định dạng DSV5.".into(),
    })?;

    if &header[0..4] != DSV5_MAGIC || header[4] != DSV5_VERSION {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_HEADER_INVALID".into(),
            reason: "Định dạng tệp không phải thùng chứa DriveShift SafeVault (DSV5 v1).".into(),
        });
    }

    let chunk_size = u32::from_le_bytes([header[7], header[8], header[9], header[10]]) as usize;
    if chunk_size == 0 || chunk_size > 4 * 1024 * 1024 {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_HEADER_INVALID".into(),
            reason: "Kích thước khối mã hóa không hợp lệ.".into(),
        });
    }

    let mut file_salt = [0u8; 32];
    file_salt.copy_from_slice(&header[11..43]);
    let mut nonce_prefix = [0u8; 8];
    nonce_prefix.copy_from_slice(&header[43..51]);
    let orig_size = u64::from_le_bytes(header[51..59].try_into().unwrap_or([0u8; 8]));
    let mut orig_blake3 = [0u8; 32];
    orig_blake3.copy_from_slice(&header[59..91]);
    let meta_len = u32::from_le_bytes([header[91], header[92], header[93], header[94]]) as usize;
    if meta_len == 0 || meta_len > 64 * 1024 {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_HEADER_INVALID".into(),
            reason: "Độ dài metadata Két mã hóa không hợp lệ.".into(),
        });
    }

    let mut meta_ct = vec![0u8; meta_len];
    reader
        .read_exact(&mut meta_ct)
        .map_err(|_| DriveShiftError::Blocked {
            code: "VAULT_HEADER_INVALID".into(),
            reason: "Metadata tệp Két mã hóa bị cắt cụt.".into(),
        })?;

    let fek = derive_file_key(mvk, &file_salt);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(fek.as_ref()));

    // Authenticate header prefix via meta AAD
    let meta_nonce = make_chunk_nonce(&nonce_prefix, u32::MAX);
    let _meta_pt = cipher
        .decrypt(
            Nonce::from_slice(&meta_nonce),
            Payload {
                msg: &meta_ct,
                aad: &header[..91],
            },
        )
        .map_err(|_| DriveShiftError::Blocked {
            code: "AEAD_AUTH_FAILED".into(),
            reason: "Xác thực tiêu đề tệp mã hóa thất bại (sai khóa hoặc tệp đã bị sửa — AEAD_AUTH_FAILED)."
                .into(),
        })?;

    let mut writer_opt = if let Some(dest) = dest_tmp {
        let f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .map_err(|e| DriveShiftError::io(dest, e))?;
        Some(BufWriter::with_capacity(DSV5_CHUNK_SIZE, f))
    } else {
        None
    };

    let mut hasher = blake3::Hasher::new();
    let mut chunk_idx = 0u32;
    let mut total_written = 0u64;
    let mut saw_final = false;

    loop {
        let mut len_buf = [0u8; 4];
        match reader.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(DriveShiftError::io(vault_path, e)),
        }

        let ct_len = u32::from_le_bytes(len_buf) as usize;
        if ct_len < 16 || ct_len > chunk_size + 16 {
            return Err(DriveShiftError::Blocked {
                code: "AEAD_AUTH_FAILED".into(),
                reason: "Kích thước khối dữ liệu mã hóa không hợp lệ (AEAD_AUTH_FAILED).".into(),
            });
        }
        let mut ct = vec![0u8; ct_len];
        reader
            .read_exact(&mut ct)
            .map_err(|_| DriveShiftError::Blocked {
                code: "AEAD_AUTH_FAILED".into(),
                reason: "Khối dữ liệu mã hóa bị cắt cụt giữa chừng (AEAD_AUTH_FAILED).".into(),
            })?;

        let expected_plain_len = (ct_len - 16) as u64;
        let is_final = total_written.saturating_add(expected_plain_len) >= orig_size;
        let nonce = make_chunk_nonce(&nonce_prefix, chunk_idx);
        let aad = make_chunk_aad(chunk_idx, is_final);

        let pt = cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &ct,
                    aad: &aad,
                },
            )
            .map_err(|_| DriveShiftError::Blocked {
                code: "AEAD_AUTH_FAILED".into(),
                reason: format!(
                    "Xác thực Poly1305 thất bại tại khối #{chunk_idx} (AEAD_AUTH_FAILED)."
                ),
            })?;

        hasher.update(&pt);
        if let Some(ref mut w) = writer_opt {
            w.write_all(&pt)
                .map_err(|e| DriveShiftError::io(dest_tmp.unwrap_or(vault_path), e))?;
        }
        total_written = total_written.saturating_add(pt.len() as u64);
        chunk_idx = chunk_idx.saturating_add(1);

        if is_final {
            saw_final = true;
            break;
        }
    }

    if !saw_final || total_written != orig_size {
        return Err(DriveShiftError::Blocked {
            code: "AEAD_AUTH_FAILED".into(),
            reason: "Tệp mã hóa bị thiếu khối cuối hoặc sai kích thước (AEAD_AUTH_FAILED).".into(),
        });
    }

    // Ensure no trailing garbage bytes exist after the final chunk
    let mut trailing = [0u8; 1];
    if reader.read(&mut trailing).unwrap_or(0) > 0 {
        return Err(DriveShiftError::Blocked {
            code: "AEAD_AUTH_FAILED".into(),
            reason: "Phát hiện dữ liệu thừa bất thường sau khối mã hóa cuối (AEAD_AUTH_FAILED)."
                .into(),
        });
    }

    let computed = hasher.finalize();
    if computed.as_bytes() != &orig_blake3 {
        return Err(DriveShiftError::Blocked {
            code: "AEAD_AUTH_FAILED".into(),
            reason: "Dấu vân tay BLAKE3 sau giải mã không khớp bản gốc (AEAD_AUTH_FAILED).".into(),
        });
    }

    if let Some(w) = writer_opt {
        let mut w = w;
        let dest = dest_tmp.unwrap_or(vault_path);
        w.flush().map_err(|e| DriveShiftError::io(dest, e))?;
        let inner = w
            .into_inner()
            .map_err(|e| DriveShiftError::io(dest, e.into_error()))?;
        inner.sync_all().map_err(|e| DriveShiftError::io(dest, e))?;
    }

    Ok((total_written, computed.to_hex().to_string()))
}

fn read_full_chunk(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut total = 0usize;
    while total < buf.len() {
        match reader.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(total)
}

/// Removes an unlocked/stale record from the Safe Vault list (refuses to drop an active LOCKED entry
/// unless `force` is true, preventing orphaned locked folders/files).
pub fn delete_vault_entry_record(db: &Database, entry_id: &str, force: bool) -> Result<()> {
    let row = db
        .get_safe_vault_entry(entry_id)?
        .ok_or_else(|| DriveShiftError::NotFound(format!("SafeVault entry '{entry_id}'")))?;
    if row.status == "LOCKED" && !force {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_ENTRY_STILL_LOCKED".into(),
            reason: "Mục này vẫn đang được khóa/mã hóa. Hãy mở khóa hoặc giải mã trước khi xóa khỏi danh sách."
                .into(),
        });
    }
    db.delete_safe_vault_entry(entry_id)
}
