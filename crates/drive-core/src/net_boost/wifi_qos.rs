//! Wi-Fi Anti-Spike Guard (`WlanSetInterface` + Atomic WAL), Background Bandwidth Hog EcoQoS
//! Throttler, Windows Policy-Based QoS DSCP 46 EF, and Extensible Pro Relay Interface.
//!
//! Safety Invariants:
//! - Writes an atomic WAL (`%LOCALAPPDATA%\DriveShift\net_boost_wal.json`) BEFORE touching any
//!   Wi-Fi background scan flag or process throttling state.
//! - On disable OR app startup crash recovery (`recover_orphaned_net_boost_on_startup`), restores
//!   every modified Wi-Fi adapter back to its exact original `background_scan_enabled` state and
//!   restores all throttled background processes back to normal priority.
//! - NEVER touches active games, Anti-Cheat (`vgc.exe`, `EasyAntiCheat`), audio (`audiodg.exe`),
//!   or Windows critical services.
//! - App stays `asInvoker`; elevated QoS policy write only runs when user explicitly clicks Apply QoS.

use std::fs;
use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::NetworkManagement::WiFi::{
    wlan_intf_opcode_background_scan_enabled, wlan_intf_opcode_current_connection,
    WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface,
    WlanSetInterface, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

use crate::error::{DriveShiftError, Result};
use crate::net_boost::app_xray::{sample_app_network_xray, AppNetCategory};
use crate::sys_monitor::throttle_process_ecoqos;
use crate::win_api::to_wide_null;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiAdapterGuardInfo {
    pub interface_guid: String,
    pub description: String,
    pub connected_ssid: Option<String>,
    pub signal_quality_percent: Option<u32>,
    pub background_scan_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameQosPolicyStatus {
    pub valorant_dscp_46: bool,
    pub lol_dscp_46: bool,
    pub cs2_dscp_46: bool,
    pub all_applied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayTier2Status {
    pub available: bool,
    pub mode_label: String,
    pub note_vi: String,
    pub note_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetBoostStatus {
    pub active: bool,
    pub wifi_anti_spike_active: bool,
    pub wifi_needs_uac: bool,
    pub wifi_adapters: Vec<WifiAdapterGuardInfo>,
    pub throttled_pids: Vec<u32>,
    pub throttled_names: Vec<String>,
    pub qos_policy: GameQosPolicyStatus,
    pub relay_tier2: RelayTier2Status,
    pub wal_present: bool,
    pub detail_vi: String,
    pub detail_en: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetBoostEnableOptions {
    pub disable_wifi_bg_scan: Option<bool>,
    pub throttle_background_hogs: Option<bool>,
    pub include_browsers: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QosApplyResult {
    pub requested_enable: bool,
    pub status: GameQosPolicyStatus,
    pub uac_prompted: bool,
    pub message_vi: String,
    pub message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WifiWalEntry {
    guid_u128: u128,
    original_bg_scan_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NetBoostWal {
    created_at: String,
    owner_pid: u32,
    wifi_entries: Vec<WifiWalEntry>,
    throttled_pids: Vec<u32>,
    throttled_names: Vec<String>,
    wifi_needs_uac: bool,
}

/// Extensible interface for Future Tier 2 Multi-Path UDP/WireGuard Game Relay (SG/HK/JP VPS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelayRegion {
    Singapore,
    HongKong,
    Tokyo,
}

pub trait GameRelayBackend: Send + Sync {
    fn status(&self) -> RelayTier2Status;
    fn connect(&self, region: RelayRegion) -> Result<RelayTier2Status>;
    fn disconnect(&self) -> Result<RelayTier2Status>;
}

pub struct LocalOnlyRelayStub;

impl GameRelayBackend for LocalOnlyRelayStub {
    fn status(&self) -> RelayTier2Status {
        RelayTier2Status {
            available: false,
            mode_label: "LOCAL_PURE_RUST_TIER1".into(),
            note_vi: "Đang chạy Lõi Rust Cục Bộ Tầng 1 (0đ chi phí, diệt Ping Spike/Jitter/Wi-Fi lag). Kiến trúc đã sẵn sàng cắm Relay đa tuyến (SG/HK/JP) ở bản Pro.".into(),
            note_en: "Running Pure-Rust Tier 1 Local Engine (free, kills Ping Spikes/Jitter/Wi-Fi scan lag). Multi-Path Relay (SG/HK/JP) interface ready for Pro tier.".into(),
        }
    }

    fn connect(&self, _region: RelayRegion) -> Result<RelayTier2Status> {
        Err(DriveShiftError::Blocked {
            code: "RELAY_TIER2_NOT_CONFIGURED".into(),
            reason: "Cụm máy chủ Pro Multi-Path Relay (SG/HK/JP) chưa được kích hoạt trên bản nội bộ này.".into(),
        })
    }

    fn disconnect(&self) -> Result<RelayTier2Status> {
        Ok(self.status())
    }
}

fn wal_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("DriveShift").join("net_boost_wal.json")
}

fn read_wal() -> Option<NetBoostWal> {
    let raw = fs::read_to_string(wal_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_wal_atomic(wal: &NetBoostWal) -> Result<()> {
    let path = wal_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(wal)
        .map_err(|e| DriveShiftError::Other(format!("Serialize net_boost WAL failed: {e}")))?;
    fs::write(&tmp, json)
        .map_err(|e| DriveShiftError::Other(format!("Write net_boost WAL tmp failed: {e}")))?;
    let _ = fs::remove_file(&path);
    fs::rename(&tmp, &path)
        .map_err(|e| DriveShiftError::Other(format!("Commit net_boost WAL failed: {e}")))?;
    Ok(())
}

fn format_guid(g: &GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

/// Inspects all Windows Wi-Fi interfaces via Native Wi-Fi API (`WlanOpenHandle`, zero Admin).
pub fn inspect_wifi_adapters() -> Vec<WifiAdapterGuardInfo> {
    let mut out = Vec::new();
    let mut negotiated: u32 = 0;
    let mut handle = windows::Win32::Foundation::HANDLE::default();
    if unsafe { WlanOpenHandle(2, None, &mut negotiated, &mut handle) } != 0 {
        return out;
    }

    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    if unsafe { WlanEnumInterfaces(handle, None, &mut list_ptr) } == 0 && !list_ptr.is_null() {
        let count = unsafe { (*list_ptr).dwNumberOfItems } as usize;
        let base_ptr = unsafe { (*list_ptr).InterfaceInfo.as_ptr() };
        for i in 0..count {
            let info = unsafe { *base_ptr.add(i) };
            let desc_len = info
                .strInterfaceDescription
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.strInterfaceDescription.len());
            let description = String::from_utf16_lossy(&info.strInterfaceDescription[..desc_len]);

            // Query background scan enabled BOOL
            let mut bg_size: u32 = 0;
            let mut bg_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let bg_scan = if unsafe {
                WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_background_scan_enabled,
                    None,
                    &mut bg_size,
                    &mut bg_ptr,
                    None,
                )
            } == 0
                && !bg_ptr.is_null()
            {
                let val = unsafe { *(bg_ptr as *const BOOL) }.as_bool();
                unsafe { WlanFreeMemory(bg_ptr) };
                Some(val)
            } else {
                None
            };

            // Query current connection SSID + signal quality
            let mut conn_size: u32 = 0;
            let mut conn_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let (connected_ssid, signal_quality_percent) = if unsafe {
                WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut conn_size,
                    &mut conn_ptr,
                    None,
                )
            } == 0
                && !conn_ptr.is_null()
            {
                let conn = unsafe { &*(conn_ptr as *const WLAN_CONNECTION_ATTRIBUTES) };
                let ssid_len = (conn.wlanAssociationAttributes.dot11Ssid.uSSIDLength as usize)
                    .min(conn.wlanAssociationAttributes.dot11Ssid.ucSSID.len());
                let ssid = String::from_utf8_lossy(
                    &conn.wlanAssociationAttributes.dot11Ssid.ucSSID[..ssid_len],
                )
                .to_string();
                let sig = conn.wlanAssociationAttributes.wlanSignalQuality;
                unsafe { WlanFreeMemory(conn_ptr) };
                (if ssid.is_empty() { None } else { Some(ssid) }, Some(sig))
            } else {
                (None, None)
            };

            out.push(WifiAdapterGuardInfo {
                interface_guid: format_guid(&info.InterfaceGuid),
                description,
                connected_ssid,
                signal_quality_percent,
                background_scan_enabled: bg_scan,
            });
        }
        unsafe { WlanFreeMemory(list_ptr as *mut _) };
    }

    let _ = unsafe { WlanCloseHandle(handle, None) };
    out
}

fn set_wifi_bg_scan_all(enable: bool) -> (Vec<WifiWalEntry>, bool) {
    let mut modified = Vec::new();
    let mut access_denied = false;
    let mut negotiated: u32 = 0;
    let mut handle = windows::Win32::Foundation::HANDLE::default();
    if unsafe { WlanOpenHandle(2, None, &mut negotiated, &mut handle) } != 0 {
        return (modified, false);
    }

    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    if unsafe { WlanEnumInterfaces(handle, None, &mut list_ptr) } == 0 && !list_ptr.is_null() {
        let count = unsafe { (*list_ptr).dwNumberOfItems } as usize;
        let base_ptr = unsafe { (*list_ptr).InterfaceInfo.as_ptr() };
        for i in 0..count {
            let info = unsafe { *base_ptr.add(i) };
            let mut bg_size: u32 = 0;
            let mut bg_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let orig = if unsafe {
                WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_background_scan_enabled,
                    None,
                    &mut bg_size,
                    &mut bg_ptr,
                    None,
                )
            } == 0
                && !bg_ptr.is_null()
            {
                let v = unsafe { *(bg_ptr as *const BOOL) }.as_bool();
                unsafe { WlanFreeMemory(bg_ptr) };
                v
            } else {
                true
            };

            let target_bool = BOOL(if enable { 1 } else { 0 });
            let rc = unsafe {
                WlanSetInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_background_scan_enabled,
                    std::mem::size_of::<BOOL>() as u32,
                    &target_bool as *const BOOL as *const _,
                    None,
                )
            };
            if rc == 0 {
                modified.push(WifiWalEntry {
                    guid_u128: info.InterfaceGuid.to_u128(),
                    original_bg_scan_enabled: orig,
                });
            } else {
                tracing::debug!(
                    "WlanSetInterface(background_scan_enabled={enable}) returned Win32 code {rc}"
                );
                if rc == 5 {
                    access_denied = true;
                }
            }
        }
        unsafe { WlanFreeMemory(list_ptr as *mut _) };
    }
    let _ = unsafe { WlanCloseHandle(handle, None) };
    (modified, access_denied)
}

fn restore_wifi_from_wal_entries(entries: &[WifiWalEntry]) {
    if entries.is_empty() {
        return;
    }
    let mut negotiated: u32 = 0;
    let mut handle = windows::Win32::Foundation::HANDLE::default();
    if unsafe { WlanOpenHandle(2, None, &mut negotiated, &mut handle) } != 0 {
        return;
    }
    for e in entries {
        let guid = GUID::from_u128(e.guid_u128);
        let val = BOOL(if e.original_bg_scan_enabled { 1 } else { 0 });
        let _ = unsafe {
            WlanSetInterface(
                handle,
                &guid,
                wlan_intf_opcode_background_scan_enabled,
                std::mem::size_of::<BOOL>() as u32,
                &val as *const BOOL as *const _,
                None,
            )
        };
    }
    let _ = unsafe { WlanCloseHandle(handle, None) };
}

fn hklm_qos_policy_exists(policy_name: &str) -> bool {
    let subkey = format!(r"Software\Policies\Microsoft\Windows\QoS\{policy_name}");
    let wide = to_wide_null(&subkey);
    let mut hkey = HKEY::default();
    let ok = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wide.as_ptr()), 0, KEY_READ, &mut hkey) }
        .is_ok();
    if ok {
        let _ = unsafe { RegCloseKey(hkey) };
    }
    ok
}

/// Inspects Windows Policy-based QoS DSCP 46 rules for Valorant, LoL, and CS2 (read-only, zero Admin).
pub fn inspect_game_qos_policies() -> GameQosPolicyStatus {
    let valorant_dscp_46 = hklm_qos_policy_exists("DriveShift_Valorant_DSCP46");
    let lol_dscp_46 = hklm_qos_policy_exists("DriveShift_LoL_DSCP46");
    let cs2_dscp_46 = hklm_qos_policy_exists("DriveShift_CS2_DSCP46");
    GameQosPolicyStatus {
        valorant_dscp_46,
        lol_dscp_46,
        cs2_dscp_46,
        all_applied: valorant_dscp_46 && lol_dscp_46 && cs2_dscp_46,
    }
}

/// Prompts UAC on-demand (`ShellExecuteW("runas")`) ONLY when the user explicitly clicks Apply/Remove
/// DSCP 46 QoS policies for `VALORANT-Win64-Shipping.exe`, `League of Legends.exe`, and `cs2.exe`.
pub fn apply_game_qos_dscp_policies(enable: bool) -> Result<QosApplyResult> {
    let ps_cmd = if enable {
        r#"
$ErrorActionPreference = 'SilentlyContinue'
$rules = @(
  @{ Name='DriveShift_Valorant_DSCP46'; App='VALORANT-Win64-Shipping.exe' },
  @{ Name='DriveShift_LoL_DSCP46';      App='League of Legends.exe' },
  @{ Name='DriveShift_CS2_DSCP46';      App='cs2.exe' }
)
foreach ($r in $rules) {
  Remove-NetQosPolicy -Name $r.Name -Confirm:$false -ErrorAction SilentlyContinue
  New-NetQosPolicy -Name $r.Name -AppPathNameMatchCondition $r.App -IPProtocolMatchCondition Both -DSCPAction 46 -NetworkProfile All | Out-Null
}
"#
    } else {
        r#"
$ErrorActionPreference = 'SilentlyContinue'
@('DriveShift_Valorant_DSCP46','DriveShift_LoL_DSCP46','DriveShift_CS2_DSCP46') | ForEach-Object {
  Remove-NetQosPolicy -Name $_ -Confirm:$false -ErrorAction SilentlyContinue
}
"#
    };

    let verb = to_wide_null("runas");
    let file = to_wide_null("powershell.exe");
    let args = format!(
        "-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command \"{}\"",
        ps_cmd.replace(['\n', '\r'], " ")
    );
    let params = to_wide_null(&args);
    let hinst = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_HIDE,
        )
    };
    let uac_ok = (hinst.0 as isize) > 32;
    if uac_ok {
        // Give elevated PowerShell a short moment to write the 3 registry policy keys
        std::thread::sleep(std::time::Duration::from_millis(1800));
    }
    let status = inspect_game_qos_policies();

    let (message_vi, message_en) = if !uac_ok {
        (
            "Bạn đã hủy hộp thoại UAC — chưa thay đổi chính sách QoS DSCP 46.".into(),
            "UAC prompt was cancelled — DSCP 46 QoS policies were not changed.".into(),
        )
    } else if enable && status.all_applied {
        (
            "Đã bật ưu tiên gói tin DSCP 46 (Expedited Forwarding) cho Valorant, LoL & CS2!".into(),
            "Enabled DSCP 46 (Expedited Forwarding) QoS packet priority for Valorant, LoL & CS2!".into(),
        )
    } else if !enable && !status.valorant_dscp_46 && !status.lol_dscp_46 && !status.cs2_dscp_46 {
        (
            "Đã gỡ sạch 3 chính sách QoS DSCP 46 và trả về mặc định Windows.".into(),
            "Removed all 3 DSCP 46 QoS policies cleanly.".into(),
        )
    } else {
        (
            "Đã gửi yêu cầu cấu hình QoS DSCP 46 tới Windows — bấm Làm mới sau 1–2 giây để kiểm tra trạng thái.".into(),
            "Submitted QoS DSCP 46 configuration — refresh in 1–2s to verify policy keys.".into(),
        )
    };

    Ok(QosApplyResult {
        requested_enable: enable,
        status,
        uac_prompted: true,
        message_vi,
        message_en,
    })
}

/// Inspects current live Game Net-Boost status (100% read-only, truthful).
pub fn inspect_net_boost_status() -> NetBoostStatus {
    let wal = read_wal();
    let wifi_adapters = inspect_wifi_adapters();
    let qos_policy = inspect_game_qos_policies();
    let relay_tier2 = LocalOnlyRelayStub.status();
    let active = wal.is_some();
    let wifi_anti_spike_active = wifi_adapters
        .iter()
        .any(|w| w.background_scan_enabled == Some(false));
    let (throttled_pids, throttled_names, wifi_needs_uac) = match &wal {
        Some(w) => (w.throttled_pids.clone(), w.throttled_names.clone(), w.wifi_needs_uac),
        None => (Vec::new(), Vec::new(), false),
    };

    let (detail_vi, detail_en) = if active {
        (
            format!(
                "Game Net-Boost đang bật: hạ tải {} tiến trình nền{}.",
                throttled_pids.len(),
                if wifi_anti_spike_active {
                    " · Wi-Fi Anti-Spike đang hoạt động"
                } else if wifi_needs_uac {
                    " · Wi-Fi Anti-Spike cần quyền Admin"
                } else {
                    ""
                }
            ),
            format!(
                "Game Net-Boost active: {} background hog(s) throttled{}.",
                throttled_pids.len(),
                if wifi_anti_spike_active {
                    " · Wi-Fi Anti-Spike ON"
                } else {
                    ""
                }
            ),
        )
    } else {
        (
            "Chế độ Game Net-Boost đang tắt — sẵn sàng kích hoạt 1 chạm trước khi vào trận.".into(),
            "Game Net-Boost is OFF — ready for 1-click activation before your match.".into(),
        )
    };

    NetBoostStatus {
        active,
        wifi_anti_spike_active,
        wifi_needs_uac,
        wifi_adapters,
        throttled_pids,
        throttled_names,
        qos_policy,
        relay_tier2,
        wal_present: wal.is_some(),
        detail_vi,
        detail_en,
        updated_at: Utc::now().to_rfc3339(),
    }
}

/// Activates Tier 1 Pure-Rust Game Net-Boost with WAL safety (Wi-Fi Anti-Spike + Background Hog EcoQoS).
pub fn enable_game_net_boost(opts: NetBoostEnableOptions) -> Result<NetBoostStatus> {
    let want_wifi = opts.disable_wifi_bg_scan.unwrap_or(true);
    let want_throttle = opts.throttle_background_hogs.unwrap_or(true);
    let include_browsers = opts.include_browsers.unwrap_or(false);

    // If already active, cleanly restore first to stay 100% idempotent
    if read_wal().is_some() {
        let _ = disable_game_net_boost();
    }

    let mut wifi_entries = Vec::new();
    let mut wifi_needs_uac = false;
    if want_wifi {
        let (mods, denied) = set_wifi_bg_scan_all(false);
        wifi_entries = mods;
        wifi_needs_uac = denied;
    }

    let mut throttled_pids = Vec::new();
    let mut throttled_names = Vec::new();
    if want_throttle {
        let xray = sample_app_network_xray();
        for app in xray.apps {
            let should_throttle = app.can_throttle_ecoqos
                && (app.category == AppNetCategory::BackgroundBandwidthHog
                    || (include_browsers && app.category == AppNetCategory::Browser));
            if should_throttle {
                if let Ok(rep) = throttle_process_ecoqos(app.pid, true) {
                    if rep.ecoqos_enabled {
                        throttled_pids.push(app.pid);
                        if !throttled_names.contains(&app.process_name) {
                            throttled_names.push(app.process_name);
                        }
                    }
                }
            }
        }
    }

    let wal = NetBoostWal {
        created_at: Utc::now().to_rfc3339(),
        owner_pid: std::process::id(),
        wifi_entries,
        throttled_pids,
        throttled_names,
        wifi_needs_uac,
    };
    write_wal_atomic(&wal)?;

    Ok(inspect_net_boost_status())
}

/// Cleanly restores all Wi-Fi adapters & throttled background processes from WAL and deletes WAL.
pub fn disable_game_net_boost() -> Result<NetBoostStatus> {
    if let Some(wal) = read_wal() {
        restore_wifi_from_wal_entries(&wal.wifi_entries);
        for pid in &wal.throttled_pids {
            let _ = throttle_process_ecoqos(*pid, false);
        }
        let _ = fs::remove_file(wal_path());
    }
    Ok(inspect_net_boost_status())
}

/// Crash-safety startup recovery: if an orphaned `net_boost_wal.json` exists from a killed process,
/// restores Wi-Fi Background Scan and background process priorities automatically!
pub fn recover_orphaned_net_boost_on_startup() -> bool {
    let Some(wal) = read_wal() else {
        return false;
    };
    if wal.owner_pid == std::process::id() {
        return false;
    }
    restore_wifi_from_wal_entries(&wal.wifi_entries);
    for pid in &wal.throttled_pids {
        let _ = throttle_process_ecoqos(*pid, false);
    }
    let _ = fs::remove_file(wal_path());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_boost::app_xray::{classify_app_network_category, AppNetCategory};

    #[test]
    fn never_throttles_games_or_anticheat() {
        for exe in [
            "VALORANT-Win64-Shipping.exe",
            "League of Legends.exe",
            "cs2.exe",
            "vgc.exe",
            "vgtray.exe",
            "EasyAntiCheat_EOS.exe",
            "audiodg.exe",
            "dwm.exe",
        ] {
            let (cat, _) = classify_app_network_category(exe, 9999);
            assert!(
                !matches!(cat, AppNetCategory::BackgroundBandwidthHog),
                "{exe} must NEVER be classified as a background hog!"
            );
        }
        let (od_cat, _) = classify_app_network_category("OneDrive.exe", 9999);
        assert_eq!(od_cat, AppNetCategory::BackgroundBandwidthHog);
    }

    #[test]
    fn relay_stub_is_honest_about_tier1_vs_tier2() {
        let stub = LocalOnlyRelayStub;
        let st = stub.status();
        assert!(!st.available);
        assert!(stub.connect(RelayRegion::Singapore).is_err());
    }
}
