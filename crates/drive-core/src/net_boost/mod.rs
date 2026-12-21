//! DriveShift v4.3 — Pure-Rust Game Net-Boost & Per-App Network X-Ray (Valorant / LoL / CS2).
//!
//! Tier 1 (100% Pure-Rust Local Engine, free):
//! - Real-time Multi-Region Server Probe (RTT Min/Avg/P95/Max, RFC 3550 Jitter, Packet Loss %)
//! - Per-App Network X-Ray (`GetExtendedTcpTable` / `GetExtendedUdpTable` + Process I/O)
//! - Wi-Fi Background Scan Anti-Spike Guard (`WlanSetInterface` + atomic WAL crash recovery)
//! - Background Bandwidth Hog EcoQoS Throttling (protects games, Anti-Cheat & audio 100%)
//! - Windows Policy-based QoS DSCP 46 EF packet marking for Valorant, LoL & CS2 (UAC on-demand)
//!
//! Tier 2 Ready: Clean `GameRelayBackend` trait prepared for future Pro Multi-Path Relay VPS (SG/HK/JP).

pub mod app_xray;
pub mod server_probe;
pub mod wifi_qos;

pub use app_xray::{
    sample_app_network_xray, AppNetCategory, AppNetworkEntry, AppNetworkXrayReport,
    DetectedGameProcess,
};
pub use server_probe::{
    probe_game_servers, GameServerProbeReport, GameServerProbeResult, GameTitle, PingGrade,
};
pub use wifi_qos::{
    apply_game_qos_dscp_policies, disable_game_net_boost, enable_game_net_boost,
    inspect_game_qos_policies, inspect_net_boost_status, inspect_wifi_adapters,
    recover_orphaned_net_boost_on_startup, GameQosPolicyStatus, GameRelayBackend,
    LocalOnlyRelayStub, NetBoostEnableOptions, NetBoostStatus, QosApplyResult, RelayRegion,
    RelayTier2Status, WifiAdapterGuardInfo,
};
