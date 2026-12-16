use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use drive_core::autopilot::{
    apply_volume_auto_relink as core_apply_volume_auto_relink,
    ensure_default_rules as core_ensure_default_rules,
    evaluate_autopilot_rules as core_evaluate_autopilot_rules,
    scan_volume_relink_opportunities as core_scan_volume_relink, AutopilotRule,
    RuleEvaluationReport, VolumeRelinkCandidate,
};
use drive_core::cleaner::{
    clean_safe_caches as core_clean_safe_caches, discover_safe_caches as core_discover_safe_caches,
    CacheCleanResult, SafeCacheCandidate,
};
use drive_core::dedup::{
    resolve_duplicates as core_resolve_duplicates, scan_duplicates as core_scan_duplicates,
    DedupResolutionRequest, DedupResolutionResult, DuplicateScanReport,
};
use drive_core::engine::{ProgressCallback, TransferControl, TransferEngine};
use drive_core::error::DriveShiftError;
use drive_core::growth::{
    capture_storage_snapshot as core_capture_storage_snapshot,
    compute_growth_diff as core_compute_growth_diff, StorageGrowthReport, StorageSnapshotSummary,
};
use drive_core::intent::{parse_command_intent as core_parse_command_intent, ParsedIntent};
use drive_core::models::{
    CloseResult, DriveInfo, DropInspection, InterruptedJobInfo, JobRequest, JobStatus,
    LockingProcess, MoveMode, RecoveryAction, RelocatedItem, SafetyIssue, TransferJob,
    TransferProgress, VerifyLevel,
};
use drive_core::presets::{discover_presets as core_discover_presets, DetectedPreset};
use drive_core::safety::{
    evaluate_safety_rules, inspect_drop_fast as core_inspect_drop_fast, validate_queue_consistency,
};
use drive_core::scanner::{calculate_path_size, scan_candidates, ScannedCandidate};
use drive_core::solver::{
    execute_autopilot_plan as core_execute_autopilot_plan,
    solve_storage_goal as core_solve_storage_goal, AutopilotPlan, PlanExecutionReport,
    PlanSessionRecord, SolveGoalRequest,
};
use drive_core::vault_portable::{
    inspect_portable_vault as core_inspect_portable_vault,
    reattach_portable_vault as core_reattach_portable_vault,
    sync_portable_vault_manifest as core_sync_portable_vault_manifest, PortableVaultInspection,
    ReattachSummary,
};
use drive_core::watchdog::{
    discover_launchable_exe as core_discover_launchable_exe,
    launch_and_watch_exe as core_launch_and_watch_exe, WatchdogReport,
};
use drive_core::win_api::context_menu::{
    is_ephemeral_exe_path, is_explorer_context_menu_enabled, set_explorer_context_menu,
};
use drive_core::win_api::drives::{get_drive_info_for_path, list_drives};
use drive_core::win_api::extended_path::{normalize_for_compare, strip_extended_prefix};
use drive_core::win_api::known_folder::detect_known_folder;
use drive_core::win_api::locks::{close_locking_processes, find_locking_processes};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: String,
    pub message: String,
    pub locking_processes: Option<Vec<LockingProcess>>,
}

impl From<DriveShiftError> for CommandError {
    fn from(err: DriveShiftError) -> Self {
        let code = err.code().to_string();
        let message = err.to_string();
        let locking_processes = match err {
            DriveShiftError::LockedByProcesses { processes, .. } => Some(processes),
            _ => None,
        };
        Self {
            code,
            message,
            locking_processes,
        }
    }
}

impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self {
            code: "INTERNAL_ERROR".into(),
            message,
            locking_processes: None,
        }
    }
}

fn default_language() -> String {
    "vi".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub default_target_root: String,
    pub default_verify_level: VerifyLevel,
    pub default_keep_safety_backup: bool,
    pub theme: String, // "system" | "light" | "dark"
    #[serde(default = "default_language")]
    pub language: String, // "vi" | "en"
    #[serde(default)]
    pub minimize_to_tray: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppBootstrapInfo {
    pub app_version: String,
    pub db_path: String,
    pub user_profile_path: String,
    pub local_app_data_path: String,
    pub roaming_app_data_path: String,
    pub settings: AppSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DropSizeUpdatedEvent {
    source_path: String,
    size_bytes: u64,
    file_count: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DropLocksUpdatedEvent {
    source_path: String,
    locking_processes: Vec<LockingProcess>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StageChangedEvent {
    job_id: String,
    from_stage: JobStatus,
    to_stage: JobStatus,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TransferBlockedEvent {
    job_id: String,
    source_path: String,
    code: String,
    reason: String,
    locking_processes: Vec<LockingProcess>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TransferDoneEvent {
    job: TransferJob,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TransferFailedEvent {
    job_id: String,
    code: String,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScannerCompletedEvent {
    scan_id: String,
    scan_root: String,
    candidates: Vec<ScannedCandidate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScannerErrorEvent {
    scan_id: String,
    message: String,
}

struct TauriProgressSink {
    app: AppHandle,
}

impl ProgressCallback for TauriProgressSink {
    fn on_stage_changed(&self, job_id: &str, from: JobStatus, to: JobStatus, message: &str) {
        let _ = self.app.emit(
            "transfer:stage_changed",
            StageChangedEvent {
                job_id: job_id.to_string(),
                from_stage: from,
                to_stage: to,
                message: message.to_string(),
            },
        );
    }

    fn on_progress(&self, progress: &TransferProgress) {
        let _ = self.app.emit("transfer:progress", progress);
    }
}

fn compute_default_target_root() -> String {
    if let Ok(drives) = list_drives() {
        // Prefer fixed non-system NTFS drive with the MOST free space (smart for 3+ drive PCs!)
        if let Some(best_ntfs) = drives
            .iter()
            .filter(|d| !d.is_system_drive && d.supports_junction)
            .max_by_key(|d| d.free_bytes)
        {
            return format!(r"{}:\DriveShift_Vault", best_ntfs.letter);
        }
        if let Some(best_any) = drives
            .iter()
            .filter(|d| !d.is_system_drive)
            .max_by_key(|d| d.free_bytes)
        {
            return format!(r"{}:\DriveShift_Vault", best_any.letter);
        }
    }
    r"D:\DriveShift_Vault".into()
}

fn load_settings(state: &AppState) -> AppSettings {
    let default_target_root = state
        .db
        .get_setting("default_target_root")
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(compute_default_target_root);

    let default_verify_level = state
        .db
        .get_setting("default_verify_level")
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok())
        .unwrap_or(VerifyLevel::Blake3);

    let default_keep_safety_backup = state
        .db
        .get_setting("default_keep_safety_backup")
        .ok()
        .flatten()
        .map(|s| s == "true")
        .unwrap_or(false);

    let theme = state
        .db
        .get_setting("theme")
        .ok()
        .flatten()
        .unwrap_or_else(|| "system".into());

    let language = state
        .db
        .get_setting("language")
        .ok()
        .flatten()
        .filter(|s| s == "vi" || s == "en")
        .unwrap_or_else(default_language);

    let minimize_to_tray = state
        .db
        .get_setting("minimize_to_tray")
        .ok()
        .flatten()
        .map(|s| s == "true")
        .unwrap_or(false);

    AppSettings {
        default_target_root,
        default_verify_level,
        default_keep_safety_backup,
        theme,
        language,
        minimize_to_tray,
    }
}

#[tauri::command]
pub async fn get_app_info(state: State<'_, AppState>) -> Result<AppBootstrapInfo, CommandError> {
    let db_path = state.db_path.to_string_lossy().to_string();
    let settings = load_settings(&state);
    Ok(AppBootstrapInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        db_path,
        user_profile_path: std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users".into()),
        local_app_data_path: std::env::var("LOCALAPPDATA").unwrap_or_default(),
        roaming_app_data_path: std::env::var("APPDATA").unwrap_or_default(),
        settings,
    })
}

#[tauri::command]
pub async fn get_drives() -> Result<Vec<DriveInfo>, CommandError> {
    tokio::task::spawn_blocking(list_drives)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn inspect_drop_fast(
    app: AppHandle,
    paths: Vec<String>,
    target_root: String,
    existing_targets: Vec<String>,
) -> Result<Vec<DropInspection>, CommandError> {
    let results = tokio::task::spawn_blocking(move || {
        let mut taken: HashSet<String> = existing_targets
            .into_iter()
            .map(|t| normalize_for_compare(Path::new(&t)))
            .collect();

        let mut inspections = Vec::with_capacity(paths.len());
        let root_path = PathBuf::from(&target_root);

        for raw in paths {
            let p = PathBuf::from(&raw);
            if let Ok(insp) = core_inspect_drop_fast(&p, &root_path, &taken) {
                taken.insert(normalize_for_compare(Path::new(
                    &insp.suggested_target_path,
                )));
                inspections.push(insp);
            }
        }
        inspections
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?;

    // Kick off non-blocking background size + lock inspection for each dropped item
    for insp in &results {
        let app_clone = app.clone();
        let src_str = insp.source_path.clone();
        let is_dir = insp.is_dir;
        tokio::task::spawn_blocking(move || {
            let p = Path::new(&src_str);
            if is_dir {
                let cancel = Arc::new(AtomicBool::new(false));
                if let Ok(calc) = calculate_path_size(p, &cancel) {
                    let _ = app_clone.emit(
                        "drop:size_updated",
                        DropSizeUpdatedEvent {
                            source_path: src_str.clone(),
                            size_bytes: calc.size_bytes,
                            file_count: calc.file_count,
                        },
                    );
                }
            }
            if let Ok(locks) = find_locking_processes(p) {
                let _ = app_clone.emit(
                    "drop:locks_updated",
                    DropLocksUpdatedEvent {
                        source_path: src_str,
                        locking_processes: locks,
                    },
                );
            }
        });
    }

    Ok(results)
}

#[tauri::command]
pub async fn re_evaluate_item(
    source_path: String,
    target_path: String,
    mode: MoveMode,
) -> Result<Vec<SafetyIssue>, CommandError> {
    tokio::task::spawn_blocking(move || {
        let src = PathBuf::from(&source_path);
        let dst = PathBuf::from(&target_path);
        let is_dir = std::fs::symlink_metadata(&src)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        let is_known = is_dir && detect_known_folder(&src).is_some();
        let src_drive = get_drive_info_for_path(&src).ok();
        let dst_drive = get_drive_info_for_path(&dst).ok();
        evaluate_safety_rules(
            &src,
            &dst,
            is_dir,
            mode,
            is_known,
            src_drive.as_ref(),
            dst_drive.as_ref(),
        )
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn check_locks(path: String) -> Result<Vec<LockingProcess>, CommandError> {
    tokio::task::spawn_blocking(move || find_locking_processes(Path::new(&path)))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn close_locking_apps(
    pids: Vec<u32>,
    force: bool,
) -> Result<Vec<CloseResult>, CommandError> {
    tokio::task::spawn_blocking(move || close_locking_processes(&pids, force, 4000))
        .await
        .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn enqueue_jobs(
    state: State<'_, AppState>,
    items: Vec<JobRequest>,
) -> Result<Vec<TransferJob>, CommandError> {
    validate_queue_consistency(&items)?;
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let mut created = Vec::with_capacity(items.len());
        for req in &items {
            created.push(db.create_job(req)?);
        }
        Ok::<_, DriveShiftError>(created)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_jobs(state: State<'_, AppState>) -> Result<Vec<TransferJob>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || db.list_jobs())
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn remove_job(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<bool, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || db.delete_queued_job(&job_id))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn start_queue(app: AppHandle, state: State<'_, AppState>) -> Result<(), CommandError> {
    if state
        .queue_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(());
    }

    let db = state.db.clone();
    let queue_flag = state.queue_running.clone();
    let queued = tokio::task::spawn_blocking({
        let db = db.clone();
        move || db.list_queued_jobs()
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))??;

    // Pre-register controls for all queued jobs
    let controls: Vec<(String, TransferControl)> = queued
        .iter()
        .map(|j| (j.id.clone(), state.get_or_create_control(&j.id)))
        .collect();

    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db.clone());
        let sink = TauriProgressSink { app: app.clone() };

        for (job_id, ctrl) in controls {
            let result = engine.execute_job(&job_id, &ctrl, Some(&sink));
            emit_job_outcome(&app, &db, &job_id, result);
        }

        queue_flag.store(false, Ordering::SeqCst);
        let _ = app.emit("queue:finished", ());
    });

    Ok(())
}

#[tauri::command]
pub async fn pause_job(state: State<'_, AppState>, job_id: String) -> Result<(), CommandError> {
    let ctrl = state.get_or_create_control(&job_id);
    ctrl.request_pause();
    Ok(())
}

#[tauri::command]
pub async fn resume_job(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), CommandError> {
    let ctrl = state.get_or_create_control(&job_id);
    ctrl.clear_pause();
    let db = state.db.clone();

    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db.clone());
        let sink = TauriProgressSink { app: app.clone() };
        let res = engine.execute_job(&job_id, &ctrl, Some(&sink));
        emit_job_outcome(&app, &db, &job_id, res);
        let _ = app.emit("queue:finished", ());
    });
    Ok(())
}

#[tauri::command]
pub async fn cancel_job(
    state: State<'_, AppState>,
    job_id: String,
    cleanup_partial: bool,
) -> Result<(), CommandError> {
    let ctrl = state.get_or_create_control(&job_id);
    ctrl.request_cancel();
    state.remove_control(&job_id);

    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db);
        let _ = engine.cancel_job(&job_id, cleanup_partial);
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?;

    Ok(())
}

#[tauri::command]
pub async fn get_interrupted_jobs(
    state: State<'_, AppState>,
) -> Result<Vec<InterruptedJobInfo>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db);
        engine.inspect_interrupted_jobs()
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn recover_interrupted_job(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    action: RecoveryAction,
) -> Result<TransferJob, CommandError> {
    let db = state.db.clone();
    let ctrl = state.get_or_create_control(&job_id);
    ctrl.clear_pause();

    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db);
        let sink = TauriProgressSink { app };
        engine.recover_job(&job_id, action, &ctrl, Some(&sink))
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn purge_safety_backup(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<u64, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db);
        engine.purge_safety_backup(&job_id)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_relocated(
    state: State<'_, AppState>,
) -> Result<Vec<RelocatedItem>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db);
        engine.recheck_vault_health()
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn relink_relocated_item(
    state: State<'_, AppState>,
    relocated_id: String,
    new_target_path: String,
) -> Result<RelocatedItem, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db);
        engine.relink_relocated_item(&relocated_id, Path::new(&new_target_path))
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn restore_item(
    app: AppHandle,
    state: State<'_, AppState>,
    relocated_id: String,
) -> Result<TransferJob, CommandError> {
    let db = state.db.clone();
    let ctrl = TransferControl::new();

    tokio::task::spawn_blocking(move || {
        let engine = TransferEngine::new(db);
        let sink = TauriProgressSink { app };
        engine.restore_relocated_item(&relocated_id, &ctrl, Some(&sink))
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn scan_drive(
    app: AppHandle,
    state: State<'_, AppState>,
    scan_root: String,
    min_size_mb: u64,
) -> Result<String, CommandError> {
    let scan_id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut guard = state.scan_cancels.lock().expect("scan mutex poisoned");
        guard.insert(scan_id.clone(), cancel.clone());
    }

    let id_clone = scan_id.clone();
    let min_bytes = min_size_mb.saturating_mul(1024 * 1024);

    tokio::task::spawn_blocking(move || {
        let root = PathBuf::from(&scan_root);
        match scan_candidates(&root, min_bytes, &cancel) {
            Ok(candidates) => {
                let _ = app.emit(
                    "scanner:completed",
                    ScannerCompletedEvent {
                        scan_id: id_clone,
                        scan_root,
                        candidates,
                    },
                );
            }
            Err(DriveShiftError::Cancelled) => {
                let _ = app.emit("scanner:cancelled", id_clone);
            }
            Err(e) => {
                let _ = app.emit(
                    "scanner:error",
                    ScannerErrorEvent {
                        scan_id: id_clone,
                        message: e.to_string(),
                    },
                );
            }
        }
    });

    Ok(scan_id)
}

#[tauri::command]
pub async fn cancel_scan(state: State<'_, AppState>, scan_id: String) -> Result<(), CommandError> {
    let mut guard = state.scan_cancels.lock().expect("scan mutex poisoned");
    if let Some(flag) = guard.remove(&scan_id) {
        flag.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, CommandError> {
    Ok(load_settings(&state))
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        db.set_setting("default_target_root", &settings.default_target_root)?;
        db.set_setting("default_verify_level", settings.default_verify_level.as_str())?;
        db.set_setting(
            "default_keep_safety_backup",
            if settings.default_keep_safety_backup {
                "true"
            } else {
                "false"
            },
        )?;
        db.set_setting("theme", &settings.theme)?;
        db.set_setting("language", &settings.language)?;
        db.set_setting(
            "minimize_to_tray",
            if settings.minimize_to_tray {
                "true"
            } else {
                "false"
            },
        )?;
        Ok::<_, DriveShiftError>(settings)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn open_path_in_explorer(path: String) -> Result<(), CommandError> {
    let clean = strip_extended_prefix(Path::new(&path));
    if !clean.exists() {
        return Err(CommandError::from(format!(
            "Đường dẫn '{}' không tồn tại",
            clean.display()
        )));
    }
    let arg = if clean.is_file() {
        format!("/select,{}", clean.display())
    } else {
        clean.to_string_lossy().to_string()
    };
    std::process::Command::new("explorer.exe")
        .arg(arg)
        .spawn()
        .map_err(|e| CommandError::from(e.to_string()))?;
    Ok(())
}

// ============================================================================
// DriveShift v2.0 Breakthrough Commands
// ============================================================================

#[tauri::command]
pub async fn discover_presets(
    state: State<'_, AppState>,
    min_size_mb: u64,
) -> Result<Vec<DetectedPreset>, CommandError> {
    let db = state.db.clone();
    let min_bytes = min_size_mb.saturating_mul(1024 * 1024);
    tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        core_discover_presets(Some(&db), min_bytes, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn scan_duplicates(
    root_path: String,
    min_size_mb: u64,
    max_groups: usize,
) -> Result<DuplicateScanReport, CommandError> {
    let min_bytes = min_size_mb.saturating_mul(1024 * 1024).max(1024);
    tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        core_scan_duplicates(Path::new(&root_path), min_bytes, max_groups, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn resolve_duplicates(
    request: DedupResolutionRequest,
) -> Result<DedupResolutionResult, CommandError> {
    tokio::task::spawn_blocking(move || core_resolve_duplicates(&request))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn inspect_portable_vault(
    vault_root: String,
) -> Result<PortableVaultInspection, CommandError> {
    tokio::task::spawn_blocking(move || core_inspect_portable_vault(Path::new(&vault_root)))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn reattach_portable_vault(
    state: State<'_, AppState>,
    vault_root: String,
    entry_ids: Vec<String>,
) -> Result<ReattachSummary, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        core_reattach_portable_vault(Path::new(&vault_root), &entry_ids, &db)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn export_portable_vault_manifest(
    state: State<'_, AppState>,
    vault_root: String,
) -> Result<String, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let p = core_sync_portable_vault_manifest(&db, Path::new(&vault_root))?;
        Ok::<_, DriveShiftError>(p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn capture_storage_snapshot(
    state: State<'_, AppState>,
    scan_root: String,
    min_folder_mb: u64,
) -> Result<StorageSnapshotSummary, CommandError> {
    let db = state.db.clone();
    let min_bytes = min_folder_mb.saturating_mul(1024 * 1024);
    tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        core_capture_storage_snapshot(&db, Path::new(&scan_root), min_bytes, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn get_growth_diff(
    state: State<'_, AppState>,
    scan_root: String,
) -> Result<StorageGrowthReport, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || core_compute_growth_diff(&db, Path::new(&scan_root)))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextMenuDetails {
    pub enabled: bool,
    pub is_ephemeral_exe: bool,
    pub exe_path: String,
}

#[tauri::command]
pub async fn get_context_menu_status() -> Result<bool, CommandError> {
    tokio::task::spawn_blocking(is_explorer_context_menu_enabled)
        .await
        .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn get_context_menu_details() -> Result<ContextMenuDetails, CommandError> {
    tokio::task::spawn_blocking(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        ContextMenuDetails {
            enabled: is_explorer_context_menu_enabled(),
            is_ephemeral_exe: is_ephemeral_exe_path(&exe),
            exe_path: exe.to_string_lossy().into_owned(),
        }
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn discover_safe_caches() -> Result<Vec<SafeCacheCandidate>, CommandError> {
    tokio::task::spawn_blocking(|| {
        let cancel = Arc::new(AtomicBool::new(false));
        core_discover_safe_caches(&cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn clean_safe_caches(
    cache_ids: Vec<String>,
    use_recycle_bin: bool,
) -> Result<CacheCleanResult, CommandError> {
    tokio::task::spawn_blocking(move || core_clean_safe_caches(&cache_ids, use_recycle_bin))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn set_context_menu_enabled(
    enabled: bool,
    label: Option<String>,
) -> Result<bool, CommandError> {
    tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe()
            .map_err(|e| DriveShiftError::Other(format!("Không xác định được exe: {e}")))?;
        let text = label.unwrap_or_else(|| "Di chuyển với DriveShift".into());
        set_explorer_context_menu(enabled, &exe, &text)?;
        Ok::<_, DriveShiftError>(is_explorer_context_menu_enabled())
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn take_pending_shift_paths(
    state: State<'_, AppState>,
) -> Result<Vec<String>, CommandError> {
    Ok(state.take_pending_shift_paths())
}

// ============================================================================
// DriveShift v3.0 Pure-Rust Storage Autopilot & Guardian Commands
// ============================================================================

#[tauri::command]
pub async fn parse_intent(query: String) -> Result<ParsedIntent, CommandError> {
    Ok(core_parse_command_intent(&query))
}

#[tauri::command]
pub async fn solve_storage_goal(
    state: State<'_, AppState>,
    request: SolveGoalRequest,
) -> Result<AutopilotPlan, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        core_solve_storage_goal(Some(&db), &request, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn execute_autopilot_plan(
    state: State<'_, AppState>,
    plan: AutopilotPlan,
    selected_step_ids: Vec<String>,
) -> Result<PlanExecutionReport, CommandError> {
    let db = state.db.clone();
    let ctrl = TransferControl::new();
    tokio::task::spawn_blocking(move || {
        core_execute_autopilot_plan(&db, &plan, &selected_step_ids, &ctrl)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_plan_sessions(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<PlanSessionRecord>, CommandError> {
    let db = state.db.clone();
    let cap = limit.unwrap_or(20);
    tokio::task::spawn_blocking(move || db.list_plan_sessions(cap))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_autopilot_rules(
    state: State<'_, AppState>,
) -> Result<Vec<AutopilotRule>, CommandError> {
    let db = state.db.clone();
    let default_target = load_settings(&state).default_target_root;
    tokio::task::spawn_blocking(move || core_ensure_default_rules(&db, &default_target))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn update_autopilot_rule(
    state: State<'_, AppState>,
    rule_id: String,
    enabled: bool,
    threshold_bytes: u64,
    min_age_days: u32,
    target_root: String,
) -> Result<Vec<AutopilotRule>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        db.update_autopilot_rule_params(&rule_id, enabled, threshold_bytes, min_age_days, &target_root)?;
        db.list_autopilot_rules()
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn evaluate_autopilot_rules(
    state: State<'_, AppState>,
) -> Result<RuleEvaluationReport, CommandError> {
    let db = state.db.clone();
    let default_target = load_settings(&state).default_target_root;
    tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        core_evaluate_autopilot_rules(&db, &default_target, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn scan_volume_relink(
    state: State<'_, AppState>,
) -> Result<Vec<VolumeRelinkCandidate>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || core_scan_volume_relink(&db))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn apply_volume_relink(
    state: State<'_, AppState>,
    candidates: Vec<VolumeRelinkCandidate>,
) -> Result<usize, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || core_apply_volume_auto_relink(&db, &candidates))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn discover_relocated_exe(folder_path: String) -> Result<Option<String>, CommandError> {
    tokio::task::spawn_blocking(move || {
        core_discover_launchable_exe(Path::new(&folder_path))
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn run_crash_watchdog(
    exe_path: String,
    watch_seconds: Option<u64>,
) -> Result<WatchdogReport, CommandError> {
    let secs = watch_seconds.unwrap_or(8);
    tokio::task::spawn_blocking(move || core_launch_and_watch_exe(Path::new(&exe_path), secs))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

fn emit_job_outcome(
    app: &AppHandle,
    db: &drive_core::db::Database,
    job_id: &str,
    result: drive_core::error::Result<TransferJob>,
) {
    match result {
        Ok(done_job) => {
            let _ = app.emit("transfer:completed", TransferDoneEvent { job: done_job });
        }
        Err(DriveShiftError::LockedByProcesses { path, processes }) => {
            let _ = app.emit(
                "transfer:blocked",
                TransferBlockedEvent {
                    job_id: job_id.to_string(),
                    source_path: path.to_string_lossy().to_string(),
                    code: "LOCKED_BY_PROCESS".into(),
                    reason: format!(
                        "Có {} tiến trình đang giữ khóa thư mục nguồn",
                        processes.len()
                    ),
                    locking_processes: processes,
                },
            );
        }
        Err(DriveShiftError::Paused) | Err(DriveShiftError::Cancelled) => {
            if let Ok(job) = db.get_job(job_id) {
                let _ = app.emit("transfer:completed", TransferDoneEvent { job });
            }
        }
        Err(err) => {
            let _ = app.emit(
                "transfer:failed",
                TransferFailedEvent {
                    job_id: job_id.to_string(),
                    code: err.code().to_string(),
                    message: err.to_string(),
                },
            );
        }
    }
}
