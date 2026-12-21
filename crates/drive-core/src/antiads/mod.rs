//! DriveShift Anti-Ads — Multi-layer Ad & Tracker Protection Engine.
//!
//! Architecture strictly separated into 4 independent layers (zero Win32 calls in core logic so
//! this module can be extracted cleanly into a standalone `antiads-core` crate later per D4):
//! - Layer A (`core_engine`): `adblock-rust 0.13.7` filter compiler, SHA-256 binary cache & matcher
//! - Layer B (`dns_sinkhole`, Batch B2): loopback DNS sinkhole with hard shared-domain guard
//! - Layer C (`mitm_proxy` + `ca_store`, Batch B6): optional selective SNI MITM (OFF by default)
//! - Layer D (`extensions/`, Batch B3–B5): Chromium & Firefox MV3 extension + bridge
//! - Layer E (`config` + UI/Tray): versioned state, health checks, and 1-click toggle contract

pub mod app_updater;
pub mod ca_cert;
pub mod config;
pub mod core_engine;
pub mod dns_sinkhole;
pub mod list_updater;
pub mod local_proxy;
pub mod media_prune;
pub mod stats_log;
pub mod youtube_prune;

use serde::{Deserialize, Serialize};

/// Independent layer identifiers (never collapsed into a single boolean flag).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AntiAdsLayer {
    Core,
    Dns,
    Mitm,
    Extension,
}

/// Real runtime health state for each layer (never reports green when degraded/missing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerStatus {
    Active,
    Disabled,
    Degraded,
    Missing,
    Error,
}

/// Per-layer health snapshot surfaced to UI, CLI, and Extension popup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerHealth {
    pub layer: AntiAdsLayer,
    pub enabled: bool,
    pub status: LayerStatus,
    pub reason: Option<String>,
}

/// Uniform bridge/command contract: `{ action, layer, payload } -> { ok, state, error }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeRequest {
    pub action: String,
    pub layer: Option<AntiAdsLayer>,
    #[serde(default)]
    pub payload: serde_json::Value,
}

/// Uniform bridge/command response contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeResponse {
    pub ok: bool,
    pub state: Option<serde_json::Value>,
    pub error: Option<String>,
}
