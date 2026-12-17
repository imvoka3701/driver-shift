//! Goal-Based Storage Solver & Multi-Step Atomic Plan Executor (`100% Pure Rust`).
//!
//! Replaces slow, token-burning, hallucination-prone AI agents with a deterministic,
//! millisecond-latency Knapsack/Scoring optimizer:
//! - Given a target free space goal (e.g., "Free 30 GB on C:"), aggregates Safe Caches,
//!   Smart App Presets, and optional BLAKE3 Hardlink Duplicates in parallel.
//! - Ranks candidates by `(Safety Weight × Zero-Disruption × Reclaimable Size)`.
//! - Produces a verifiable, 100% Dry-Run `AutopilotPlan` before touching a single disk byte.
//! - Executes selected steps in safest order (Recycle Bin Cache → Atomic NTFS Hardlink →
//!   BLAKE3-Verified Junction/KnownFolder Relocation) inside a tracked SQLite `plan_sessions`
//!   record for 1-click session rollback.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::cleaner::{clean_safe_caches, discover_safe_caches, SafeCacheCandidate};
use crate::compactor::{compress_folder_in_place, CompressionAlgorithm};
use crate::db::Database;
use crate::dedup::{resolve_duplicates, scan_duplicates, DedupAction, DedupResolutionRequest};
use crate::engine::{ProgressCallback, TransferControl, TransferEngine};
use crate::error::{DriveShiftError, Result};
use crate::leftovers::{
    discover_orphaned_leftovers, recycle_leftover_folders, LeftoverCandidate, LeftoverConfidence,
};
use crate::models::{
    JobRequest, JobStatus, LockingProcess, MoveMode, TransferProgress, VerifyLevel,
};
use crate::presets::{discover_presets, DetectedPreset, PresetCategory, PresetSafety};
use crate::win_api::drives::get_drive_info_for_path;
use crate::win_api::extended_path::{
    extract_drive_letter, normalize_for_compare, strip_extended_prefix,
};
use crate::win_api::known_folder::detect_known_folder;
use crate::xray::classify_xray_protection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SolveStrategy {
    /// Only Safe Caches + Hardlinks + Recommended Presets (zero app restarts).
    Conservative,
    /// Includes Safe Presets in addition to Conservative steps.
    Balanced,
    /// Includes Caution Presets (Steam/WSL/Creative apps that should be closed first) to maximize reclaimed GB.
    Maximum,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SolveGoalRequest {
    /// Source drive letter or root (e.g. `"C:"` or `"C:\\"`).
    pub source_drive: String,
    /// Destination Vault directory (e.g. `"D:\\DriveShift_Vault"`).
    pub target_vault_root: String,
    /// Additional free bytes the user wants to reclaim on `source_drive`.
    pub target_free_bytes: u64,
    pub strategy: SolveStrategy,
    /// Optional folder to also scan for BLAKE3 NTFS Hardlink duplicates during planning.
    pub include_dedup_root: Option<String>,
    /// Optional case-insensitive exclusion terms (e.g. `["steam", "adobe"]` from `Ctrl+K`).
    #[serde(default)]
    pub exclude_terms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlanStepKind {
    CleanSafeCache {
        #[serde(rename = "cacheId")]
        cache_id: String,
        #[serde(rename = "useRecycleBin")]
        use_recycle_bin: bool,
    },
    HardlinkDuplicates {
        #[serde(rename = "keepPath")]
        keep_path: String,
        #[serde(rename = "duplicatePaths")]
        duplicate_paths: Vec<String>,
    },
    RelocateFolder {
        #[serde(rename = "sourcePath")]
        source_path: String,
        #[serde(rename = "targetPath")]
        target_path: String,
        mode: MoveMode,
        #[serde(rename = "knownFolderGuid")]
        known_folder_guid: Option<String>,
    },
    CleanLeftoverFolder {
        #[serde(rename = "folderPath")]
        folder_path: String,
        #[serde(rename = "useRecycleBin")]
        use_recycle_bin: bool,
    },
    CompressFolderLzx {
        #[serde(rename = "folderPath")]
        folder_path: String,
        algorithm: CompressionAlgorithm,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotPlanStep {
    pub id: String,
    pub kind: PlanStepKind,
    pub title_vi: String,
    pub title_en: String,
    pub reason_vi: String,
    pub reason_en: String,
    pub path: String,
    pub reclaimable_bytes: u64,
    /// Deterministic safety score from 0 to 100 (higher = safer / lower disruption).
    pub safety_score: u8,
    pub reversible: bool,
    pub requires_app_close: bool,
    /// Pre-selected by the Knapsack/Scoring solver to reach `target_free_bytes`.
    pub selected: bool,
    pub estimated_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotPlan {
    pub id: String,
    pub source_drive: String,
    pub target_vault_root: String,
    #[serde(default)]
    pub single_drive_mode: bool,
    pub target_free_bytes: u64,
    pub current_free_bytes: u64,
    pub projected_free_bytes: u64,
    pub total_selected_bytes: u64,
    pub total_available_bytes: u64,
    pub goal_met: bool,
    pub strategy: SolveStrategy,
    pub steps: Vec<AutopilotPlanStep>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanStepOutcome {
    pub step_id: String,
    pub title: String,
    pub succeeded: bool,
    pub reclaimed_bytes: u64,
    pub relocated_item_id: Option<String>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locking_processes: Option<Vec<LockingProcess>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanExecutionReport {
    pub session_id: String,
    pub succeeded_count: usize,
    pub failed_count: usize,
    #[serde(default)]
    pub cancelled: bool,
    pub total_reclaimed_bytes: u64,
    pub relocated_ids: Vec<String>,
    pub outcomes: Vec<PlanStepOutcome>,
}

/// Real-time progress snapshot emitted during Autopilot plan execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotStepProgress {
    pub session_id: String,
    pub step_index: usize,
    pub total_steps: usize,
    pub step_id: String,
    pub step_title_vi: String,
    pub step_title_en: String,
    pub stage: String,
    pub step_bytes_done: u64,
    pub step_bytes_total: u64,
    pub overall_bytes_done: u64,
    pub overall_bytes_total: u64,
    pub speed_bytes_per_sec: u64,
    pub eta_seconds: Option<u64>,
    pub paused: bool,
}

/// Execution policy options forwarded from user settings.
#[derive(Debug, Clone, Default)]
pub struct PlanExecutionOptions {
    pub keep_safety_backup: bool,
}

/// Callback interface streaming live Autopilot step progress & lock events to GUI/CLI.
pub trait PlanProgressCallback: Send + Sync {
    fn on_step_progress(&self, _progress: AutopilotStepProgress) {}
    fn on_step_locked(&self, _step_id: &str, _source_path: &str, _processes: &[LockingProcess]) {}
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanRollbackReport {
    pub session_id: String,
    pub restored_count: usize,
    pub failed_count: usize,
    pub skipped_non_relocation_count: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSessionRecord {
    pub id: String,
    pub goal_label: String,
    pub requested_bytes: u64,
    pub planned_bytes: u64,
    pub reclaimed_bytes: u64,
    pub status: String,
    pub steps_json: String,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Solves a deterministic, dry-run `AutopilotPlan` to free `req.target_free_bytes` on `req.source_drive`.
pub fn solve_storage_goal(
    db: Option<&Database>,
    req: &SolveGoalRequest,
    cancel: &Arc<AtomicBool>,
) -> Result<AutopilotPlan> {
    let started = Instant::now();
    let src_letter = normalize_drive_letter(&req.source_drive);
    let trimmed_vault = req.target_vault_root.trim();
    let target_letter_opt = if trimmed_vault.is_empty() {
        None
    } else {
        extract_drive_letter(Path::new(trimmed_vault))
            .and_then(|s| s.chars().next())
            .map(|c| c.to_ascii_uppercase())
    };
    let target_drive_info = target_letter_opt
        .filter(|&tl| tl != src_letter)
        .and_then(|tl| get_drive_info_for_path(Path::new(&format!("{tl}:\\"))).ok());
    let target_drive_valid = target_drive_info
        .as_ref()
        .map(|d| d.supports_junction)
        .unwrap_or(false);
    // Reserve 512 MB safety headroom on the destination drive so Autopilot NEVER fills D: to 0 bytes.
    const TARGET_DRIVE_HEADROOM_BYTES: u64 = 512 * 1024 * 1024;
    let target_usable_bytes: u64 = target_drive_info
        .as_ref()
        .map(|d| d.free_bytes.saturating_sub(TARGET_DRIVE_HEADROOM_BYTES))
        .unwrap_or(0);
    let single_drive_mode = !target_drive_valid;
    let src_root_str = format!("{src_letter}:\\");
    let src_drive_info = get_drive_info_for_path(Path::new(&src_root_str)).ok();
    let current_free_bytes = src_drive_info.as_ref().map(|d| d.free_bytes).unwrap_or(0);
    let src_supports_ntfs = src_drive_info
        .as_ref()
        .map(|d| d.file_system.eq_ignore_ascii_case("NTFS"))
        .unwrap_or(false);

    // Parallel discovery across Safe Caches + Smart App Presets + High-Confidence Orphaned Leftovers
    let ((caches_res, presets_res), leftovers_res) = rayon::join(
        || {
            rayon::join(
                || discover_safe_caches(cancel),
                || discover_presets(db, 20 * 1024 * 1024, cancel),
            )
        },
        || discover_orphaned_leftovers(25 * 1024 * 1024, 30, cancel),
    );

    let caches = caches_res.unwrap_or_default();
    let presets = presets_res.unwrap_or_default();
    let leftovers = leftovers_res.map(|r| r.candidates).unwrap_or_default();

    let mut candidates = Vec::new();
    let mut used_targets = HashSet::new();
    let mut claimed_source_paths = HashSet::new();

    // 1. Safe Reconstructible Caches on source_drive (highest safety score: 92..98)
    for c in caches {
        if drive_matches(&c.path, src_letter) {
            claimed_source_paths.insert(normalize_for_compare(Path::new(&c.path)));
            candidates.push(cache_to_step(&c));
        }
    }

    // 2. Optional BLAKE3 Hardlink Duplicates on source_drive (safety score: 94)
    if let Some(ref dedup_root) = req.include_dedup_root {
        let p = Path::new(dedup_root);
        if p.is_dir() && drive_matches(dedup_root, src_letter) {
            if let Ok(report) = scan_duplicates(p, 5 * 1024 * 1024, 40, cancel) {
                for g in report.groups {
                    if !g.can_hardlink_all || g.files.len() < 2 {
                        continue;
                    }
                    let keep = g.files[0].path.clone();
                    let dups: Vec<String> = g.files[1..].iter().map(|f| f.path.clone()).collect();
                    let short_name = Path::new(&keep)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "Duplicate".into());
                    candidates.push(AutopilotPlanStep {
                        id: format!(
                            "dedup-{}",
                            g.hash_blake3.get(..12).unwrap_or(&g.hash_blake3)
                        ),
                        kind: PlanStepKind::HardlinkDuplicates {
                            keep_path: keep.clone(),
                            duplicate_paths: dups.clone(),
                        },
                        title_vi: format!("Gộp Hardlink {} bản sao ({short_name})", dups.len()),
                        title_en: format!("Hardlink {} duplicate(s) ({short_name})", dups.len()),
                        reason_vi: "Khớp 100% BLAKE3 trên cùng ổ NTFS — giữ nguyên mọi đường dẫn."
                            .into(),
                        reason_en: "100% BLAKE3 match on same NTFS volume — preserves every path."
                            .into(),
                        path: keep,
                        reclaimable_bytes: g.reclaimable_bytes,
                        safety_score: 94,
                        reversible: true,
                        requires_app_close: false,
                        selected: false,
                        estimated_seconds: 1,
                    });
                }
            }
        }
    }

    // 2.5. High-confidence orphaned leftovers of uninstalled apps on source_drive (safety score: 86, Recycle Bin)
    for cand in leftovers {
        if cand.confidence != LeftoverConfidence::High {
            continue;
        }
        if !drive_matches(&cand.path, src_letter) {
            continue;
        }
        let norm = normalize_for_compare(Path::new(&cand.path));
        if !claimed_source_paths.insert(norm) {
            continue;
        }
        candidates.push(leftover_to_step(&cand));
    }

    // 3. Smart App & Ecosystem Presets strictly on source_drive:
    //    - Multi-drive mode: relocate via atomic BLAKE3 + NTFS Junction / Known Folder ONLY if
    //      the target drive has enough usable free space; if the target drive is too tight for a
    //      heavy folder, automatically fall back to transparent in-place NTFS WOF compression on C:!
    //    - Single-drive C: mode: apply transparent in-place NTFS WOF XPRESS8K compression (zero Junction)!
    if !single_drive_mode {
        let clean_vault = strip_extended_prefix(Path::new(trimmed_vault));
        for p in presets {
            if p.already_relocated {
                continue;
            }
            if !drive_matches(&p.path, src_letter) {
                continue;
            }
            if !strategy_allows_preset(req.strategy, p.safety) {
                continue;
            }
            // Prevent double-counting or colliding with a Safe Cache step on the exact same folder
            if claimed_source_paths.contains(&normalize_for_compare(Path::new(&p.path))) {
                continue;
            }
            if p.size_bytes <= target_usable_bytes {
                if let Some(step) = preset_to_step(&p, &clean_vault, &mut used_targets) {
                    candidates.push(step);
                }
            } else if src_supports_ntfs
                && p.size_bytes >= 100 * 1024 * 1024
                && matches!(
                    p.category,
                    PresetCategory::Developer
                        | PresetCategory::Games
                        | PresetCategory::Creative
                        | PresetCategory::AiModels
                )
                && classify_xray_protection(Path::new(&p.path), true, false, false).is_none()
            {
                // Target drive lacks space for full relocation -> transparent in-place WOF compression!
                candidates.push(preset_to_wof_compress_step(&p));
            }
        }
    } else if src_supports_ntfs {
        for p in presets {
            if p.already_relocated || p.size_bytes < 100 * 1024 * 1024 {
                continue;
            }
            if !drive_matches(&p.path, src_letter) {
                continue;
            }
            if !strategy_allows_preset(req.strategy, p.safety) {
                continue;
            }
            if !matches!(
                p.category,
                PresetCategory::Developer
                    | PresetCategory::Games
                    | PresetCategory::Creative
                    | PresetCategory::AiModels
            ) {
                continue;
            }
            let p_path = Path::new(&p.path);
            if claimed_source_paths.contains(&normalize_for_compare(p_path)) {
                continue;
            }
            if classify_xray_protection(p_path, true, false, false).is_some() {
                continue;
            }
            candidates.push(preset_to_wof_compress_step(&p));
        }
    }

    // Apply optional multi-constraint exclusion terms from Ctrl+K Omnibar (e.g. "trừ Steam, Adobe")
    if !req.exclude_terms.is_empty() {
        let needles: Vec<String> = req
            .exclude_terms
            .iter()
            .map(|t| crate::intent::fold_vietnamese_ascii(t.trim()))
            .filter(|t| !t.is_empty())
            .collect();
        if !needles.is_empty() {
            candidates.retain(|step| {
                let hay = crate::intent::fold_vietnamese_ascii(&format!(
                    "{} {} {} {}",
                    step.id, step.title_vi, step.title_en, step.path
                ));
                !needles.iter().any(|n| hay.contains(n.as_str()))
            });
        }
    }

    let target_budget = if single_drive_mode {
        None
    } else {
        Some(target_usable_bytes)
    };
    let steps = select_optimal_steps_with_budget(candidates, req.target_free_bytes, target_budget);
    let total_available_bytes: u64 = steps.iter().map(|s| s.reclaimable_bytes).sum();
    let total_selected_bytes: u64 = steps
        .iter()
        .filter(|s| s.selected)
        .map(|s| s.reclaimable_bytes)
        .sum();
    let goal_met = req.target_free_bytes == 0 || total_selected_bytes >= req.target_free_bytes;

    Ok(AutopilotPlan {
        id: uuid::Uuid::new_v4().to_string(),
        source_drive: format!("{src_letter}:"),
        target_vault_root: if single_drive_mode {
            String::new()
        } else {
            trimmed_vault.to_string()
        },
        single_drive_mode,
        target_free_bytes: req.target_free_bytes,
        current_free_bytes,
        projected_free_bytes: current_free_bytes.saturating_add(total_selected_bytes),
        total_selected_bytes,
        total_available_bytes,
        goal_met,
        strategy: req.strategy,
        steps,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Pure deterministic scoring & subset selection solver (unit-tested independently).
///
/// Sorts candidates by:
/// 1. Safety tier (90+ instant low-disruption steps first, then safe relocations, then caution apps)
/// 2. Composite utility `(safety_score^2 * reclaimable_bytes)` so we prefer safe high-impact wins
///    and never unnecessarily disturb risky apps when safer steps already satisfy `target_free_bytes`.
pub fn select_optimal_steps(
    candidates: Vec<AutopilotPlanStep>,
    target_free_bytes: u64,
) -> Vec<AutopilotPlanStep> {
    select_optimal_steps_with_budget(candidates, target_free_bytes, None)
}

/// Deterministic subset selection with optional cumulative destination-drive free-space budget.
///
/// Guarantees that the sum of selected `RelocateFolder` steps never exceeds `target_drive_budget_bytes`
/// (preventing mid-plan `InsufficientSpace` failures when `D:` is nearly full).
pub fn select_optimal_steps_with_budget(
    mut candidates: Vec<AutopilotPlanStep>,
    target_free_bytes: u64,
    target_drive_budget_bytes: Option<u64>,
) -> Vec<AutopilotPlanStep> {
    candidates.sort_by(|a, b| {
        let tier_a = safety_tier(a.safety_score);
        let tier_b = safety_tier(b.safety_score);
        tier_b
            .cmp(&tier_a)
            .then_with(|| {
                let score_a = (a.safety_score as u128).pow(2) * (a.reclaimable_bytes as u128);
                let score_b = (b.safety_score as u128).pow(2) * (b.reclaimable_bytes as u128);
                score_b.cmp(&score_a)
            })
            .then_with(|| b.reclaimable_bytes.cmp(&a.reclaimable_bytes))
    });

    let mut accumulated: u64 = 0;
    let mut relocation_budget_used: u64 = 0;
    for step in &mut candidates {
        let want_more = target_free_bytes == 0 || accumulated < target_free_bytes;
        if !want_more {
            step.selected = false;
            continue;
        }
        if matches!(step.kind, PlanStepKind::RelocateFolder { .. }) {
            if let Some(budget) = target_drive_budget_bytes {
                if relocation_budget_used.saturating_add(step.reclaimable_bytes) > budget {
                    step.selected = false;
                    continue;
                }
                relocation_budget_used =
                    relocation_budget_used.saturating_add(step.reclaimable_bytes);
            }
        }
        step.selected = true;
        accumulated = accumulated.saturating_add(step.reclaimable_bytes);
    }
    candidates
}

/// Executes the selected steps of an `AutopilotPlan` in safest deterministic order and records
/// a durable `plan_sessions` audit entry in SQLite WAL (default options, no progress callback).
pub fn execute_autopilot_plan(
    db: &Database,
    plan: &AutopilotPlan,
    selected_step_ids: &[String],
    ctrl: &TransferControl,
) -> Result<PlanExecutionReport> {
    execute_autopilot_plan_with_options(
        db,
        plan,
        selected_step_ids,
        ctrl,
        &PlanExecutionOptions::default(),
        None,
    )
}

/// Bridges `TransferEngine` per-file progress callbacks into `PlanProgressCallback` so the UI
/// renders live percentage, MB/s throughput, ETA, and pause state during multi-step Autopilot runs.
struct StepProgressBridge<'a> {
    cb: &'a dyn PlanProgressCallback,
    session_id: String,
    step_index: usize,
    total_steps: usize,
    step: &'a AutopilotPlanStep,
    completed_before_bytes: u64,
    overall_bytes_total: u64,
    ctrl: &'a TransferControl,
}

impl ProgressCallback for StepProgressBridge<'_> {
    fn on_stage_changed(&self, _job_id: &str, _from: JobStatus, to: JobStatus, _message: &str) {
        self.cb.on_step_progress(AutopilotStepProgress {
            session_id: self.session_id.clone(),
            step_index: self.step_index,
            total_steps: self.total_steps,
            step_id: self.step.id.clone(),
            step_title_vi: self.step.title_vi.clone(),
            step_title_en: self.step.title_en.clone(),
            stage: to.as_str().to_string(),
            step_bytes_done: 0,
            step_bytes_total: self.step.reclaimable_bytes,
            overall_bytes_done: self.completed_before_bytes,
            overall_bytes_total: self.overall_bytes_total,
            speed_bytes_per_sec: 0,
            eta_seconds: None,
            paused: self.ctrl.is_paused(),
        });
    }

    fn on_progress(&self, progress: &TransferProgress) {
        let step_done = progress.copied_bytes.min(progress.total_bytes.max(1));
        let overall_done = self
            .completed_before_bytes
            .saturating_add(step_done)
            .min(self.overall_bytes_total.max(step_done));
        self.cb.on_step_progress(AutopilotStepProgress {
            session_id: self.session_id.clone(),
            step_index: self.step_index,
            total_steps: self.total_steps,
            step_id: self.step.id.clone(),
            step_title_vi: self.step.title_vi.clone(),
            step_title_en: self.step.title_en.clone(),
            stage: progress.stage.as_str().to_string(),
            step_bytes_done: step_done,
            step_bytes_total: progress.total_bytes.max(self.step.reclaimable_bytes),
            overall_bytes_done: overall_done,
            overall_bytes_total: self.overall_bytes_total,
            speed_bytes_per_sec: progress.speed_bytes_per_sec.max(0.0) as u64,
            eta_seconds: progress.eta_seconds.map(|s| s.max(0.0) as u64),
            paused: self.ctrl.is_paused(),
        });
    }
}

/// Executes an `AutopilotPlan` with full real-time progress streaming, Pause/Resume/Cancel,
/// Safety Net 24h setting adherence, and `LockResolveModal` process-lock reporting.
pub fn execute_autopilot_plan_with_options(
    db: &Database,
    plan: &AutopilotPlan,
    selected_step_ids: &[String],
    ctrl: &TransferControl,
    options: &PlanExecutionOptions,
    callback: Option<&dyn PlanProgressCallback>,
) -> Result<PlanExecutionReport> {
    let selected_set: HashSet<&str> = selected_step_ids.iter().map(String::as_str).collect();
    let chosen: Vec<&AutopilotPlanStep> = plan
        .steps
        .iter()
        .filter(|s| {
            if selected_set.is_empty() {
                s.selected
            } else {
                selected_set.contains(s.id.as_str())
            }
        })
        .collect();

    let session_id = uuid::Uuid::new_v4().to_string();
    let planned_bytes: u64 = chosen.iter().map(|s| s.reclaimable_bytes).sum();
    let total_steps = chosen.len();
    let initial_session = PlanSessionRecord {
        id: session_id.clone(),
        goal_label: format!(
            "Free {} on {}",
            fmt_gb(plan.target_free_bytes),
            plan.source_drive
        ),
        requested_bytes: plan.target_free_bytes,
        planned_bytes,
        reclaimed_bytes: 0,
        status: "RUNNING".into(),
        steps_json: serde_json::to_string(&chosen).unwrap_or_else(|_| "[]".into()),
        created_at: Utc::now(),
        completed_at: None,
    };
    let _ = db.insert_plan_session(&initial_session);

    let mut outcomes = Vec::with_capacity(total_steps);
    let mut relocated_ids = Vec::new();
    let mut total_reclaimed = 0u64;
    let mut completed_before_bytes = 0u64;
    let mut succeeded_count = 0usize;
    let mut failed_count = 0usize;
    let mut cancelled = false;
    let engine = TransferEngine::new(db.clone());

    for (idx, step) in chosen.iter().enumerate() {
        // Cooperative Pause/Cancel check before starting each step
        while ctrl.is_paused() && !ctrl.is_cancelled() {
            if let Some(cb) = callback {
                cb.on_step_progress(AutopilotStepProgress {
                    session_id: session_id.clone(),
                    step_index: idx,
                    total_steps,
                    step_id: step.id.clone(),
                    step_title_vi: step.title_vi.clone(),
                    step_title_en: step.title_en.clone(),
                    stage: "PAUSED".into(),
                    step_bytes_done: 0,
                    step_bytes_total: step.reclaimable_bytes,
                    overall_bytes_done: completed_before_bytes,
                    overall_bytes_total: planned_bytes,
                    speed_bytes_per_sec: 0,
                    eta_seconds: None,
                    paused: true,
                });
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }

        if ctrl.is_cancelled() {
            cancelled = true;
            break;
        }

        if let Some(cb) = callback {
            cb.on_step_progress(AutopilotStepProgress {
                session_id: session_id.clone(),
                step_index: idx,
                total_steps,
                step_id: step.id.clone(),
                step_title_vi: step.title_vi.clone(),
                step_title_en: step.title_en.clone(),
                stage: "STARTING".into(),
                step_bytes_done: 0,
                step_bytes_total: step.reclaimable_bytes,
                overall_bytes_done: completed_before_bytes,
                overall_bytes_total: planned_bytes,
                speed_bytes_per_sec: 0,
                eta_seconds: Some(step.estimated_seconds),
                paused: false,
            });
        }

        match &step.kind {
            PlanStepKind::CleanSafeCache {
                cache_id,
                use_recycle_bin,
            } => match clean_safe_caches(std::slice::from_ref(cache_id), *use_recycle_bin) {
                Ok(res) => {
                    total_reclaimed = total_reclaimed.saturating_add(res.cleaned_bytes);
                    succeeded_count += 1;
                    outcomes.push(PlanStepOutcome {
                        step_id: step.id.clone(),
                        title: step.title_en.clone(),
                        succeeded: true,
                        reclaimed_bytes: res.cleaned_bytes,
                        relocated_item_id: None,
                        error: res.failures.first().map(|f| f.reason.clone()),
                        locking_processes: None,
                    });
                }
                Err(e) => {
                    failed_count += 1;
                    outcomes.push(PlanStepOutcome {
                        step_id: step.id.clone(),
                        title: step.title_en.clone(),
                        succeeded: false,
                        reclaimed_bytes: 0,
                        relocated_item_id: None,
                        error: Some(e.to_string()),
                        locking_processes: None,
                    });
                }
            },
            PlanStepKind::HardlinkDuplicates {
                keep_path,
                duplicate_paths,
            } => {
                let req = DedupResolutionRequest {
                    keep_path: keep_path.clone(),
                    duplicate_paths: duplicate_paths.clone(),
                    action: DedupAction::Hardlink,
                };
                match resolve_duplicates(&req) {
                    Ok(res) if res.failures.is_empty() => {
                        total_reclaimed = total_reclaimed.saturating_add(res.reclaimed_bytes);
                        succeeded_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: true,
                            reclaimed_bytes: res.reclaimed_bytes,
                            relocated_item_id: None,
                            error: None,
                            locking_processes: None,
                        });
                    }
                    Ok(res) => {
                        failed_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: false,
                            reclaimed_bytes: res.reclaimed_bytes,
                            relocated_item_id: None,
                            error: res.failures.first().map(|f| f.reason.clone()),
                            locking_processes: None,
                        });
                    }
                    Err(e) => {
                        failed_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: false,
                            reclaimed_bytes: 0,
                            relocated_item_id: None,
                            error: Some(e.to_string()),
                            locking_processes: None,
                        });
                    }
                }
            }
            PlanStepKind::RelocateFolder {
                source_path,
                target_path,
                mode,
                known_folder_guid,
            } => {
                let job_req = JobRequest {
                    source_path: source_path.clone(),
                    target_path: target_path.clone(),
                    mode: *mode,
                    verify_level: VerifyLevel::Blake3,
                    keep_safety_backup: options.keep_safety_backup,
                    known_folder_guid: known_folder_guid.clone(),
                };
                let bridge = callback.map(|cb| StepProgressBridge {
                    cb,
                    session_id: session_id.clone(),
                    step_index: idx,
                    total_steps,
                    step,
                    completed_before_bytes,
                    overall_bytes_total: planned_bytes,
                    ctrl,
                });
                let exec_res = match db.create_job(&job_req) {
                    Err(e) => Err(e),
                    Ok(job) => loop {
                        let cb_ref = bridge.as_ref().map(|b| b as &dyn ProgressCallback);
                        match engine.execute_job(&job.id, ctrl, cb_ref) {
                            Err(DriveShiftError::Paused) => {
                                while ctrl.is_paused() && !ctrl.is_cancelled() {
                                    if let Some(cb) = callback {
                                        cb.on_step_progress(AutopilotStepProgress {
                                            session_id: session_id.clone(),
                                            step_index: idx,
                                            total_steps,
                                            step_id: step.id.clone(),
                                            step_title_vi: step.title_vi.clone(),
                                            step_title_en: step.title_en.clone(),
                                            stage: "PAUSED".into(),
                                            step_bytes_done: 0,
                                            step_bytes_total: step.reclaimable_bytes,
                                            overall_bytes_done: completed_before_bytes,
                                            overall_bytes_total: planned_bytes,
                                            speed_bytes_per_sec: 0,
                                            eta_seconds: None,
                                            paused: true,
                                        });
                                    }
                                    std::thread::sleep(std::time::Duration::from_millis(120));
                                }
                                if ctrl.is_cancelled() {
                                    let _ = engine.cancel_job(&job.id, true);
                                    break Err(DriveShiftError::Cancelled);
                                }
                                continue;
                            }
                            Err(DriveShiftError::Cancelled) => {
                                let _ = engine.cancel_job(&job.id, true);
                                break Err(DriveShiftError::Cancelled);
                            }
                            other => break other,
                        }
                    },
                };
                match exec_res {
                    Ok(done)
                        if done.status == JobStatus::Completed
                            || done.status == JobStatus::SafetyHold =>
                    {
                        let rel_id = db
                            .list_relocated_items()
                            .ok()
                            .and_then(|items| {
                                items
                                    .into_iter()
                                    .find(|it| it.job_id == done.id)
                                    .map(|it| it.id)
                            });
                        if let Some(ref rid) = rel_id {
                            relocated_ids.push(rid.clone());
                        }
                        total_reclaimed = total_reclaimed.saturating_add(done.total_bytes);
                        succeeded_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: true,
                            reclaimed_bytes: done.total_bytes,
                            relocated_item_id: rel_id,
                            error: None,
                            locking_processes: None,
                        });
                    }
                    Ok(done) => {
                        failed_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: false,
                            reclaimed_bytes: 0,
                            relocated_item_id: None,
                            error: done
                                .error_message
                                .or_else(|| Some(format!("Job ended with {:?}", done.status))),
                            locking_processes: None,
                        });
                    }
                    Err(DriveShiftError::Cancelled) => {
                        cancelled = true;
                        break;
                    }
                    Err(DriveShiftError::LockedByProcesses { path, processes }) => {
                        if let Some(cb) = callback {
                            cb.on_step_locked(&step.id, &path.to_string_lossy(), &processes);
                        }
                        failed_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: false,
                            reclaimed_bytes: 0,
                            relocated_item_id: None,
                            error: Some(format!(
                                "Đang bị khóa bởi {} tiến trình ({})",
                                processes.len(),
                                processes
                                    .iter()
                                    .map(|p| p.name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )),
                            locking_processes: Some(processes),
                        });
                    }
                    Err(e) => {
                        failed_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: false,
                            reclaimed_bytes: 0,
                            relocated_item_id: None,
                            error: Some(e.to_string()),
                            locking_processes: None,
                        });
                    }
                }
            }
            PlanStepKind::CleanLeftoverFolder { folder_path, .. } => {
                match recycle_leftover_folders(std::slice::from_ref(folder_path)) {
                    Ok(res) if res.recycled_count > 0 && res.failures.is_empty() => {
                        total_reclaimed = total_reclaimed.saturating_add(res.cleaned_bytes);
                        succeeded_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: true,
                            reclaimed_bytes: res.cleaned_bytes,
                            relocated_item_id: None,
                            error: None,
                            locking_processes: None,
                        });
                    }
                    Ok(res) => {
                        failed_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: false,
                            reclaimed_bytes: res.cleaned_bytes,
                            relocated_item_id: None,
                            error: res
                                .failures
                                .first()
                                .map(|f| f.reason.clone())
                                .or_else(|| Some("Không thể đưa thư mục tàn dư vào Thùng rác.".into())),
                            locking_processes: None,
                        });
                    }
                    Err(e) => {
                        failed_count += 1;
                        outcomes.push(PlanStepOutcome {
                            step_id: step.id.clone(),
                            title: step.title_en.clone(),
                            succeeded: false,
                            reclaimed_bytes: 0,
                            relocated_item_id: None,
                            error: Some(e.to_string()),
                            locking_processes: None,
                        });
                    }
                }
            }
            PlanStepKind::CompressFolderLzx {
                folder_path,
                algorithm,
            } => match compress_folder_in_place(
                Path::new(folder_path),
                *algorithm,
                true,
                &ctrl.cancel_flag(),
            ) {
                Ok(res) => {
                    total_reclaimed = total_reclaimed.saturating_add(res.bytes_saved);
                    succeeded_count += 1;
                    outcomes.push(PlanStepOutcome {
                        step_id: step.id.clone(),
                        title: step.title_en.clone(),
                        succeeded: true,
                        reclaimed_bytes: res.bytes_saved,
                        relocated_item_id: None,
                        error: None,
                        locking_processes: None,
                    });
                }
                Err(DriveShiftError::Cancelled) => {
                    cancelled = true;
                    break;
                }
                Err(e) => {
                    failed_count += 1;
                    outcomes.push(PlanStepOutcome {
                        step_id: step.id.clone(),
                        title: step.title_en.clone(),
                        succeeded: false,
                        reclaimed_bytes: 0,
                        relocated_item_id: None,
                        error: Some(e.to_string()),
                        locking_processes: None,
                    });
                }
            },
        }

        completed_before_bytes = completed_before_bytes.saturating_add(step.reclaimable_bytes);
        if let Some(cb) = callback {
            cb.on_step_progress(AutopilotStepProgress {
                session_id: session_id.clone(),
                step_index: idx,
                total_steps,
                step_id: step.id.clone(),
                step_title_vi: step.title_vi.clone(),
                step_title_en: step.title_en.clone(),
                stage: "STEP_DONE".into(),
                step_bytes_done: step.reclaimable_bytes,
                step_bytes_total: step.reclaimable_bytes,
                overall_bytes_done: completed_before_bytes.min(planned_bytes),
                overall_bytes_total: planned_bytes,
                speed_bytes_per_sec: 0,
                eta_seconds: None,
                paused: false,
            });
        }
    }

    let final_status = if cancelled {
        "CANCELLED"
    } else if failed_count == 0 {
        "COMPLETED"
    } else if succeeded_count > 0 {
        "PARTIAL"
    } else {
        "FAILED"
    };
    let _ = db.complete_plan_session(
        &session_id,
        final_status,
        total_reclaimed,
        &serde_json::to_string(&outcomes).unwrap_or_else(|_| "[]".into()),
    );

    Ok(PlanExecutionReport {
        session_id,
        succeeded_count,
        failed_count,
        cancelled,
        total_reclaimed_bytes: total_reclaimed,
        relocated_ids,
        outcomes,
    })
}

/// Rolls back all folder relocations recorded in a previous Autopilot `plan_sessions` entry
/// in reverse order using full BLAKE3 disk verification.
pub fn rollback_plan_session(
    db: &Database,
    session_id: &str,
    ctrl: &TransferControl,
) -> Result<PlanRollbackReport> {
    let session = db
        .get_plan_session(session_id)?
        .ok_or_else(|| DriveShiftError::NotFound(format!("Plan session '{session_id}'")))?;

    let outcomes: Vec<PlanStepOutcome> =
        serde_json::from_str(&session.steps_json).unwrap_or_default();

    let engine = TransferEngine::new(db.clone());
    let mut restored_count = 0usize;
    let mut failed_count = 0usize;
    let mut skipped_non_relocation_count = 0usize;
    let mut errors = Vec::new();

    for outcome in outcomes.iter().rev() {
        if !outcome.succeeded {
            continue;
        }
        let Some(ref rel_id) = outcome.relocated_item_id else {
            skipped_non_relocation_count += 1;
            continue;
        };
        match engine.restore_relocated_item(rel_id, ctrl, None) {
            Ok(_) => {
                restored_count += 1;
            }
            Err(e) => {
                failed_count += 1;
                errors.push(format!("{}: {e}", outcome.title));
            }
        }
    }

    let next_status = if failed_count == 0 && restored_count > 0 {
        "ROLLED_BACK"
    } else if restored_count > 0 {
        "PARTIAL_ROLLBACK"
    } else {
        &session.status
    };
    if next_status != session.status {
        let _ = db.update_plan_session_status(session_id, next_status);
    }

    Ok(PlanRollbackReport {
        session_id: session_id.to_string(),
        restored_count,
        failed_count,
        skipped_non_relocation_count,
        errors,
    })
}

fn cache_to_step(c: &SafeCacheCandidate) -> AutopilotPlanStep {
    let score = if c.recommended_default { 98 } else { 92 };
    AutopilotPlanStep {
        id: format!("cache-{}", c.id),
        kind: PlanStepKind::CleanSafeCache {
            cache_id: c.id.clone(),
            use_recycle_bin: true,
        },
        title_vi: c.name_vi.clone(),
        title_en: c.name_en.clone(),
        reason_vi: format!(
            "{} (Chuyển vào Thùng rác, khôi phục được).",
            c.description_vi
        ),
        reason_en: format!("{} (Sent to Recycle Bin, reversible).", c.description_en),
        path: c.path.clone(),
        reclaimable_bytes: c.size_bytes,
        safety_score: score,
        reversible: true,
        requires_app_close: false,
        selected: false,
        estimated_seconds: (c.size_bytes / (300 * 1024 * 1024)).max(1),
    }
}

fn preset_to_step(
    p: &DetectedPreset,
    vault_root: &Path,
    used_targets: &mut HashSet<String>,
) -> Option<AutopilotPlanStep> {
    let src_path = Path::new(&p.path);
    let base = src_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())?;
    let mut candidate_target = vault_root.join(&base);
    let mut suffix = 2u32;
    while !used_targets.insert(candidate_target.to_string_lossy().to_ascii_lowercase()) {
        candidate_target = vault_root.join(format!("{base}_{suffix}"));
        suffix += 1;
    }

    let known_guid = if p.recommended_mode == MoveMode::KnownFolder {
        detect_known_folder(src_path).map(|d| d.guid_str.to_string())
    } else {
        None
    };

    let (safety_score, requires_app_close) = match p.safety {
        PresetSafety::Recommended => (88, false),
        PresetSafety::Safe => (80, false),
        PresetSafety::Caution => (64, true),
    };

    Some(AutopilotPlanStep {
        id: format!("relocate-{}", p.id),
        kind: PlanStepKind::RelocateFolder {
            source_path: p.path.clone(),
            target_path: candidate_target.to_string_lossy().into_owned(),
            mode: p.recommended_mode,
            known_folder_guid: known_guid,
        },
        title_vi: format!("Chuyển {}", p.name),
        title_en: format!("Relocate {}", p.name),
        reason_vi: p.description_vi.clone(),
        reason_en: p.description_en.clone(),
        path: p.path.clone(),
        reclaimable_bytes: p.size_bytes,
        safety_score,
        reversible: true,
        requires_app_close,
        selected: false,
        // Estimate ~250 MB/s conservative copy+verify throughput
        estimated_seconds: (p.size_bytes / (250 * 1024 * 1024)).max(2),
    })
}

fn leftover_to_step(c: &LeftoverCandidate) -> AutopilotPlanStep {
    AutopilotPlanStep {
        id: c.id.clone(),
        kind: PlanStepKind::CleanLeftoverFolder {
            folder_path: c.path.clone(),
            use_recycle_bin: true,
        },
        title_vi: format!("Dọn tàn dư app đã gỡ ({})", c.name),
        title_en: format!("Clean orphaned leftover ({})", c.name),
        reason_vi: c.reason_vi.clone(),
        reason_en: c.reason_en.clone(),
        path: c.path.clone(),
        reclaimable_bytes: c.size_bytes,
        safety_score: 86,
        reversible: true,
        requires_app_close: false,
        selected: false,
        estimated_seconds: (c.size_bytes / (300 * 1024 * 1024)).max(1),
    }
}

fn preset_to_wof_compress_step(p: &DetectedPreset) -> AutopilotPlanStep {
    // Conservative 25% space savings estimate for transparent NTFS WOF XPRESS8K compression
    let est_savings = (p.size_bytes / 4).max(1);
    AutopilotPlanStep {
        id: format!("compress-{}", p.id),
        kind: PlanStepKind::CompressFolderLzx {
            folder_path: p.path.clone(),
            algorithm: CompressionAlgorithm::Xpress8k,
        },
        title_vi: format!("Nén trong suốt tại chỗ ({})", p.name),
        title_en: format!("In-place NTFS compress ({})", p.name),
        reason_vi:
            "Nén NTFS WOF XPRESS8K tại chỗ trên ổ C: — không đổi đường dẫn, không cần ổ thứ 2, giải nén 1 chạm."
                .into(),
        reason_en:
            "In-place NTFS WOF XPRESS8K compression on C: — zero path changes, works on single-drive PCs, 1-click reversible."
                .into(),
        path: p.path.clone(),
        reclaimable_bytes: est_savings,
        safety_score: 90,
        reversible: true,
        requires_app_close: false,
        selected: false,
        estimated_seconds: (p.size_bytes / (120 * 1024 * 1024)).max(2),
    }
}

fn strategy_allows_preset(strategy: SolveStrategy, safety: PresetSafety) -> bool {
    match strategy {
        SolveStrategy::Conservative => matches!(safety, PresetSafety::Recommended),
        SolveStrategy::Balanced => matches!(safety, PresetSafety::Recommended | PresetSafety::Safe),
        SolveStrategy::Maximum => true,
    }
}

fn safety_tier(score: u8) -> u8 {
    if score >= 90 {
        3
    } else if score >= 75 {
        2
    } else {
        1
    }
}

fn normalize_drive_letter(input: &str) -> char {
    input
        .trim()
        .chars()
        .find(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('C')
}

fn drive_matches(path: &str, letter: char) -> bool {
    path.trim()
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase() == letter)
        .unwrap_or(false)
}

fn fmt_gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}
