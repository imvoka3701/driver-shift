//! Local-only per-domain & per-layer Anti-Ads blocking statistics (FR-5, P3).
//!
//! Decision P3: Production statistics record `domain + layer + category` ONLY
//! (no raw filter rule strings from `FilterSet::new(true)` in background execution).
//! Zero Win32 calls — pure Rust so this module stays portable per D4.

use std::collections::BTreeMap;
use std::sync::Mutex;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::antiads::AntiAdsLayer;

/// Point-in-time snapshot of local blocking statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainStatsSnapshot {
    pub day: String,
    pub total_blocked: u64,
    pub by_layer: BTreeMap<String, u64>,
    pub by_category: BTreeMap<String, u64>,
    pub by_domain: BTreeMap<String, u64>,
}

/// Thread-safe in-memory per-domain counter (rolls daily on `YYYY-MM-DD`).
#[derive(Debug)]
pub struct DomainStatsTracker {
    inner: Mutex<DomainStatsSnapshot>,
}

impl Default for DomainStatsTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl DomainStatsTracker {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(DomainStatsSnapshot {
                day: today_utc(),
                total_blocked: 0,
                by_layer: BTreeMap::new(),
                by_category: BTreeMap::new(),
                by_domain: BTreeMap::new(),
            }),
        }
    }

    /// Records a single blocked request/query by normalized domain, layer, and category.
    pub fn record_block(&self, domain: &str, layer: AntiAdsLayer, category: &str) {
        let normalized = domain.trim().trim_end_matches('.').to_ascii_lowercase();
        if normalized.is_empty() {
            return;
        }
        let today = today_utc();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.day != today {
            guard.day = today;
            guard.total_blocked = 0;
            guard.by_layer.clear();
            guard.by_category.clear();
            guard.by_domain.clear();
        }
        guard.total_blocked = guard.total_blocked.saturating_add(1);
        let layer_key = layer_label(layer).to_string();
        *guard.by_layer.entry(layer_key).or_insert(0) += 1;
        *guard
            .by_category
            .entry(category.trim().to_ascii_lowercase())
            .or_insert(0) += 1;
        *guard.by_domain.entry(normalized).or_insert(0) += 1;
    }

    /// Returns a cloned snapshot for CLI/UI/status reporting.
    pub fn snapshot(&self) -> DomainStatsSnapshot {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    }
}

fn today_utc() -> String {
    Utc::now().format("%Y-%m-%d").to_string()
}

fn layer_label(layer: AntiAdsLayer) -> &'static str {
    match layer {
        AntiAdsLayer::Core => "core",
        AntiAdsLayer::Dns => "dns",
        AntiAdsLayer::Mitm => "mitm",
        AntiAdsLayer::Extension => "extension",
    }
}
