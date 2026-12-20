//! DriveShift Anti-Ads — Phase G (P0.5) Tauri Backend Integration.
//!
//! Wires `drive-core::antiads` (Layer A `CoreEngine` + Layer B `DnsSinkholeServer`) into the
//! real `driveshift-app.exe` Tauri v2 process with:
//! - G1: `antiads_status`, `antiads_enable`, `antiads_disable`, `antiads_inventory`, `antiads_diag`.
//! - G2: Single DNS owner arbitration (`dns_owner()` + `DNS_OWNED_BY_ANTIADS`), dual-stack WAL,
//!   and gateway/virtual/VPN/WARP adapter skip logging.
//! - G3: Self-relaunch UAC elevation helper (`--antiads-dns-apply --payload <abs> --result <abs>`).
//! - G4/G5: Startup WAL crash-recovery hook (`recover_pending_dns_on_startup`) running in
//!   `AppState::init()` BEFORE any UI status is rendered + `antiads://recovered` event.
//! - G6: Real process Working Set / Peak footprint + verified rule/list inventory parity.
//! - L13: Layer B NEVER auto-enables on startup; requires explicit user toggle (`antiads_enable`).

pub mod dns_control;
pub mod ext_store;
pub mod ipc_bridge;
pub mod nm_host;
pub mod win_ca;
pub mod win_ffi;
pub mod win_proxy;

use std::fs;
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use drive_core::antiads::config::{
    cache_dir_for, lists_dir_for, load_or_init_config, resolve_antiads_dir, save_config_idempotent,
    DEFAULT_DNS_PRIMARY_PORT,
};
use drive_core::antiads::core_engine::{CoreEngine, CoreEngineStats};
use drive_core::antiads::dns_sinkhole::{
    inspect_doh_bypass_risks, is_snapshot_already_loopback, sanitize_upstream_ips, wal_path_for,
    DnsSinkholeServer, DohBypassReport,
};
use drive_core::antiads::list_updater::{
    read_lists_meta, update_filter_lists_online, FilterListsMeta, FilterListsUpdateResult,
};
use drive_core::antiads::local_proxy::{
    audit_tier1_enforceability, parse_blocked_domains_set, run_local_proxy_self_test,
    LocalFilteringProxyServer, LocalProxySelfTestResult, LocalProxyStatsSnapshot,
    Tier1EnforceabilityAudit, DEFAULT_LOCAL_PROXY_PORT,
};
use drive_core::antiads::stats_log::{DomainStatsSnapshot, DomainStatsTracker};
use drive_core::network_dns::{
    flush_dns_cache, is_antiads_owning_dns, set_antiads_owns_dns, DNS_OWNED_BY_ANTIADS_CODE,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tracing::{info, warn};

use crate::state::AppState;

use self::dns_control::{
    build_dry_run_dns_plan, compute_dns_owner, execute_elevated_payload, inspect_all_adapters,
    read_any_wal, remove_wal_file, restore_single_snapshot, run_dns_elevation_step,
    snapshot_adapter_netsh, AdapterBeforeAfter, DnsOwner, ElevationAction, ElevationResultFile,
    ElevationResultStatus, MultiAdapterWal, NetworkInventorySnapshot, SkippedAdapterLog,
};
use self::ext_store::{
    detect_installed_browsers, sync_browsers_and_store_registry, DetectedBrowserInfo,
    StoreRegistrySyncResult,
};
use self::win_ca::{
    inspect_ca_status, install_ca_to_current_user_root, load_or_create_machine_ca,
    remove_driveshift_ca_from_current_user_root, CaInstallOutcome,
};
use self::win_ffi::{
    get_process_memory_info, inspect_port_53_listeners, is_current_process_elevated, is_pid_alive,
    run_port_53_live_probe, utc_now_rfc3339, Port53ListenerInfo, Port53LiveProbeResult,
    Port53ProbeVerdict, ProcessMemoryInfo, ERROR_CANCELLED,
};
use self::win_proxy::{
    apply_local_proxy_with_wal, deploy_rescue_bat, ensure_independent_watchdog_started,
    recover_orphaned_proxy_wal_on_startup, register_watchdog_boot_restore,
    restore_proxy_from_wal_with_reason, unregister_watchdog_boot_restore,
    verify_independent_watchdog_running, write_app_heartbeat,
};

/// D6.1 hard guard: startup auto-UAC elevation may fire AT MOST ONCE per process launch (never loop).
static STARTUP_AUTO_UAC_ATTEMPTED: AtomicBool = AtomicBool::new(false);

/// Live extension heartbeat freshness window (10 minutes). If no Native Messaging heartbeat
/// has been received within this window during the running app session, `layer_c` / `layer_d`
/// truthfully report `NOT_INSTALLED` instead of faking `ON`.
pub const EXTENSION_HEARTBEAT_TTL_SECS: u64 = 600;

/// Live telemetry reported by the browser extension (Layer C DNR + Layer D Cosmetic/Scriptlets/YouTube)
/// over the authenticated `com.driveshift.antiads` Native Messaging bridge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionHeartbeatInfo {
    pub connected: bool,
    pub extension_id: String,
    pub origin: String,
    pub extension_version: String,
    pub enabled: bool,
    pub rules_loaded: usize,
    pub rules_planned: usize,
    pub enabled_rulesets_count: usize,
    pub total_rulesets_count: usize,
    pub quota_available: usize,
    pub quota_shortfall: usize,
    pub cosmetic_domains_count: usize,
    pub cosmetic_selectors_total: usize,
    pub yt_hook_loaded: bool,
    pub registered_scripts_count: usize,
    pub host_pid: u32,
    pub browser_hint: String,
    pub last_seen_at: String,
}

/// Event payload emitted on `antiads://recovered` and stored on `AntiAdsManager`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupRecoveryInfo {
    pub wal_found: bool,
    pub wal_path: String,
    pub wal_pid: u32,
    pub recovered: bool,
    pub wal_deleted: bool,
    pub needs_uac: bool,
    #[serde(default)]
    pub auto_uac_attempted: bool,
    #[serde(default)]
    pub blocking_modal: bool,
    #[serde(default)]
    pub reason_code: Option<String>,
    pub adapters: Vec<AdapterBeforeAfter>,
    pub detail: String,
    pub pid: u32,
    pub exe_path: String,
    pub timestamp: String,
}

/// P0.6 Lỗ 5 (6.1 / 6.2): Real in-process memory split across App+IPC, Layer A, and Layer B.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootprintBreakdown {
    pub startup_before_ipc_and_ui: ProcessMemoryInfo,
    pub app_base_and_ipc_before_enable: ProcessMemoryInfo,
    pub after_layer_a: ProcessMemoryInfo,
    pub after_layer_b: ProcessMemoryInfo,
    pub ipc_and_app_runtime_ws_delta_mb: f64,
    pub ipc_and_app_runtime_private_delta_mb: f64,
    pub layer_a_ws_delta_mb: f64,
    pub layer_a_private_delta_mb: f64,
    pub layer_a_peak_delta_mb: f64,
    pub layer_a_from_cache: bool,
    pub layer_a_cache_bytes: usize,
    pub layer_b_ws_delta_mb: f64,
    pub layer_b_private_delta_mb: f64,
    pub layer_b_peak_delta_mb: f64,
    pub layer_b_unique_domains: usize,
    pub layer_b_hickory_entries: usize,
    pub total_enable_ws_delta_mb: f64,
    pub total_enable_private_delta_mb: f64,
    pub total_enable_peak_delta_mb: f64,
    pub layer_b_exceeds_15mb_budget: bool,
    pub layer_b_reduction_proposals: Vec<String>,
}

/// Canonical G1 layer / master status enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AntiAdsLayerState {
    Off,
    Starting,
    On,
    Degraded,
    Overridden,
    BlockedUac,
    NotInstalled,
    Error,
}

/// Single automated step record reported during 1-slide Anti-Ads orchestration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiAdsPipelineStep {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
}

/// Primary G1 status contract returned by `antiads_status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntiAdsStatus {
    pub master: AntiAdsLayerState,
    pub layer_a: AntiAdsLayerState,
    pub layer_b: AntiAdsLayerState,
    pub layer_c: AntiAdsLayerState,
    pub layer_d: AntiAdsLayerState,
    pub dns_owner: DnsOwner,
    pub reason_code: Option<String>,
    pub detail: String,
    pub pid: u32,
    pub exe_path: String,
    pub timestamp: String,
    pub is_elevated: bool,
    pub blocking_modal: bool,
    pub warnings: Vec<String>,
    pub port_53_shared_with: Vec<Port53ListenerInfo>,
    pub port_53_probe: Option<Port53LiveProbeResult>,
    pub layer_b_bind_v4: Option<String>,
    pub layer_b_bind_v6: Option<String>,
    pub warp_detected: bool,
    pub doh_bypass_detected: bool,
    pub doh_warning_vi: Option<String>,
    pub extension_status: Option<ExtensionHeartbeatInfo>,
    pub active_adapters: Vec<String>,
    pub skipped_adapters: Vec<SkippedAdapterLog>,
    pub recovered_on_startup: Option<StartupRecoveryInfo>,
    #[serde(default = "default_layer_off")]
    pub proxy_state: AntiAdsLayerState,
    #[serde(default)]
    pub proxy_addr: Option<String>,
    #[serde(default)]
    pub proxy_system_applied: bool,
    #[serde(default)]
    pub proxy_stats: LocalProxyStatsSnapshot,
    #[serde(default)]
    pub proxy_self_test: Option<LocalProxySelfTestResult>,
    #[serde(default)]
    pub youtube_mitm_active: bool,
    #[serde(default)]
    pub ca_trusted: bool,
    #[serde(default)]
    pub ca_thumbprint: Option<String>,
    #[serde(default)]
    pub ca_declined: bool,
    #[serde(default)]
    pub browsers_detected: Vec<DetectedBrowserInfo>,
    #[serde(default)]
    pub store_registry_sync: StoreRegistrySyncResult,
    #[serde(default)]
    pub pipeline_steps: Vec<AntiAdsPipelineStep>,
    /// P0.10: Live independent `driveshift-watchdog.exe` liveness & PID (protects user network on crash/hang).
    #[serde(default)]
    pub watchdog_active: bool,
    #[serde(default)]
    pub watchdog_pid: Option<u32>,
    /// Honest count of rules actively enforced at Tier 1 (e.g. 97,401), never conflated with raw ruleset size.
    #[serde(default)]
    pub tier1_enforceable_rules: usize,
}

fn default_layer_off() -> AntiAdsLayerState {
    AntiAdsLayerState::Off
}

/// Optional enable parameters (all default to safe production consent values).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntiAdsEnableOptions {
    pub enable_layer_a: Option<bool>,
    pub enable_layer_b: Option<bool>,
    pub apply_system_dns: Option<bool>,
    pub allow_uac: Option<bool>,
    pub layer_a_list_path: Option<String>,
    pub layer_b_list_path: Option<String>,
    /// Optional non-default bind port used ONLY for Section 5.3(c) simulated port-53 hijack test.
    pub bind_port_override: Option<u16>,
    /// Enable Rust Local Filtering Proxy (Tier 1 SNI/URL + Tier 2 Selective YouTube HTTPS).
    #[serde(default)]
    pub enable_local_proxy: Option<bool>,
    /// Apply WinINET HKCU System Proxy with WAL (instant effect on Chrome/Edge without restart).
    #[serde(default)]
    pub apply_system_proxy: Option<bool>,
    /// Activate Tier 2 Selective YouTube HTTPS pruning if CA is trusted.
    #[serde(default)]
    pub enable_youtube_mitm: Option<bool>,
    /// Prompt Windows 1-time `CurrentUser\Root` CA trust dialog if not yet trusted.
    #[serde(default)]
    pub install_youtube_ca: Option<bool>,
}

/// Optional disable parameters.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntiAdsDisableOptions {
    pub allow_uac: Option<bool>,
}

/// Response returned by `antiads_enable`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntiAdsEnableResult {
    pub status: AntiAdsStatus,
    pub elevation: Option<ElevationResultFile>,
    pub inventory: AntiAdsInventory,
    pub footprint_breakdown: Option<FootprintBreakdown>,
}

/// Response returned by `antiads_disable`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntiAdsDisableResult {
    pub status: AntiAdsStatus,
    pub elevation: Option<ElevationResultFile>,
}

/// Real inventory reported by `antiads_inventory` (G6 + P0.7 Mục 7 / L18 non-tautology).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntiAdsInventory {
    pub pid: u32,
    pub exe_path: String,
    pub timestamp: String,
    pub canonical_lists_dir: String,
    pub bench_list_path_flag: Option<String>,
    pub lists_missing: bool,
    pub rules_formula: String,
    pub layer_a_loaded: bool,
    pub layer_a_source_kind: String,
    pub layer_a_list_path: String,
    pub layer_a_stats: Option<CoreEngineStats>,
    pub layer_a_file_valid_rules: usize,
    pub layer_a_file_non_comment_lines: usize,
    pub layer_b_loaded: bool,
    pub layer_b_source_kind: String,
    pub layer_b_list_path: String,
    pub layer_b_file_planned_unique_hosts: usize,
    pub layer_b_file_planned_entries: usize,
    pub layer_b_unique_domains: usize,
    pub layer_b_hickory_entries: usize,
    pub layer_b_silent_drops: usize,
    pub rules_match_inventory: bool,
    pub rules_loaded_total: usize,
    pub rules_planned_total: usize,
    #[serde(default)]
    pub tier1_enforceability: Option<Tier1EnforceabilityAudit>,
}

/// Full diagnostics payload returned by `antiads_diag`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntiAdsDiag {
    pub status: AntiAdsStatus,
    pub inventory: AntiAdsInventory,
    pub memory: ProcessMemoryInfo,
    pub footprint_breakdown: Option<FootprintBreakdown>,
    pub port_53_all_listeners: Vec<Port53ListenerInfo>,
    pub network: NetworkInventorySnapshot,
    pub wal_path: String,
    pub wal_exists: bool,
    pub wal_snapshot: Option<MultiAdapterWal>,
    pub last_elevation: Option<ElevationResultFile>,
    pub doh_bypass: DohBypassReport,
    pub dns_stats: DomainStatsSnapshot,
    pub startup_recovery: Option<StartupRecoveryInfo>,
}

/// Serializable error returned by Anti-Ads Tauri commands.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AntiAdsCmdError {
    pub code: String,
    pub message: String,
}

impl AntiAdsCmdError {
    fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

struct AntiAdsRuntime {
    transitioning: bool,
    desired_master: bool,
    desired_layer_a: bool,
    desired_layer_b: bool,
    lists_missing: bool,
    core_engine: Option<Arc<CoreEngine>>,
    layer_a_list_path: String,
    layer_a_source_kind: String,
    layer_a_file_valid_rules: usize,
    layer_a_file_non_comment_lines: usize,
    dns_server: Option<DnsSinkholeServer>,
    layer_b_list_path: String,
    layer_b_source_kind: String,
    layer_b_file_planned_unique_hosts: usize,
    layer_b_file_planned_entries: usize,
    layer_b_unique_domains: usize,
    layer_b_hickory_entries: usize,
    layer_b_uac_blocked: bool,
    layer_b_system_dns_applied: bool,
    last_port_53_probe: Option<Port53LiveProbeResult>,
    last_elevation: Option<ElevationResultFile>,
    last_reason_code: Option<String>,
    last_detail: String,
    startup_recovery: Option<StartupRecoveryInfo>,
    footprint_breakdown: Option<FootprintBreakdown>,
    extension_heartbeat: Option<ExtensionHeartbeatInfo>,
    extension_last_seen_mono: Option<std::time::Instant>,
    local_proxy: Option<LocalFilteringProxyServer>,
    proxy_system_applied: bool,
    proxy_self_test: Option<LocalProxySelfTestResult>,
    ca_declined: bool,
    store_registry_sync: StoreRegistrySyncResult,
    pipeline_steps: Vec<AntiAdsPipelineStep>,
    tier1_enforceability: Option<Tier1EnforceabilityAudit>,
    warp_watch_task: Option<tokio::task::JoinHandle<()>>,
    proxy_supervisor_task: Option<tokio::task::JoinHandle<()>>,
    watchdog_pid: Option<u32>,
}

impl Default for AntiAdsRuntime {
    fn default() -> Self {
        Self {
            transitioning: false,
            desired_master: false,
            desired_layer_a: false,
            desired_layer_b: false,
            lists_missing: false,
            core_engine: None,
            layer_a_list_path: String::new(),
            layer_a_source_kind: "unloaded".into(),
            layer_a_file_valid_rules: 0,
            layer_a_file_non_comment_lines: 0,
            dns_server: None,
            layer_b_list_path: String::new(),
            layer_b_source_kind: "unloaded".into(),
            layer_b_file_planned_unique_hosts: 0,
            layer_b_file_planned_entries: 0,
            layer_b_unique_domains: 0,
            layer_b_hickory_entries: 0,
            layer_b_uac_blocked: false,
            layer_b_system_dns_applied: false,
            last_port_53_probe: None,
            last_elevation: None,
            last_reason_code: None,
            last_detail: "Anti-Ads tắt (chưa bật Lớp A/B — L13 consent required)".into(),
            startup_recovery: None,
            footprint_breakdown: None,
            extension_heartbeat: None,
            extension_last_seen_mono: None,
            local_proxy: None,
            proxy_system_applied: false,
            proxy_self_test: None,
            ca_declined: false,
            store_registry_sync: StoreRegistrySyncResult::default(),
            pipeline_steps: Vec::new(),
            tier1_enforceability: None,
            warp_watch_task: None,
            proxy_supervisor_task: None,
            watchdog_pid: None,
        }
    }
}

/// Thread-safe backend controller owned by `AppState`.
pub struct AntiAdsManager {
    state_root: PathBuf,
    bench_list_dir: Option<PathBuf>,
    startup_memory: ProcessMemoryInfo,
    runtime: tokio::sync::Mutex<AntiAdsRuntime>,
    stats: Arc<DomainStatsTracker>,
    network_dns_applied: AtomicBool,
    startup_recovery_sync: Mutex<Option<StartupRecoveryInfo>>,
}

impl AntiAdsManager {
    /// Initializes `AntiAdsManager` WITHOUT enabling Layer B (L13), and immediately executes
    /// `recover_pending_dns_on_startup()` BEFORE any UI window renders status (D2c / G4 / D6.1).
    ///
    /// `bench_list_dir` MUST be `None` in production and `Some(dir)` ONLY when the user explicitly
    /// launched the app with `--bench-list-path <dir>` (P0.6 Lỗ 1 / 2.1).
    pub fn init_with_startup_recovery(bench_list_dir: Option<PathBuf>) -> Self {
        let startup_memory = get_process_memory_info();
        let state_root = resolve_antiads_dir();
        let recovery = recover_pending_dns_on_startup(&state_root);
        let proxy_recovery = recover_orphaned_proxy_wal_on_startup(&state_root);
        if proxy_recovery.recovered {
            info!(
                wal_pid = proxy_recovery.wal_pid,
                detail = %proxy_recovery.detail,
                "antiads: recovered orphaned WinINET System Proxy WAL on startup"
            );
        }

        let mut rt = AntiAdsRuntime::default();
        if let Some(ref rec) = recovery {
            rt.startup_recovery = Some(rec.clone());
            if !rec.recovered {
                rt.last_reason_code = rec
                    .reason_code
                    .clone()
                    .or_else(|| rec.needs_uac.then(|| "RECOVERY_NEEDS_UAC".into()));
                rt.last_detail = rec.detail.clone();
            } else {
                rt.last_detail = rec.detail.clone();
            }
        }

        // L13: Never hold DNS ownership at startup unless an unrecovered WAL remains on disk.
        let wal_still_present = wal_path_for(&state_root).is_file();
        set_antiads_owns_dns(false);
        if wal_still_present {
            warn!(
                "antiads: unrecovered WAL still exists at {}; network_dns remains blocked until recovery completes",
                wal_path_for(&state_root).display()
            );
        }

        Self {
            state_root,
            bench_list_dir,
            startup_memory,
            runtime: tokio::sync::Mutex::new(rt),
            stats: Arc::new(DomainStatsTracker::new()),
            network_dns_applied: AtomicBool::new(false),
            startup_recovery_sync: Mutex::new(recovery),
        }
    }

    pub fn startup_recovery_snapshot(&self) -> Option<StartupRecoveryInfo> {
        self.startup_recovery_sync
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Computes live, truthful `AntiAdsStatus` (never fakes `ON` if socket not bound, lists missing,
    /// DNS overridden, port 53 hijacked, or extension not connected via Native Messaging).
    pub async fn status(&self) -> AntiAdsStatus {
        let (inv, port53, doh) = tokio::task::spawn_blocking(|| {
            (
                inspect_all_adapters(),
                inspect_port_53_listeners(),
                inspect_doh_bypass_risks(),
            )
        })
        .await
        .unwrap_or_else(|_| {
            (
                NetworkInventorySnapshot {
                    all_adapters: Vec::new(),
                    eligible_adapters: Vec::new(),
                    skipped_adapters: Vec::new(),
                    warp_service_running: false,
                    warp_dns_active: false,
                },
                Vec::new(),
                DohBypassReport {
                    bypass_detected: false,
                    warning_vi: None,
                    probes: Vec::new(),
                },
            )
        });
        let wal_path = wal_path_for(&self.state_root);
        let wal = read_any_wal(&wal_path).ok().flatten();
        let rt = self.runtime.lock().await;
        self.build_status_locked(&rt, &inv, wal.as_ref(), &port53, &doh)
    }

    /// Records a verified live heartbeat from the browser extension via Native Messaging -> IPC bridge.
    /// Updates `layer_c` (Extension DNR) and `layer_d` (Cosmetic + Scriptlets + YouTube Hook) in real time,
    /// pushes `antiads://status` to the UI, and synchronizes the Windows System Tray menu.
    pub async fn record_extension_heartbeat(
        &self,
        mut hb: ExtensionHeartbeatInfo,
        app: Option<&AppHandle>,
    ) -> AntiAdsStatus {
        hb.connected = true;
        hb.last_seen_at = utc_now_rfc3339();
        {
            let mut rt = self.runtime.lock().await;
            rt.extension_heartbeat = Some(hb);
            rt.extension_last_seen_mono = Some(std::time::Instant::now());
        }
        let status = self.status().await;
        if let Some(handle) = app {
            let _ = handle.emit("antiads://status", &status);
            crate::sync_antiads_tray(handle, &status);
        }
        status
    }

    fn build_status_locked(
        &self,
        rt: &AntiAdsRuntime,
        inv: &NetworkInventorySnapshot,
        wal: Option<&MultiAdapterWal>,
        port_53_listeners: &[Port53ListenerInfo],
        doh: &DohBypassReport,
    ) -> AntiAdsStatus {
        let exe_path = current_exe_string();
        let pid = std::process::id();
        let elevated = is_current_process_elevated();
        let net_dns_managed = self.network_dns_applied.load(Ordering::SeqCst);

        let socket_bound_53 = rt
            .dns_server
            .as_ref()
            .is_some_and(|s| s.bound_port() == DEFAULT_DNS_PRIMARY_PORT && !s.port_53_fallback_used());

        let dns_owner = compute_dns_owner(inv, socket_bound_53, wal, net_dns_managed);

        // Keep `network_dns` atomic ownership synchronized with actual runtime ownership.
        let antiads_currently_owns = dns_owner == DnsOwner::AntiAds;
        set_antiads_owns_dns(antiads_currently_owns);

        let shared_port_53: Vec<Port53ListenerInfo> = port_53_listeners
            .iter()
            .filter(|l| !l.is_self && l.overlaps_loopback)
            .cloned()
            .collect();
        let mut warnings: Vec<String> = Vec::new();
        if inv.warp_dns_active {
            warnings.push("WARP_BYPASS_LIMITATION".into());
        }
        if doh.bypass_detected {
            warnings.push("BROWSER_DOH_BYPASS".into());
        }

        let layer_a = if rt.transitioning && rt.desired_layer_a {
            AntiAdsLayerState::Starting
        } else if rt.core_engine.is_some() {
            AntiAdsLayerState::On
        } else if rt.desired_layer_a && rt.lists_missing {
            AntiAdsLayerState::Degraded
        } else if rt.desired_layer_a {
            AntiAdsLayerState::Error
        } else {
            AntiAdsLayerState::Off
        };

        let mut reason_code = rt.last_reason_code.clone();
        let mut detail = rt.last_detail.clone();
        let blocking_modal = rt
            .startup_recovery
            .as_ref()
            .is_some_and(|r| r.blocking_modal && !r.recovered);

        let mut layer_b = if rt.transitioning && rt.desired_layer_b {
            AntiAdsLayerState::Starting
        } else if rt.layer_b_uac_blocked {
            reason_code = Some("ELEVATION_CANCELLED".into());
            AntiAdsLayerState::BlockedUac
        } else if !rt.desired_layer_b {
            if let Some(rec) = rt.startup_recovery.as_ref().filter(|r| !r.recovered && r.needs_uac) {
                reason_code = rec
                    .reason_code
                    .clone()
                    .or_else(|| Some("RECOVERY_NEEDS_UAC".into()));
                AntiAdsLayerState::Degraded
            } else {
                AntiAdsLayerState::Off
            }
        } else if rt.lists_missing && rt.dns_server.is_none() {
            reason_code = Some("LISTS_MISSING".into());
            AntiAdsLayerState::Degraded
        } else if !socket_bound_53 {
            if reason_code.is_none() {
                reason_code = Some("PORT_53_NOT_BOUND".into());
            }
            AntiAdsLayerState::Error
        } else if dns_owner == DnsOwner::AntiAds {
            reason_code = None;
            detail = format!(
                "Lớp A ({} rules) + Lớp B (127.0.0.1:53 / [::1]:53, {} domains) đang hoạt động",
                rt.core_engine
                    .as_ref()
                    .map(|e| e.stats().valid_rule_count)
                    .unwrap_or(0),
                rt.layer_b_unique_domains
            );
            AntiAdsLayerState::On
        } else if rt.layer_b_system_dns_applied && dns_owner == DnsOwner::ExternalOverride {
            let adapter_diag: String = inv
                .eligible_adapters
                .iter()
                .map(|a| {
                    format!(
                        "{}[v4_dhcp={},v4={:?},v6_dhcp={},v6={:?},lb={}]",
                        a.adapter_name,
                        a.ipv4_is_dhcp,
                        a.ipv4_servers,
                        a.ipv6_is_dhcp,
                        a.ipv6_servers,
                        a.is_loopback_dns
                    )
                })
                .collect::<Vec<_>>()
                .join("; ");
            warn!(
                wal_present = wal.is_some(),
                socket_bound_53,
                adapters = %adapter_diag,
                "antiads: DNS_EXTERNAL_OVERRIDE detected while layer_b_system_dns_applied=true"
            );
            reason_code = Some(if inv.warp_dns_active {
                "DNS_OVERRIDDEN_BY_WARP".into()
            } else {
                "DNS_EXTERNAL_OVERRIDE".into()
            });
            detail = format!(
                "Adapter DNS đã bị tiến trình khác (ví dụ WARP/VPN) ghi đè — Lớp B không lọc DNS khi WARP đang bật (wal={}, {})",
                wal.is_some(),
                adapter_diag
            );
            AntiAdsLayerState::Overridden
        } else {
            if reason_code.is_none() {
                reason_code = Some("SYSTEM_DNS_NOT_APPLIED".into());
            }
            AntiAdsLayerState::Degraded
        };

        // P0.7 D7.4 / Section 5: Live UDP probe replaces hard PORT_53_SHARED degradation.
        // - Probe PASS -> `PORT_53_DETECTED_OK` warning only; Layer B stays ON (when dns_owner == AntiAds)!
        // - Probe FAIL (or wrong-port hijack) -> `PORT_53_HIJACKED` + Layer B DEGRADED!
        if rt.desired_layer_b && rt.dns_server.is_some() {
            match rt.last_port_53_probe.as_ref().map(|p| p.verdict) {
                Some(Port53ProbeVerdict::Port53Hijacked) => {
                    warnings.push("PORT_53_HIJACKED".into());
                    layer_b = AntiAdsLayerState::Degraded;
                    reason_code = Some("PORT_53_HIJACKED".into());
                    if let Some(ref probe) = rt.last_port_53_probe {
                        detail = probe.detail.clone();
                    }
                }
                Some(Port53ProbeVerdict::Port53DetectedOk) => {
                    if !shared_port_53.is_empty() {
                        warnings.push("PORT_53_DETECTED_OK".into());
                    }
                }
                _ => {
                    if !shared_port_53.is_empty() {
                        warnings.push("PORT_53_SHARED".into());
                    }
                }
            }
        } else if !shared_port_53.is_empty() {
            warnings.push("PORT_53_SHARED".into());
        }

        // Layer C (Browser Extension DNR) & Layer D (Cosmetic + Scriptlets + YouTube hardened-v4 Hook):
        // Driven strictly by authenticated Native Messaging heartbeats (D4 / D8.4 / P1 / P3.1).
        // Never fakes ON when the browser extension has not connected or heartbeat has expired.
        let live_extension = match (&rt.extension_heartbeat, rt.extension_last_seen_mono) {
            (Some(hb), Some(seen_at))
                if seen_at.elapsed().as_secs() <= EXTENSION_HEARTBEAT_TTL_SECS =>
            {
                Some(hb.clone())
            }
            _ => None,
        };
        let (layer_c, layer_d) = match &live_extension {
            None => (
                AntiAdsLayerState::NotInstalled,
                AntiAdsLayerState::NotInstalled,
            ),
            Some(hb) if !hb.enabled => (AntiAdsLayerState::Off, AntiAdsLayerState::Off),
            Some(hb) => {
                let lc = if hb.rules_loaded == 0 || hb.enabled_rulesets_count == 0 {
                    AntiAdsLayerState::Error
                } else if hb.quota_shortfall > 0 {
                    AntiAdsLayerState::Degraded
                } else {
                    AntiAdsLayerState::On
                };
                let ld = if !hb.yt_hook_loaded || hb.registered_scripts_count == 0 {
                    AntiAdsLayerState::Degraded
                } else {
                    AntiAdsLayerState::On
                };
                (lc, ld)
            }
        };

        let proxy_state = if rt.transitioning && rt.desired_master {
            AntiAdsLayerState::Starting
        } else if let Some(ref srv) = rt.local_proxy {
            let _ = srv;
            if rt.proxy_system_applied {
                if rt
                    .proxy_self_test
                    .as_ref()
                    .map(|st| st.passed)
                    .unwrap_or(true)
                {
                    AntiAdsLayerState::On
                } else {
                    AntiAdsLayerState::Degraded
                }
            } else {
                AntiAdsLayerState::Degraded
            }
        } else {
            AntiAdsLayerState::Off
        };

        let proxy_addr = rt.local_proxy.as_ref().map(|p| p.bound_addr().to_string());
        let proxy_stats = rt
            .local_proxy
            .as_ref()
            .map(|p| p.stats_snapshot())
            .unwrap_or_default();
        let youtube_mitm_active = rt
            .local_proxy
            .as_ref()
            .map(|p| p.is_youtube_mitm_active())
            .unwrap_or(false);
        let ca_snap = inspect_ca_status(&self.state_root);
        let browsers_detected = detect_installed_browsers(&self.state_root);

        // P0.6 Lỗ 1 (2.3): When lists are missing, master MUST NEVER be ON -> DEGRADED + LISTS_MISSING.
        // When Rust Local Filtering Proxy is active + System Proxy applied + live self-test passed,
        // traffic from Chrome/Edge/Brave/Cốc Cốc is genuinely filtered even if WARP owns Wi-Fi DNS!
        let proxy_carrying_traffic = proxy_state == AntiAdsLayerState::On
            && rt.proxy_system_applied
            && rt
                .proxy_self_test
                .as_ref()
                .map(|st| st.passed)
                .unwrap_or(false);

        let master = if rt.transitioning {
            AntiAdsLayerState::Starting
        } else if !rt.desired_master {
            if layer_b == AntiAdsLayerState::Degraded || blocking_modal {
                AntiAdsLayerState::Degraded
            } else {
                AntiAdsLayerState::Off
            }
        } else if rt.lists_missing {
            reason_code = Some("LISTS_MISSING".into());
            AntiAdsLayerState::Degraded
        } else if layer_a == AntiAdsLayerState::On
            && (layer_b == AntiAdsLayerState::On || proxy_carrying_traffic)
        {
            if proxy_carrying_traffic && layer_b != AntiAdsLayerState::On {
                reason_code = None;
                let t1_enforceable = rt
                    .tier1_enforceability
                    .as_ref()
                    .map(|a| a.rules_enforceable_at_tier1)
                    .unwrap_or(rt.layer_b_unique_domains);
                detail = format!(
                    "Rust Local Proxy ({}) đang thực thi {} quy tắc tại Tier 1 (xuyên WARP/DoH){}",
                    proxy_addr.as_deref().unwrap_or("127.0.0.1"),
                    t1_enforceable,
                    if youtube_mitm_active {
                        " · Lọc YouTube cục bộ ON"
                    } else {
                        ""
                    }
                );
            }
            AntiAdsLayerState::On
        } else if layer_a == AntiAdsLayerState::Error && layer_b == AntiAdsLayerState::Error {
            AntiAdsLayerState::Error
        } else {
            AntiAdsLayerState::Degraded
        };

        let layer_b_bind_v4 = rt
            .dns_server
            .as_ref()
            .map(|s| s.bound_ipv4().to_string());
        let layer_b_bind_v6 = rt
            .dns_server
            .as_ref()
            .and_then(|s| s.bound_ipv6().map(|a| a.to_string()));

        let watchdog_pid = rt.watchdog_pid.filter(|&pid| is_pid_alive(pid));
        let watchdog_active = watchdog_pid.is_some();
        let tier1_enforceable_rules = rt
            .tier1_enforceability
            .as_ref()
            .map(|a| a.rules_enforceable_at_tier1)
            .unwrap_or(0);

        AntiAdsStatus {
            master,
            layer_a,
            layer_b,
            layer_c,
            layer_d,
            dns_owner,
            reason_code,
            detail,
            pid,
            exe_path,
            timestamp: utc_now_rfc3339(),
            is_elevated: elevated,
            blocking_modal,
            warnings,
            port_53_shared_with: shared_port_53,
            port_53_probe: rt.last_port_53_probe.clone(),
            layer_b_bind_v4,
            layer_b_bind_v6,
            warp_detected: inv.warp_dns_active,
            doh_bypass_detected: doh.bypass_detected,
            doh_warning_vi: doh.warning_vi.clone(),
            extension_status: live_extension,
            active_adapters: inv
                .eligible_adapters
                .iter()
                .map(|a| a.adapter_name.clone())
                .collect(),
            skipped_adapters: inv.skipped_adapters.clone(),
            recovered_on_startup: rt.startup_recovery.clone(),
            proxy_state,
            proxy_addr,
            proxy_system_applied: rt.proxy_system_applied,
            proxy_stats,
            proxy_self_test: rt.proxy_self_test.clone(),
            youtube_mitm_active,
            ca_trusted: ca_snap.trusted_in_user_root,
            ca_thumbprint: ca_snap.sha256_thumbprint,
            ca_declined: rt.ca_declined,
            browsers_detected,
            store_registry_sync: rt.store_registry_sync.clone(),
            pipeline_steps: rt.pipeline_steps.clone(),
            watchdog_active,
            watchdog_pid,
            tier1_enforceable_rules,
        }
    }

    /// Builds exact rule + list-path inventory (G6 + P0.6 Lỗ 1/3).
    pub async fn inventory(&self) -> AntiAdsInventory {
        let rt = self.runtime.lock().await;
        self.build_inventory_locked(&rt)
    }

    fn build_inventory_locked(&self, rt: &AntiAdsRuntime) -> AntiAdsInventory {
        let layer_a_stats = rt.core_engine.as_ref().map(|e| e.stats().clone());
        let layer_a_valid = layer_a_stats
            .as_ref()
            .map(|s| s.valid_rule_count)
            .unwrap_or(0);
        let layer_a_malformed = layer_a_stats
            .as_ref()
            .map(|s| s.skipped_malformed_count)
            .unwrap_or(0);
        let layer_a_dups = layer_a_stats
            .as_ref()
            .map(|s| s.audit.duplicate_lines)
            .unwrap_or(0);

        // L18 / Section 2.8: `layer_b_hickory_entries` is read from live runtime `.len()`,
        // while `layer_b_file_planned_entries` / `layer_b_file_planned_unique_hosts` are counted
        // independently from disk (ZERO tautology!).
        let layer_b_runtime_entries = rt
            .dns_server
            .as_ref()
            .map(|s| s.hickory_entries())
            .unwrap_or(0);
        // D8.2 Option 2: 1 exact entry (`H.`) per unique blocked host + parent-walk in guard!
        let layer_b_runtime_unique = layer_b_runtime_entries;
        let layer_b_silent_drops = rt
            .layer_b_file_planned_entries
            .saturating_sub(layer_b_runtime_entries);

        // Independent Layer A check: loaded(valid + malformed + duplicates) == disk non-blank/non-comment lines
        let a_matches = if rt.core_engine.is_some() {
            layer_a_valid > 0
                && rt.layer_a_file_non_comment_lines > 0
                && (layer_a_valid + layer_a_malformed + layer_a_dups)
                    == rt.layer_a_file_non_comment_lines
        } else {
            !rt.lists_missing
        };
        // Independent Layer B check: runtime `.len()` == disk planned entries == runtime unique (1x D8.2 Option 2)
        let b_matches = if rt.dns_server.is_some() {
            layer_b_runtime_entries == rt.layer_b_file_planned_entries
                && layer_b_runtime_unique == rt.layer_b_file_planned_unique_hosts
                && layer_b_runtime_entries == layer_b_runtime_unique
                && layer_b_silent_drops == 0
        } else {
            !rt.lists_missing
        };

        AntiAdsInventory {
            pid: std::process::id(),
            exe_path: current_exe_string(),
            timestamp: utc_now_rfc3339(),
            canonical_lists_dir: canonical_lists_dir(&self.state_root).display().to_string(),
            bench_list_path_flag: self
                .bench_list_dir
                .as_ref()
                .map(|p| p.display().to_string()),
            lists_missing: rt.lists_missing,
            rules_formula: "layer_a_valid_rules + layer_b_unique_hosts".into(),
            layer_a_loaded: rt.core_engine.is_some(),
            layer_a_source_kind: rt.layer_a_source_kind.clone(),
            layer_a_list_path: rt.layer_a_list_path.clone(),
            layer_a_stats,
            layer_a_file_valid_rules: rt.layer_a_file_valid_rules,
            layer_a_file_non_comment_lines: rt.layer_a_file_non_comment_lines,
            layer_b_loaded: rt.dns_server.is_some(),
            layer_b_source_kind: rt.layer_b_source_kind.clone(),
            layer_b_list_path: rt.layer_b_list_path.clone(),
            layer_b_file_planned_unique_hosts: rt.layer_b_file_planned_unique_hosts,
            layer_b_file_planned_entries: rt.layer_b_file_planned_entries,
            layer_b_unique_domains: layer_b_runtime_unique,
            layer_b_hickory_entries: layer_b_runtime_entries,
            layer_b_silent_drops,
            rules_match_inventory: a_matches && b_matches,
            rules_loaded_total: layer_a_valid + layer_b_runtime_unique,
            rules_planned_total: rt.layer_a_file_valid_rules + rt.layer_b_file_planned_unique_hosts,
            tier1_enforceability: rt.tier1_enforceability.clone(),
        }
    }

    /// Enables Layer A + Layer B (strictly on user consent).
    pub async fn enable(
        &self,
        opts: AntiAdsEnableOptions,
        app: Option<&AppHandle>,
    ) -> Result<AntiAdsEnableResult, AntiAdsCmdError> {
        let enable_a = opts.enable_layer_a.unwrap_or(true);
        let enable_b = opts.enable_layer_b.unwrap_or(true);
        let apply_sys_dns = opts.apply_system_dns.unwrap_or(true);
        let allow_uac = opts.allow_uac.unwrap_or(true);
        let enable_local_proxy = opts.enable_local_proxy.unwrap_or(apply_sys_dns);
        let apply_system_proxy = opts.apply_system_proxy.unwrap_or(enable_local_proxy);
        let enable_youtube_mitm = opts.enable_youtube_mitm.unwrap_or(enable_local_proxy);
        let install_youtube_ca = opts.install_youtube_ca.unwrap_or(false);

        let mut rt = self.runtime.lock().await;
        rt.transitioning = true;
        rt.desired_master = true;
        rt.desired_layer_a = enable_a;
        rt.desired_layer_b = enable_b;
        rt.lists_missing = false;
        rt.layer_b_uac_blocked = false;
        rt.layer_b_system_dns_applied = false;
        rt.last_reason_code = None;
        rt.ca_declined = false;
        rt.pipeline_steps.clear();

        // Drop previous instances first so Lỗ 5 footprint delta measures a clean load from OFF -> ON.
        if let Some(prev_watch) = rt.warp_watch_task.take() {
            prev_watch.abort();
        }
        if let Some(prev_proxy) = rt.local_proxy.take() {
            prev_proxy.shutdown().await;
        }
        rt.proxy_system_applied = false;
        rt.proxy_self_test = None;
        rt.tier1_enforceability = None;
        if let Some(prev_srv) = rt.dns_server.take() {
            prev_srv.shutdown().await;
        }
        rt.core_engine = None;
        rt.layer_a_file_valid_rules = 0;
        rt.layer_a_file_non_comment_lines = 0;
        rt.layer_b_file_planned_unique_hosts = 0;
        rt.layer_b_file_planned_entries = 0;
        rt.layer_b_unique_domains = 0;
        rt.layer_b_hickory_entries = 0;
        rt.last_port_53_probe = None;

        let mem_before_enable = get_process_memory_info();

        let cfg = load_or_init_config(&self.state_root).unwrap_or_default();
        let whitelist = cfg.whitelist.clone();
        let bypass_mitm = cfg.bypass_mitm.clone();
        let cache_dir = cache_dir_for(&self.state_root);

        // 1. Layer A: Compile/load CoreEngine with SHA-256 binary cache.
        if enable_a {
            let state_root_clone = self.state_root.clone();
            let bench_dir_a = self.bench_list_dir.clone();
            let override_a = opts.layer_a_list_path.clone();
            let wl_a = whitelist.clone();
            let cache_a = cache_dir.clone();

            let loaded_a = tokio::task::spawn_blocking(move || {
                let (source_kind, list_path_str, filter_text) = resolve_layer_a_list(
                    &state_root_clone,
                    bench_dir_a.as_deref(),
                    override_a.as_deref(),
                )?;
                // Independent disk line count (separate from CoreEngine::compile_with_cache, L18).
                let disk_non_comment = count_layer_a_disk_rule_lines(Path::new(&list_path_str));
                let engine = CoreEngine::compile_with_cache(&filter_text, &wl_a, Some(&cache_a))
                    .map_err(|e| ListLoadError::Other(format!("CoreEngine compile failed: {e}")))?;
                let valid_rules = engine.stats().valid_rule_count;
                Ok::<_, ListLoadError>((
                    Arc::new(engine),
                    source_kind,
                    list_path_str,
                    valid_rules,
                    disk_non_comment,
                ))
            })
            .await
            .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;

            match loaded_a {
                Ok((engine, source_kind, list_path, valid_rules, disk_non_comment)) => {
                    info!(
                        source_kind = %source_kind,
                        list_path = %list_path,
                        valid_rules = valid_rules,
                        disk_non_comment = disk_non_comment,
                        from_cache = engine.stats().from_cache,
                        compile_ms = engine.stats().compile_ms,
                        "antiads: Layer A CoreEngine loaded"
                    );
                    rt.core_engine = Some(engine);
                    rt.layer_a_source_kind = source_kind;
                    rt.layer_a_list_path = list_path;
                    rt.layer_a_file_valid_rules = valid_rules;
                    rt.layer_a_file_non_comment_lines = disk_non_comment;
                }
                Err(ListLoadError::Missing(detail)) => {
                    rt.core_engine = None;
                    rt.lists_missing = true;
                    rt.layer_a_source_kind = "missing".into();
                    rt.layer_a_list_path = String::new();
                    rt.layer_a_file_valid_rules = 0;
                    rt.layer_a_file_non_comment_lines = 0;
                    rt.last_reason_code = Some("LISTS_MISSING".into());
                    rt.last_detail = detail;
                }
                Err(ListLoadError::Other(e)) => {
                    rt.core_engine = None;
                    rt.last_reason_code = Some("LAYER_A_LOAD_FAILED".into());
                    rt.last_detail = e;
                }
            }
        }

        let mem_after_layer_a = get_process_memory_info();
        if let Some(stats_a) = rt.core_engine.as_ref().map(|e| e.stats().clone()) {
            rt.pipeline_steps.push(AntiAdsPipelineStep {
                id: "lists".into(),
                label: "Nạp danh sách lọc Rust (SHA-256)".into(),
                status: "ok".into(),
                detail: format!(
                    "{} quy tắc hợp lệ · {} ms ({})",
                    stats_a.valid_rule_count,
                    stats_a.compile_ms,
                    if stats_a.from_cache { "cache" } else { "compiled" }
                ),
            });
        } else if enable_a {
            let err_detail = rt.last_detail.clone();
            rt.pipeline_steps.push(AntiAdsPipelineStep {
                id: "lists".into(),
                label: "Nạp danh sách lọc Rust (SHA-256)".into(),
                status: "error".into(),
                detail: err_detail,
            });
        }

        // 2. Layer B: Stream pre-generated D8.1 blocklist text directly into BlocklistZoneHandler
        //    WITHOUT allocating any duplicate `DnsBlocklistPolicy.blocked` HashSet (2.2 / D8.2)!
        let mut elevation_res: Option<ElevationResultFile> = None;
        let mut proxy_blocked_domains: std::collections::HashSet<String> =
            std::collections::HashSet::new();

        if enable_b {
            let inv_before = tokio::task::spawn_blocking(inspect_all_adapters)
                .await
                .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;
            let warp_active_now = inv_before.warp_dns_active;

            let mut raw_upstreams: Vec<String> = Vec::new();
            for ad in &inv_before.eligible_adapters {
                raw_upstreams.extend(ad.ipv4_servers.clone());
                raw_upstreams.extend(ad.ipv6_servers.clone());
            }
            let upstreams = sanitize_upstream_ips(&raw_upstreams);

            let state_root_b = self.state_root.clone();
            let bench_dir_b = self.bench_list_dir.clone();
            let override_b = opts.layer_b_list_path.clone();
            let list_loaded = tokio::task::spawn_blocking(move || {
                resolve_layer_b_blocklist_text(
                    &state_root_b,
                    bench_dir_b.as_deref(),
                    override_b.as_deref(),
                )
            })
            .await
            .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;

            match list_loaded {
                Ok(b_info) => {
                    if enable_local_proxy {
                        proxy_blocked_domains = parse_blocked_domains_set(&b_info.blocklist_text);
                    }
                    let bind_port = opts
                        .bind_port_override
                        .unwrap_or(DEFAULT_DNS_PRIMARY_PORT);
                    let start_res = DnsSinkholeServer::start_from_blocklist_text(
                        Ipv4Addr::LOCALHOST,
                        bind_port,
                        None,
                        true,
                        &b_info.blocklist_text,
                        &whitelist,
                        upstreams.clone(),
                        Arc::clone(&self.stats),
                        false,
                    )
                    .await;
                    let source_kind = b_info.source_kind;
                    let list_path = b_info.list_path;
                    let planned_unique = b_info.file_planned_unique_hosts;
                    let planned_entries = b_info.file_planned_entries;
                    let probe_domain = b_info.probe_domain;
                    // Drop raw blocklist_text immediately so RAM measurement reflects steady-state runtime only.
                    drop(b_info.blocklist_text);

                    match start_res {
                        Ok(server) => {
                            // L18 / D8.2 Option 2: entry_count read strictly from runtime `.len()` (1x `H.` + parent-walk)!
                            let hickory_entries = server.hickory_entries();
                            let runtime_unique = hickory_entries;
                            let v6_bound = server.bound_ipv6().is_some();
                            info!(
                                bind_v4 = %server.bound_ipv4(),
                                bind_v6 = ?server.bound_ipv6(),
                                runtime_unique = runtime_unique,
                                hickory_entries = hickory_entries,
                                planned_entries = planned_entries,
                                list_path = %list_path,
                                "antiads: Layer B DNS sinkhole bound"
                            );
                            rt.dns_server = Some(server);
                            rt.layer_b_source_kind = source_kind;
                            rt.layer_b_list_path = list_path;
                            rt.layer_b_file_planned_unique_hosts = planned_unique;
                            rt.layer_b_file_planned_entries = planned_entries;
                            rt.layer_b_unique_domains = runtime_unique;
                            rt.layer_b_hickory_entries = hickory_entries;

                            // P0.7 D7.4 / Section 5: Run live UDP probe against 127.0.0.1:53 (& [::1]:53)
                            if let Some(pd) = probe_domain {
                                let v4_probe = SocketAddr::new(
                                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                                    DEFAULT_DNS_PRIMARY_PORT,
                                );
                                let v6_probe = v6_bound.then(|| {
                                    SocketAddr::new(
                                        IpAddr::V6(Ipv6Addr::LOCALHOST),
                                        DEFAULT_DNS_PRIMARY_PORT,
                                    )
                                });
                                let probe_res = tokio::task::spawn_blocking(move || {
                                    run_port_53_live_probe(&pd, v4_probe, v6_probe)
                                })
                                .await
                                .ok();
                                rt.last_port_53_probe = probe_res;
                            }

                            if !apply_sys_dns {
                                rt.layer_b_system_dns_applied = false;
                                if !rt.lists_missing {
                                    rt.last_reason_code = Some("SYSTEM_DNS_NOT_APPLIED".into());
                                    rt.last_detail =
                                        "Lớp B đã bind 127.0.0.1:53 / [::1]:53 (chưa ghi adapter DNS do apply_system_dns=false)".into();
                                }
                            } else if warp_active_now && enable_local_proxy {
                                // Cloudflare WARP holds Wi-Fi DNS (127.0.2.2) — don't trigger a futile UAC prompt;
                                // Rust Local Filtering Proxy (Step 3) seamlessly filters all browser traffic through WARP!
                                rt.layer_b_system_dns_applied = true;
                                rt.pipeline_steps.push(AntiAdsPipelineStep {
                                    id: "dns".into(),
                                    label: "Kiểm tra DNS máy & Cloudflare WARP".into(),
                                    status: "warn".into(),
                                    detail: format!(
                                        "Phát hiện Cloudflare WARP đang bật — giữ nguyên WARP và chuyển {} tên miền sang Rust Local Proxy để chặn xuyên WARP/DoH",
                                        proxy_blocked_domains.len()
                                    ),
                                });
                            } else if rt.lists_missing {
                                rt.layer_b_system_dns_applied = false;
                            } else if inv_before.eligible_adapters.is_empty() {
                                rt.layer_b_system_dns_applied = false;
                                rt.last_reason_code = Some("NO_GATEWAY_ADAPTER".into());
                                rt.last_detail =
                                    "Không tìm thấy card mạng có default gateway để đặt DNS 127.0.0.1/::1".into();
                            } else {
                                let now = utc_now_rfc3339();
                                let snapshots = inv_before
                                    .eligible_adapters
                                    .iter()
                                    .map(|a| a.to_dns_snapshot(&now))
                                    .collect();
                                let skipped = inv_before.skipped_adapters.clone();
                                let sr = self.state_root.clone();
                                let wal_p = wal_path_for(&self.state_root);

                                let elev = tokio::task::spawn_blocking(move || {
                                    run_dns_elevation_step(
                                        &sr,
                                        ElevationAction::Apply,
                                        &wal_p,
                                        snapshots,
                                        skipped,
                                        allow_uac,
                                        false,
                                    )
                                })
                                .await
                                .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;

                                match elev.status {
                                    ElevationResultStatus::Ok => {
                                        rt.layer_b_system_dns_applied = true;
                                        rt.last_reason_code = None;
                                        rt.last_detail =
                                            "Đã ghi DNS 127.0.0.1 + ::1 và xóa DNS cache Windows"
                                                .into();
                                        let mut next_cfg = cfg.clone();
                                        next_cfg.master_enabled = true;
                                        next_cfg.layers.core = enable_a;
                                        next_cfg.layers.dns = true;
                                        next_cfg.dns.enabled = true;
                                        next_cfg.dns.upstream = upstreams
                                            .iter()
                                            .map(|ip| ip.to_string())
                                            .collect();
                                        let _ = save_config_idempotent(&self.state_root, &next_cfg);
                                    }
                                    ElevationResultStatus::ElevationCancelled => {
                                        // D3: User clicked No (1223) -> degraded mode, NO retry loop!
                                        rt.layer_b_uac_blocked = true;
                                        rt.layer_b_system_dns_applied = false;
                                        rt.last_reason_code = Some("ELEVATION_CANCELLED".into());
                                        rt.last_detail =
                                            "Người dùng bấm No trên hộp thoại UAC (ERROR_CANCELLED 1223) — chạy chế độ Degraded"
                                                .into();
                                        set_antiads_owns_dns(false);
                                    }
                                    ElevationResultStatus::Timeout => {
                                        rt.layer_b_system_dns_applied = false;
                                        rt.last_reason_code = Some("ELEVATION_TIMEOUT".into());
                                        rt.last_detail = elev
                                            .error
                                            .clone()
                                            .unwrap_or_else(|| "Hết thời gian chờ UAC (30s)".into());
                                        set_antiads_owns_dns(false);
                                    }
                                    ElevationResultStatus::Error => {
                                        rt.layer_b_system_dns_applied = false;
                                        rt.last_reason_code = Some("DNS_APPLY_ERROR".into());
                                        rt.last_detail = elev
                                            .error
                                            .clone()
                                            .unwrap_or_else(|| "Lỗi ghi DNS adapter".into());
                                        set_antiads_owns_dns(false);
                                    }
                                }
                                rt.last_elevation = Some(elev.clone());
                                elevation_res = Some(elev);
                            }
                        }
                        Err(e) => {
                            rt.last_reason_code = Some("PORT_53_BIND_FAILED".into());
                            rt.last_detail = format!("Không bind được 127.0.0.1:53: {e}");
                        }
                    }
                }
                Err(ListLoadError::Missing(detail)) => {
                    rt.lists_missing = true;
                    rt.layer_b_source_kind = "missing".into();
                    rt.layer_b_list_path = String::new();
                    rt.layer_b_file_planned_unique_hosts = 0;
                    rt.layer_b_file_planned_entries = 0;
                    rt.layer_b_unique_domains = 0;
                    rt.layer_b_hickory_entries = 0;
                    rt.last_reason_code = Some("LISTS_MISSING".into());
                    rt.last_detail = detail;
                }
                Err(ListLoadError::Other(e)) => {
                    rt.last_reason_code = Some("LAYER_B_LIST_FAILED".into());
                    rt.last_detail = e;
                }
            }
        }

        let mem_after_layer_b = get_process_memory_info();

        // 3. Step 3: Start Rust Local Filtering Proxy (Tier 1 SNI/URL + Tier 2 Selective YouTube HTTPS)
        //    Works through Cloudflare WARP & Browser DoH with ZERO Admin required!
        if enable_local_proxy {
            // If Layer B UDP:53 sinkhole was intentionally skipped (Zero-UAC proxy-first 1-click mode),
            // load the canonical/bundled domain blocklist directly into `proxy_blocked_domains` so
            // Tier 1 still blocks all 97,409 ad domains while saving ~25 MB RAM and avoiding UAC!
            if proxy_blocked_domains.is_empty() {
                let state_root_p = self.state_root.clone();
                let bench_dir_p = self.bench_list_dir.clone();
                let override_p = opts.layer_b_list_path.clone();
                if let Ok(Ok(b_info)) = tokio::task::spawn_blocking(move || {
                    resolve_layer_b_blocklist_text(
                        &state_root_p,
                        bench_dir_p.as_deref(),
                        override_p.as_deref(),
                    )
                })
                .await
                {
                    proxy_blocked_domains = parse_blocked_domains_set(&b_info.blocklist_text);
                    rt.layer_b_source_kind = b_info.source_kind;
                    rt.layer_b_list_path = b_info.list_path;
                    rt.layer_b_file_planned_unique_hosts = b_info.file_planned_unique_hosts;
                    rt.layer_b_file_planned_entries = b_info.file_planned_entries;
                    rt.layer_b_unique_domains = proxy_blocked_domains.len();
                }
            }

            if let Some(engine_arc) = rt.core_engine.clone() {
                // Prepare machine-unique CA & optional 1-time CurrentUser\Root trust prompt
                let sr_ca = self.state_root.clone();
                let ca_prep = tokio::task::spawn_blocking(move || {
                    let ca = load_or_create_machine_ca(&sr_ca)?;
                    let mut trusted = win_ca::is_ca_trusted_in_current_user_root(ca.ca_cert_der());
                    let mut declined = false;
                    if !trusted && install_youtube_ca && enable_youtube_mitm {
                        match install_ca_to_current_user_root(ca.ca_cert_der())? {
                            CaInstallOutcome::Installed | CaInstallOutcome::AlreadyTrusted => {
                                trusted = true;
                            }
                            CaInstallOutcome::UserDeclined => {
                                declined = true;
                            }
                            CaInstallOutcome::UnsupportedPlatform => {}
                        }
                    }
                    Ok::<_, String>((ca, trusted, declined))
                })
                .await
                .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;

                let (ca_opt, yt_mitm_ready) = match ca_prep {
                    Ok((ca, trusted, declined)) => {
                        rt.ca_declined = declined;
                        (Some(ca), trusted && enable_youtube_mitm)
                    }
                    Err(err) => {
                        warn!("antiads: local CA prep failed (falling back to Tier 1 proxy): {err}");
                        (None, false)
                    }
                };

                // Compute exact Tier 1 enforceability audit (L20: never report raw ruleset size 142,329 as active Tier 1 rules!)
                let layer_a_path_for_audit = rt.layer_a_list_path.clone();
                if !layer_a_path_for_audit.is_empty() {
                    let dom_ref = proxy_blocked_domains.clone();
                    if let Ok(Ok(t1_audit)) = tokio::task::spawn_blocking(move || {
                        fs::read_to_string(&layer_a_path_for_audit)
                            .map(|txt| audit_tier1_enforceability(&txt, &dom_ref))
                    })
                    .await
                    {
                        rt.tier1_enforceability = Some(t1_audit);
                    }
                }

                match LocalFilteringProxyServer::start(
                    DEFAULT_LOCAL_PROXY_PORT,
                    engine_arc,
                    Arc::new(proxy_blocked_domains),
                    &whitelist,
                    bypass_mitm,
                    ca_opt,
                    yt_mitm_ready,
                    Arc::clone(&self.stats),
                )
                .await
                {
                    Ok(proxy_srv) => {
                        let bound_addr = proxy_srv.bound_addr();
                        let shared_ref = proxy_srv.shared_state();
                        let yt_on = proxy_srv.is_youtube_mitm_active();

                        if apply_system_proxy {
                            if let Some(prev_sup) = rt.proxy_supervisor_task.take() {
                                prev_sup.abort();
                            }
                            let sr_px = self.state_root.clone();
                            let port = proxy_srv.port();
                            let pid_now = std::process::id();

                            // P0.10 L33 / G5: Ensure independent watchdog is running OUTSIDE app tree
                            // BEFORE touching WinINET! `apply_local_proxy_with_wal` then enforces
                            // L33 (verify watchdog) -> L35 (CONNECT health) -> L34 (WAL fsync) -> L40 (audit log).
                            let sr_wd = sr_px.clone();
                            let apply_outcome = tokio::task::spawn_blocking(move || {
                                let wd_res = ensure_independent_watchdog_started(&sr_wd, pid_now, port);
                                if let Ok(ref ws) = wd_res {
                                    let _ = register_watchdog_boot_restore(&sr_wd);
                                    let _ = deploy_rescue_bat();
                                    let _ = write_app_heartbeat(&sr_wd, pid_now, port);
                                    let apply_res = apply_local_proxy_with_wal(&sr_wd, port, pid_now);
                                    apply_res.map(|st| (st, ws.watchdog_pid))
                                } else {
                                    // Call apply_local_proxy_with_wal anyway so L40 REFUSED_NO_WATCHDOG
                                    // is deterministically written to proxy_audit.log & stderr!
                                    let _ = apply_local_proxy_with_wal(&sr_wd, port, pid_now);
                                    Err(wd_res.unwrap_err())
                                }
                            })
                            .await;

                            match apply_outcome {
                                Ok(Ok((_, wd_pid))) => {
                                    rt.proxy_system_applied = true;
                                    rt.watchdog_pid = Some(wd_pid);
                                    proxy_srv.set_watchdog_alive(true);

                                    // P0.10 L37 (5s heartbeat w/ main-thread responsiveness check for G2)
                                    // + L44 (2s watchdog liveness monitor -> proxy OFF, never 503 if watchdog dies)
                                    let sr_sup = self.state_root.clone();
                                    let shared_sup = Arc::clone(&shared_ref);
                                    let app_opt = app.cloned();
                                    let sup_handle = tokio::spawn(async move {
                                        let mut hb_ticks: u32 = 0;
                                        let mut wd_consecutive_fails: u32 = 0;
                                        loop {
                                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                            hb_ticks += 2;

                                            // L44: Verify independent watchdog is still alive every 2s.
                                            // Require 3 consecutive misses (6s) to eliminate false-positives from
                                            // transient file locks / antivirus scans while still cutting off promptly.
                                            let sr_chk = sr_sup.clone();
                                            let wd_res = tokio::task::spawn_blocking(move || {
                                                verify_independent_watchdog_running(&sr_chk)
                                            })
                                            .await
                                            .unwrap_or_else(|e| Err(format!("join error: {e}")));

                                            match wd_res {
                                                Ok(_) => {
                                                    wd_consecutive_fails = 0;
                                                }
                                                Err(err) => {
                                                    wd_consecutive_fails += 1;
                                                    warn!(
                                                        "P0.10 L44: watchdog liveness check miss ({wd_consecutive_fails}/3): {err}"
                                                    );
                                                    if wd_consecutive_fails >= 3 {
                                                        warn!("P0.10 L44: independent watchdog died (3x consecutive) -> disabling 503 & restoring WinINET OFF");
                                                        shared_sup
                                                            .watchdog_alive
                                                            .store(false, Ordering::SeqCst);
                                                        let sr_rst = sr_sup.clone();
                                                        let reason_detail = format!(
                                                            "independent watchdog died -> proxy OFF (L44: {err})"
                                                        );
                                                        let _ = tokio::task::spawn_blocking(move || {
                                                            restore_proxy_from_wal_with_reason(
                                                                &sr_rst,
                                                                "RESTORE_WATCHDOG_DIED",
                                                                &reason_detail,
                                                            )
                                                        })
                                                        .await;
                                                        if let Some(ref ah) = app_opt {
                                                            let st = ah.state::<AppState>();
                                                            {
                                                                let mut rt_g = st.antiads.runtime.lock().await;
                                                                rt_g.proxy_system_applied = false;
                                                                rt_g.watchdog_pid = None;
                                                                rt_g.desired_master = false;
                                                                rt_g.last_reason_code = Some("WATCHDOG_DIED".into());
                                                                rt_g.last_detail =
                                                                    "Watchdog dừng bất thường — đã tự tắt khiên để bảo vệ mạng.".into();
                                                            }
                                                            let updated = st.antiads.status().await;
                                                            let _ = ah.emit("antiads://status", &updated);
                                                            crate::sync_antiads_tray(ah, &updated);
                                                        }
                                                        break;
                                                    }
                                                }
                                            }

                                            // L37 / G2: Write heartbeat every ~4-5s ONLY if UI/main thread responds!
                                            if hb_ticks >= 4 {
                                                hb_ticks = 0;
                                                let mut main_responsive = true;
                                                if let Some(ref ah) = app_opt {
                                                    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
                                                    if ah.run_on_main_thread(move || { let _ = tx.send(()); }).is_ok() {
                                                        main_responsive = tokio::time::timeout(
                                                            std::time::Duration::from_secs(3),
                                                            rx,
                                                        )
                                                        .await
                                                        .is_ok();
                                                    } else {
                                                        main_responsive = false;
                                                    }
                                                }
                                                if main_responsive {
                                                    let sr_hb = sr_sup.clone();
                                                    let _ = tokio::task::spawn_blocking(move || {
                                                        write_app_heartbeat(&sr_hb, pid_now, port)
                                                    })
                                                    .await;
                                                } else {
                                                    warn!("P0.10 G2: main thread did not respond within 3s -> withholding heartbeat so watchdog restores WinINET");
                                                }
                                            }
                                        }
                                    });
                                    rt.proxy_supervisor_task = Some(sup_handle);
                                }
                                Ok(Err(e)) => {
                                    warn!("antiads: WinINET proxy refused/failed: {e}");
                                    proxy_srv.set_watchdog_alive(false);
                                    rt.proxy_system_applied = false;
                                    rt.watchdog_pid = None;
                                    if e.contains("REFUSED: no watchdog") {
                                        rt.last_reason_code = Some("REFUSED_NO_WATCHDOG".into());
                                        rt.last_detail = "REFUSED: no watchdog".into();
                                    }
                                }
                                Err(e) => {
                                    warn!("antiads: apply WinINET proxy join failed: {e}");
                                    proxy_srv.set_watchdog_alive(false);
                                    rt.proxy_system_applied = false;
                                    rt.watchdog_pid = None;
                                }
                            }
                        }

                        // Step 5: Live loopback self-test verifying real ad blocking & bank bypass!
                        let self_test = run_local_proxy_self_test(bound_addr, &shared_ref).await;
                        let px_applied = rt.proxy_system_applied;
                        let ca_decl = rt.ca_declined;
                        rt.pipeline_steps.push(AntiAdsPipelineStep {
                            id: "proxy".into(),
                            label: "Khởi động Rust Local Filtering Proxy".into(),
                            status: if px_applied && self_test.passed {
                                "ok".into()
                            } else {
                                "warn".into()
                            },
                            detail: format!(
                                "{} · WinINET={} · YouTube HTTPS={} · Self-test={}",
                                bound_addr,
                                if px_applied { "ON" } else { "OFF" },
                                if yt_on {
                                    "ON"
                                } else if ca_decl {
                                    "Đã từ chối CA"
                                } else {
                                    "Chờ xác nhận CA"
                                },
                                if self_test.passed { "PASS" } else { "FAIL" }
                            ),
                        });
                        rt.proxy_self_test = Some(self_test);
                        rt.local_proxy = Some(proxy_srv);
                    }
                    Err(e) => {
                        warn!("antiads: failed to start Rust Local Filtering Proxy: {e}");
                        rt.pipeline_steps.push(AntiAdsPipelineStep {
                            id: "proxy".into(),
                            label: "Khởi động Rust Local Filtering Proxy".into(),
                            status: "error".into(),
                            detail: e.to_string(),
                        });
                    }
                }
            }
        }

        // 4. Step 4: Auto-sync Native Messaging & Store External Extension Registry (Zero Developer Mode!)
        let sr_ext = self.state_root.clone();
        if let Ok(sync_res) =
            tokio::task::spawn_blocking(move || sync_browsers_and_store_registry(&sr_ext)).await
        {
            rt.pipeline_steps.push(AntiAdsPipelineStep {
                id: "extension_store".into(),
                label: "Đồng bộ trình duyệt & Store Registry (không Dev Mode)".into(),
                status: if !sync_res.registered_browsers.is_empty()
                    || !sync_res.native_hosts_synced.is_empty()
                {
                    "ok".into()
                } else {
                    "skipped".into()
                },
                detail: sync_res.detail.clone(),
            });
            rt.store_registry_sync = sync_res;
        }

        let footprint = build_footprint_breakdown(
            &self.startup_memory,
            &mem_before_enable,
            &mem_after_layer_a,
            &mem_after_layer_b,
            rt.core_engine.as_ref().map(|e| e.stats()),
            rt.layer_b_unique_domains,
            rt.layer_b_hickory_entries,
        );
        rt.footprint_breakdown = Some(footprint.clone());

        rt.transitioning = false;

        let (mut inv_after, port53_after, doh_after) = tokio::task::spawn_blocking(|| {
            (
                inspect_all_adapters(),
                inspect_port_53_listeners(),
                inspect_doh_bypass_risks(),
            )
        })
        .await
        .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;
        let wal = match read_any_wal(&wal_path_for(&self.state_root)) {
            Ok(w) => w,
            Err(e) => {
                warn!("antiads: read_any_wal failed during enable status check: {e}");
                None
            }
        };
        // Give Windows NDIS/DNS client a single 250ms settle pass if netsh apply just succeeded
        // before declaring ExternalOverride (never fakes ON if adapter truly remains non-loopback).
        if rt.layer_b_system_dns_applied
            && !inv_after.eligible_adapters.is_empty()
            && !inv_after.eligible_adapters.iter().all(|a| a.is_loopback_dns)
        {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            if let Ok(rechecked) = tokio::task::spawn_blocking(inspect_all_adapters).await {
                inv_after = rechecked;
            }
        }
        let status = self.build_status_locked(&rt, &inv_after, wal.as_ref(), &port53_after, &doh_after);
        let inventory = self.build_inventory_locked(&rt);

        if let Some(handle) = app {
            let _ = handle.emit("antiads://status", &status);
            crate::sync_antiads_tray(handle, &status);

            // P0.8 Item 5.2: Live WARP on/off monitor — emits updated status whenever WARP flips!
            let app_clone = handle.clone();
            let initial_warp = status.warp_detected;
            let watch_handle = tokio::spawn(async move {
                let mut last_warp = initial_warp;
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(3));
                ticker.tick().await;
                loop {
                    ticker.tick().await;
                    let cur_warp = tokio::task::spawn_blocking(|| {
                        let inv = inspect_all_adapters();
                        inv.warp_dns_active
                    })
                    .await
                    .unwrap_or(last_warp);
                    if cur_warp != last_warp {
                        last_warp = cur_warp;
                        if let Some(st_state) = app_clone.try_state::<AppState>() {
                            let fresh = st_state.antiads.status().await;
                            let _ = app_clone.emit("antiads://status", &fresh);
                            crate::sync_antiads_tray(&app_clone, &fresh);
                        }
                    }
                }
            });
            rt.warp_watch_task = Some(watch_handle);
        }

        Ok(AntiAdsEnableResult {
            status,
            elevation: elevation_res,
            inventory,
            footprint_breakdown: Some(footprint),
        })
    }

    /// Disables Layer A + Layer B, restores original DNS from WAL, deletes WAL, and releases DNS ownership (D1).
    pub async fn disable(
        &self,
        opts: AntiAdsDisableOptions,
        app: Option<&AppHandle>,
    ) -> Result<AntiAdsDisableResult, AntiAdsCmdError> {
        let allow_uac = opts.allow_uac.unwrap_or(true);
        let mut rt = self.runtime.lock().await;
        rt.transitioning = true;

        // P0.10: Abort supervisor & restore WinINET System Proxy FIRST (before stopping local proxy!)
        if let Some(prev_sup) = rt.proxy_supervisor_task.take() {
            prev_sup.abort();
        }
        if let Some(prev_watch) = rt.warp_watch_task.take() {
            prev_watch.abort();
        }
        let sr_px = self.state_root.clone();
        let _ = tokio::task::spawn_blocking(move || {
            restore_proxy_from_wal_with_reason(&sr_px, "DISABLE_PROXY", "antiads_disable clean stop")
        })
        .await;
        if let Some(proxy_srv) = rt.local_proxy.take() {
            proxy_srv.set_watchdog_alive(false);
            proxy_srv.shutdown().await;
        }
        rt.proxy_system_applied = false;
        rt.watchdog_pid = None;
        rt.proxy_self_test = None;
        rt.tier1_enforceability = None;
        rt.pipeline_steps.clear();

        if let Some(srv) = rt.dns_server.take() {
            srv.shutdown().await;
        }
        rt.core_engine = None;
        rt.lists_missing = false;
        rt.layer_a_source_kind = "unloaded".into();
        rt.layer_a_file_valid_rules = 0;
        rt.layer_a_file_non_comment_lines = 0;
        rt.layer_b_source_kind = "unloaded".into();
        rt.layer_b_file_planned_unique_hosts = 0;
        rt.layer_b_file_planned_entries = 0;
        rt.layer_b_unique_domains = 0;
        rt.layer_b_hickory_entries = 0;
        rt.last_port_53_probe = None;
        rt.desired_master = false;
        rt.desired_layer_a = false;
        rt.desired_layer_b = false;
        rt.layer_b_uac_blocked = false;
        rt.layer_b_system_dns_applied = false;

        let wal_path = wal_path_for(&self.state_root);
        let mut elevation_res = None;

        if let Ok(Some(wal)) = read_any_wal(&wal_path) {
            let sr = self.state_root.clone();
            let wp = wal_path.clone();
            let adapters = wal.adapters.clone();
            let skipped = wal.skipped_adapters.clone();

            let elev = tokio::task::spawn_blocking(move || {
                run_dns_elevation_step(
                    &sr,
                    ElevationAction::Restore,
                    &wp,
                    adapters,
                    skipped,
                    allow_uac,
                    true,
                )
            })
            .await
            .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;

            if elev.ok {
                set_antiads_owns_dns(false);
                rt.last_reason_code = None;
                rt.last_detail =
                    "Đã tắt Anti-Ads, khôi phục DNS gốc từ WAL và xóa WAL".into();
            } else {
                rt.last_reason_code = Some(match elev.status {
                    ElevationResultStatus::ElevationCancelled => "RESTORE_ELEVATION_CANCELLED",
                    ElevationResultStatus::Timeout => "RESTORE_TIMEOUT",
                    _ => "RESTORE_FAILED",
                }.into());
                rt.last_detail = elev
                    .error
                    .clone()
                    .unwrap_or_else(|| "Không thể khôi phục DNS gốc".into());
            }
            rt.last_elevation = Some(elev.clone());
            elevation_res = Some(elev);
        } else {
            set_antiads_owns_dns(false);
            rt.last_reason_code = None;
            rt.last_detail = "Anti-Ads đã tắt (DNS ở trạng thái hệ thống ban đầu)".into();
        }

        if let Ok(mut cfg) = load_or_init_config(&self.state_root) {
            cfg.master_enabled = false;
            cfg.layers.dns = false;
            cfg.dns.enabled = false;
            let _ = save_config_idempotent(&self.state_root, &cfg);
        }

        rt.transitioning = false;

        let (inv_after, port53_after, doh_after) = tokio::task::spawn_blocking(|| {
            (
                inspect_all_adapters(),
                inspect_port_53_listeners(),
                inspect_doh_bypass_risks(),
            )
        })
        .await
        .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;
        let wal_after = read_any_wal(&wal_path).ok().flatten();
        let status = self.build_status_locked(&rt, &inv_after, wal_after.as_ref(), &port53_after, &doh_after);

        if let Some(handle) = app {
            let _ = handle.emit("antiads://status", &status);
            crate::sync_antiads_tray(handle, &status);
        }

        Ok(AntiAdsDisableResult {
            status,
            elevation: elevation_res,
        })
    }

    /// Manual recovery trigger (for `asInvoker` users when startup recovery reported `RECOVERY_NEEDS_UAC`).
    pub async fn recover_dns_now(
        &self,
        allow_uac: bool,
        app: Option<&AppHandle>,
    ) -> Result<StartupRecoveryInfo, AntiAdsCmdError> {
        let wal_path = wal_path_for(&self.state_root);
        let wal_opt = read_any_wal(&wal_path)
            .map_err(|e| AntiAdsCmdError::new("WAL_READ_ERROR", e))?;
        let Some(wal) = wal_opt else {
            return Ok(StartupRecoveryInfo {
                wal_found: false,
                wal_path: wal_path.display().to_string(),
                wal_pid: 0,
                recovered: false,
                wal_deleted: false,
                needs_uac: false,
                auto_uac_attempted: false,
                blocking_modal: false,
                reason_code: None,
                adapters: Vec::new(),
                detail: "Không có WAL treo cần khôi phục".into(),
                pid: std::process::id(),
                exe_path: current_exe_string(),
                timestamp: utc_now_rfc3339(),
            });
        };

        let sr = self.state_root.clone();
        let wp = wal_path.clone();
        let adapters = wal.adapters.clone();
        let skipped = wal.skipped_adapters.clone();
        let elev = tokio::task::spawn_blocking(move || {
            run_dns_elevation_step(
                &sr,
                ElevationAction::Recover,
                &wp,
                adapters,
                skipped,
                allow_uac,
                true,
            )
        })
        .await
        .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?;

        let wal_deleted = !wal_path.is_file();
        let info = StartupRecoveryInfo {
            wal_found: true,
            wal_path: wal_path.display().to_string(),
            wal_pid: wal.pid,
            recovered: elev.ok,
            wal_deleted,
            needs_uac: elev.status == ElevationResultStatus::ElevationCancelled,
            auto_uac_attempted: false,
            blocking_modal: !elev.ok
                && matches!(
                    elev.status,
                    ElevationResultStatus::ElevationCancelled | ElevationResultStatus::Timeout
                ),
            reason_code: if elev.ok {
                None
            } else if matches!(
                elev.status,
                ElevationResultStatus::ElevationCancelled | ElevationResultStatus::Timeout
            ) {
                Some("RECOVERY_AUTO_ELEVATION_CANCELLED".into())
            } else {
                Some("RECOVERY_FAILED".into())
            },
            adapters: elev.adapters.clone(),
            detail: if elev.ok {
                "Đã khôi phục DNS gốc từ WAL và xóa WAL thành công".into()
            } else {
                elev.error
                    .clone()
                    .unwrap_or_else(|| "Khôi phục DNS thất bại".into())
            },
            pid: std::process::id(),
            exe_path: current_exe_string(),
            timestamp: utc_now_rfc3339(),
        };

        {
            let mut rt = self.runtime.lock().await;
            rt.startup_recovery = Some(info.clone());
            rt.last_elevation = Some(elev);
            if info.recovered {
                set_antiads_owns_dns(false);
                rt.last_reason_code = None;
                rt.last_detail = info.detail.clone();
            }
        }
        if let Ok(mut guard) = self.startup_recovery_sync.lock() {
            *guard = Some(info.clone());
        }
        if let Some(handle) = app {
            let _ = handle.emit("antiads://recovered", &info);
            let updated_status = self.status().await;
            let _ = handle.emit("antiads://status", &updated_status);
            crate::sync_antiads_tray(handle, &updated_status);
        }

        Ok(info)
    }

    /// Synchronous safety helper called on Tray Quit / app exit to ensure WinINET proxy is NEVER left stuck.
    pub fn emergency_restore_proxy_sync(&self) {
        let _ = restore_proxy_from_wal_with_reason(
            &self.state_root,
            "DISABLE_APP_EXIT",
            "emergency_restore_proxy_sync on app exit",
        );
    }

    /// Zero-admin 1-click emergency network rescue invoked from the UI:
    /// immediately restores WinINET proxy settings from WAL / clears DriveShift proxy,
    /// shuts down local proxy cleanly, refreshes `InternetSetOptionW`, and deploys `rescue.bat`.
    pub async fn emergency_rescue_now(
        &self,
        app: Option<&AppHandle>,
    ) -> Result<AntiAdsStatus, AntiAdsCmdError> {
        {
            let mut rt = self.runtime.lock().await;
            if let Some(prev_sup) = rt.proxy_supervisor_task.take() {
                prev_sup.abort();
            }
            if let Some(prev_watch) = rt.warp_watch_task.take() {
                prev_watch.abort();
            }
            let sr = self.state_root.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = restore_proxy_from_wal_with_reason(
                    &sr,
                    "RESTORE_MANUAL_RESCUE",
                    "user clicked 1-click emergency network rescue",
                );
                let _ = deploy_rescue_bat();
            })
            .await;
            if let Some(proxy_srv) = rt.local_proxy.take() {
                proxy_srv.set_watchdog_alive(false);
                proxy_srv.shutdown().await;
            }
            rt.proxy_system_applied = false;
            rt.proxy_self_test = None;
            rt.watchdog_pid = None;
            rt.desired_master = false;
            rt.last_reason_code = None;
            rt.last_detail = "Đã khôi phục cài đặt mạng Windows gốc thành công (0 Admin).".into();
        }
        let updated = self.status().await;
        if let Some(handle) = app {
            let _ = handle.emit("antiads://status", &updated);
            crate::sync_antiads_tray(handle, &updated);
        }
        Ok(updated)
    }

    /// Reads canonical filter list metadata (SHA-256, rule counts, last updated timestamp).
    pub async fn get_lists_meta(&self) -> Option<FilterListsMeta> {
        let lists_dir = canonical_lists_dir(&self.state_root);
        tokio::task::spawn_blocking(move || read_lists_meta(&lists_dir))
            .await
            .ok()
            .flatten()
    }

    /// Downloads latest official filter lists over HTTPS (EasyList + EasyPrivacy + uAssets + ABPVN),
    /// dry-run validates with CoreEngine + Layer B generator, atomically swaps files with `.bak`
    /// rollback safety, and hot-reloads the live filter engine if the shield is currently ON.
    pub async fn update_lists_now(
        &self,
        app: Option<&AppHandle>,
    ) -> Result<FilterListsUpdateResult, AntiAdsCmdError> {
        let lists_dir = canonical_lists_dir(&self.state_root);
        let res = update_filter_lists_online(&lists_dir)
            .await
            .map_err(|e| AntiAdsCmdError::new("LIST_UPDATE_FAILED", e.to_string()))?;

        // If protection is currently active and lists actually changed, hot-reload live proxy in place!
        if res.changed {
            let was_active = {
                let rt = self.runtime.lock().await;
                rt.desired_master && rt.proxy_system_applied
            };
            if was_active {
                let _ = self
                    .enable(
                        AntiAdsEnableOptions {
                            enable_layer_a: Some(true),
                            enable_layer_b: Some(false),
                            apply_system_dns: Some(false),
                            allow_uac: Some(false),
                            enable_local_proxy: Some(true),
                            apply_system_proxy: Some(true),
                            enable_youtube_mitm: Some(true),
                            install_youtube_ca: Some(false),
                            ..Default::default()
                        },
                        app,
                    )
                    .await;
            }
        }
        Ok(res)
    }

    /// Launches YouTube, Spotify Web (`open.spotify.com`), or SoundCloud in a clean standalone
    /// browser app window (`--app=<url>`, no address bar, using the user's logged-in browser profile)
    /// and optionally creates a Desktop `.lnk` shortcut.
    pub fn launch_clean_media_app(
        &self,
        platform: &str,
        launch: bool,
        create_shortcut: bool,
    ) -> Result<CleanMediaLaunchResult, AntiAdsCmdError> {
        let (norm_id, display_name, url, lnk_name) = match platform.trim().to_ascii_lowercase().as_str() {
            "spotify" => (
                "spotify",
                "Spotify",
                "https://open.spotify.com",
                "Spotify (Ad-Free - DriveShift).lnk",
            ),
            "soundcloud" => (
                "soundcloud",
                "SoundCloud",
                "https://soundcloud.com",
                "SoundCloud (Ad-Free - DriveShift).lnk",
            ),
            "youtube" => (
                "youtube",
                "YouTube",
                "https://www.youtube.com",
                "YouTube (Ad-Free - DriveShift).lnk",
            ),
            other => {
                return Err(AntiAdsCmdError::new(
                    "INVALID_PLATFORM",
                    format!("Nền tảng không hỗ trợ: `{other}` (chỉ hỗ trợ youtube, spotify, soundcloud)"),
                ));
            }
        };

        let (browser_name, browser_exe) = find_installed_chromium_browser().ok_or_else(|| {
            AntiAdsCmdError::new(
                "BROWSER_NOT_FOUND",
                "Không tìm thấy Chrome, Edge, Brave hoặc Cốc Cốc trên máy.",
            )
        })?;

        let mut shortcut_path_out: Option<String> = None;
        if create_shortcut {
            let p = create_desktop_app_shortcut(&browser_exe, url, lnk_name, display_name)
                .map_err(|e| AntiAdsCmdError::new("SHORTCUT_FAILED", e))?;
            shortcut_path_out = Some(p.display().to_string());
        }

        let mut launched = false;
        if launch {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
                std::process::Command::new(&browser_exe)
                    .arg(format!("--app={url}"))
                    .creation_flags(CREATE_NEW_PROCESS_GROUP)
                    .spawn()
                    .map_err(|e| {
                        AntiAdsCmdError::new(
                            "LAUNCH_FAILED",
                            format!("Không thể mở {display_name} qua {browser_name}: {e}"),
                        )
                    })?;
                launched = true;
            }
            #[cfg(not(windows))]
            {
                let _ = (&browser_exe, url);
            }
        }

        let detail = match (launched, &shortcut_path_out) {
            (true, Some(_)) => format!("Đã mở {display_name} sạch QC qua {browser_name} & ghim lối tắt ra Desktop."),
            (true, None) => format!("Đã mở cửa sổ {display_name} sạch QC qua {browser_name}."),
            (false, Some(_)) => format!("Đã ghim lối tắt \"{lnk_name}\" ra Desktop."),
            (false, None) => format!("Sẵn sàng mở {display_name} qua {browser_name}."),
        };

        Ok(CleanMediaLaunchResult {
            platform: norm_id.into(),
            url: url.into(),
            browser_name,
            browser_exe: browser_exe.display().to_string(),
            launched,
            shortcut_path: shortcut_path_out,
            detail,
        })
    }

    /// Installs DriveShift's machine-unique Local YouTube CA into `CurrentUser\Root` (1-time Windows prompt, NO Admin)
    /// and dynamically activates Tier 2 Selective YouTube HTTPS pruning on the running proxy without restarting it!
    pub async fn install_youtube_ca_now(
        &self,
        app: Option<&AppHandle>,
    ) -> Result<AntiAdsStatus, AntiAdsCmdError> {
        let sr = self.state_root.clone();
        let (ca, outcome) = tokio::task::spawn_blocking(move || {
            let ca = load_or_create_machine_ca(&sr)?;
            let outcome = install_ca_to_current_user_root(ca.ca_cert_der())?;
            Ok::<_, String>((ca, outcome))
        })
        .await
        .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?
        .map_err(|e| AntiAdsCmdError::new("CA_INSTALL_ERROR", e))?;

        {
            let mut rt = self.runtime.lock().await;
            match outcome {
                CaInstallOutcome::Installed | CaInstallOutcome::AlreadyTrusted => {
                    rt.ca_declined = false;
                    if let Some(ref proxy) = rt.local_proxy {
                        proxy.set_youtube_mitm(Some(ca), true);
                        let st =
                            run_local_proxy_self_test(proxy.bound_addr(), &proxy.shared_state())
                                .await;
                        rt.proxy_self_test = Some(st);
                    }
                }
                CaInstallOutcome::UserDeclined => {
                    rt.ca_declined = true;
                }
                CaInstallOutcome::UnsupportedPlatform => {}
            }
        }

        let updated = self.status().await;
        if let Some(handle) = app {
            let _ = handle.emit("antiads://status", &updated);
            crate::sync_antiads_tray(handle, &updated);
        }
        Ok(updated)
    }


    /// Disables Tier 2 Selective YouTube HTTPS pruning and deletes DriveShift's CA from `CurrentUser\Root`.
    pub async fn remove_youtube_ca_now(
        &self,
        app: Option<&AppHandle>,
    ) -> Result<AntiAdsStatus, AntiAdsCmdError> {
        {
            let mut rt = self.runtime.lock().await;
            if let Some(ref proxy) = rt.local_proxy {
                proxy.set_youtube_mitm(None, false);
            }
            rt.ca_declined = false;
        }
        let sr = self.state_root.clone();
        tokio::task::spawn_blocking(move || {
            remove_driveshift_ca_from_current_user_root(&sr, false)
        })
        .await
        .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?
        .map_err(|e| AntiAdsCmdError::new("CA_REMOVE_ERROR", e))?;

        let updated = self.status().await;
        if let Some(handle) = app {
            let _ = handle.emit("antiads://status", &updated);
            crate::sync_antiads_tray(handle, &updated);
        }
        Ok(updated)
    }


    /// Runs a live loopback self-test against the active Rust Local Filtering Proxy on demand.
    pub async fn run_proxy_self_test_now(&self) -> Result<LocalProxySelfTestResult, AntiAdsCmdError> {
        let mut rt = self.runtime.lock().await;
        let Some(ref proxy) = rt.local_proxy else {
            return Err(AntiAdsCmdError::new(
                "PROXY_NOT_RUNNING",
                "Rust Local Filtering Proxy đang tắt — hãy trượt bật khiên trước.",
            ));
        };
        let res = run_local_proxy_self_test(proxy.bound_addr(), &proxy.shared_state()).await;
        rt.proxy_self_test = Some(res.clone());
        Ok(res)
    }

    /// Saves optional Chrome Web Store / Edge Add-ons Store IDs and syncs HKCU External Extension
    /// `update_url` + Native Messaging keys across Chrome, Edge, Brave, and Cốc Cốc (ZERO Dev Mode).
    pub async fn sync_store_extension_now(
        &self,
        chrome_store_id: Option<String>,
        edge_store_id: Option<String>,
        app: Option<&AppHandle>,
    ) -> Result<AntiAdsStatus, AntiAdsCmdError> {
        let sr = self.state_root.clone();
        let sync_res = tokio::task::spawn_blocking(move || {
            if chrome_store_id.is_some() || edge_store_id.is_some() {
                let mut cur = ext_store::load_store_ids(&sr);
                if let Some(cid) = chrome_store_id {
                    if !cid.trim().is_empty() && !nm_host::is_valid_chromium_extension_id(&cid) {
                        return Err(format!("Chrome Store ID không hợp lệ: {cid}"));
                    }
                    cur.chrome_web_store_id = if cid.trim().is_empty() {
                        None
                    } else {
                        Some(cid.trim().to_string())
                    };
                }
                if let Some(eid) = edge_store_id {
                    if !eid.trim().is_empty() && !nm_host::is_valid_chromium_extension_id(&eid) {
                        return Err(format!("Edge Add-ons Store ID không hợp lệ: {eid}"));
                    }
                    cur.edge_addons_id = if eid.trim().is_empty() {
                        None
                    } else {
                        Some(eid.trim().to_string())
                    };
                }
                dns_control::write_json_atomic(&ext_store::store_ids_path(&sr), &cur)?;
            }
            Ok::<_, String>(sync_browsers_and_store_registry(&sr))
        })
        .await
        .map_err(|e| AntiAdsCmdError::new("JOIN_ERROR", e.to_string()))?
        .map_err(|e| AntiAdsCmdError::new("STORE_SYNC_ERROR", e))?;

        {
            let mut rt = self.runtime.lock().await;
            rt.store_registry_sync = sync_res;
        }
        let updated = self.status().await;
        if let Some(handle) = app {
            let _ = handle.emit("antiads://status", &updated);
            crate::sync_antiads_tray(handle, &updated);
        }
        Ok(updated)
    }


    /// Full diagnostics snapshot (`antiads_diag`).
    pub async fn diag(&self) -> AntiAdsDiag {
        let (network, port_53_all_listeners) = tokio::task::spawn_blocking(|| {
            (inspect_all_adapters(), inspect_port_53_listeners())
        })
        .await
        .unwrap_or_else(|_| {
            (
                NetworkInventorySnapshot {
                    all_adapters: Vec::new(),
                    eligible_adapters: Vec::new(),
                    skipped_adapters: Vec::new(),
                    warp_service_running: false,
                    warp_dns_active: false,
                },
                Vec::new(),
            )
        });
        let doh_bypass = tokio::task::spawn_blocking(inspect_doh_bypass_risks)
            .await
            .unwrap_or_else(|_| DohBypassReport {
                bypass_detected: false,
                warning_vi: None,
                probes: Vec::new(),
            });
        let wal_path = wal_path_for(&self.state_root);
        let wal_exists = wal_path.is_file();
        let wal_snapshot = read_any_wal(&wal_path).ok().flatten();
        let memory = get_process_memory_info();
        let dns_stats = self.stats.snapshot();

        let rt = self.runtime.lock().await;
        let status = self.build_status_locked(
            &rt,
            &network,
            wal_snapshot.as_ref(),
            &port_53_all_listeners,
            &doh_bypass,
        );
        let inventory = self.build_inventory_locked(&rt);

        AntiAdsDiag {
            status,
            inventory,
            memory,
            footprint_breakdown: rt.footprint_breakdown.clone(),
            port_53_all_listeners,
            network,
            wal_path: wal_path.display().to_string(),
            wal_exists,
            wal_snapshot,
            last_elevation: rt.last_elevation.clone(),
            doh_bypass,
            dns_stats,
            startup_recovery: rt.startup_recovery.clone(),
        }
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn bytes_delta_mb(after: u64, before: u64) -> f64 {
    round2((after as f64 - before as f64) / (1024.0 * 1024.0))
}

/// P0.6 Lỗ 5 (6.1 / 6.2): Builds the exact 3-part footprint attribution measured inside live `driveshift-app.exe`.
fn build_footprint_breakdown(
    startup_before_ipc_and_ui: &ProcessMemoryInfo,
    app_base_and_ipc_before_enable: &ProcessMemoryInfo,
    after_layer_a: &ProcessMemoryInfo,
    after_layer_b: &ProcessMemoryInfo,
    layer_a_stats: Option<&CoreEngineStats>,
    layer_b_unique_domains: usize,
    layer_b_hickory_entries: usize,
) -> FootprintBreakdown {
    let ipc_ws = bytes_delta_mb(
        app_base_and_ipc_before_enable.working_set_bytes,
        startup_before_ipc_and_ui.working_set_bytes,
    );
    let ipc_priv = bytes_delta_mb(
        app_base_and_ipc_before_enable.private_bytes,
        startup_before_ipc_and_ui.private_bytes,
    );
    let a_ws = bytes_delta_mb(
        after_layer_a.working_set_bytes,
        app_base_and_ipc_before_enable.working_set_bytes,
    );
    let a_priv = bytes_delta_mb(
        after_layer_a.private_bytes,
        app_base_and_ipc_before_enable.private_bytes,
    );
    let a_peak = bytes_delta_mb(
        after_layer_a.peak_working_set_bytes,
        app_base_and_ipc_before_enable.peak_working_set_bytes,
    );
    let b_ws = bytes_delta_mb(
        after_layer_b.working_set_bytes,
        after_layer_a.working_set_bytes,
    );
    let b_priv = bytes_delta_mb(
        after_layer_b.private_bytes,
        after_layer_a.private_bytes,
    );
    let b_peak = bytes_delta_mb(
        after_layer_b.peak_working_set_bytes,
        after_layer_a.peak_working_set_bytes,
    );
    let total_ws = bytes_delta_mb(
        after_layer_b.working_set_bytes,
        app_base_and_ipc_before_enable.working_set_bytes,
    );
    let total_priv = bytes_delta_mb(
        after_layer_b.private_bytes,
        app_base_and_ipc_before_enable.private_bytes,
    );
    let total_peak = bytes_delta_mb(
        after_layer_b.peak_working_set_bytes,
        app_base_and_ipc_before_enable.peak_working_set_bytes,
    );

    let layer_b_exceeds_15mb_budget = b_ws > 15.0 || b_priv > 15.0;
    let layer_b_reduction_proposals = if layer_b_exceeds_15mb_budget {
        vec![
            "P1 (Giảm ~65-75% RAM Lớp B): Bỏ trùng lặp 2 bản sao danh sách domain trong RAM (hiện vừa giữ Arc<DnsBlocklistPolicy> HashSet<String> vừa nạp 2x LowerName vào hickory BlocklistZoneHandler). Thay bằng 1 bộ lookup gọn (compact arena/FST/radix-trie trên nhãn đảo ngược hoặc sorted packed byte buffer + binary search) chia sẻ trực tiếp trong RequestHandler.".into(),
            "P2 (Giảm ~50% số entry hickory): Không nhân đôi từng domain thành 2 đối tượng hickory::Name (`domain.` và `*.domain.`); chỉ lưu 1 khóa domain chuẩn hóa và kiểm tra chuỗi hậu tố cha (parent-domain walk) ngay lúc query (tối đa 4-6 lần tra bảng cho mỗi QNAME).".into(),
            "P3 (B7 — Giảm số domain nạp): Chuyển nguồn Lớp B sang DNS-specific blocklist gọn hơn (ví dụ Hagezi Light / OISD Small ~25k-40k pure-ad domains) thay vì ép toàn bộ EasyList+EasyPrivacy URL/tracker list (~84k-97k domains) xuống DNS.".into(),
        ]
    } else {
        Vec::new()
    };

    FootprintBreakdown {
        startup_before_ipc_and_ui: startup_before_ipc_and_ui.clone(),
        app_base_and_ipc_before_enable: app_base_and_ipc_before_enable.clone(),
        after_layer_a: after_layer_a.clone(),
        after_layer_b: after_layer_b.clone(),
        ipc_and_app_runtime_ws_delta_mb: ipc_ws,
        ipc_and_app_runtime_private_delta_mb: ipc_priv,
        layer_a_ws_delta_mb: a_ws,
        layer_a_private_delta_mb: a_priv,
        layer_a_peak_delta_mb: a_peak,
        layer_a_from_cache: layer_a_stats.map(|s| s.from_cache).unwrap_or(false),
        layer_a_cache_bytes: layer_a_stats.map(|s| s.cache_bytes).unwrap_or(0),
        layer_b_ws_delta_mb: b_ws,
        layer_b_private_delta_mb: b_priv,
        layer_b_peak_delta_mb: b_peak,
        layer_b_unique_domains,
        layer_b_hickory_entries,
        total_enable_ws_delta_mb: total_ws,
        total_enable_private_delta_mb: total_priv,
        total_enable_peak_delta_mb: total_peak,
        layer_b_exceeds_15mb_budget,
        layer_b_reduction_proposals,
    }
}

/// D2(c) / G4 / D6.1 Startup Crash-Recovery Hook:
/// Runs synchronously inside `AppState::init()` BEFORE any UI window renders status!
/// - Try non-elevated restore first.
/// - If `ERROR_ACCESS_DENIED` (`needs_admin`) AND `cfg.master_enabled == true`:
///   launches `ShellExecuteExW("runas")` AT MOST ONCE per launch (guarded by `STARTUP_AUTO_UAC_ATTEMPTED`).
///   - On `No` (`ERROR_CANCELLED 1223`) or `Timeout` -> returns `DEGRADED` +
///     `reason_code = "RECOVERY_AUTO_ELEVATION_CANCELLED"` + `blocking_modal = true` (NEVER loops!).
/// - If `cfg.master_enabled == false`: FORBIDDEN to launch UAC at startup (D6.1).
/// - Strictly preserves L13: NEVER auto-enables Layer B on startup.
pub fn recover_pending_dns_on_startup(state_root: &Path) -> Option<StartupRecoveryInfo> {
    recover_pending_dns_on_startup_with_hooks(
        state_root,
        &STARTUP_AUTO_UAC_ATTEMPTED,
        restore_single_snapshot,
        run_dns_elevation_step,
    )
}

fn recover_pending_dns_on_startup_with_hooks<FRestore, FUac>(
    state_root: &Path,
    auto_uac_guard: &AtomicBool,
    restore_fn: FRestore,
    uac_fn: FUac,
) -> Option<StartupRecoveryInfo>
where
    FRestore: Fn(&drive_core::antiads::config::DnsAdapterSnapshot) -> Result<usize, (bool, String)>,
    FUac: Fn(
        &Path,
        ElevationAction,
        &Path,
        Vec<drive_core::antiads::config::DnsAdapterSnapshot>,
        Vec<SkippedAdapterLog>,
        bool,
        bool,
    ) -> ElevationResultFile,
{
    let wal_path = wal_path_for(state_root);
    if !wal_path.is_file() {
        return None;
    }

    let wal = match read_any_wal(&wal_path) {
        Ok(Some(w)) => w,
        Ok(None) => return None,
        Err(e) => {
            warn!("antiads startup recovery: corrupt WAL {}: {e}", wal_path.display());
            return Some(StartupRecoveryInfo {
                wal_found: true,
                wal_path: wal_path.display().to_string(),
                wal_pid: 0,
                recovered: false,
                wal_deleted: false,
                needs_uac: false,
                auto_uac_attempted: false,
                blocking_modal: false,
                reason_code: Some("WAL_CORRUPT".into()),
                adapters: Vec::new(),
                detail: format!("WAL bị lỗi định dạng JSON: {e}"),
                pid: std::process::id(),
                exe_path: current_exe_string(),
                timestamp: utc_now_rfc3339(),
            });
        }
    };

    // If another live DriveShift instance owns the WAL, do not interfere.
    if wal.pid != 0 && wal.pid != std::process::id() && is_pid_alive(wal.pid) {
        return None;
    }

    let mut adapters_report = Vec::new();
    let mut all_ok = true;
    let mut any_needs_admin = false;

    for snap in &wal.adapters {
        let before = snapshot_adapter_netsh(&snap.adapter_name).ok();
        match restore_fn(snap) {
            Ok(calls) => {
                let after = snapshot_adapter_netsh(&snap.adapter_name).ok();
                adapters_report.push(AdapterBeforeAfter {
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
                if needs_admin {
                    any_needs_admin = true;
                }
                all_ok = false;
                let after = snapshot_adapter_netsh(&snap.adapter_name).ok();
                adapters_report.push(AdapterBeforeAfter {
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

    if all_ok {
        let _ = flush_dns_cache();
        set_antiads_owns_dns(false);
        let wal_deleted = remove_wal_file(&wal_path).is_ok();
        let detail = format!(
            "Đã tự động khôi phục DNS gốc cho {} adapter từ WAL treo (dead pid={}) và xóa WAL trước khi mở UI",
            adapters_report.len(),
            wal.pid
        );
        info!(
            recovered = true,
            wal_deleted = wal_deleted,
            wal_pid = wal.pid,
            detail = %detail,
            "antiads: startup WAL recovery succeeded non-elevated"
        );
        return Some(StartupRecoveryInfo {
            wal_found: true,
            wal_path: wal_path.display().to_string(),
            wal_pid: wal.pid,
            recovered: true,
            wal_deleted,
            needs_uac: false,
            auto_uac_attempted: false,
            blocking_modal: false,
            reason_code: None,
            adapters: adapters_report,
            detail,
            pid: std::process::id(),
            exe_path: current_exe_string(),
            timestamp: utc_now_rfc3339(),
        });
    }

    // D6.1: Non-elevated restore failed with ERROR_ACCESS_DENIED.
    if any_needs_admin {
        let cfg = load_or_init_config(state_root).unwrap_or_default();
        if !cfg.master_enabled {
            // D6.1 HARD RULE: FORBIDDEN to trigger UAC when master=OFF!
            let detail = format!(
                "Phát hiện WAL treo (dead pid={}) nhưng master=OFF — cấm tự gọi UAC lúc khởi động (D6.1), giữ nguyên WAL",
                wal.pid
            );
            warn!("{detail}");
            return Some(StartupRecoveryInfo {
                wal_found: true,
                wal_path: wal_path.display().to_string(),
                wal_pid: wal.pid,
                recovered: false,
                wal_deleted: false,
                needs_uac: true,
                auto_uac_attempted: false,
                blocking_modal: false,
                reason_code: Some("RECOVERY_NEEDS_UAC".into()),
                adapters: adapters_report,
                detail,
                pid: std::process::id(),
                exe_path: current_exe_string(),
                timestamp: utc_now_rfc3339(),
            });
        }

        // D6.1: master=ON -> trigger ShellExecuteEx("runas") AT MOST ONCE per process launch (no loop!).
        let first_attempt = !auto_uac_guard.swap(true, Ordering::SeqCst);
        if !first_attempt {
            let detail = format!(
                "Auto-UAC recovery đã chạy 1 lần trong phiên này (dead pid={}) — cấm lặp lại (D6.1), giữ chế độ DEGRADED + modal chặn",
                wal.pid
            );
            return Some(StartupRecoveryInfo {
                wal_found: true,
                wal_path: wal_path.display().to_string(),
                wal_pid: wal.pid,
                recovered: false,
                wal_deleted: false,
                needs_uac: true,
                auto_uac_attempted: true,
                blocking_modal: true,
                reason_code: Some("RECOVERY_AUTO_ELEVATION_CANCELLED".into()),
                adapters: adapters_report,
                detail,
                pid: std::process::id(),
                exe_path: current_exe_string(),
                timestamp: utc_now_rfc3339(),
            });
        }

        let elev = uac_fn(
            state_root,
            ElevationAction::Recover,
            &wal_path,
            wal.adapters.clone(),
            wal.skipped_adapters.clone(),
            true,
            true,
        );
        if elev.status == ElevationResultStatus::Ok && elev.ok {
            set_antiads_owns_dns(false);
            let wal_deleted = !wal_path.is_file();
            let mut next_cfg = cfg;
            next_cfg.master_enabled = false;
            next_cfg.layers.dns = false;
            next_cfg.dns.enabled = false;
            let _ = save_config_idempotent(state_root, &next_cfg);
            let detail = format!(
                "D6.1: Đã tự động gọi UAC 1 lần khôi phục DNS gốc từ WAL treo (dead pid={}) và xóa WAL trước khi mở UI (Lớp B giữ OFF theo L13)",
                wal.pid
            );
            return Some(StartupRecoveryInfo {
                wal_found: true,
                wal_path: wal_path.display().to_string(),
                wal_pid: wal.pid,
                recovered: true,
                wal_deleted,
                needs_uac: false,
                auto_uac_attempted: true,
                blocking_modal: false,
                reason_code: None,
                adapters: elev.adapters,
                detail,
                pid: std::process::id(),
                exe_path: current_exe_string(),
                timestamp: utc_now_rfc3339(),
            });
        }

        let cancelled_or_timeout = matches!(
            elev.status,
            ElevationResultStatus::ElevationCancelled | ElevationResultStatus::Timeout
        ) || elev.win32_error == Some(ERROR_CANCELLED);
        let reason = if cancelled_or_timeout {
            "RECOVERY_AUTO_ELEVATION_CANCELLED"
        } else {
            "RECOVERY_AUTO_ELEVATION_ERROR"
        };
        let detail = format!(
            "D6.1: Auto-UAC 1 lần khôi phục WAL treo (dead pid={}) bị hủy/hết giờ ({reason}) — chuyển DEGRADED + modal chặn, không lặp UAC: {}",
            wal.pid,
            elev.error.unwrap_or_else(|| "elevation cancelled/timeout".into())
        );
        warn!("{detail}");
        return Some(StartupRecoveryInfo {
            wal_found: true,
            wal_path: wal_path.display().to_string(),
            wal_pid: wal.pid,
            recovered: false,
            wal_deleted: false,
            needs_uac: true,
            auto_uac_attempted: true,
            blocking_modal: true,
            reason_code: Some(reason.into()),
            adapters: if elev.adapters.is_empty() {
                adapters_report
            } else {
                elev.adapters
            },
            detail,
            pid: std::process::id(),
            exe_path: current_exe_string(),
            timestamp: utc_now_rfc3339(),
        });
    }

    // Non-admin non-permission failure: never delete WAL if any adapter still points to loopback.
    let still_loopback = adapters_report
        .iter()
        .any(|a| a.after.as_ref().is_some_and(is_snapshot_already_loopback));
    let wal_deleted = if !still_loopback {
        remove_wal_file(&wal_path).is_ok()
    } else {
        false
    };
    let detail = format!(
        "Khôi phục WAL treo (dead pid={}) gặp lỗi — giữ nguyên WAL để tránh mất cấu hình gốc",
        wal.pid
    );
    Some(StartupRecoveryInfo {
        wal_found: true,
        wal_path: wal_path.display().to_string(),
        wal_pid: wal.pid,
        recovered: false,
        wal_deleted,
        needs_uac: false,
        auto_uac_attempted: false,
        blocking_modal: false,
        reason_code: Some("RECOVERY_FAILED".into()),
        adapters: adapters_report,
        detail,
        pid: std::process::id(),
        exe_path: current_exe_string(),
        timestamp: utc_now_rfc3339(),
    })
}

/// Early CLI dispatcher called at the VERY TOP of `driveshift_app_lib::run()` BEFORE
/// single-instance lock or Tauri window creation.
///
/// Handles:
///   `<exe> --antiads-native-host` / `<exe> chrome-extension://<id>/ ...` (B5-P1 Native Messaging)
///   `<exe> --antiads-nm-install [--host-exe <abs>]` / `--antiads-nm-uninstall` (P1.3)
///   `<exe> --antiads-dns-apply --dry-run [--adapter <NAME>] [--result <abs>]` (P0.6 Lỗ 4 / 5.1)
///   `<exe> --antiads-dns-apply --payload <abs path json> --result <abs path json>` (G3)
pub fn maybe_handle_cli_mode() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // B5-P1: Native Messaging stdio host (ZERO stdout noise before binary frames!)
    if nm_host::is_native_host_invocation(&args) {
        return Some(nm_host::run_stdio_host(&args));
    }

    if args.iter().any(|a| a == "--antiads-nm-install") {
        let mut host_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("driveshift-app.exe"));
        let mut extra_origins: Vec<String> = Vec::new();
        for idx in 0..args.len() {
            if args[idx] == "--host-exe" {
                if let Some(v) = args.get(idx + 1) {
                    host_exe = PathBuf::from(v);
                }
            } else if args[idx] == "--extra-origin" {
                if let Some(v) = args.get(idx + 1) {
                    extra_origins.push(v.clone());
                }
            }
        }
        return match nm_host::install_native_messaging_host_with_extra_origins(&host_exe, &extra_origins) {
            Ok(rep) => {
                if let Ok(json) = serde_json::to_string_pretty(&rep) {
                    println!("{json}");
                }
                Some(0)
            }
            Err(e) => {
                eprintln!("antiads-nm-install failed: {e}");
                Some(1)
            }
        };
    }

    if args.iter().any(|a| a == "--antiads-nm-uninstall") {
        return match nm_host::uninstall_native_messaging_host() {
            Ok(()) => {
                println!(r#"{{"ok":true,"action":"uninstalled"}}"#);
                Some(0)
            }
            Err(e) => {
                eprintln!("antiads-nm-uninstall failed: {e}");
                Some(1)
            }
        };
    }

    if args.iter().any(|a| a == "--antiads-uninstall-cleanup") {
        let state_root = resolve_antiads_dir();
        // P0.10 G4: Restore WinINET proxy FIRST, unregister login boot-check, and stop watchdog cleanly!
        let _ = win_proxy::restore_proxy_from_wal_with_reason(
            &state_root,
            "RESTORE_UNINSTALL",
            "msi --antiads-uninstall-cleanup",
        );
        unregister_watchdog_boot_restore();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/IM", win_proxy::WATCHDOG_EXE_NAME])
                .creation_flags(0x0800_0000)
                .status();
        }
        let _ = win_ca::remove_driveshift_ca_from_current_user_root(&state_root, true);
        ext_store::cleanup_store_registry_on_uninstall(&state_root);
        let rep = nm_host::uninstall_antiads_artifacts();
        if let Ok(json) = serde_json::to_string_pretty(&rep) {
            println!("{json}");
        }
        return Some(if rep.ok { 0 } else { 1 });
    }

    if !args.iter().any(|a| a == "--antiads-dns-apply") {
        return None;
    }

    let is_dry_run = args.iter().any(|a| a == "--dry-run");
    let mut payload_arg: Option<PathBuf> = None;
    let mut result_arg: Option<PathBuf> = None;
    let mut adapter_arg: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--payload" => {
                if let Some(v) = args.get(i + 1) {
                    payload_arg = Some(PathBuf::from(v));
                    i += 2;
                    continue;
                }
            }
            "--result" => {
                if let Some(v) = args.get(i + 1) {
                    result_arg = Some(PathBuf::from(v));
                    i += 2;
                    continue;
                }
            }
            "--adapter" => {
                if let Some(v) = args.get(i + 1) {
                    adapter_arg = Some(v.clone());
                    i += 2;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }

    if is_dry_run {
        let wal_p = wal_path_for(&resolve_antiads_dir());
        return match build_dry_run_dns_plan(&wal_p, adapter_arg.as_deref()) {
            Ok(plan) => {
                if let Some(ref res_path) = result_arg {
                    let _ = dns_control::write_json_atomic(res_path, &plan);
                }
                if let Ok(json) = serde_json::to_string_pretty(&plan) {
                    println!("{json}");
                }
                Some(0)
            }
            Err(e) => {
                eprintln!("dry-run failed: {e}");
                Some(1)
            }
        };
    }

    let (Some(payload_path), Some(result_path)) = (payload_arg, result_arg) else {
        eprintln!("Missing required --payload <abs> and --result <abs> arguments (or pass --dry-run)");
        return Some(2);
    };

    // D3 + Phase S1 security invariant: strictly confine elevated argv paths BEFORE any disk write!
    if let Err(e) = dns_control::validate_elevated_antiads_file_path(
        &payload_path,
        dns_control::ElevatedPathKind::Payload,
    ) {
        eprintln!("{e}");
        return Some(2);
    }
    if let Err(e) = dns_control::validate_elevated_antiads_file_path(
        &result_path,
        dns_control::ElevatedPathKind::Result,
    ) {
        eprintln!("{e}");
        return Some(2);
    }

    match execute_elevated_payload(&payload_path, &result_path) {
        Ok(res) => Some(if res.ok { 0 } else { 1 }),
        Err(e) => {
            let err_res = ElevationResultFile {
                status: ElevationResultStatus::Error,
                ok: false,
                win32_error: None,
                action: ElevationAction::Apply,
                elevated_pid: Some(std::process::id()),
                requested_pid: 0,
                exe_path: current_exe_string(),
                wal_path: String::new(),
                adapters: Vec::new(),
                skipped_adapters: Vec::new(),
                cache_flushed: false,
                error: Some(e),
                timestamp: utc_now_rfc3339(),
            };
            if dns_control::validate_elevated_antiads_file_path(
                &result_path,
                dns_control::ElevatedPathKind::Result,
            )
            .is_ok()
            {
                let _ = dns_control::write_json_atomic(&result_path, &err_res);
            }
            Some(1)
        }
    }
}

fn current_exe_string() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

/// P0.6 Lỗ 1 (2.1): Canonical app resource directory for Anti-Ads lists (`%LOCALAPPDATA%\DriveShift\antiads\lists\`).
pub fn canonical_lists_dir(state_root: &Path) -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app_data.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("DriveShift")
                .join("antiads")
                .join("lists");
        }
    }
    lists_dir_for(state_root)
}

fn bundled_resource_lists_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("resources").join("antiads").join("lists"));
            dirs.push(parent.join("antiads").join("lists"));
        }
    }
    dirs
}

/// Returns `true` if `path` resides inside `%TEMP%` (case-insensitive on Windows).
pub fn is_path_inside_temp_dir(path: &Path) -> bool {
    let temp = std::env::temp_dir();
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    let p_str = norm(path);
    let t_str = norm(&temp);
    if t_str.is_empty() {
        return false;
    }
    p_str == t_str || p_str.starts_with(&format!("{t_str}\\"))
}

enum ListLoadError {
    Missing(String),
    Other(String),
}

/// Deterministic Layer A filter list resolution (P0.6 Lỗ 1):
/// - NEVER reads `%TEMP%` unless explicit `--bench-list-path <dir>` CLI flag was passed!
/// - NEVER silently falls back to embedded baseline when real lists are missing -> `LISTS_MISSING`.
fn resolve_layer_a_list(
    state_root: &Path,
    bench_list_dir: Option<&Path>,
    override_path: Option<&str>,
) -> Result<(String, String, String), ListLoadError> {
    if let Some(ov) = override_path {
        let p = PathBuf::from(ov);
        if bench_list_dir.is_none() && is_path_inside_temp_dir(&p) {
            return Err(ListLoadError::Other(format!(
                "Cấm đọc list từ %TEMP% ({}) khi không truyền cờ --bench-list-path (P0.6 Lỗ 1 / 2.1)",
                p.display()
            )));
        }
        if p.is_file() {
            let text = fs::read_to_string(&p)
                .map_err(|e| ListLoadError::Other(format!("Failed reading {}: {e}", p.display())))?;
            return Ok(("override".into(), p.display().to_string(), text));
        }
        return Err(ListLoadError::Missing(format!(
            "Không tìm thấy Layer A list tại {}",
            p.display()
        )));
    }

    if let Some(bdir) = bench_list_dir {
        let bench_merged = bdir.join("merged_real_lists.txt");
        if bench_merged.is_file() {
            let text = fs::read_to_string(&bench_merged).map_err(|e| {
                ListLoadError::Other(format!("Failed reading {}: {e}", bench_merged.display()))
            })?;
            return Ok((
                "bench_flag_merged_list".into(),
                bench_merged.display().to_string(),
                text,
            ));
        }
        return Err(ListLoadError::Missing(format!(
            "Thiếu merged_real_lists.txt trong --bench-list-path ({})",
            bdir.display()
        )));
    }

    let mut checked = Vec::new();
    let local_dir = canonical_lists_dir(state_root);
    let local_merged = local_dir.join("merged_real_lists.txt");
    checked.push(local_merged.display().to_string());
    if local_merged.is_file() {
        let text = fs::read_to_string(&local_merged).map_err(|e| {
            ListLoadError::Other(format!("Failed reading {}: {e}", local_merged.display()))
        })?;
        return Ok((
            "localappdata_merged_list".into(),
            local_merged.display().to_string(),
            text,
        ));
    }

    for res_dir in bundled_resource_lists_dirs() {
        let cand = res_dir.join("merged_real_lists.txt");
        checked.push(cand.display().to_string());
        if cand.is_file() {
            let text = fs::read_to_string(&cand)
                .map_err(|e| ListLoadError::Other(format!("Failed reading {}: {e}", cand.display())))?;
            return Ok((
                "bundled_resource_merged_list".into(),
                cand.display().to_string(),
                text,
            ));
        }
    }

    let roaming_dir = lists_dir_for(state_root);
    if roaming_dir != local_dir && !is_path_inside_temp_dir(&roaming_dir) {
        let roaming_merged = roaming_dir.join("merged_real_lists.txt");
        checked.push(roaming_merged.display().to_string());
        if roaming_merged.is_file() {
            let text = fs::read_to_string(&roaming_merged).map_err(|e| {
                ListLoadError::Other(format!("Failed reading {}: {e}", roaming_merged.display()))
            })?;
            return Ok((
                "appdata_merged_list".into(),
                roaming_merged.display().to_string(),
                text,
            ));
        }
    }

    Err(ListLoadError::Missing(format!(
        "Thiếu Layer A filter list (merged_real_lists.txt). Đã kiểm tra: {}",
        checked.join(" | ")
    )))
}

/// Independent streaming file counter for Layer A (`merged_real_lists.txt`) — counts non-blank,
/// non-comment/header lines directly from disk (separate from `CoreEngine`, L18).
fn count_layer_a_disk_rule_lines(path: &Path) -> usize {
    let Ok(file) = fs::File::open(path) else {
        return 0;
    };
    let reader = BufReader::new(file);
    let mut count = 0usize;
    for line in reader.lines().map_while(|r| r.ok()) {
        let t = line.trim_start_matches('\u{feff}').trim();
        if t.is_empty() || t.starts_with('!') || (t.starts_with('[') && t.ends_with(']')) {
            continue;
        }
        count += 1;
    }
    count
}

struct LoadedLayerBFile {
    source_kind: String,
    list_path: String,
    blocklist_text: String,
    file_planned_unique_hosts: usize,
    file_planned_entries: usize,
    probe_domain: Option<String>,
}

/// Counts planned entries & unique hosts independently from a D8.1 blocklist file (`H.` + `*.H.`)
/// and extracts a guaranteed-blocked probe domain for Section 5 live UDP probe.
fn inspect_layer_b_text(text: &str) -> (usize, usize, Option<String>) {
    let mut planned_entries = 0usize;
    let mut planned_unique_hosts = 0usize;
    let mut preferred_probe: Option<String> = None;
    let mut first_probe: Option<String> = None;

    for raw in text.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        planned_entries += 1;
        if !line.starts_with("*.") {
            planned_unique_hosts += 1;
            let clean = line.trim_end_matches('.');
            if !clean.is_empty() {
                if clean.eq_ignore_ascii_case("ad.doubleclick.net") {
                    preferred_probe = Some(clean.to_string());
                } else if first_probe.is_none() {
                    first_probe = Some(clean.to_string());
                }
            }
        }
    }

    (
        planned_unique_hosts,
        planned_entries,
        preferred_probe.or(first_probe),
    )
}

/// Deterministic Layer B domain blocklist resolution (P0.6 Lỗ 1 + P0.7-CONT 2.2):
/// - NEVER reads `%TEMP%` unless explicit `--bench-list-path <dir>` CLI flag was passed!
/// - Streams raw text directly for `DnsSinkholeServer::start_from_blocklist_text` (ZERO duplicate
///   `DnsBlocklistPolicy.blocked` HashSet and ZERO 23-domain default patch!).
/// - NEVER silently falls back to `builtin_defaults` when the list is missing -> `LISTS_MISSING`.
fn resolve_layer_b_blocklist_text(
    state_root: &Path,
    bench_list_dir: Option<&Path>,
    override_path: Option<&str>,
) -> Result<LoadedLayerBFile, ListLoadError> {
    let read_file = |p: &Path, source_kind: &str| -> Result<LoadedLayerBFile, ListLoadError> {
        let text = fs::read_to_string(p)
            .map_err(|e| ListLoadError::Other(format!("Failed reading {}: {e}", p.display())))?;
        let (unique_hosts, entries, probe_domain) = inspect_layer_b_text(&text);
        Ok(LoadedLayerBFile {
            source_kind: source_kind.to_string(),
            list_path: p.display().to_string(),
            blocklist_text: text,
            file_planned_unique_hosts: unique_hosts,
            file_planned_entries: entries,
            probe_domain,
        })
    };

    if let Some(ov) = override_path {
        let p = PathBuf::from(ov);
        if bench_list_dir.is_none() && is_path_inside_temp_dir(&p) {
            return Err(ListLoadError::Other(format!(
                "Cấm đọc domain blocklist từ %TEMP% ({}) khi không truyền cờ --bench-list-path (P0.6 Lỗ 1 / 2.1)",
                p.display()
            )));
        }
        if p.is_file() {
            return read_file(&p, "override");
        }
        return Err(ListLoadError::Missing(format!(
            "Không tìm thấy Layer B domain blocklist tại {}",
            p.display()
        )));
    }

    if let Some(bdir) = bench_list_dir {
        let bench_dns = bdir.join("antiads-domain-blocklist.txt");
        if bench_dns.is_file() {
            return read_file(&bench_dns, "bench_flag_domain_blocklist");
        }
        return Err(ListLoadError::Missing(format!(
            "Thiếu antiads-domain-blocklist.txt trong --bench-list-path ({})",
            bdir.display()
        )));
    }

    let mut checked = Vec::new();
    let local_dir = canonical_lists_dir(state_root);
    let local_dns = local_dir.join("antiads-domain-blocklist.txt");
    checked.push(local_dns.display().to_string());
    if local_dns.is_file() {
        return read_file(&local_dns, "localappdata_domain_blocklist");
    }

    for res_dir in bundled_resource_lists_dirs() {
        let cand = res_dir.join("antiads-domain-blocklist.txt");
        checked.push(cand.display().to_string());
        if cand.is_file() {
            return read_file(&cand, "bundled_resource_domain_blocklist");
        }
    }

    let roaming_dir = lists_dir_for(state_root);
    if roaming_dir != local_dir && !is_path_inside_temp_dir(&roaming_dir) {
        let roaming_dns = roaming_dir.join("antiads-domain-blocklist.txt");
        checked.push(roaming_dns.display().to_string());
        if roaming_dns.is_file() {
            return read_file(&roaming_dns, "appdata_domain_blocklist");
        }
    }

    Err(ListLoadError::Missing(format!(
        "Thiếu Layer B domain blocklist (antiads-domain-blocklist.txt). Đã kiểm tra: {}",
        checked.join(" | ")
    )))
}

// ============================================================================
// Tauri v2 Commands (F6 — registered via tauri::generate_handler! in lib.rs)
// ============================================================================

#[tauri::command]
pub async fn antiads_status(state: State<'_, AppState>) -> Result<AntiAdsStatus, AntiAdsCmdError> {
    Ok(state.antiads.status().await)
}

#[tauri::command]
pub async fn antiads_enable(
    options: Option<AntiAdsEnableOptions>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AntiAdsEnableResult, AntiAdsCmdError> {
    state
        .antiads
        .enable(options.unwrap_or_default(), Some(&app))
        .await
}

#[tauri::command]
pub async fn antiads_disable(
    options: Option<AntiAdsDisableOptions>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AntiAdsDisableResult, AntiAdsCmdError> {
    state
        .antiads
        .disable(options.unwrap_or_default(), Some(&app))
        .await
}

#[tauri::command]
pub async fn antiads_inventory(
    state: State<'_, AppState>,
) -> Result<AntiAdsInventory, AntiAdsCmdError> {
    Ok(state.antiads.inventory().await)
}

#[tauri::command]
pub async fn antiads_diag(state: State<'_, AppState>) -> Result<AntiAdsDiag, AntiAdsCmdError> {
    Ok(state.antiads.diag().await)
}

#[tauri::command]
pub async fn antiads_recover_dns(
    allow_uac: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<StartupRecoveryInfo, AntiAdsCmdError> {
    state
        .antiads
        .recover_dns_now(allow_uac.unwrap_or(true), Some(&app))
        .await
}

#[tauri::command]
pub async fn antiads_install_youtube_ca(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AntiAdsStatus, AntiAdsCmdError> {
    state.antiads.install_youtube_ca_now(Some(&app)).await
}

#[tauri::command]
pub async fn antiads_remove_youtube_ca(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AntiAdsStatus, AntiAdsCmdError> {
    state.antiads.remove_youtube_ca_now(Some(&app)).await
}

#[tauri::command]
pub async fn antiads_proxy_self_test(
    state: State<'_, AppState>,
) -> Result<LocalProxySelfTestResult, AntiAdsCmdError> {
    state.antiads.run_proxy_self_test_now().await
}

#[tauri::command]
pub async fn antiads_sync_store_extension(
    chrome_store_id: Option<String>,
    edge_store_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AntiAdsStatus, AntiAdsCmdError> {
    state
        .antiads
        .sync_store_extension_now(chrome_store_id, edge_store_id, Some(&app))
        .await
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanMediaLaunchResult {
    pub platform: String,
    pub url: String,
    pub browser_name: String,
    pub browser_exe: String,
    pub launched: bool,
    pub shortcut_path: Option<String>,
    pub detail: String,
}

fn find_installed_chromium_browser() -> Option<(String, PathBuf)> {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let pf86 =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();

    let candidates: Vec<(&str, PathBuf)> = vec![
        ("Google Chrome", PathBuf::from(&pf).join(r"Google\Chrome\Application\chrome.exe")),
        ("Google Chrome", PathBuf::from(&pf86).join(r"Google\Chrome\Application\chrome.exe")),
        ("Google Chrome", PathBuf::from(&local).join(r"Google\Chrome\Application\chrome.exe")),
        ("Microsoft Edge", PathBuf::from(&pf86).join(r"Microsoft\Edge\Application\msedge.exe")),
        ("Microsoft Edge", PathBuf::from(&pf).join(r"Microsoft\Edge\Application\msedge.exe")),
        ("Brave", PathBuf::from(&pf).join(r"BraveSoftware\Brave-Browser\Application\brave.exe")),
        ("Brave", PathBuf::from(&local).join(r"BraveSoftware\Brave-Browser\Application\brave.exe")),
        ("Cốc Cốc", PathBuf::from(&local).join(r"CocCoc\Browser\Application\browser.exe")),
        ("Cốc Cốc", PathBuf::from(&pf).join(r"CocCoc\Browser\Application\browser.exe")),
    ];

    for (name, path) in candidates {
        if path.is_file() {
            return Some((name.to_string(), path));
        }
    }
    None
}

fn encode_ps_utf16le_base64(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for u in script.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        let n = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn create_desktop_app_shortcut(
    browser_exe: &Path,
    url: &str,
    lnk_filename: &str,
    display_name: &str,
) -> std::result::Result<PathBuf, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let esc = |s: &str| s.replace('\'', "''");
        let ps_script = format!(
            "$ErrorActionPreference = 'Stop'; \
             $desk = [Environment]::GetFolderPath('Desktop'); \
             if (-not (Test-Path $desk)) {{ New-Item -ItemType Directory -Path $desk -Force | Out-Null }}; \
             $lnk = Join-Path $desk '{}'; \
             $ws = New-Object -ComObject WScript.Shell; \
             $s = $ws.CreateShortcut($lnk); \
             $s.TargetPath = '{}'; \
             $s.Arguments = '--app={}'; \
             $s.Description = 'Open {} Ad-Free via DriveShift'; \
             $s.IconLocation = '{},0'; \
             $s.Save(); \
             Write-Output $lnk",
            esc(lnk_filename),
            esc(&browser_exe.to_string_lossy()),
            esc(url),
            esc(display_name),
            esc(&browser_exe.to_string_lossy()),
        );
        let encoded = encode_ps_utf16le_base64(&ps_script);
        let output = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encoded,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("PowerShell shortcut error: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Tạo shortcut thất bại (exit={:?}): {}",
                output.status.code(),
                stderr.trim()
            ));
        }
        let stdout_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !stdout_path.is_empty() {
            return Ok(PathBuf::from(stdout_path));
        }
        let user_profile = std::env::var("USERPROFILE").unwrap_or_default();
        Ok(PathBuf::from(user_profile).join("Desktop").join(lnk_filename))
    }
    #[cfg(not(windows))]
    {
        let _ = (browser_exe, url, display_name);
        Ok(PathBuf::from(lnk_filename))
    }
}

#[tauri::command]
pub async fn antiads_emergency_rescue(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AntiAdsStatus, AntiAdsCmdError> {
    state.antiads.emergency_rescue_now(Some(&app)).await
}

#[tauri::command]
pub async fn antiads_get_lists_meta(
    state: State<'_, AppState>,
) -> Result<Option<FilterListsMeta>, AntiAdsCmdError> {
    Ok(state.antiads.get_lists_meta().await)
}

#[tauri::command]
pub async fn antiads_update_lists_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FilterListsUpdateResult, AntiAdsCmdError> {
    state.antiads.update_lists_now(Some(&app)).await
}

#[tauri::command]
pub async fn antiads_launch_clean_media(
    platform: String,
    launch: Option<bool>,
    create_shortcut: Option<bool>,
    state: State<'_, AppState>,
) -> Result<CleanMediaLaunchResult, AntiAdsCmdError> {
    state.antiads.launch_clean_media_app(
        &platform,
        launch.unwrap_or(true),
        create_shortcut.unwrap_or(false),
    )
}

/// D1 / G2 IPC interceptor for `apply_clean_dns_preset` (called from `lib.rs` invoke_handler).
/// Returns `true` (rejected with exact `code: "DNS_OWNED_BY_ANTIADS"`) when Anti-Ads owns DNS,
/// preventing `network_dns` from mutating any adapter while keeping `commands.rs` untouched (L4).
pub fn maybe_reject_network_dns_ipc<R: tauri::Runtime>(
    invoke: tauri::ipc::Invoke<R>,
) -> Option<tauri::ipc::Invoke<R>> {
    if invoke.message.command() == "apply_clean_dns_preset" && is_antiads_owning_dns() {
        invoke.resolver.reject(serde_json::json!({
            "code": DNS_OWNED_BY_ANTIADS_CODE,
            "message": "DNS đang do Anti-Ads quản",
            "lockingProcesses": null
        }));
        return None;
    }
    Some(invoke)
}

#[cfg(test)]
mod tests {
    use super::*;
    use drive_core::network_dns::DnsPreset;

    #[test]
    fn layer_state_enum_serializes_to_exact_g1_strings() {
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::Off).unwrap(), "\"OFF\"");
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::Starting).unwrap(), "\"STARTING\"");
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::On).unwrap(), "\"ON\"");
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::Degraded).unwrap(), "\"DEGRADED\"");
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::Overridden).unwrap(), "\"OVERRIDDEN\"");
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::BlockedUac).unwrap(), "\"BLOCKED_UAC\"");
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::NotInstalled).unwrap(), "\"NOT_INSTALLED\"");
        assert_eq!(serde_json::to_string(&AntiAdsLayerState::Error).unwrap(), "\"ERROR\"");
    }

    #[test]
    fn network_dns_refuses_with_dns_owned_by_antiads_when_owned() {
        set_antiads_owns_dns(true);
        let res = drive_core::network_dns::apply_clean_dns_preset("Wi-Fi", DnsPreset::Cloudflare);
        set_antiads_owns_dns(false);
        match res {
            Err(drive_core::error::DriveShiftError::Blocked { code, reason }) => {
                assert_eq!(code, DNS_OWNED_BY_ANTIADS_CODE);
                assert!(reason.contains("DNS đang do Anti-Ads quản"));
            }
            other => panic!("Expected Blocked(DNS_OWNED_BY_ANTIADS), got: {other:?}"),
        }
    }

    #[test]
    fn p06_d61_startup_recovery_never_triggers_uac_when_master_off_and_caps_at_one_when_on() {
        use std::sync::atomic::AtomicUsize;

        let dir = std::env::temp_dir().join(format!(
            "ds_p06_d61_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&dir).unwrap();
        let wal_p = wal_path_for(&dir);
        let wal = MultiAdapterWal {
            schema_version: 2,
            pid: 999_999,
            created_at: utc_now_rfc3339(),
            adapters: vec![drive_core::antiads::config::DnsAdapterSnapshot {
                adapter_name: "Wi-Fi".into(),
                ipv4_is_dhcp: true,
                ipv4_servers: vec!["192.168.1.1".into()],
                ipv6_is_dhcp: true,
                ipv6_servers: vec![],
                captured_at: utc_now_rfc3339(),
            }],
            skipped_adapters: vec![],
            target_ipv4: "127.0.0.1".into(),
            target_ipv6: "::1".into(),
        };
        dns_control::write_json_atomic(&wal_p, &wal).unwrap();

        // 1) master=OFF -> ZERO UAC call allowed!
        let mut cfg = load_or_init_config(&dir).unwrap();
        cfg.master_enabled = false;
        save_config_idempotent(&dir, &cfg).unwrap();

        let guard1 = AtomicBool::new(false);
        let uac_calls = AtomicUsize::new(0);
        let rec_off = recover_pending_dns_on_startup_with_hooks(
            &dir,
            &guard1,
            |_| Err((true, "The requested operation requires elevation".into())),
            |_, action, wp, _, _, _, _| {
                uac_calls.fetch_add(1, Ordering::SeqCst);
                ElevationResultFile {
                    status: ElevationResultStatus::ElevationCancelled,
                    ok: false,
                    win32_error: Some(ERROR_CANCELLED),
                    action,
                    elevated_pid: None,
                    requested_pid: 1,
                    exe_path: String::new(),
                    wal_path: wp.display().to_string(),
                    adapters: vec![],
                    skipped_adapters: vec![],
                    cache_flushed: false,
                    error: Some("cancelled".into()),
                    timestamp: utc_now_rfc3339(),
                }
            },
        )
        .unwrap();
        assert_eq!(uac_calls.load(Ordering::SeqCst), 0, "D6.1: master=OFF must NEVER invoke UAC");
        assert!(!rec_off.auto_uac_attempted);
        assert!(!rec_off.blocking_modal);
        assert_eq!(rec_off.reason_code.as_deref(), Some("RECOVERY_NEEDS_UAC"));

        // 2) master=ON + UAC No -> fires ONCE -> DEGRADED + RECOVERY_AUTO_ELEVATION_CANCELLED + blocking_modal!
        cfg.master_enabled = true;
        save_config_idempotent(&dir, &cfg).unwrap();
        let rec_on_1 = recover_pending_dns_on_startup_with_hooks(
            &dir,
            &guard1,
            |_| Err((true, "The requested operation requires elevation".into())),
            |_, action, wp, _, _, _, _| {
                uac_calls.fetch_add(1, Ordering::SeqCst);
                ElevationResultFile {
                    status: ElevationResultStatus::ElevationCancelled,
                    ok: false,
                    win32_error: Some(ERROR_CANCELLED),
                    action,
                    elevated_pid: None,
                    requested_pid: 1,
                    exe_path: String::new(),
                    wal_path: wp.display().to_string(),
                    adapters: vec![],
                    skipped_adapters: vec![],
                    cache_flushed: false,
                    error: Some("User clicked No (1223)".into()),
                    timestamp: utc_now_rfc3339(),
                }
            },
        )
        .unwrap();
        assert_eq!(uac_calls.load(Ordering::SeqCst), 1);
        assert!(rec_on_1.auto_uac_attempted);
        assert!(rec_on_1.blocking_modal);
        assert_eq!(
            rec_on_1.reason_code.as_deref(),
            Some("RECOVERY_AUTO_ELEVATION_CANCELLED")
        );

        // 3) Second call in same launch -> NEVER loops (uac_calls stays 1)!
        let rec_on_2 = recover_pending_dns_on_startup_with_hooks(
            &dir,
            &guard1,
            |_| Err((true, "The requested operation requires elevation".into())),
            |_, action, wp, _, _, _, _| {
                uac_calls.fetch_add(1, Ordering::SeqCst);
                ElevationResultFile {
                    status: ElevationResultStatus::Ok,
                    ok: true,
                    win32_error: None,
                    action,
                    elevated_pid: Some(1),
                    requested_pid: 1,
                    exe_path: String::new(),
                    wal_path: wp.display().to_string(),
                    adapters: vec![],
                    skipped_adapters: vec![],
                    cache_flushed: true,
                    error: None,
                    timestamp: utc_now_rfc3339(),
                }
            },
        )
        .unwrap();
        assert_eq!(uac_calls.load(Ordering::SeqCst), 1, "D6.1: must NEVER loop UAC");
        assert!(rec_on_2.blocking_modal);
        assert_eq!(
            rec_on_2.reason_code.as_deref(),
            Some("RECOVERY_AUTO_ELEVATION_CANCELLED")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p06_lo1_rejects_temp_override_without_bench_flag_and_lo2_drops_23_domain_patch() {
        let dir = std::env::temp_dir().join(format!(
            "ds_p06_lo12_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&dir).unwrap();
        let synth_dns = dir.join("antiads-domain-blocklist.txt");
        fs::write(&synth_dns, "foo.com.\n").unwrap();

        // Without --bench-list-path, passing a %TEMP% override MUST be rejected (Lỗ 1 / 2.1).
        let err = resolve_layer_b_blocklist_text(&dir, None, Some(&synth_dns.to_string_lossy()));
        assert!(err.is_err(), "Lỗ 1: %TEMP% override must be blocked without --bench-list-path");

        // With explicit --bench-list-path, synthetic list loads ONLY foo.com (no 23-domain default patch).
        let loaded = resolve_layer_b_blocklist_text(&dir, Some(&dir), None).ok().unwrap();
        assert_eq!(loaded.source_kind, "bench_flag_domain_blocklist");
        assert_eq!(loaded.file_planned_unique_hosts, 1);
        assert_eq!(loaded.file_planned_entries, 1);
        assert_eq!(loaded.probe_domain.as_deref(), Some("foo.com"));
        assert!(!loaded.blocklist_text.contains("doubleclick.net"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extension_heartbeat_drives_layer_c_and_layer_d_truthfully() {
        let dir = std::env::temp_dir().join(format!(
            "ds_ext_hb_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&dir).unwrap();
        let mgr = AntiAdsManager {
            state_root: dir.clone(),
            bench_list_dir: None,
            startup_memory: get_process_memory_info(),
            runtime: tokio::sync::Mutex::new(AntiAdsRuntime::default()),
            stats: Arc::new(DomainStatsTracker::new()),
            network_dns_applied: AtomicBool::new(false),
            startup_recovery_sync: Mutex::new(None),
        };
        let empty_inv = NetworkInventorySnapshot {
            all_adapters: Vec::new(),
            eligible_adapters: Vec::new(),
            skipped_adapters: Vec::new(),
            warp_service_running: false,
            warp_dns_active: false,
        };
        let no_doh = DohBypassReport {
            bypass_detected: false,
            warning_vi: None,
            probes: Vec::new(),
        };

        let mut rt = AntiAdsRuntime::default();
        // 1) No heartbeat yet -> NOT_INSTALLED
        let s0 = mgr.build_status_locked(&rt, &empty_inv, None, &[], &no_doh);
        assert_eq!(s0.layer_c, AntiAdsLayerState::NotInstalled);
        assert_eq!(s0.layer_d, AntiAdsLayerState::NotInstalled);
        assert!(s0.extension_status.is_none());

        // 2) Healthy active extension -> Layer C = ON, Layer D = ON
        rt.extension_heartbeat = Some(ExtensionHeartbeatInfo {
            connected: true,
            extension_id: "lnnfahpphmneplcmmkjemehbikbpdjgk".into(),
            origin: "chrome-extension://lnnfahpphmneplcmmkjemehbikbpdjgk/".into(),
            extension_version: "0.1.0".into(),
            enabled: true,
            rules_loaded: 135_370,
            rules_planned: 135_370,
            enabled_rulesets_count: 10,
            total_rulesets_count: 10,
            quota_available: 194_630,
            quota_shortfall: 0,
            cosmetic_domains_count: 19_000,
            cosmetic_selectors_total: 42_000,
            yt_hook_loaded: true,
            registered_scripts_count: 4,
            host_pid: 1234,
            browser_hint: "Edge".into(),
            last_seen_at: utc_now_rfc3339(),
        });
        rt.extension_last_seen_mono = Some(std::time::Instant::now());
        let s1 = mgr.build_status_locked(&rt, &empty_inv, None, &[], &no_doh);
        assert_eq!(s1.layer_c, AntiAdsLayerState::On);
        assert_eq!(s1.layer_d, AntiAdsLayerState::On);
        assert_eq!(s1.extension_status.as_ref().unwrap().rules_loaded, 135_370);

        // 3) Quota shortfall + missing yt_hook -> Layer C = DEGRADED, Layer D = DEGRADED
        rt.extension_heartbeat.as_mut().unwrap().quota_shortfall = 5000;
        rt.extension_heartbeat.as_mut().unwrap().yt_hook_loaded = false;
        let s2 = mgr.build_status_locked(&rt, &empty_inv, None, &[], &no_doh);
        assert_eq!(s2.layer_c, AntiAdsLayerState::Degraded);
        assert_eq!(s2.layer_d, AntiAdsLayerState::Degraded);

        // 4) Extension master OFF -> Layer C = OFF, Layer D = OFF
        rt.extension_heartbeat.as_mut().unwrap().enabled = false;
        let s3 = mgr.build_status_locked(&rt, &empty_inv, None, &[], &no_doh);
        assert_eq!(s3.layer_c, AntiAdsLayerState::Off);
        assert_eq!(s3.layer_d, AntiAdsLayerState::Off);

        // 5) Stale heartbeat (> TTL) -> reverts to NOT_INSTALLED
        rt.extension_last_seen_mono = Some(
            std::time::Instant::now() - std::time::Duration::from_secs(EXTENSION_HEARTBEAT_TTL_SECS + 5),
        );
        let s4 = mgr.build_status_locked(&rt, &empty_inv, None, &[], &no_doh);
        assert_eq!(s4.layer_c, AntiAdsLayerState::NotInstalled);
        assert_eq!(s4.layer_d, AntiAdsLayerState::NotInstalled);
        assert!(s4.extension_status.is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
