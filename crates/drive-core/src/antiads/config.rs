//! Versioned `config.json` persistence for DriveShift Anti-Ads (OS-agnostic core logic).
//!
//! Contract (Section 5.1 & 5.2):
//! - Schema versioned (`schema_version: 1`) with explicit migration hook.
//! - Separate flags per layer (`core`, `dns`, `mitm`, `extension`) plus `master_enabled`.
//! - Default policy (D5): `core = true`, `dns = true`, `mitm = false` (NEVER enabled by default),
//!   `extension = true`.
//! - Windows state root: `%APPDATA%\DriveShift\antiads\`.
//! - Idempotent writes (L8): saving identical config returns `ConfigWriteOutcome::AlreadyApplied`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};

pub const CONFIG_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_DNS_PRIMARY_PORT: u16 = 53;
pub const DEFAULT_DNS_FALLBACK_PORT: u16 = 53535;
pub const DEFAULT_DNS_LOOPBACK_PORT: u16 = DEFAULT_DNS_PRIMARY_PORT;
pub const CONFIG_FILENAME: &str = "config.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerFlags {
    pub core: bool,
    pub dns: bool,
    pub mitm: bool,
    pub extension: bool,
}

impl Default for LayerFlags {
    fn default() -> Self {
        // Decision D5: Core + DNS + Extension ON, MITM strictly OFF by default.
        Self {
            core: true,
            dns: true,
            mitm: false,
            extension: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterListEntry {
    pub url: String,
    pub sha256: String,
    pub updated: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyBlockStats {
    pub day: String,
    pub blocked: u64,
}

impl Default for DailyBlockStats {
    fn default() -> Self {
        Self {
            day: Utc::now().format("%Y-%m-%d").to_string(),
            blocked: 0,
        }
    }
}

/// Snapshot of an adapter's original DNS configuration prior to applying Layer B (D8, D10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsAdapterSnapshot {
    pub adapter_name: String,
    pub ipv4_is_dhcp: bool,
    pub ipv4_servers: Vec<String>,
    pub ipv6_is_dhcp: bool,
    pub ipv6_servers: Vec<String>,
    pub captured_at: String,
}

/// Expected dual-stack loopback DNS targets when Layer B is active (D9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsExpectedState {
    pub ipv4: String,
    pub ipv6: String,
}

impl Default for DnsExpectedState {
    fn default() -> Self {
        Self {
            ipv4: "127.0.0.1".into(),
            ipv6: "::1".into(),
        }
    }
}

/// Dedicated Layer B (DNS Sinkhole) configuration block inside `config.json` (B2 Section 5.1).
/// All fields have defaults so `schema_version: 1` remains backward-compatible with B1 configs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsLayerConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_listen_addr")]
    pub listen_addr: String,
    #[serde(default = "default_dns_port")]
    pub listen_port: u16,
    #[serde(default = "default_upstream_dns")]
    pub upstream: Vec<String>,
    #[serde(default)]
    pub last_snapshot: Option<DnsAdapterSnapshot>,
    #[serde(default)]
    pub expected: DnsExpectedState,
    /// Set to `true` when Layer B overrides Windows DoH / DNS Guard so they do not conflict (D12).
    #[serde(default)]
    pub dns_guard_doh_disabled_by_antiads: bool,
}

impl Default for DnsLayerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            listen_addr: default_listen_addr(),
            listen_port: DEFAULT_DNS_PRIMARY_PORT,
            upstream: default_upstream_dns(),
            last_snapshot: None,
            expected: DnsExpectedState::default(),
            dns_guard_doh_disabled_by_antiads: false,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_listen_addr() -> String {
    "127.0.0.1".into()
}

pub fn default_upstream_dns() -> Vec<String> {
    vec!["1.1.1.1".into(), "8.8.8.8".into()]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiAdsConfig {
    pub schema_version: u32,
    pub master_enabled: bool,
    pub layers: LayerFlags,
    #[serde(default = "default_dns_port")]
    pub dns_port: u16,
    #[serde(default)]
    pub dns: DnsLayerConfig,
    #[serde(default)]
    pub whitelist: Vec<String>,
    #[serde(default = "default_bypass_mitm")]
    pub bypass_mitm: Vec<String>,
    #[serde(default)]
    pub lists: BTreeMap<String, FilterListEntry>,
    #[serde(default)]
    pub stats: DailyBlockStats,
}

fn default_dns_port() -> u16 {
    DEFAULT_DNS_LOOPBACK_PORT
}

/// Default MITM bypass patterns (Vietnamese banks, e-wallets, payment gateways, OS/AV/game updates).
pub fn default_bypass_mitm() -> Vec<String> {
    vec![
        "*.bank".into(),
        "*.gov".into(),
        "*.gov.vn".into(),
        "*.vietcombank.com.vn".into(),
        "*.techcombank.com.vn".into(),
        "*.bidv.com.vn".into(),
        "*.vietinbank.vn".into(),
        "*.mbbank.com.vn".into(),
        "*.acb.com.vn".into(),
        "*.vpbank.com.vn".into(),
        "*.tpb.vn".into(),
        "*.sacombank.com.vn".into(),
        "*.momo.vn".into(),
        "*.zalopay.vn".into(),
        "*.vnpay.vn".into(),
        "*.napas.com.vn".into(),
        "*.paypal.com".into(),
        "*.stripe.com".into(),
        "*.windowsupdate.com".into(),
        "*.update.microsoft.com".into(),
        "*.steampowered.com".into(),
        "*.riotgames.com".into(),
    ]
}

impl Default for AntiAdsConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            master_enabled: true,
            layers: LayerFlags::default(),
            dns_port: DEFAULT_DNS_PRIMARY_PORT,
            dns: DnsLayerConfig::default(),
            whitelist: Vec::new(),
            bypass_mitm: default_bypass_mitm(),
            lists: BTreeMap::new(),
            stats: DailyBlockStats::default(),
        }
    }
}

/// Result of an idempotent config write (L8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigWriteOutcome {
    Updated,
    AlreadyApplied,
}

/// Resolves the canonical Anti-Ads state directory (`%APPDATA%\DriveShift\antiads\` on Windows).
pub fn resolve_antiads_dir() -> PathBuf {
    if let Ok(app_data) = std::env::var("APPDATA") {
        let trimmed = app_data.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("DriveShift").join("antiads");
        }
    }
    std::env::temp_dir().join("DriveShift").join("antiads")
}

/// Resolves the subdirectory for compiled binary engine caches.
pub fn cache_dir_for(state_root: &Path) -> PathBuf {
    state_root.join("cache")
}

/// Resolves the subdirectory for runtime-downloaded filter lists (per D6).
pub fn lists_dir_for(state_root: &Path) -> PathBuf {
    state_root.join("lists")
}

/// Normalizes a domain string for whitelist/bypass matching (lowercase, trims protocol/path/port).
pub fn normalize_domain(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix("https://") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix("http://") {
        s = rest.to_string();
    }
    if let Some((host, _)) = s.split_once('/') {
        s = host.to_string();
    }
    if let Some((host, _)) = s.split_once(':') {
        s = host.to_string();
    }
    let s = s.trim_matches('.').to_string();
    if s.is_empty() || s.contains(char::is_whitespace) || !s.contains('.') {
        return None;
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return None;
    }
    Some(s)
}

/// Returns `true` if `host` matches any wildcard (`*.bank`, `*.vietcombank.com.vn`) or exact domain
/// entry in `patterns` (e.g. `bypass_mitm` protecting banks, wallets, gov, games, and OS updates).
pub fn host_matches_bypass(host: &str, patterns: &[String]) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    for pat in patterns {
        let p = pat.trim().trim_end_matches('.').to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        if let Some(suffix) = p.strip_prefix("*.") {
            if h == suffix || h.ends_with(&format!(".{suffix}")) {
                return true;
            }
        } else if h == p || h.ends_with(&format!(".{p}")) {
            return true;
        }
    }
    false
}

/// Migrates older `config.json` payloads forward to `CONFIG_SCHEMA_VERSION`.
pub fn migrate_config_value(mut value: serde_json::Value) -> Result<AntiAdsConfig> {
    let version = value
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    if version > CONFIG_SCHEMA_VERSION {
        return Err(DriveShiftError::Other(format!(
            "Unsupported antiads config schema_version {version} (max supported: {CONFIG_SCHEMA_VERSION})"
        )));
    }

    if version == 0 {
        if let Some(obj) = value.as_object_mut() {
            obj.insert(
                "schema_version".to_string(),
                serde_json::Value::from(CONFIG_SCHEMA_VERSION),
            );
            // Guardrail D5: ensure MITM is never silently enabled on schema upgrade.
            if let Some(layers) = obj.get_mut("layers").and_then(|v| v.as_object_mut()) {
                layers
                    .entry("mitm".to_string())
                    .or_insert(serde_json::Value::Bool(false));
            }
        }
    }

    let mut cfg: AntiAdsConfig = serde_json::from_value(value).map_err(|e| {
        DriveShiftError::Other(format!("Failed to parse antiads config.json: {e}"))
    })?;
    cfg.schema_version = CONFIG_SCHEMA_VERSION;
    Ok(cfg)
}

/// Loads `config.json` from `state_root` (migrating if needed), or initializes defaults on disk.
pub fn load_or_init_config(state_root: &Path) -> Result<AntiAdsConfig> {
    let path = state_root.join(CONFIG_FILENAME);
    if !path.is_file() {
        let cfg = AntiAdsConfig::default();
        let _ = save_config_idempotent(state_root, &cfg)?;
        return Ok(cfg);
    }
    let raw = fs::read_to_string(&path).map_err(|e| DriveShiftError::io(&path, e))?;
    let val: serde_json::Value =
        serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| {
            DriveShiftError::Other(format!("Invalid JSON in {}: {e}", path.display()))
        })?;
    let cfg = migrate_config_value(val)?;
    Ok(cfg)
}

/// Saves `config.json` atomically (`tmp` + `sync_all` + rename) and idempotently (L8).
pub fn save_config_idempotent(
    state_root: &Path,
    cfg: &AntiAdsConfig,
) -> Result<ConfigWriteOutcome> {
    fs::create_dir_all(state_root).map_err(|e| DriveShiftError::io(state_root, e))?;
    let path = state_root.join(CONFIG_FILENAME);
    let mut bytes = serde_json::to_vec_pretty(cfg)
        .map_err(|e| DriveShiftError::Other(format!("Serialize antiads config failed: {e}")))?;
    bytes.push(b'\n');

    if path.is_file() {
        if let Ok(existing) = fs::read(&path) {
            if existing == bytes {
                return Ok(ConfigWriteOutcome::AlreadyApplied);
            }
        }
    }

    let tmp_path = state_root.join(format!(
        "{CONFIG_FILENAME}.tmp_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    {
        let mut f = File::create(&tmp_path).map_err(|e| DriveShiftError::io(&tmp_path, e))?;
        f.write_all(&bytes)
            .map_err(|e| DriveShiftError::io(&tmp_path, e))?;
        f.sync_all()
            .map_err(|e| DriveShiftError::io(&tmp_path, e))?;
    }
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp_path, &path).map_err(|e| DriveShiftError::io(&path, e))?;
    Ok(ConfigWriteOutcome::Updated)
}
