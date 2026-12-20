//! Phase G (G2–G5): Multi-adapter DNS ownership arbitration, gateway filtering,
//! dual-stack IPv4/IPv6 WAL, and self-relaunch UAC elevation helper (`--antiads-dns-apply`).
//!
//! Strictly adheres to:
//! - D1: Single DNS owner (`AntiAds > network_dns`).
//! - D3: `asInvoker` app; elevates only via `<exe> --antiads-dns-apply --payload <abs> --result <abs>`,
//!   parent waits ≤ 30s, classifies `OK | ELEVATION_CANCELLED | TIMEOUT | ERROR`, never relies on
//!   `%APPDATA%` inside elevated child, never loops UAC, never auto-relaunches at startup.
//! - F8: Flushes Windows DNS client cache after every apply/restore.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use drive_core::antiads::config::DnsAdapterSnapshot;
use drive_core::antiads::dns_sinkhole::{
    is_snapshot_already_loopback, parse_netsh_dns_output, DnsPendingWal,
};
use drive_core::network_dns::{flush_dns_cache, validate_adapter_name};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use super::win_ffi::{
    is_current_process_elevated, is_pid_alive, is_warp_service_running, launch_elevated_and_wait,
    system32_netsh_path, utc_now_rfc3339, ElevationLaunchResult, ERROR_CANCELLED,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const ELEVATION_TIMEOUT_SECS: u64 = 30;
pub const MULTI_WAL_SCHEMA_VERSION: u32 = 2;

/// D1 / G2 single DNS adapter ownership classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DnsOwner {
    System,
    NetworkDnsModule,
    AntiAds,
    ExternalOverride,
}

/// Logged explanation for every adapter skipped by Layer B (G2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedAdapterLog {
    pub adapter_name: String,
    pub interface_index: u32,
    pub state: String,
    pub has_v4_gateway: bool,
    pub has_v6_gateway: bool,
    pub reason_code: String,
    pub detail: String,
}

/// Live per-adapter network + DNS inspection snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterInspection {
    pub adapter_name: String,
    pub interface_index: u32,
    pub state: String,
    pub has_v4_gateway: bool,
    pub has_v6_gateway: bool,
    pub ipv4_gateways: Vec<String>,
    pub ipv6_gateways: Vec<String>,
    pub ipv4_is_dhcp: bool,
    pub ipv4_servers: Vec<String>,
    pub ipv6_is_dhcp: bool,
    pub ipv6_servers: Vec<String>,
    pub is_warp_dns: bool,
    pub is_loopback_dns: bool,
    pub eligible: bool,
    pub skip_reason: Option<String>,
}

impl AdapterInspection {
    pub fn to_dns_snapshot(&self, captured_at: &str) -> DnsAdapterSnapshot {
        DnsAdapterSnapshot {
            adapter_name: self.adapter_name.clone(),
            ipv4_is_dhcp: self.ipv4_is_dhcp,
            ipv4_servers: self.ipv4_servers.clone(),
            ipv6_is_dhcp: self.ipv6_is_dhcp,
            ipv6_servers: self.ipv6_servers.clone(),
            captured_at: captured_at.to_string(),
        }
    }
}

/// Complete adapter inventory returned for G2 verification and diagnostics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInventorySnapshot {
    pub all_adapters: Vec<AdapterInspection>,
    pub eligible_adapters: Vec<AdapterInspection>,
    pub skipped_adapters: Vec<SkippedAdapterLog>,
    pub warp_service_running: bool,
    pub warp_dns_active: bool,
}

/// Multi-adapter Write-Ahead Log (`dns_pending.json`, schema v2) storing original IPv4 + IPv6 DNS
/// of ALL modified gateway adapters before any mutation (G2 / G4 / G5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultiAdapterWal {
    pub schema_version: u32,
    pub pid: u32,
    pub created_at: String,
    pub adapters: Vec<DnsAdapterSnapshot>,
    #[serde(default)]
    pub skipped_adapters: Vec<SkippedAdapterLog>,
    pub target_ipv4: String,
    pub target_ipv6: String,
}

/// Action executed by `<exe> --antiads-dns-apply --payload <abs> --result <abs>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ElevationAction {
    Apply,
    Restore,
    Recover,
}

/// Payload passed via absolute path `--payload <abs>` to the elevated child (D3).
/// Contains ONLY absolute paths so over-the-shoulder elevation never reads `%APPDATA%`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElevationPayload {
    pub schema_version: u32,
    pub action: ElevationAction,
    pub wal_path: String,
    pub result_path: String,
    pub adapters: Vec<DnsAdapterSnapshot>,
    #[serde(default)]
    pub skipped_adapters: Vec<SkippedAdapterLog>,
    pub requested_pid: u32,
    #[serde(default)]
    pub force: bool,
    pub created_at: String,
}

/// Standardized G3 elevation outcome classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ElevationResultStatus {
    Ok,
    ElevationCancelled,
    Timeout,
    Error,
}

/// Per-adapter before/after DNS evidence captured by the elevated helper.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterBeforeAfter {
    pub adapter_name: String,
    pub before: Option<DnsAdapterSnapshot>,
    pub after: Option<DnsAdapterSnapshot>,
    pub netsh_calls: usize,
    pub ok: bool,
    #[serde(default)]
    pub needs_admin: bool,
    pub error: Option<String>,
}

/// P0.6 Lỗ 4 (5.1): Exact `netsh` commands planned for one adapter during `--dry-run`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DryRunAdapterPlan {
    pub adapter_name: String,
    pub interface_index: u32,
    pub state: String,
    pub eligible: bool,
    pub skip_reason: Option<String>,
    pub current_dns: DnsAdapterSnapshot,
    pub apply_commands: Vec<String>,
    pub restore_commands: Vec<String>,
}

/// P0.6 Lỗ 4 (5.1): Complete JSON output of `<exe> --antiads-dns-apply --dry-run`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DryRunDnsPlan {
    pub dry_run: bool,
    pub pid: u32,
    pub exe_path: String,
    pub is_elevated: bool,
    pub netsh_exe: String,
    pub wal_path: String,
    pub target_ipv4: String,
    pub target_ipv6: String,
    pub adapters: Vec<DryRunAdapterPlan>,
    pub skipped_adapters: Vec<SkippedAdapterLog>,
    pub cache_flush_command: String,
    pub timestamp: String,
}

/// Standardized JSON result file written to `--result <abs>` for BOTH Yes and No UAC branches (G3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElevationResultFile {
    pub status: ElevationResultStatus,
    pub ok: bool,
    pub win32_error: Option<u32>,
    pub action: ElevationAction,
    pub elevated_pid: Option<u32>,
    pub requested_pid: u32,
    pub exe_path: String,
    pub wal_path: String,
    pub adapters: Vec<AdapterBeforeAfter>,
    pub skipped_adapters: Vec<SkippedAdapterLog>,
    pub cache_flushed: bool,
    pub error: Option<String>,
    pub timestamp: String,
}

/// Raw parsed interface line from `netsh interface ipv4 show interfaces`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawNetshInterface {
    pub idx: u32,
    pub state: String,
    pub name: String,
}

/// Parses `netsh interface ipv4 show interfaces` output into `(idx, state, name)`.
pub fn parse_netsh_interfaces(stdout: &str) -> Vec<RawNetshInterface> {
    let mut out = Vec::new();
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("Idx")
            || line.starts_with("---")
            || line.starts_with("Id")
        {
            continue;
        }
        // Format: `<Idx> <Met> <MTU> <State> <Name with spaces...>`
        let mut parts = line.split_whitespace();
        let Some(idx_s) = parts.next() else { continue };
        let Ok(idx) = idx_s.parse::<u32>() else { continue };
        let Some(_met) = parts.next() else { continue };
        let Some(_mtu) = parts.next() else { continue };
        let Some(state) = parts.next() else { continue };
        let rest: Vec<&str> = parts.collect();
        if rest.is_empty() {
            continue;
        }
        let name = rest.join(" ");
        out.push(RawNetshInterface {
            idx,
            state: state.to_ascii_lowercase(),
            name,
        });
    }
    out
}

/// Parses `netsh interface ipv4 show route` or `netsh interface ipv6 show route` and extracts
/// default-route (`0.0.0.0/0` or `::/0`) gateways grouped by interface index.
pub fn parse_default_gateways(stdout: &str, default_prefix: &str) -> HashMap<u32, Vec<String>> {
    let mut map: HashMap<u32, Vec<String>> = HashMap::new();
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("Publish") || line.starts_with("---") {
            continue;
        }
        // Format: `<Publish> <Type> <Met> <Prefix> <Idx> <Gateway/Interface Name>`
        let mut parts = line.split_whitespace();
        let Some(_publish) = parts.next() else { continue };
        let Some(_rtype) = parts.next() else { continue };
        let Some(_met) = parts.next() else { continue };
        let Some(prefix) = parts.next() else { continue };
        if prefix != default_prefix {
            continue;
        }
        let Some(idx_s) = parts.next() else { continue };
        let Ok(idx) = idx_s.parse::<u32>() else { continue };
        let gw: Vec<&str> = parts.collect();
        let gw_str = gw.join(" ");
        if !gw_str.is_empty() {
            let entry = map.entry(idx).or_default();
            if !entry.contains(&gw_str) {
                entry.push(gw_str);
            }
        }
    }
    map
}

/// Returns `Some((reason_code, detail))` if an adapter must be skipped by Layer B (G2).
pub fn classify_adapter_skip_reason(
    name: &str,
    state: &str,
    has_v4_gateway: bool,
    has_v6_gateway: bool,
) -> Option<(String, String)> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("loopback") {
        return Some((
            "NO_GATEWAY_LOOPBACK".into(),
            "Loopback pseudo-interface skipped".into(),
        ));
    }
    if state != "connected" {
        return Some((
            "ADAPTER_DISCONNECTED".into(),
            format!("Adapter state is `{state}` (not connected)"),
        ));
    }
    const VIRTUAL_OR_VPN_KEYWORDS: &[&str] = &[
        "vethernet",
        "virtualbox",
        "vmware",
        "hyper-v",
        "cloudflare",
        "warp",
        "wireguard",
        "wintun",
        "tailscale",
        "zerotier",
        "tap-windows",
        "openvpn",
        "nordlynx",
        "proton",
        "teredo",
        "isatap",
        "vpn",
    ];
    if let Some(kw) = VIRTUAL_OR_VPN_KEYWORDS
        .iter()
        .find(|&&k| lower.contains(k))
    {
        return Some((
            "VIRTUAL_OR_VPN_ADAPTER".into(),
            format!(
                "Virtual/VPN/WARP adapter matched `{kw}` (v4_gw={has_v4_gateway}, v6_gw={has_v6_gateway})"
            ),
        ));
    }
    if !has_v4_gateway && !has_v6_gateway {
        return Some((
            "NO_DEFAULT_GATEWAY".into(),
            "Connected adapter has neither IPv4 (0.0.0.0/0) nor IPv6 (::/0) default gateway".into(),
        ));
    }
    None
}

/// Returns `true` if a DNS server list contains Cloudflare WARP local proxy addresses (`127.0.2.*`).
pub fn has_warp_dns_servers(v4: &[String], v6: &[String]) -> bool {
    v4.iter().any(|ip| ip.starts_with("127.0.2."))
        || v6
            .iter()
            .any(|ip| ip.starts_with("::ffff:127.0.2.") || ip.starts_with("127.0.2."))
}

/// Returns `true` if a DNS server list contains another non-AntiAds loopback proxy (e.g. `127.0.2.2`).
pub fn has_other_loopback_dns(v4: &[String], v6: &[String]) -> bool {
    v4.iter()
        .any(|ip| ip.starts_with("127.") && ip != "127.0.0.1")
        || v6
            .iter()
            .any(|ip| ip.starts_with("::ffff:127.") && ip != "::ffff:127.0.0.1")
}

/// Runs `%SystemRoot%\System32\netsh.exe` with `CREATE_NO_WINDOW`.
pub fn run_netsh(args: &[&str]) -> Result<String, (bool, String)> {
    let exe = system32_netsh_path();
    let out = Command::new(&exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| (false, format!("Failed to spawn {}: {e}", exe.display())))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let combined = format!("{} {}", stdout.trim(), stderr.trim())
        .trim()
        .to_string();

    if out.status.success() {
        Ok(stdout)
    } else {
        let lower = combined.to_ascii_lowercase();
        let needs_admin = lower.contains("elevation")
            || lower.contains("administrator")
            || lower.contains("access is denied")
            || lower.contains("requested operation requires");
        Err((
            needs_admin,
            if combined.is_empty() {
                format!("netsh exited with status {}", out.status)
            } else {
                combined
            },
        ))
    }
}

/// Snapshots a single adapter's IPv4 + IPv6 DNS via `netsh`.
pub fn snapshot_adapter_netsh(adapter_name: &str) -> Result<DnsAdapterSnapshot, String> {
    let clean = validate_adapter_name(adapter_name).map_err(|e| e.to_string())?;
    let name_arg = format!("name={clean}");

    let v4_out = run_netsh(&["interface", "ip", "show", "dns", &name_arg])
        .map_err(|(_, msg)| format!("netsh show ip dns `{clean}` failed: {msg}"))?;
    let (ipv4_is_dhcp, ipv4_servers) = parse_netsh_dns_output(&v4_out);

    let (ipv6_is_dhcp, ipv6_servers) =
        match run_netsh(&["interface", "ipv6", "show", "dnsservers", &name_arg]) {
            Ok(v6_out) => parse_netsh_dns_output(&v6_out),
            Err(_) => (true, Vec::new()),
        };

    Ok(DnsAdapterSnapshot {
        adapter_name: clean,
        ipv4_is_dhcp,
        ipv4_servers,
        ipv6_is_dhcp,
        ipv6_servers,
        captured_at: utc_now_rfc3339(),
    })
}

/// Inspects ALL Windows network interfaces, classifies gateway-bearing eligible adapters vs skipped
/// adapters (logging every skip clearly per G2), and detects WARP DNS state.
pub fn inspect_all_adapters() -> NetworkInventorySnapshot {
    let raw_ifaces = run_netsh(&["interface", "ipv4", "show", "interfaces"])
        .map(|s| parse_netsh_interfaces(&s))
        .unwrap_or_default();
    let v4_routes = run_netsh(&["interface", "ipv4", "show", "route"])
        .map(|s| parse_default_gateways(&s, "0.0.0.0/0"))
        .unwrap_or_default();
    let v6_routes = run_netsh(&["interface", "ipv6", "show", "route"])
        .map(|s| parse_default_gateways(&s, "::/0"))
        .unwrap_or_default();

    let warp_service_running = is_warp_service_running();
    let mut all_adapters = Vec::new();
    let mut eligible_adapters = Vec::new();
    let mut skipped_adapters = Vec::new();
    let mut warp_dns_active = false;

    for iface in raw_ifaces {
        let ipv4_gateways = v4_routes.get(&iface.idx).cloned().unwrap_or_default();
        let ipv6_gateways = v6_routes.get(&iface.idx).cloned().unwrap_or_default();
        let has_v4_gateway = !ipv4_gateways.is_empty();
        let has_v6_gateway = !ipv6_gateways.is_empty();

        let skip = classify_adapter_skip_reason(
            &iface.name,
            &iface.state,
            has_v4_gateway,
            has_v6_gateway,
        );

        let (ipv4_is_dhcp, ipv4_servers, ipv6_is_dhcp, ipv6_servers) =
            if iface.state == "connected" && !iface.name.to_ascii_lowercase().contains("loopback") {
                let snap_res = snapshot_adapter_netsh(&iface.name).or_else(|first_err| {
                    std::thread::sleep(Duration::from_millis(150));
                    snapshot_adapter_netsh(&iface.name).map_err(|second_err| {
                        format!("first={first_err}; retry={second_err}")
                    })
                });
                match snap_res {
                    Ok(snap) => (
                        snap.ipv4_is_dhcp,
                        snap.ipv4_servers,
                        snap.ipv6_is_dhcp,
                        snap.ipv6_servers,
                    ),
                    Err(e) => {
                        warn!(
                            adapter = %iface.name,
                            err = %e,
                            "antiads: snapshot_adapter_netsh failed after retry during inspect_all_adapters"
                        );
                        (true, Vec::new(), true, Vec::new())
                    }
                }
            } else {
                (true, Vec::new(), true, Vec::new())
            };

        let is_warp_dns = has_warp_dns_servers(&ipv4_servers, &ipv6_servers);
        if is_warp_dns {
            warp_dns_active = true;
        }
        let temp_snap = DnsAdapterSnapshot {
            adapter_name: iface.name.clone(),
            ipv4_is_dhcp,
            ipv4_servers: ipv4_servers.clone(),
            ipv6_is_dhcp,
            ipv6_servers: ipv6_servers.clone(),
            captured_at: String::new(),
        };
        let is_loopback_dns = is_snapshot_already_loopback(&temp_snap);

        let eligible = skip.is_none();
        let skip_reason = skip.as_ref().map(|(c, _)| c.clone());

        if let Some((reason_code, detail)) = skip {
            info!(
                adapter = %iface.name,
                idx = iface.idx,
                state = %iface.state,
                v4_gw = has_v4_gateway,
                v6_gw = has_v6_gateway,
                reason_code = %reason_code,
                detail = %detail,
                "antiads: skipped adapter during DNS inspection"
            );
            skipped_adapters.push(SkippedAdapterLog {
                adapter_name: iface.name.clone(),
                interface_index: iface.idx,
                state: iface.state.clone(),
                has_v4_gateway,
                has_v6_gateway,
                reason_code,
                detail,
            });
        }

        let entry = AdapterInspection {
            adapter_name: iface.name,
            interface_index: iface.idx,
            state: iface.state,
            has_v4_gateway,
            has_v6_gateway,
            ipv4_gateways,
            ipv6_gateways,
            ipv4_is_dhcp,
            ipv4_servers,
            ipv6_is_dhcp,
            ipv6_servers,
            is_warp_dns,
            is_loopback_dns,
            eligible,
            skip_reason,
        };
        if entry.eligible {
            eligible_adapters.push(entry.clone());
        }
        all_adapters.push(entry);
    }

    NetworkInventorySnapshot {
        all_adapters,
        eligible_adapters,
        skipped_adapters,
        warp_service_running,
        warp_dns_active,
    }
}

/// Computes single-owner DNS arbitration state (D1 / G2).
/// Never returns `DnsOwner::AntiAds` unless Layer B socket is actually active AND WAL exists
/// AND every eligible adapter currently points to `127.0.0.1` + `::1`.
pub fn compute_dns_owner(
    inv: &NetworkInventorySnapshot,
    layer_b_socket_active: bool,
    wal: Option<&MultiAdapterWal>,
    network_dns_applied_by_module: bool,
) -> DnsOwner {
    if layer_b_socket_active && wal.is_some() {
        let managed = &inv.eligible_adapters;
        if !managed.is_empty() && managed.iter().all(|a| a.is_loopback_dns) {
            return DnsOwner::AntiAds;
        }
        return DnsOwner::ExternalOverride;
    }

    if inv.warp_dns_active
        || inv
            .eligible_adapters
            .iter()
            .any(|a| has_other_loopback_dns(&a.ipv4_servers, &a.ipv6_servers))
    {
        return DnsOwner::ExternalOverride;
    }

    if network_dns_applied_by_module {
        return DnsOwner::NetworkDnsModule;
    }

    // If a gateway adapter uses a static public preset (1.1.1.1 / 8.8.8.8 / 9.9.9.9) set statically,
    // keep `System` unless explicitly set via `network_dns` module (avoids false attribution).
    DnsOwner::System
}

/// Security classification for files touched by elevated `--antiads-dns-apply`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElevatedPathKind {
    Payload,
    Result,
    Wal,
}

#[cfg(windows)]
fn is_reparse_point(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    fs::symlink_metadata(path)
        .map(|m| (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 || m.file_type().is_symlink())
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn is_reparse_point(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Phase S1 Security Guard: Confines elevated `--antiads-dns-apply` reads/writes strictly to
/// allowlisted filenames inside a real (non-symlink, non-UNC) `...\DriveShift\antiads\` folder.
/// Preserves D3 over-the-shoulder elevation (works for any user profile's `DriveShift\antiads`)
/// while preventing an unprivileged caller from steering elevated writes to system files.
pub fn validate_elevated_antiads_file_path(
    path: &Path,
    kind: ElevatedPathKind,
) -> Result<(), String> {
    use std::path::Component;

    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return Err(format!(
            "SECURITY_BLOCK: UNC or device namespace path rejected: {}",
            path.display()
        ));
    }
    if !path.is_absolute() {
        return Err(format!(
            "SECURITY_BLOCK: relative path rejected in elevated helper: {}",
            path.display()
        ));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!(
                "SECURITY_BLOCK: parent traversal (`..`) rejected: {}",
                path.display()
            ));
        }
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("SECURITY_BLOCK: missing filename in {}", path.display()))?;
    let valid_name = match kind {
        ElevatedPathKind::Wal => file_name.eq_ignore_ascii_case("dns_pending.json"),
        ElevatedPathKind::Result => {
            file_name.eq_ignore_ascii_case("dns_apply_result.json")
                || (file_name.starts_with("dns_apply_result_")
                    && file_name.ends_with(".json")
                    && file_name[17..file_name.len() - 5]
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        }
        ElevatedPathKind::Payload => {
            file_name.starts_with("dns_payload_")
                && file_name.ends_with(".json")
                && file_name.len() > 17
                && file_name[12..file_name.len() - 5]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        }
    };
    if !valid_name {
        return Err(format!(
            "SECURITY_BLOCK: filename `{file_name}` not in elevated {:?} allowlist",
            kind
        ));
    }

    let parent = path
        .parent()
        .ok_or_else(|| format!("SECURITY_BLOCK: missing parent directory for {}", path.display()))?;
    let parent_name = parent.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let grandparent_name = parent
        .parent()
        .and_then(|gp| gp.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if !(parent_name.eq_ignore_ascii_case("antiads")
        && grandparent_name.eq_ignore_ascii_case("DriveShift"))
    {
        return Err(format!(
            "SECURITY_BLOCK: elevated path must reside inside `...\\DriveShift\\antiads\\`, got: {}",
            path.display()
        ));
    }

    // Refuse NTFS symlinks / directory junctions on target, parent (`antiads`), and grandparent (`DriveShift`).
    if is_reparse_point(path) || is_reparse_point(parent) {
        return Err(format!(
            "SECURITY_BLOCK: symlink/reparse-point detected at {}",
            path.display()
        ));
    }
    if let Some(gp) = parent.parent() {
        if is_reparse_point(gp) {
            return Err(format!(
                "SECURITY_BLOCK: symlink/reparse-point detected on parent {}",
                gp.display()
            ));
        }
    }

    Ok(())
}

/// Writes any serializable JSON atomically (`tmp` + `sync_all` + rename), refusing symlinks/reparse points.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if is_reparse_point(path) {
        return Err(format!(
            "SECURITY_BLOCK: refusing atomic write over symlink/reparse-point {}",
            path.display()
        ));
    }
    if let Some(parent) = path.parent() {
        if is_reparse_point(parent) {
            return Err(format!(
                "SECURITY_BLOCK: refusing atomic write inside symlink/reparse-point {}",
                parent.display()
            ));
        }
        fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all({}) failed: {e}", parent.display()))?;
    }
    let mut bytes =
        serde_json::to_vec_pretty(value).map_err(|e| format!("JSON serialize failed: {e}"))?;
    bytes.push(b'\n');
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("temp.json");
    let tmp = path.with_file_name(format!(
        "{file_name}.tmp_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    {
        let mut f = File::create(&tmp)
            .map_err(|e| format!("File::create({}) failed: {e}", tmp.display()))?;
        f.write_all(&bytes)
            .map_err(|e| format!("write_all({}) failed: {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("sync_all({}) failed: {e}", tmp.display()))?;
    }
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let tmp_w: Vec<u16> = tmp
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let dst_w: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // True atomic replace on Windows: ZERO gap where `path` disappears between remove & rename!
        let replaced = unsafe {
            MoveFileExW(
                PCWSTR(tmp_w.as_ptr()),
                PCWSTR(dst_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if replaced.is_ok() {
            return Ok(());
        }
    }
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)
        .map_err(|e| format!("rename({} -> {}) failed: {e}", tmp.display(), path.display()))?;
    Ok(())
}

/// Reads either v2 (`MultiAdapterWal`) or legacy v1 (`DnsPendingWal`) JSON from `wal_path`
/// (stripping any UTF-8 BOM per RULED OUT #14).
pub fn read_any_wal(wal_path: &Path) -> Result<Option<MultiAdapterWal>, String> {
    if !wal_path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(wal_path)
        .map_err(|e| format!("read WAL {} failed: {e}", wal_path.display()))?;
    let clean = raw.trim_start_matches('\u{feff}');

    if let Ok(v2) = serde_json::from_str::<MultiAdapterWal>(clean) {
        if !v2.adapters.is_empty() {
            return Ok(Some(v2));
        }
    }

    if let Ok(v1) = serde_json::from_str::<DnsPendingWal>(clean) {
        return Ok(Some(MultiAdapterWal {
            schema_version: 1,
            pid: v1.pid,
            created_at: v1.created_at.clone(),
            adapters: vec![v1.to_snapshot()],
            skipped_adapters: Vec::new(),
            target_ipv4: v1.target_ipv4,
            target_ipv6: v1.target_ipv6,
        }));
    }

    Err(format!(
        "Unrecognized WAL JSON format in {}",
        wal_path.display()
    ))
}

pub fn remove_wal_file(wal_path: &Path) -> Result<(), String> {
    if wal_path.is_file() {
        fs::remove_file(wal_path)
            .map_err(|e| format!("remove WAL {} failed: {e}", wal_path.display()))?;
    }
    Ok(())
}

/// Formats a single Windows command-line argument safely for human/audit display.
fn quote_cmd_arg(arg: &str) -> String {
    if arg.is_empty() || arg.contains([' ', '\t', '"']) {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

fn format_netsh_cmd(netsh_exe: &Path, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(quote_cmd_arg(&netsh_exe.display().to_string()));
    for a in args {
        parts.push(quote_cmd_arg(a));
    }
    parts.join(" ")
}

/// Returns the EXACT `netsh` argument lists that `apply_loopback_single()` executes (single source of truth).
pub fn build_apply_loopback_args(adapter_name: &str) -> Result<Vec<Vec<String>>, String> {
    let clean = validate_adapter_name(adapter_name).map_err(|e| e.to_string())?;
    let name_arg = format!("name={clean}");
    Ok(vec![
        vec![
            "interface".into(),
            "ip".into(),
            "set".into(),
            "dns".into(),
            name_arg,
            "static".into(),
            "127.0.0.1".into(),
            "primary".into(),
        ],
        vec![
            "interface".into(),
            "ipv6".into(),
            "set".into(),
            "dnsservers".into(),
            clean,
            "static".into(),
            "::1".into(),
            "primary".into(),
        ],
    ])
}

/// Returns the EXACT `netsh` argument lists that `restore_single_snapshot()` executes (single source of truth).
pub fn build_restore_snapshot_args(snapshot: &DnsAdapterSnapshot) -> Result<Vec<Vec<String>>, String> {
    let clean = validate_adapter_name(&snapshot.adapter_name).map_err(|e| e.to_string())?;
    let name_arg = format!("name={clean}");
    let mut cmds = Vec::new();

    if snapshot.ipv4_is_dhcp || snapshot.ipv4_servers.is_empty() {
        cmds.push(vec![
            "interface".into(),
            "ip".into(),
            "set".into(),
            "dns".into(),
            name_arg.clone(),
            "source=dhcp".into(),
        ]);
    } else {
        cmds.push(vec![
            "interface".into(),
            "ip".into(),
            "set".into(),
            "dns".into(),
            name_arg.clone(),
            "static".into(),
            snapshot.ipv4_servers[0].clone(),
            "primary".into(),
        ]);
        for (idx, ip) in snapshot.ipv4_servers.iter().skip(1).enumerate() {
            cmds.push(vec![
                "interface".into(),
                "ip".into(),
                "add".into(),
                "dns".into(),
                name_arg.clone(),
                ip.clone(),
                format!("index={}", idx + 2),
            ]);
        }
    }

    if snapshot.ipv6_is_dhcp || snapshot.ipv6_servers.is_empty() {
        cmds.push(vec![
            "interface".into(),
            "ipv6".into(),
            "set".into(),
            "dnsservers".into(),
            clean.clone(),
            "source=dhcp".into(),
        ]);
    } else {
        cmds.push(vec![
            "interface".into(),
            "ipv6".into(),
            "set".into(),
            "dnsservers".into(),
            clean.clone(),
            "static".into(),
            snapshot.ipv6_servers[0].clone(),
            "primary".into(),
        ]);
        for (idx, ip) in snapshot.ipv6_servers.iter().skip(1).enumerate() {
            cmds.push(vec![
                "interface".into(),
                "ipv6".into(),
                "add".into(),
                "dnsservers".into(),
                clean.clone(),
                ip.clone(),
                format!("index={}", idx + 2),
            ]);
        }
    }

    Ok(cmds)
}

/// Builds a complete zero-mutation `--dry-run` DNS execution plan (P0.6 Lỗ 4 / 5.1).
pub fn build_dry_run_dns_plan(
    wal_path: &Path,
    adapter_override: Option<&str>,
) -> Result<DryRunDnsPlan, String> {
    let inv = inspect_all_adapters();
    let netsh_exe = system32_netsh_path();
    let now = utc_now_rfc3339();
    let targets: Vec<&AdapterInspection> = if let Some(target_name) = adapter_override {
        let found: Vec<&AdapterInspection> = inv
            .all_adapters
            .iter()
            .filter(|a| a.adapter_name.eq_ignore_ascii_case(target_name))
            .collect();
        if found.is_empty() {
            return Err(format!("Adapter `{target_name}` not found on this host"));
        }
        found
    } else {
        inv.eligible_adapters.iter().collect()
    };

    let mut adapters = Vec::with_capacity(targets.len());
    for a in targets {
        let snap = a.to_dns_snapshot(&now);
        let apply_cmds = build_apply_loopback_args(&a.adapter_name)?
            .iter()
            .map(|args| format_netsh_cmd(&netsh_exe, args))
            .collect();
        let restore_cmds = build_restore_snapshot_args(&snap)?
            .iter()
            .map(|args| format_netsh_cmd(&netsh_exe, args))
            .collect();
        adapters.push(DryRunAdapterPlan {
            adapter_name: a.adapter_name.clone(),
            interface_index: a.interface_index,
            state: a.state.clone(),
            eligible: a.eligible,
            skip_reason: a.skip_reason.clone(),
            current_dns: snap,
            apply_commands: apply_cmds,
            restore_commands: restore_cmds,
        });
    }

    let exe_path = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    Ok(DryRunDnsPlan {
        dry_run: true,
        pid: std::process::id(),
        exe_path,
        is_elevated: is_current_process_elevated(),
        netsh_exe: netsh_exe.display().to_string(),
        wal_path: wal_path.display().to_string(),
        target_ipv4: "127.0.0.1".into(),
        target_ipv6: "::1".into(),
        adapters,
        skipped_adapters: inv.skipped_adapters,
        cache_flush_command: "ipconfig /flushdns (drive_core::network_dns::flush_dns_cache)".into(),
        timestamp: now,
    })
}

/// Applies dual-stack loopback (`127.0.0.1` + `::1`) to a single adapter via `netsh` (G2).
pub fn apply_loopback_single(adapter_name: &str) -> Result<usize, (bool, String)> {
    let cmds = build_apply_loopback_args(adapter_name).map_err(|e| (false, e))?;
    for args in &cmds {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        run_netsh(&arg_refs)?;
    }
    Ok(cmds.len())
}

/// Restores a single adapter's exact original IPv4 + IPv6 DNS (DHCP or ordered static) via `netsh`.
pub fn restore_single_snapshot(snapshot: &DnsAdapterSnapshot) -> Result<usize, (bool, String)> {
    let cmds = build_restore_snapshot_args(snapshot).map_err(|e| (false, e))?;
    for args in &cmds {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        run_netsh(&arg_refs)?;
    }
    Ok(cmds.len())
}

/// Executes `--antiads-dns-apply --payload <abs> --result <abs>` inside the elevated child
/// (or directly in-process when already elevated).
///
/// D3 invariant: ZERO reads of `%APPDATA%` or environment profile paths — ONLY absolute paths
/// supplied in argv / payload JSON.
pub fn execute_elevated_payload(
    payload_path: &Path,
    result_path: &Path,
) -> Result<ElevationResultFile, String> {
    validate_elevated_antiads_file_path(payload_path, ElevatedPathKind::Payload)?;
    validate_elevated_antiads_file_path(result_path, ElevatedPathKind::Result)?;

    let exe_path = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let raw = fs::read_to_string(payload_path)
        .map_err(|e| format!("Read payload {} failed: {e}", payload_path.display()))?;
    let payload: ElevationPayload = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Invalid ElevationPayload JSON: {e}"))?;

    let wal_path = PathBuf::from(&payload.wal_path);
    validate_elevated_antiads_file_path(&wal_path, ElevatedPathKind::Wal)?;

    let mut results: Vec<AdapterBeforeAfter> = Vec::new();
    let mut overall_ok = true;
    let mut any_needs_admin = false;
    let mut overall_err: Option<String> = None;

    match payload.action {
        ElevationAction::Apply => {
            if payload.adapters.is_empty() {
                overall_ok = false;
                overall_err = Some("No eligible gateway adapters to apply DNS".into());
            } else {
                // Capture fresh before snapshots and preserve any pre-existing non-loopback WAL entries.
                let existing_wal = read_any_wal(&wal_path).ok().flatten();
                let mut existing_map: BTreeMap<String, DnsAdapterSnapshot> = BTreeMap::new();
                if let Some(ew) = existing_wal {
                    for a in ew.adapters {
                        if !is_snapshot_already_loopback(&a) {
                            existing_map.insert(a.adapter_name.to_ascii_lowercase(), a);
                        }
                    }
                }

                let mut wal_adapters: Vec<DnsAdapterSnapshot> = Vec::new();
                for requested in &payload.adapters {
                    let live = snapshot_adapter_netsh(&requested.adapter_name)
                        .unwrap_or_else(|_| requested.clone());
                    let key = live.adapter_name.to_ascii_lowercase();
                    let original = if let Some(prev) = existing_map.get(&key) {
                        prev.clone()
                    } else if is_snapshot_already_loopback(&live) {
                        requested.clone()
                    } else {
                        live.clone()
                    };
                    wal_adapters.push(original);
                }

                // G2 / D10: Persist WAL atomically BEFORE first netsh write.
                let wal = MultiAdapterWal {
                    schema_version: MULTI_WAL_SCHEMA_VERSION,
                    pid: payload.requested_pid,
                    created_at: utc_now_rfc3339(),
                    adapters: wal_adapters.clone(),
                    skipped_adapters: payload.skipped_adapters.clone(),
                    target_ipv4: "127.0.0.1".into(),
                    target_ipv6: "::1".into(),
                };
                if let Err(e) = write_json_atomic(&wal_path, &wal) {
                    overall_ok = false;
                    overall_err = Some(format!("Failed writing WAL before DNS apply: {e}"));
                } else {
                    let mut applied_originals: Vec<DnsAdapterSnapshot> = Vec::new();
                    for orig in &wal_adapters {
                        let before = snapshot_adapter_netsh(&orig.adapter_name).ok();
                        if before.as_ref().is_some_and(is_snapshot_already_loopback) {
                            results.push(AdapterBeforeAfter {
                                adapter_name: orig.adapter_name.clone(),
                                before: before.clone(),
                                after: before,
                                netsh_calls: 0,
                                ok: true,
                                needs_admin: false,
                                error: None,
                            });
                            applied_originals.push(orig.clone());
                            continue;
                        }
                        match apply_loopback_single(&orig.adapter_name) {
                            Ok(calls) => {
                                let after = snapshot_adapter_netsh(&orig.adapter_name).ok();
                                results.push(AdapterBeforeAfter {
                                    adapter_name: orig.adapter_name.clone(),
                                    before,
                                    after,
                                    netsh_calls: calls,
                                    ok: true,
                                    needs_admin: false,
                                    error: None,
                                });
                                applied_originals.push(orig.clone());
                            }
                            Err((needs_admin, msg)) => {
                                overall_ok = false;
                                if needs_admin {
                                    any_needs_admin = true;
                                }
                                overall_err = Some(msg.clone());
                                let after = snapshot_adapter_netsh(&orig.adapter_name).ok();
                                results.push(AdapterBeforeAfter {
                                    adapter_name: orig.adapter_name.clone(),
                                    before,
                                    after,
                                    netsh_calls: 1,
                                    ok: false,
                                    needs_admin,
                                    error: Some(msg),
                                });
                                // Roll back every adapter already modified in this batch.
                                for prev in &applied_originals {
                                    let _ = restore_single_snapshot(prev);
                                }
                                let _ = remove_wal_file(&wal_path);
                                break;
                            }
                        }
                    }
                }
            }
        }
        ElevationAction::Restore | ElevationAction::Recover => {
            let wal_opt = read_any_wal(&wal_path)?;
            let targets: Vec<DnsAdapterSnapshot> = match wal_opt {
                Some(ref w) => {
                    if payload.action == ElevationAction::Recover
                        && !payload.force
                        && w.pid != std::process::id()
                        && is_pid_alive(w.pid)
                    {
                        Vec::new()
                    } else {
                        w.adapters.clone()
                    }
                }
                None => payload.adapters.clone(),
            };

            for snap in &targets {
                let before = snapshot_adapter_netsh(&snap.adapter_name).ok();
                match restore_single_snapshot(snap) {
                    Ok(calls) => {
                        let after = snapshot_adapter_netsh(&snap.adapter_name).ok();
                        results.push(AdapterBeforeAfter {
                            adapter_name: snap.adapter_name.clone(),
                            before,
                            after,
                            netsh_calls: calls,
                            ok: true,
                            needs_admin: false,
                            error: None,
                        });
                    }
                    Err((needs_admin, msg)) => {
                        overall_ok = false;
                        if needs_admin {
                            any_needs_admin = true;
                        }
                        overall_err = Some(msg.clone());
                        let after = snapshot_adapter_netsh(&snap.adapter_name).ok();
                        results.push(AdapterBeforeAfter {
                            adapter_name: snap.adapter_name.clone(),
                            before,
                            after,
                            netsh_calls: 1,
                            ok: false,
                            needs_admin,
                            error: Some(msg),
                        });
                    }
                }
            }

            if overall_ok {
                if let Err(e) = remove_wal_file(&wal_path) {
                    warn!("Failed removing WAL after restore: {e}");
                }
            }
        }
    }

    let cache_flushed = if overall_ok {
        flush_dns_cache().is_ok()
    } else {
        false
    };
    let res = ElevationResultFile {
        status: if overall_ok {
            ElevationResultStatus::Ok
        } else {
            ElevationResultStatus::Error
        },
        ok: overall_ok,
        win32_error: if any_needs_admin { Some(5) } else { None },
        action: payload.action,
        elevated_pid: Some(std::process::id()),
        requested_pid: payload.requested_pid,
        exe_path,
        wal_path: payload.wal_path,
        adapters: results,
        skipped_adapters: payload.skipped_adapters,
        cache_flushed,
        error: overall_err,
        timestamp: utc_now_rfc3339(),
    };

    write_json_atomic(result_path, &res)?;
    Ok(res)
}

/// Parent-side elevation orchestrator (D3 / G3):
/// - If already elevated, runs `execute_elevated_payload` directly (zero UAC popup).
/// - Otherwise launches `<current_exe> --antiads-dns-apply --payload "<abs>" --result "<abs>"`
///   via Win32 `ShellExecuteExW("runas")`, waits ≤ 30s, and classifies:
///   `OK | ELEVATION_CANCELLED | TIMEOUT | ERROR`.
/// - Always writes `result_path` so BOTH Yes and No branches produce inspectable result JSON.
pub fn run_dns_elevation_step(
    state_root: &Path,
    action: ElevationAction,
    wal_path: &Path,
    adapters: Vec<DnsAdapterSnapshot>,
    skipped_adapters: Vec<SkippedAdapterLog>,
    allow_uac: bool,
    force: bool,
) -> ElevationResultFile {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("driveshift-app.exe"));
    let exe_str = exe_path.display().to_string();
    let requested_pid = std::process::id();

    let suffix = &uuid::Uuid::new_v4().simple().to_string()[..10];
    let payload_path = state_root.join(format!("dns_payload_{suffix}.json"));
    let result_path = state_root.join("dns_apply_result.json");
    let _ = fs::remove_file(&result_path);

    let payload = ElevationPayload {
        schema_version: 1,
        action,
        wal_path: wal_path.display().to_string(),
        result_path: result_path.display().to_string(),
        adapters,
        skipped_adapters: skipped_adapters.clone(),
        requested_pid,
        force,
        created_at: utc_now_rfc3339(),
    };

    if let Err(e) = write_json_atomic(&payload_path, &payload) {
        let err_res = ElevationResultFile {
            status: ElevationResultStatus::Error,
            ok: false,
            win32_error: None,
            action,
            elevated_pid: None,
            requested_pid,
            exe_path: exe_str,
            wal_path: wal_path.display().to_string(),
            adapters: Vec::new(),
            skipped_adapters,
            cache_flushed: false,
            error: Some(format!("Failed writing elevation payload: {e}")),
            timestamp: utc_now_rfc3339(),
        };
        let _ = write_json_atomic(&result_path, &err_res);
        return err_res;
    }

    let final_res = if is_current_process_elevated() {
        match execute_elevated_payload(&payload_path, &result_path) {
            Ok(res) => res,
            Err(e) => ElevationResultFile {
                status: ElevationResultStatus::Error,
                ok: false,
                win32_error: None,
                action,
                elevated_pid: Some(requested_pid),
                requested_pid,
                exe_path: exe_str,
                wal_path: wal_path.display().to_string(),
                adapters: Vec::new(),
                skipped_adapters,
                cache_flushed: false,
                error: Some(e),
                timestamp: utc_now_rfc3339(),
            },
        }
    } else if !allow_uac {
        let res = ElevationResultFile {
            status: ElevationResultStatus::Error,
            ok: false,
            win32_error: None,
            action,
            elevated_pid: None,
            requested_pid,
            exe_path: exe_str,
            wal_path: wal_path.display().to_string(),
            adapters: Vec::new(),
            skipped_adapters,
            cache_flushed: false,
            error: Some("Administrator elevation required (allow_uac=false)".into()),
            timestamp: utc_now_rfc3339(),
        };
        let _ = write_json_atomic(&result_path, &res);
        res
    } else {
        let params = format!(
            "--antiads-dns-apply --payload \"{}\" --result \"{}\"",
            payload_path.display(),
            result_path.display()
        );
        match launch_elevated_and_wait(
            &exe_path,
            &params,
            &result_path,
            Duration::from_secs(ELEVATION_TIMEOUT_SECS),
        ) {
            ElevationLaunchResult::LaunchedAndCompleted { .. } => {
                match fs::read_to_string(&result_path)
                    .map_err(|e| format!("Failed reading result file: {e}"))
                    .and_then(|raw| {
                        serde_json::from_str::<ElevationResultFile>(raw.trim_start_matches('\u{feff}'))
                            .map_err(|e| format!("Invalid result JSON: {e}"))
                    }) {
                    Ok(parsed) => parsed,
                    Err(e) => ElevationResultFile {
                        status: ElevationResultStatus::Error,
                        ok: false,
                        win32_error: None,
                        action,
                        elevated_pid: None,
                        requested_pid,
                        exe_path: exe_str,
                        wal_path: wal_path.display().to_string(),
                        adapters: Vec::new(),
                        skipped_adapters,
                        cache_flushed: false,
                        error: Some(e),
                        timestamp: utc_now_rfc3339(),
                    },
                }
            }
            ElevationLaunchResult::CancelledByUser { win32_error } => {
                let res = ElevationResultFile {
                    status: ElevationResultStatus::ElevationCancelled,
                    ok: false,
                    win32_error: Some(win32_error),
                    action,
                    elevated_pid: None,
                    requested_pid,
                    exe_path: exe_str,
                    wal_path: wal_path.display().to_string(),
                    adapters: Vec::new(),
                    skipped_adapters,
                    cache_flushed: false,
                    error: Some(format!(
                        "User cancelled UAC elevation (ERROR_CANCELLED {ERROR_CANCELLED})"
                    )),
                    timestamp: utc_now_rfc3339(),
                };
                let _ = write_json_atomic(&result_path, &res);
                res
            }
            ElevationLaunchResult::TimedOut { waited_ms } => {
                let res = ElevationResultFile {
                    status: ElevationResultStatus::Timeout,
                    ok: false,
                    win32_error: None,
                    action,
                    elevated_pid: None,
                    requested_pid,
                    exe_path: exe_str,
                    wal_path: wal_path.display().to_string(),
                    adapters: Vec::new(),
                    skipped_adapters,
                    cache_flushed: false,
                    error: Some(format!(
                        "Elevated DNS helper timed out after {waited_ms} ms (limit {}s)",
                        ELEVATION_TIMEOUT_SECS
                    )),
                    timestamp: utc_now_rfc3339(),
                };
                let _ = write_json_atomic(&result_path, &res);
                res
            }
            ElevationLaunchResult::Error {
                win32_error,
                message,
            } => {
                let res = ElevationResultFile {
                    status: ElevationResultStatus::Error,
                    ok: false,
                    win32_error: if win32_error == 0 {
                        None
                    } else {
                        Some(win32_error)
                    },
                    action,
                    elevated_pid: None,
                    requested_pid,
                    exe_path: exe_str,
                    wal_path: wal_path.display().to_string(),
                    adapters: Vec::new(),
                    skipped_adapters,
                    cache_flushed: false,
                    error: Some(message),
                    timestamp: utc_now_rfc3339(),
                };
                let _ = write_json_atomic(&result_path, &res);
                res
            }
        }
    };

    let _ = fs::remove_file(&payload_path);
    final_res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_windows_netsh_interfaces_and_gateways() {
        let ifaces_txt = r#"
Idx     Met         MTU          State                Name
---  ----------  ----------  ------------  ---------------------------
  1          75  4294967295  connected     Loopback Pseudo-Interface 1
  7           5        1500  disconnected  Ethernet
  9          30        1500  connected     Wi-Fi
 39        5000        1500  connected     vEthernet (Default Switch)
 19          25        1500  connected     Ethernet 2
"#;
        let parsed = parse_netsh_interfaces(ifaces_txt);
        assert_eq!(parsed.len(), 5);
        assert_eq!(parsed[2].idx, 9);
        assert_eq!(parsed[2].name, "Wi-Fi");
        assert_eq!(parsed[3].name, "vEthernet (Default Switch)");

        let v4_route = r#"
Publish  Type      Met  Prefix                    Idx  Gateway/Interface Name
-------  --------  ---  ------------------------  ---  ------------------------
No       Manual    0    0.0.0.0/0                   9  192.168.1.1
No       System    256  127.0.0.0/8                 1  Loopback Pseudo-Interface 1
"#;
        let gws = parse_default_gateways(v4_route, "0.0.0.0/0");
        assert_eq!(gws.get(&9), Some(&vec!["192.168.1.1".to_string()]));
        assert!(!gws.contains_key(&19));
        assert!(!gws.contains_key(&39));

        let v6_route = r#"
No       Manual    256  ::/0                        9  fe80::1
No       System    256  ::1/128                     1  Loopback Pseudo-Interface 1
"#;
        let gws6 = parse_default_gateways(v6_route, "::/0");
        assert_eq!(gws6.get(&9), Some(&vec!["fe80::1".to_string()]));
    }

    #[test]
    fn skip_classifier_skips_loopback_virtual_vpn_and_no_gateway() {
        assert_eq!(
            classify_adapter_skip_reason("Loopback Pseudo-Interface 1", "connected", false, false)
                .map(|(c, _)| c),
            Some("NO_GATEWAY_LOOPBACK".into())
        );
        assert_eq!(
            classify_adapter_skip_reason("vEthernet (Default Switch)", "connected", false, false)
                .map(|(c, _)| c),
            Some("VIRTUAL_OR_VPN_ADAPTER".into())
        );
        assert_eq!(
            classify_adapter_skip_reason("CloudflareWARP", "connected", true, true)
                .map(|(c, _)| c),
            Some("VIRTUAL_OR_VPN_ADAPTER".into())
        );
        assert_eq!(
            classify_adapter_skip_reason("Ethernet 2", "connected", false, false).map(|(c, _)| c),
            Some("NO_DEFAULT_GATEWAY".into())
        );
        assert_eq!(
            classify_adapter_skip_reason("Ethernet", "disconnected", false, false).map(|(c, _)| c),
            Some("ADAPTER_DISCONNECTED".into())
        );
        assert!(classify_adapter_skip_reason("Wi-Fi", "connected", true, true).is_none());
    }

    #[test]
    fn dns_owner_covers_all_four_states_honestly() {
        let base_adapter = AdapterInspection {
            adapter_name: "Wi-Fi".into(),
            interface_index: 9,
            state: "connected".into(),
            has_v4_gateway: true,
            has_v6_gateway: true,
            ipv4_gateways: vec!["192.168.1.1".into()],
            ipv6_gateways: vec!["fe80::1".into()],
            ipv4_is_dhcp: true,
            ipv4_servers: vec!["192.168.1.1".into()],
            ipv6_is_dhcp: true,
            ipv6_servers: vec![],
            is_warp_dns: false,
            is_loopback_dns: false,
            eligible: true,
            skip_reason: None,
        };
        let inv_sys = NetworkInventorySnapshot {
            all_adapters: vec![base_adapter.clone()],
            eligible_adapters: vec![base_adapter.clone()],
            skipped_adapters: vec![],
            warp_service_running: false,
            warp_dns_active: false,
        };
        assert_eq!(
            compute_dns_owner(&inv_sys, false, None, false),
            DnsOwner::System
        );
        assert_eq!(
            compute_dns_owner(&inv_sys, false, None, true),
            DnsOwner::NetworkDnsModule
        );

        let wal = MultiAdapterWal {
            schema_version: 2,
            pid: 999,
            created_at: utc_now_rfc3339(),
            adapters: vec![base_adapter.to_dns_snapshot("2026-12-18T00:00:00.000Z")],
            skipped_adapters: vec![],
            target_ipv4: "127.0.0.1".into(),
            target_ipv6: "::1".into(),
        };
        // Socket active + WAL present, BUT adapter not pointing to loopback -> ExternalOverride!
        assert_eq!(
            compute_dns_owner(&inv_sys, true, Some(&wal), false),
            DnsOwner::ExternalOverride
        );

        let mut loopback_adapter = base_adapter.clone();
        loopback_adapter.ipv4_is_dhcp = false;
        loopback_adapter.ipv4_servers = vec!["127.0.0.1".into()];
        loopback_adapter.ipv6_is_dhcp = false;
        loopback_adapter.ipv6_servers = vec!["::1".into()];
        loopback_adapter.is_loopback_dns = true;
        let inv_antiads = NetworkInventorySnapshot {
            all_adapters: vec![loopback_adapter.clone()],
            eligible_adapters: vec![loopback_adapter],
            skipped_adapters: vec![],
            warp_service_running: false,
            warp_dns_active: false,
        };
        assert_eq!(
            compute_dns_owner(&inv_antiads, true, Some(&wal), false),
            DnsOwner::AntiAds
        );

        let mut warp_adapter = base_adapter;
        warp_adapter.ipv4_servers = vec!["127.0.2.2".into()];
        warp_adapter.is_warp_dns = true;
        let inv_warp = NetworkInventorySnapshot {
            all_adapters: vec![warp_adapter.clone()],
            eligible_adapters: vec![warp_adapter],
            skipped_adapters: vec![],
            warp_service_running: true,
            warp_dns_active: true,
        };
        assert_eq!(
            compute_dns_owner(&inv_warp, false, None, false),
            DnsOwner::ExternalOverride
        );
    }

    #[test]
    fn read_any_wal_parses_v2_and_bom_prefixed_v1() {
        let dir = std::env::temp_dir().join(format!(
            "ds_wal_test_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&dir).unwrap();

        let v2_path = dir.join("v2.json");
        let v2 = MultiAdapterWal {
            schema_version: 2,
            pid: 4242,
            created_at: "2026-12-18T00:00:00.000Z".into(),
            adapters: vec![DnsAdapterSnapshot {
                adapter_name: "Wi-Fi".into(),
                ipv4_is_dhcp: true,
                ipv4_servers: vec!["192.168.1.1".into()],
                ipv6_is_dhcp: true,
                ipv6_servers: vec![],
                captured_at: "2026-12-18T00:00:00.000Z".into(),
            }],
            skipped_adapters: vec![],
            target_ipv4: "127.0.0.1".into(),
            target_ipv6: "::1".into(),
        };
        write_json_atomic(&v2_path, &v2).unwrap();
        let loaded_v2 = read_any_wal(&v2_path).unwrap().unwrap();
        assert_eq!(loaded_v2.adapters.len(), 1);
        assert_eq!(loaded_v2.pid, 4242);

        let v1_path = dir.join("v1_bom.json");
        let v1_json = "\u{feff}{\"schema_version\":1,\"adapter_name\":\"Wi-Fi\",\"ipv4_is_dhcp\":false,\"ipv4_servers\":[\"8.8.8.8\"],\"ipv6_is_dhcp\":true,\"ipv6_servers\":[],\"target_ipv4\":\"127.0.0.1\",\"target_ipv6\":\"::1\",\"pid\":777,\"created_at\":\"2026-12-18T00:00:00.000Z\",\"dns_guard_doh_disabled_by_antiads\":true}";
        fs::write(&v1_path, v1_json).unwrap();
        let loaded_v1 = read_any_wal(&v1_path).unwrap().unwrap();
        assert_eq!(loaded_v1.pid, 777);
        assert_eq!(loaded_v1.adapters[0].adapter_name, "Wi-Fi");
        assert_eq!(loaded_v1.adapters[0].ipv4_servers, vec!["8.8.8.8"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dry_run_formats_exact_netsh_apply_and_restore_commands() {
        let apply_args = build_apply_loopback_args("Wi-Fi").unwrap();
        assert_eq!(apply_args.len(), 2);
        assert_eq!(
            apply_args[0],
            vec!["interface", "ip", "set", "dns", "name=Wi-Fi", "static", "127.0.0.1", "primary"]
        );
        assert_eq!(
            apply_args[1],
            vec!["interface", "ipv6", "set", "dnsservers", "Wi-Fi", "static", "::1", "primary"]
        );

        let snap = DnsAdapterSnapshot {
            adapter_name: "Ethernet 2".into(),
            ipv4_is_dhcp: false,
            ipv4_servers: vec!["1.1.1.1".into(), "1.0.0.1".into()],
            ipv6_is_dhcp: true,
            ipv6_servers: vec![],
            captured_at: "2026-12-18T00:00:00.000Z".into(),
        };
        let restore_args = build_restore_snapshot_args(&snap).unwrap();
        assert_eq!(restore_args.len(), 3);
        assert_eq!(
            restore_args[0],
            vec!["interface", "ip", "set", "dns", "name=Ethernet 2", "static", "1.1.1.1", "primary"]
        );
        assert_eq!(
            restore_args[1],
            vec!["interface", "ip", "add", "dns", "name=Ethernet 2", "1.0.0.1", "index=2"]
        );
        assert_eq!(
            restore_args[2],
            vec!["interface", "ipv6", "set", "dnsservers", "Ethernet 2", "source=dhcp"]
        );
    }

    #[test]
    fn elevated_path_validation_blocks_traversal_unc_foreign_dirs_and_bad_filenames() {
        let valid_dir = PathBuf::from(r"C:\Users\alice\AppData\Roaming\DriveShift\antiads");
        assert!(validate_elevated_antiads_file_path(
            &valid_dir.join("dns_payload_abc1234567.json"),
            ElevatedPathKind::Payload
        )
        .is_ok());
        assert!(validate_elevated_antiads_file_path(
            &valid_dir.join("dns_apply_result.json"),
            ElevatedPathKind::Result
        )
        .is_ok());
        assert!(validate_elevated_antiads_file_path(
            &valid_dir.join("dns_pending.json"),
            ElevatedPathKind::Wal
        )
        .is_ok());

        // Block arbitrary system file overwrite attempts
        assert!(validate_elevated_antiads_file_path(
            Path::new(r"C:\Windows\System32\evil.dll"),
            ElevatedPathKind::Result
        )
        .is_err());
        // Block UNC / device namespace paths
        assert!(validate_elevated_antiads_file_path(
            Path::new(r"\\attacker\share\DriveShift\antiads\dns_apply_result.json"),
            ElevatedPathKind::Result
        )
        .is_err());
        // Block `..` parent directory traversal
        assert!(validate_elevated_antiads_file_path(
            Path::new(r"C:\Users\alice\AppData\Roaming\DriveShift\antiads\..\evil\dns_apply_result.json"),
            ElevatedPathKind::Result
        )
        .is_err());
        // Block non-allowlisted filenames even inside DriveShift\antiads
        assert!(validate_elevated_antiads_file_path(
            &valid_dir.join("config.json"),
            ElevatedPathKind::Wal
        )
        .is_err());
        // Block relative paths
        assert!(validate_elevated_antiads_file_path(
            Path::new(r"DriveShift\antiads\dns_pending.json"),
            ElevatedPathKind::Wal
        )
        .is_err());
    }
}
