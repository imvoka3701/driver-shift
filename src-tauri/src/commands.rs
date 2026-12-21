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
use drive_core::compactor::{
    compress_folder_in_place as core_compress_folder_in_place,
    decompress_folder_in_place as core_decompress_folder_in_place,
    inspect_compression_candidate as core_inspect_compression_candidate, CompressionAlgorithm,
    CompressionInspection, CompressionResult, DecompressionResult,
};
use drive_core::dedup::{
    resolve_duplicates as core_resolve_duplicates, scan_duplicates as core_scan_duplicates,
    DedupResolutionRequest, DedupResolutionResult, DuplicateScanReport,
};
use drive_core::engine::{ProgressCallback, TransferControl, TransferEngine};
use drive_core::error::DriveShiftError;
use drive_core::game_relocator::{
    collect_game_catalog_paths as core_collect_game_catalog_paths,
    discover_installed_games as core_discover_installed_games,
    record_game_relocation_audit as core_record_game_relocation_audit,
    relocate_game_native as core_relocate_game_native, GameDiscoveryReport, GameRelocateRequest,
    GameRelocateResult,
};
use drive_core::growth::{
    capture_storage_snapshot as core_capture_storage_snapshot,
    compute_growth_diff as core_compute_growth_diff, StorageGrowthReport, StorageSnapshotSummary,
};
use drive_core::intent::{parse_command_intent as core_parse_command_intent, ParsedIntent};
use drive_core::leftovers::{
    collect_leftover_catalog_paths as core_collect_leftover_catalog_paths,
    discover_orphaned_leftovers as core_discover_orphaned_leftovers,
    recycle_leftover_folders as core_recycle_leftover_folders, LeftoverCleanupResult,
    LeftoverScanReport,
};
use drive_core::media_dedup::{
    collect_photo_catalog_paths as core_collect_photo_catalog_paths,
    resolve_photo_duplicates as core_resolve_photo_duplicates,
    scan_similar_photos as core_scan_similar_photos, PhotoResolveRequest, PhotoResolveResult,
    PhotoScanReport, PhotoScanRequest,
};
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
    execute_autopilot_plan_with_options as core_execute_autopilot_plan_with_options,
    rollback_plan_session as core_rollback_plan_session,
    solve_storage_goal as core_solve_storage_goal, AutopilotPlan, AutopilotStepProgress,
    PlanExecutionOptions, PlanExecutionReport, PlanProgressCallback, PlanRollbackReport,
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
use drive_core::xray::{
    collect_deletable_catalog_paths as core_collect_xray_catalog_paths,
    recycle_xray_items as core_recycle_xray_items, scan_disk_xray as core_scan_disk_xray,
    XrayCleanupResult, XrayReport, XrayScanRequest,
};
use drive_core::win_api::context_menu::{
    is_ephemeral_exe_path, is_explorer_context_menu_enabled, set_explorer_context_menu,
};
use drive_core::win_api::startup::{is_windows_startup_enabled, set_windows_startup};
use drive_core::win_api::drives::{
    get_drive_info_for_path, list_drives, resolve_default_vault_root,
};
use drive_core::win_api::extended_path::{normalize_for_compare, strip_extended_prefix};
use drive_core::win_api::known_folder::detect_known_folder;
use drive_core::win_api::locks::{close_locking_processes, find_locking_processes};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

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
    resolve_default_vault_root().unwrap_or_default()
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
    let auto_shutdown = state.auto_shutdown.clone();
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
        auto_shutdown.notify_queue_finished();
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
        let mut guard = state.scan_cancels.lock().unwrap_or_else(|e| e.into_inner());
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
    let mut guard = state.scan_cancels.lock().unwrap_or_else(|e| e.into_inner());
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedAutopilotPlan {
    pub plan: AutopilotPlan,
    pub execution_token: String,
    pub token_expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AutopilotLockedEvent {
    step_id: String,
    source_path: String,
    locking_processes: Vec<LockingProcess>,
}

struct TauriPlanProgressSink {
    app: AppHandle,
}

impl PlanProgressCallback for TauriPlanProgressSink {
    fn on_step_progress(&self, progress: AutopilotStepProgress) {
        let _ = self.app.emit("autopilot:progress", progress);
    }

    fn on_step_locked(&self, step_id: &str, source_path: &str, processes: &[LockingProcess]) {
        let _ = self.app.emit(
            "autopilot:locked",
            AutopilotLockedEvent {
                step_id: step_id.to_string(),
                source_path: source_path.to_string(),
                locking_processes: processes.to_vec(),
            },
        );
    }
}

#[tauri::command]
pub async fn solve_storage_goal(
    state: State<'_, AppState>,
    request: SolveGoalRequest,
) -> Result<SignedAutopilotPlan, CommandError> {
    let db = state.db.clone();
    let plan = tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        core_solve_storage_goal(Some(&db), &request, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)?;

    let issued = state.token_manager.issue_plan_token(&plan);
    Ok(SignedAutopilotPlan {
        plan,
        execution_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn execute_autopilot_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    plan: AutopilotPlan,
    selected_step_ids: Vec<String>,
    execution_token: String,
    permanent_delete_junk: Option<bool>,
) -> Result<PlanExecutionReport, CommandError> {
    // Zero-Trust Backend Verification: reject forged, expired, replayed, or tampered IPC payloads!
    state
        .token_manager
        .verify_and_consume_plan_token(&execution_token, &plan, &selected_step_ids)
        .map_err(CommandError::from)?;

    let settings = load_settings(&state);
    let options = PlanExecutionOptions {
        keep_safety_backup: settings.default_keep_safety_backup,
        permanent_delete_junk: permanent_delete_junk.unwrap_or(false),
    };

    let db = state.db.clone();
    let ctrl = TransferControl::new();
    state.set_autopilot_control(Some(ctrl.clone()));
    let sink = TauriPlanProgressSink { app };

    let res = tokio::task::spawn_blocking(move || {
        core_execute_autopilot_plan_with_options(
            &db,
            &plan,
            &selected_step_ids,
            &ctrl,
            &options,
            Some(&sink),
        )
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));

    state.set_autopilot_control(None);
    res
}

#[tauri::command]
pub async fn pause_autopilot_plan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    if let Some(ctrl) = state.get_autopilot_control() {
        ctrl.request_pause();
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub async fn resume_autopilot_plan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    if let Some(ctrl) = state.get_autopilot_control() {
        ctrl.clear_pause();
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub async fn cancel_autopilot_plan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    if let Some(ctrl) = state.get_autopilot_control() {
        ctrl.request_cancel();
        ctrl.clear_pause();
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub async fn rollback_plan_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<PlanRollbackReport, CommandError> {
    let db = state.db.clone();
    let ctrl = TransferControl::new();
    tokio::task::spawn_blocking(move || core_rollback_plan_session(&db, &session_id, &ctrl))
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

// ============================================================================
// DriveShift v4.0 Phase 1: Deep Disk X-Ray, Hidden Files & NTFS ADS Commands
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedXrayReport {
    pub report: XrayReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn scan_disk_xray(
    state: State<'_, AppState>,
    request: XrayScanRequest,
) -> Result<SignedXrayReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_xray_cancel(Some(cancel.clone()));

    let res = tokio::task::spawn_blocking(move || core_scan_disk_xray(&request, &cancel))
        .await
        .map_err(|e| CommandError::from(e.to_string()))
        .and_then(|r| r.map_err(CommandError::from));

    state.set_xray_cancel(None);
    let report = res?;
    let allowed = core_collect_xray_catalog_paths(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("XRAY_RECYCLE", &allowed);

    Ok(SignedXrayReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_xray_scan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_xray_cancel())
}

#[tauri::command]
pub async fn recycle_xray_items(
    state: State<'_, AppState>,
    paths: Vec<String>,
    action_token: String,
) -> Result<XrayCleanupResult, CommandError> {
    // Zero-Trust Backend Verification: only paths inside the signed Rust X-Ray catalog can be recycled!
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "XRAY_RECYCLE", &paths)
        .map_err(CommandError::from)?;

    tokio::task::spawn_blocking(move || core_recycle_xray_items(&paths))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

// ============================================================================
// DriveShift v4.0 Phase 2: Perceptual Photo & Visual Media Deduplicator Commands
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedPhotoScanReport {
    pub report: PhotoScanReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn scan_similar_photos(
    state: State<'_, AppState>,
    request: PhotoScanRequest,
) -> Result<SignedPhotoScanReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_photo_cancel(Some(cancel.clone()));

    let res = tokio::task::spawn_blocking(move || core_scan_similar_photos(&request, &cancel))
        .await
        .map_err(|e| CommandError::from(e.to_string()))
        .and_then(|r| r.map_err(CommandError::from));

    state.set_photo_cancel(None);
    let report = res?;
    let allowed = core_collect_photo_catalog_paths(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("PHOTO_DEDUP_RESOLVE", &allowed);

    Ok(SignedPhotoScanReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_photo_scan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_photo_cancel())
}

#[tauri::command]
pub async fn resolve_photo_duplicates(
    state: State<'_, AppState>,
    request: PhotoResolveRequest,
    action_token: String,
) -> Result<PhotoResolveResult, CommandError> {
    // Zero-Trust Backend Verification: every duplicate path must come from the signed Rust photo scan!
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "PHOTO_DEDUP_RESOLVE", &request.duplicate_paths)
        .map_err(CommandError::from)?;

    tokio::task::spawn_blocking(move || core_resolve_photo_duplicates(&request))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

// ============================================================================
// DriveShift v4.0 Phase 3: Orphaned App Leftovers & NTFS WOF LZX Compactor
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedLeftoverReport {
    pub report: LeftoverScanReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedCompressionInspection {
    pub inspection: CompressionInspection,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn discover_orphaned_leftovers(
    state: State<'_, AppState>,
    min_size_mb: Option<u64>,
    min_stale_days: Option<u32>,
) -> Result<SignedLeftoverReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_leftover_cancel(Some(cancel.clone()));

    let min_bytes = min_size_mb.unwrap_or(5).saturating_mul(1024 * 1024);
    let stale_days = min_stale_days.unwrap_or(14);
    let res = tokio::task::spawn_blocking(move || {
        core_discover_orphaned_leftovers(min_bytes, stale_days, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));

    state.set_leftover_cancel(None);
    let report = res?;
    let allowed = core_collect_leftover_catalog_paths(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("LEFTOVER_RECYCLE", &allowed);

    Ok(SignedLeftoverReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_leftover_scan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_leftover_cancel())
}

#[tauri::command]
pub async fn recycle_leftover_folders(
    state: State<'_, AppState>,
    paths: Vec<String>,
    action_token: String,
) -> Result<LeftoverCleanupResult, CommandError> {
    // Zero-Trust Backend Verification: every leftover folder must come from the signed Rust scan!
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "LEFTOVER_RECYCLE", &paths)
        .map_err(CommandError::from)?;

    tokio::task::spawn_blocking(move || core_recycle_leftover_folders(&paths))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn inspect_compression_candidate(
    state: State<'_, AppState>,
    folder_path: String,
) -> Result<SignedCompressionInspection, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_compactor_cancel(Some(cancel.clone()));

    let res = tokio::task::spawn_blocking(move || {
        core_inspect_compression_candidate(Path::new(&folder_path), &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));

    state.set_compactor_cancel(None);
    let inspection = res?;
    let bound_path = normalize_for_compare(Path::new(&inspection.folder_path));
    let issued = state
        .token_manager
        .issue_action_token("WOF_COMPRESS", &[bound_path]);

    Ok(SignedCompressionInspection {
        inspection,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn compress_folder_in_place(
    state: State<'_, AppState>,
    folder_path: String,
    algorithm: CompressionAlgorithm,
    verify_blake3: bool,
    action_token: String,
) -> Result<CompressionResult, CommandError> {
    // Zero-Trust Backend Verification: reject tampered folder paths or replayed tokens!
    let bound_path = normalize_for_compare(Path::new(&folder_path));
    state
        .token_manager
        .verify_and_consume_action_token(&action_token, "WOF_COMPRESS", &[bound_path])
        .map_err(CommandError::from)?;

    let cancel = Arc::new(AtomicBool::new(false));
    state.set_compactor_cancel(Some(cancel.clone()));

    let res = tokio::task::spawn_blocking(move || {
        core_compress_folder_in_place(Path::new(&folder_path), algorithm, verify_blake3, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));

    state.set_compactor_cancel(None);
    res
}

#[tauri::command]
pub async fn decompress_folder_in_place(
    state: State<'_, AppState>,
    folder_path: String,
) -> Result<DecompressionResult, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_compactor_cancel(Some(cancel.clone()));

    let res = tokio::task::spawn_blocking(move || {
        core_decompress_folder_in_place(Path::new(&folder_path), &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));

    state.set_compactor_cancel(None);
    res
}

#[tauri::command]
pub async fn cancel_compactor(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_compactor_cancel())
}

// ============================================================================
// DriveShift v4.0 Phase 4: Game-Aware Native Relocator, Startup & DPAPI Audit
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedGameDiscoveryReport {
    pub report: GameDiscoveryReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsStartupDetails {
    pub enabled: bool,
    pub is_ephemeral_exe: bool,
    pub exe_path: String,
}

#[tauri::command]
pub async fn discover_installed_games(
    state: State<'_, AppState>,
) -> Result<SignedGameDiscoveryReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_game_cancel(Some(cancel.clone()));

    let res = tokio::task::spawn_blocking(move || core_discover_installed_games(&cancel))
        .await
        .map_err(|e| CommandError::from(e.to_string()))
        .and_then(|r| r.map_err(CommandError::from));

    state.set_game_cancel(None);
    let report = res?;
    let allowed = core_collect_game_catalog_paths(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("GAME_NATIVE_RELOCATE", &allowed);

    Ok(SignedGameDiscoveryReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_game_operation(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_game_cancel())
}

#[tauri::command]
pub async fn relocate_game_native(
    state: State<'_, AppState>,
    request: GameRelocateRequest,
    action_token: String,
) -> Result<GameRelocateResult, CommandError> {
    // Zero-Trust Backend Verification: game install_path must come from the signed Rust discovery scan!
    state
        .token_manager
        .verify_catalog_subset_token(
            &action_token,
            "GAME_NATIVE_RELOCATE",
            std::slice::from_ref(&request.install_path),
        )
        .map_err(CommandError::from)?;

    let cancel = Arc::new(AtomicBool::new(false));
    state.set_game_cancel(Some(cancel.clone()));
    let db = state.db.clone();
    let req_for_audit = request.clone();

    let res = tokio::task::spawn_blocking(move || {
        let outcome = core_relocate_game_native(&request, &cancel);
        let _ = core_record_game_relocation_audit(&db, &req_for_audit, &outcome);
        outcome
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));

    state.set_game_cancel(None);
    res
}

#[tauri::command]
pub async fn get_windows_startup_details() -> Result<WindowsStartupDetails, CommandError> {
    tokio::task::spawn_blocking(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        WindowsStartupDetails {
            enabled: is_windows_startup_enabled(),
            is_ephemeral_exe: is_ephemeral_exe_path(&exe),
            exe_path: exe.to_string_lossy().into_owned(),
        }
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn set_windows_startup_enabled(enabled: bool) -> Result<bool, CommandError> {
    tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe().map_err(|e| DriveShiftError::io(Path::new("exe"), e))?;
        set_windows_startup(enabled, &exe)?;
        Ok::<bool, DriveShiftError>(is_windows_startup_enabled())
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn verify_vault_db_integrity(
    state: State<'_, AppState>,
) -> Result<Vec<String>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let key = drive_core::security::DpapiIntegrityKey::default_for_current_user()?;
        db.verify_relocated_items_integrity_with_key(&key)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

// -----------------------------------------------------------------------------
// DriveShift v5.0 Phase 5.1: Multi-Drive Diagnosis, Dev Artifacts, Recycle Bin,
// File Unlocker, Startup Optimizer (`StartupApproved`) & Multi-Browser Cleaner
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedDevArtifactReport {
    pub report: drive_core::dev_artifacts::DevArtifactScanReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedRecycleBinSummary {
    pub summary: drive_core::recycle_mgr::RecycleBinSummary,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedLockInspectionReport {
    pub report: drive_core::unlocker::LockInspectionReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedBrowserCleanReport {
    pub report: drive_core::browser_cleaner::BrowserCleanReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn diagnose_all_drives_fast(
    state: State<'_, AppState>,
) -> Result<drive_core::space_audit::MultiDriveDiagnosisReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_space_audit_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::space_audit::diagnose_all_drives_fast(&cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_space_audit_cancel(None);
    res
}

#[tauri::command]
pub async fn cancel_space_audit(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_space_audit_cancel())
}

#[tauri::command]
pub async fn scan_dev_build_artifacts(
    state: State<'_, AppState>,
    custom_roots: Option<Vec<String>>,
    min_size_mb: Option<u64>,
) -> Result<SignedDevArtifactReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_dev_artifact_cancel(Some(cancel.clone()));
    let min_bytes = min_size_mb.unwrap_or(5).saturating_mul(1024 * 1024);
    let root_bufs: Option<Vec<PathBuf>> = custom_roots.map(|list| {
        list.into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .collect()
    });

    let res = tokio::task::spawn_blocking(move || {
        drive_core::dev_artifacts::discover_dev_build_artifacts(
            root_bufs.as_deref(),
            min_bytes,
            &cancel,
        )
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_dev_artifact_cancel(None);

    let report = res?;
    let catalog = drive_core::dev_artifacts::collect_dev_artifact_catalog_paths(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("DEV_ARTIFACT_PURGE", &catalog);
    Ok(SignedDevArtifactReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_dev_artifact_scan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_dev_artifact_cancel())
}

#[tauri::command]
pub async fn purge_dev_artifacts_fast(
    state: State<'_, AppState>,
    paths: Vec<String>,
    action_token: String,
) -> Result<drive_core::dev_artifacts::DevArtifactPurgeResult, CommandError> {
    if paths.is_empty() {
        return Err(CommandError::from(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn thư mục rác biên dịch nào để dọn.".into(),
        }));
    }
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "DEV_ARTIFACT_PURGE", &paths)
        .map_err(CommandError::from)?;

    let cancel = Arc::new(AtomicBool::new(false));
    state.set_dev_artifact_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::dev_artifacts::purge_dev_artifacts_fast(&paths, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_dev_artifact_cancel(None);
    res
}

#[tauri::command]
pub async fn query_recycle_bins_all_drives(
    state: State<'_, AppState>,
) -> Result<SignedRecycleBinSummary, CommandError> {
    let summary = tokio::task::spawn_blocking(drive_core::recycle_mgr::query_recycle_bins_all_drives)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)?;

    let scopes: Vec<String> = std::iter::once("ALL".to_string())
        .chain(summary.drives.iter().map(|d| d.root_path.clone()))
        .collect();
    let issued = state
        .token_manager
        .issue_catalog_token("RECYCLE_PURGE", &scopes);

    Ok(SignedRecycleBinSummary {
        summary,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn empty_recycle_bin_drive(
    state: State<'_, AppState>,
    drive_root: Option<String>,
    action_token: String,
) -> Result<drive_core::recycle_mgr::RecyclePurgeResult, CommandError> {
    let normalized = drive_core::recycle_mgr::normalize_recycle_drive_scope(drive_root.as_deref())
        .map_err(CommandError::from)?;
    let scope_token_key = normalized.clone().unwrap_or_else(|| "ALL".into());

    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "RECYCLE_PURGE", &[scope_token_key])
        .map_err(CommandError::from)?;

    tokio::task::spawn_blocking(move || {
        drive_core::recycle_mgr::empty_recycle_bin_drive(normalized.as_deref())
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn inspect_file_locks_deep(
    state: State<'_, AppState>,
    target_path: String,
) -> Result<SignedLockInspectionReport, CommandError> {
    let report = tokio::task::spawn_blocking(move || {
        drive_core::unlocker::inspect_file_locks_deep(Path::new(&target_path))
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)?;

    let issued = state
        .token_manager
        .issue_catalog_token("FILE_UNLOCK", std::slice::from_ref(&report.target_path));

    Ok(SignedLockInspectionReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn execute_file_unlock(
    state: State<'_, AppState>,
    request: drive_core::unlocker::UnlockRequest,
    action_token: String,
) -> Result<drive_core::unlocker::UnlockResult, CommandError> {
    state
        .token_manager
        .verify_catalog_subset_token(
            &action_token,
            "FILE_UNLOCK",
            std::slice::from_ref(&request.target_path),
        )
        .map_err(CommandError::from)?;

    tokio::task::spawn_blocking(move || drive_core::unlocker::execute_file_unlock(&request))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_startup_entries(
    state: State<'_, AppState>,
) -> Result<drive_core::startup_mgr::StartupInventory, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::startup_mgr::list_startup_entries(Some(&db)))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn set_startup_entry_enabled(
    state: State<'_, AppState>,
    entry_id: String,
    enabled: bool,
) -> Result<drive_core::startup_mgr::StartupEntry, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::startup_mgr::set_startup_entry_enabled(&db, &entry_id, enabled)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn restore_startup_defaults(state: State<'_, AppState>) -> Result<usize, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::startup_mgr::restore_startup_audit_defaults(&db)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn scan_browser_profiles(
    state: State<'_, AppState>,
) -> Result<SignedBrowserCleanReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_browser_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::browser_cleaner::scan_browser_profiles(&cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_browser_cancel(None);

    let report = res?;
    let catalog = drive_core::browser_cleaner::collect_browser_catalog_paths(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("BROWSER_CLEAN", &catalog);

    Ok(SignedBrowserCleanReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_browser_scan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_browser_cancel())
}

#[tauri::command]
pub async fn execute_browser_clean(
    state: State<'_, AppState>,
    request: drive_core::browser_cleaner::BrowserCleanRequest,
    action_token: String,
) -> Result<drive_core::browser_cleaner::BrowserCleanResult, CommandError> {
    let mut all_paths: Vec<String> = Vec::new();
    for p in &request.item_paths {
        if !all_paths.contains(p) {
            all_paths.push(p.clone());
        }
    }
    for p in &request.vacuum_paths {
        if !all_paths.contains(p) {
            all_paths.push(p.clone());
        }
    }
    if all_paths.is_empty() {
        return Err(CommandError::from(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn bộ đệm hoặc cơ sở dữ liệu trình duyệt nào.".into(),
        }));
    }

    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "BROWSER_CLEAN", &all_paths)
        .map_err(CommandError::from)?;

    let cancel = Arc::new(AtomicBool::new(false));
    state.set_browser_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::browser_cleaner::execute_browser_clean(&request, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_browser_cancel(None);
    res
}

#[tauri::command]
pub async fn audit_browser_extensions_and_homepage(
) -> Result<drive_core::browser_cleaner::BrowserSecurityAudit, CommandError> {
    tokio::task::spawn_blocking(drive_core::browser_cleaner::audit_browser_extensions_and_homepage)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

// -----------------------------------------------------------------------------
// DriveShift v5.0 Phase 5.2: Focus / Game Boost (EcoQoS + Power Plan),
// Auto Shutdown Timer, Context Menu Manager (`LegacyDisable`),
// Surgical Orphan Repair (UTF-16LE `.reg` Backup & Undo) & Win 11 Safe Tweaks
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedSurgicalRepairReport {
    pub report: drive_core::system_repair::SurgicalRepairReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn preview_boost_profile(
    state: State<'_, AppState>,
    mode: drive_core::boost::BoostMode,
) -> Result<drive_core::boost::BoostPlan, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::boost::preview_boost_profile(&db, mode))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn apply_boost_profile(
    state: State<'_, AppState>,
    request: drive_core::boost::BoostApplyRequest,
) -> Result<drive_core::boost::BoostSessionRecord, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::boost::apply_boost_profile(&db, &request))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn restore_boost_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<drive_core::boost::BoostRestoreReport, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::boost::restore_boost_session(&db, &session_id))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn schedule_auto_shutdown(
    state: State<'_, AppState>,
    request: drive_core::boost::AutoShutdownRequest,
) -> Result<drive_core::boost::AutoShutdownStatus, CommandError> {
    state
        .auto_shutdown
        .schedule(request)
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn cancel_auto_shutdown(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.auto_shutdown.cancel())
}

#[tauri::command]
pub async fn get_auto_shutdown_status(
    state: State<'_, AppState>,
) -> Result<drive_core::boost::AutoShutdownStatus, CommandError> {
    Ok(state.auto_shutdown.status())
}

#[tauri::command]
pub async fn list_shell_context_menu_entries(
) -> Result<Vec<drive_core::system_repair::ContextMenuEntry>, CommandError> {
    tokio::task::spawn_blocking(drive_core::system_repair::list_context_menu_entries)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn set_shell_context_menu_enabled(
    entry_id: String,
    enabled: bool,
) -> Result<drive_core::system_repair::ContextMenuEntry, CommandError> {
    tokio::task::spawn_blocking(move || {
        drive_core::system_repair::set_context_menu_enabled(&entry_id, enabled)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn scan_surgical_repairs(
    state: State<'_, AppState>,
) -> Result<SignedSurgicalRepairReport, CommandError> {
    let report = tokio::task::spawn_blocking(drive_core::system_repair::scan_surgical_repairs)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)?;

    let catalog = drive_core::system_repair::collect_surgical_repair_catalog_ids(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("SURGICAL_REPAIR", &catalog);

    Ok(SignedSurgicalRepairReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn apply_surgical_repairs(
    state: State<'_, AppState>,
    selected_ids: Vec<String>,
    action_token: String,
) -> Result<drive_core::system_repair::SurgicalRepairResult, CommandError> {
    if selected_ids.is_empty() {
        return Err(CommandError::from(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn mục nào để sửa lỗi.".into(),
        }));
    }
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "SURGICAL_REPAIR", &selected_ids)
        .map_err(CommandError::from)?;

    let db = state.db.clone();
    let backups_dir = state
        .db_path
        .parent()
        .map(|p| p.join("backups"))
        .unwrap_or_else(|| std::env::temp_dir().join("DriveShift").join("backups"));

    tokio::task::spawn_blocking(move || {
        drive_core::system_repair::apply_surgical_repairs(&db, &selected_ids, &backups_dir)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_registry_undo_snapshots(
    state: State<'_, AppState>,
) -> Result<Vec<drive_core::system_repair::RegistryUndoSnapshot>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::system_repair::list_registry_undo_snapshots(&db))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn restore_registry_snapshot(
    state: State<'_, AppState>,
    snapshot_id: String,
) -> Result<usize, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::system_repair::restore_registry_snapshot(&db, &snapshot_id)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn read_safe_system_tweaks(
) -> Result<Vec<drive_core::system_repair::SafeSystemTweak>, CommandError> {
    tokio::task::spawn_blocking(drive_core::system_repair::read_safe_system_tweaks)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn apply_safe_system_tweak(
    tweak_id: String,
    enabled: bool,
) -> Result<Vec<drive_core::system_repair::SafeSystemTweak>, CommandError> {
    tokio::task::spawn_blocking(move || {
        drive_core::system_repair::apply_safe_system_tweak(&tweak_id, enabled)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn open_windows_default_apps() -> Result<(), CommandError> {
    tokio::task::spawn_blocking(drive_core::system_repair::open_windows_default_apps)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

// -----------------------------------------------------------------------------
// DriveShift v5.0 Phase 5.3: Clean App Uninstaller, Install Monitor
// (`Pre/Post Snapshot Diff`) & Microsoft `winget` Updater (Zero Injection)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedUninstallFollowupReport {
    pub report: drive_core::uninstaller::UninstallFollowupReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedSoftwareUpdateReport {
    pub report: drive_core::updater::SoftwareUpdateReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn list_installed_apps(
    state: State<'_, AppState>,
) -> Result<drive_core::uninstaller::InstalledAppsReport, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::uninstaller::list_installed_apps(&db))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn run_monitored_uninstall(
    state: State<'_, AppState>,
    app: drive_core::uninstaller::InstalledAppInfo,
) -> Result<SignedUninstallFollowupReport, CommandError> {
    let db = state.db.clone();
    let report =
        tokio::task::spawn_blocking(move || drive_core::uninstaller::run_monitored_uninstall(&db, &app))
            .await
            .map_err(|e| CommandError::from(e.to_string()))?
            .map_err(CommandError::from)?;

    let allowed: Vec<String> = report.leftovers.iter().map(|l| l.path.clone()).collect();
    let issued = state
        .token_manager
        .issue_catalog_token("UNINSTALL_LEFTOVER_RECYCLE", &allowed);

    Ok(SignedUninstallFollowupReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn recycle_uninstall_leftovers(
    state: State<'_, AppState>,
    paths: Vec<String>,
    action_token: String,
) -> Result<drive_core::uninstaller::UninstallLeftoverCleanResult, CommandError> {
    if paths.is_empty() {
        return Err(CommandError::from(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn thư mục tàn dư nào để đưa vào Thùng rác.".into(),
        }));
    }
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "UNINSTALL_LEFTOVER_RECYCLE", &paths)
        .map_err(CommandError::from)?;

    tokio::task::spawn_blocking(move || drive_core::uninstaller::recycle_uninstall_leftovers(&paths))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn launch_monitored_installer(
    state: State<'_, AppState>,
    installer_path: String,
    app_name_hint: Option<String>,
) -> Result<drive_core::uninstaller::InstallManifestRecord, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::uninstaller::launch_monitored_installer(
            &db,
            Path::new(&installer_path),
            app_name_hint.as_deref(),
        )
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_install_manifests(
    state: State<'_, AppState>,
) -> Result<Vec<drive_core::uninstaller::InstallManifestRecord>, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::uninstaller::list_install_manifests(&db))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn delete_install_manifest(
    state: State<'_, AppState>,
    manifest_id: String,
) -> Result<(), CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::uninstaller::delete_install_manifest(&db, &manifest_id)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn check_winget_updates(
    state: State<'_, AppState>,
) -> Result<SignedSoftwareUpdateReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_winget_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || drive_core::updater::check_winget_updates(&cancel))
        .await
        .map_err(|e| CommandError::from(e.to_string()))
        .and_then(|r| r.map_err(CommandError::from));
    state.set_winget_cancel(None);

    let report = res?;
    let catalog = drive_core::updater::collect_winget_catalog_ids(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("WINGET_UPGRADE", &catalog);

    Ok(SignedSoftwareUpdateReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_winget_operation(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_winget_cancel())
}

#[tauri::command]
pub async fn run_winget_upgrades(
    state: State<'_, AppState>,
    package_ids: Vec<String>,
    action_token: String,
) -> Result<drive_core::updater::SoftwareUpdateExecution, CommandError> {
    if package_ids.is_empty() {
        return Err(CommandError::from(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn ứng dụng nào để cập nhật.".into(),
        }));
    }
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "WINGET_UPGRADE", &package_ids)
        .map_err(CommandError::from)?;

    let cancel = Arc::new(AtomicBool::new(false));
    state.set_winget_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::updater::run_winget_upgrades(&package_ids, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_winget_cancel(None);
    res
}

// ============================================================================
// DriveShift v5.0 Phase 5.4: Safe Vault, File Shredder, DNS Guard,
// Smart Drive Optimize, Hardware/Driver Health & Live System Monitor
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedShredInspection {
    pub inspection: drive_core::shredder::ShredInspection,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn get_safe_vault_status(
    state: State<'_, AppState>,
) -> Result<drive_core::safe_vault::SafeVaultStatus, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || drive_core::safe_vault::get_safe_vault_status(&db))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn assess_vault_password_strength(
    password: String,
) -> Result<drive_core::safe_vault::PasswordStrengthReport, CommandError> {
    Ok(drive_core::safe_vault::assess_password_strength(&password))
}

#[tauri::command]
pub async fn init_safe_vault_password(
    state: State<'_, AppState>,
    password: String,
) -> Result<drive_core::safe_vault::VaultInitResult, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::safe_vault::init_safe_vault_master_password(&db, &password)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn reset_vault_password_with_recovery(
    state: State<'_, AppState>,
    recovery_key: String,
    new_password: String,
) -> Result<drive_core::safe_vault::VaultInitResult, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::safe_vault::reset_vault_password_with_recovery_key(
            &db,
            &recovery_key,
            &new_password,
        )
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn quick_lock_folder(
    state: State<'_, AppState>,
    folder_path: String,
    password: String,
) -> Result<drive_core::safe_vault::SafeVaultEntry, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::safe_vault::quick_lock_folder(&db, Path::new(&folder_path), &password)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn quick_unlock_folder(
    state: State<'_, AppState>,
    entry_id: String,
    password: String,
) -> Result<drive_core::safe_vault::SafeVaultEntry, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::safe_vault::quick_unlock_folder(&db, &entry_id, &password)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn encrypt_file_to_vault(
    state: State<'_, AppState>,
    file_path: String,
    vault_dir: Option<String>,
    password: String,
    delete_original: bool,
) -> Result<drive_core::safe_vault::VaultEncryptResult, CommandError> {
    let db = state.db.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_vault_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::safe_vault::encrypt_file_to_vault(
            &db,
            Path::new(&file_path),
            vault_dir.as_deref().map(Path::new),
            &password,
            delete_original,
            Some(&cancel),
        )
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_vault_cancel(None);
    res
}

#[tauri::command]
pub async fn cancel_vault_operation(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_vault_cancel())
}

#[tauri::command]
pub async fn decrypt_file_from_vault(
    state: State<'_, AppState>,
    entry_id: String,
    password: String,
    dest_override: Option<String>,
    remove_vault_file: bool,
) -> Result<drive_core::safe_vault::VaultDecryptResult, CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::safe_vault::decrypt_file_from_vault(
            &db,
            &entry_id,
            &password,
            dest_override.as_deref().map(Path::new),
            remove_vault_file,
        )
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn delete_vault_entry_record(
    state: State<'_, AppState>,
    entry_id: String,
    force: bool,
) -> Result<(), CommandError> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        drive_core::safe_vault::delete_vault_entry_record(&db, &entry_id, force)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn inspect_shred_targets(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<SignedShredInspection, CommandError> {
    let inspection =
        tokio::task::spawn_blocking(move || drive_core::shredder::inspect_shred_targets(&paths))
            .await
            .map_err(|e| CommandError::from(e.to_string()))?
            .map_err(CommandError::from)?;

    let issued = state
        .token_manager
        .issue_catalog_token("SHRED_FILES", &inspection.allowed_paths);

    Ok(SignedShredInspection {
        inspection,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn shred_files_secure(
    state: State<'_, AppState>,
    paths: Vec<String>,
    passes: u8,
    action_token: String,
) -> Result<drive_core::shredder::ShredResult, CommandError> {
    if paths.is_empty() {
        return Err(CommandError::from(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn tệp hoặc thư mục nào để hủy.".into(),
        }));
    }
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "SHRED_FILES", &paths)
        .map_err(CommandError::from)?;

    let cancel = Arc::new(AtomicBool::new(false));
    state.set_shredder_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::shredder::shred_files_secure(&paths, passes, Some(&cancel))
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_shredder_cancel(None);
    res
}

#[tauri::command]
pub async fn cancel_shredder(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_shredder_cancel())
}

#[tauri::command]
pub async fn inspect_dns_status(
) -> Result<drive_core::network_dns::DnsStatusReport, CommandError> {
    tokio::task::spawn_blocking(drive_core::network_dns::inspect_dns_status)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn flush_dns_cache() -> Result<drive_core::network_dns::DnsFlushResult, CommandError> {
    tokio::task::spawn_blocking(drive_core::network_dns::flush_dns_cache)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn apply_clean_dns_preset(
    adapter_name: String,
    preset: drive_core::network_dns::DnsPreset,
) -> Result<drive_core::network_dns::DnsApplyResult, CommandError> {
    tokio::task::spawn_blocking(move || {
        drive_core::network_dns::apply_clean_dns_preset(&adapter_name, preset)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn inspect_drive_dirty_and_health(
) -> Result<drive_core::disk_driver::DriveAndSecurityHealthReport, CommandError> {
    tokio::task::spawn_blocking(drive_core::disk_driver::inspect_drive_dirty_and_health)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn optimize_drive_smart(
    drive_letter: String,
) -> Result<drive_core::disk_driver::DriveOptimizeResult, CommandError> {
    let ch = drive_letter
        .trim()
        .chars()
        .next()
        .ok_or_else(|| CommandError::from("Thiếu ký tự ổ đĩa.".to_string()))?;
    tokio::task::spawn_blocking(move || drive_core::disk_driver::optimize_drive_smart(ch))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn inspect_hardware_health(
) -> Result<drive_core::disk_driver::HardwareDriverReport, CommandError> {
    tokio::task::spawn_blocking(drive_core::disk_driver::inspect_hardware_health)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn export_driver_backup(
    dest_dir: Option<String>,
) -> Result<drive_core::disk_driver::DriverBackupResult, CommandError> {
    tokio::task::spawn_blocking(move || {
        drive_core::disk_driver::export_driver_backup(dest_dir.as_deref().map(Path::new))
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn sample_live_system_metrics(
) -> Result<drive_core::sys_monitor::LiveSystemSnapshot, CommandError> {
    tokio::task::spawn_blocking(drive_core::sys_monitor::sample_live_system_metrics)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn throttle_process_ecoqos(
    pid: u32,
    enable: bool,
) -> Result<drive_core::sys_monitor::EcoQosToggleResult, CommandError> {
    tokio::task::spawn_blocking(move || drive_core::sys_monitor::throttle_process_ecoqos(pid, enable))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn list_recycle_bin_recent(
    limit: Option<usize>,
) -> Result<Vec<drive_core::sys_monitor::RecycledItemSummary>, CommandError> {
    let lim = limit.unwrap_or(40);
    tokio::task::spawn_blocking(move || drive_core::sys_monitor::list_recycle_bin_recent(lim))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn restore_recycled_item(
    i_file_path: String,
) -> Result<drive_core::sys_monitor::RecycledRestoreResult, CommandError> {
    tokio::task::spawn_blocking(move || {
        drive_core::sys_monitor::restore_recycled_item(&i_file_path)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

// ============================================================================
// DriveShift v4.2 Phase 2: 1-Click Smart RAM Trim & Floating Performance Pill
// ============================================================================

#[tauri::command]
pub async fn trim_ram_smart() -> Result<drive_core::sys_monitor::RamTrimReport, CommandError> {
    tokio::task::spawn_blocking(drive_core::sys_monitor::trim_ram_smart)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

/// Dynamically creates or destroys the `floating-pill` WebviewWindow on demand so hidden = 0 MB RAM & 0% CPU!
pub fn set_floating_pill_visibility_internal(app: &AppHandle, visible: bool) -> bool {
    if visible {
        if let Some(win) = app.get_webview_window("floating-pill") {
            let _ = win.show();
            let _ = win.set_always_on_top(true);
            let _ = app.emit("pill:visibility", true);
            return true;
        }
        let created = tauri::WebviewWindowBuilder::new(
            app,
            "floating-pill",
            tauri::WebviewUrl::App("index.html?window=pill".into()),
        )
        .title("DriveShift Monitor")
        .inner_size(292.0, 54.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .focused(false)
        .build();
        let ok = created.is_ok();
        let _ = app.emit("pill:visibility", ok);
        ok
    } else {
        if let Some(win) = app.get_webview_window("floating-pill") {
            let _ = win.destroy();
        }
        let _ = app.emit("pill:visibility", false);
        false
    }
}

#[tauri::command]
pub fn set_floating_pill_visible(app: AppHandle, visible: bool) -> Result<bool, CommandError> {
    Ok(set_floating_pill_visibility_internal(&app, visible))
}

#[tauri::command]
pub fn get_floating_pill_visible(app: AppHandle) -> Result<bool, CommandError> {
    Ok(app.get_webview_window("floating-pill").is_some())
}

#[tauri::command]
pub fn focus_main_window(app: AppHandle) -> Result<(), CommandError> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
    Ok(())
}

// ============================================================================
// DriveShift v4.2 Phase 3, 4 & 5: Privacy Shield, WHQL Drivers & App Updater
// ============================================================================

#[tauri::command]
pub async fn audit_privacy_shield(
    include_bloatware: Option<bool>,
) -> Result<drive_core::privacy_shield::PrivacyShieldAudit, CommandError> {
    let inc = include_bloatware.unwrap_or(true);
    tokio::task::spawn_blocking(move || drive_core::privacy_shield::audit_privacy_shield(inc))
        .await
        .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn apply_privacy_rules(
    rule_ids: Vec<String>,
) -> Result<drive_core::privacy_shield::PrivacyApplyResult, CommandError> {
    tokio::task::spawn_blocking(move || drive_core::privacy_shield::apply_privacy_rules(&rule_ids))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn revert_privacy_rule(
    rule_id: String,
) -> Result<drive_core::privacy_shield::PrivacyApplyResult, CommandError> {
    tokio::task::spawn_blocking(move || drive_core::privacy_shield::revert_privacy_rule(&rule_id))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn restore_privacy_defaults() -> Result<drive_core::privacy_shield::PrivacyApplyResult, CommandError> {
    tokio::task::spawn_blocking(drive_core::privacy_shield::restore_privacy_defaults)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn remove_curated_bloatware(
    package_names: Vec<String>,
) -> Result<drive_core::privacy_shield::BloatwareRemoveResult, CommandError> {
    tokio::task::spawn_blocking(move || {
        drive_core::privacy_shield::remove_curated_bloatware(&package_names)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn scan_whql_driver_updates(
) -> Result<drive_core::disk_driver::WhqlDriverScanReport, CommandError> {
    tokio::task::spawn_blocking(drive_core::disk_driver::scan_whql_driver_updates)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn open_windows_driver_updates() -> Result<(), CommandError> {
    tokio::task::spawn_blocking(drive_core::disk_driver::open_windows_driver_updates)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn check_app_update(
) -> Result<drive_core::antiads::app_updater::AppUpdateCheckResult, CommandError> {
    drive_core::antiads::app_updater::check_github_app_update(env!("CARGO_PKG_VERSION"))
        .await
        .map_err(CommandError::from)
}

// ============================================================================
// DriveShift v4.2 Sprint 1: AI Vibe-Coding & Project Deep Cleaner
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedAiFootprintReport {
    pub report: drive_core::ai_cleaner::AiFootprintReport,
    pub action_token: String,
    pub token_expires_in_secs: u64,
}

#[tauri::command]
pub async fn scan_ai_coding_footprint(
    state: State<'_, AppState>,
    custom_roots: Option<Vec<String>>,
    stale_days: Option<u32>,
) -> Result<SignedAiFootprintReport, CommandError> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_ai_cleaner_cancel(Some(cancel.clone()));
    let root_bufs: Option<Vec<PathBuf>> = custom_roots.map(|list| {
        list.into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .collect()
    });

    let res = tokio::task::spawn_blocking(move || {
        drive_core::ai_cleaner::scan_ai_coding_footprint(root_bufs.as_deref(), stale_days, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_ai_cleaner_cancel(None);

    let report = res?;
    let catalog = drive_core::ai_cleaner::collect_ai_footprint_catalog_paths(&report);
    let issued = state
        .token_manager
        .issue_catalog_token("AI_CODING_CLEAN", &catalog);

    Ok(SignedAiFootprintReport {
        report,
        action_token: issued.token,
        token_expires_in_secs: issued.expires_in_secs,
    })
}

#[tauri::command]
pub async fn cancel_ai_coding_scan(state: State<'_, AppState>) -> Result<bool, CommandError> {
    Ok(state.trigger_ai_cleaner_cancel())
}

#[tauri::command]
pub async fn clean_ai_coding_items(
    state: State<'_, AppState>,
    paths: Vec<String>,
    mode: drive_core::ai_cleaner::AiCleanMode,
    action_token: String,
) -> Result<drive_core::ai_cleaner::AiCleanExecutionReport, CommandError> {
    if paths.is_empty() {
        return Err(CommandError::from(DriveShiftError::Blocked {
            code: "EMPTY_SELECTION".into(),
            reason: "Chưa chọn mục AI / Project nào để xử lý.".into(),
        }));
    }
    state
        .token_manager
        .verify_catalog_subset_token(&action_token, "AI_CODING_CLEAN", &paths)
        .map_err(CommandError::from)?;

    let cancel = Arc::new(AtomicBool::new(false));
    state.set_ai_cleaner_cancel(Some(cancel.clone()));
    let res = tokio::task::spawn_blocking(move || {
        drive_core::ai_cleaner::execute_ai_coding_clean(&paths, mode, &cancel)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
    .and_then(|r| r.map_err(CommandError::from));
    state.set_ai_cleaner_cancel(None);
    res
}

// ============================================================================
// DriveShift v4.3 Sprint 2: Game Net-Boost & Per-App Network X-Ray (Valorant / LoL / CS2)
// ============================================================================

#[tauri::command]
pub async fn probe_game_servers(
    game_filter: Option<drive_core::net_boost::GameTitle>,
    samples: Option<u32>,
) -> Result<drive_core::net_boost::GameServerProbeReport, CommandError> {
    tokio::task::spawn_blocking(move || {
        drive_core::net_boost::probe_game_servers(game_filter, samples)
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn sample_app_network_xray(
) -> Result<drive_core::net_boost::AppNetworkXrayReport, CommandError> {
    tokio::task::spawn_blocking(drive_core::net_boost::sample_app_network_xray)
        .await
        .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn inspect_net_boost_status(
) -> Result<drive_core::net_boost::NetBoostStatus, CommandError> {
    tokio::task::spawn_blocking(drive_core::net_boost::inspect_net_boost_status)
        .await
        .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn enable_game_net_boost(
    options: Option<drive_core::net_boost::NetBoostEnableOptions>,
) -> Result<drive_core::net_boost::NetBoostStatus, CommandError> {
    let opts = options.unwrap_or_default();
    tokio::task::spawn_blocking(move || drive_core::net_boost::enable_game_net_boost(opts))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn disable_game_net_boost(
) -> Result<drive_core::net_boost::NetBoostStatus, CommandError> {
    tokio::task::spawn_blocking(drive_core::net_boost::disable_game_net_boost)
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn apply_game_qos_dscp_policies(
    enable: bool,
) -> Result<drive_core::net_boost::QosApplyResult, CommandError> {
    tokio::task::spawn_blocking(move || drive_core::net_boost::apply_game_qos_dscp_policies(enable))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

// ============================================================================
// DriveShift v4.4 Sprint 3: Watchdog-Protected App Deep-Freeze
// ============================================================================

fn spawn_detached_freeze_guard_watchdog() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

        let Ok(cur_exe) = std::env::current_exe() else {
            return;
        };
        let Some(dir) = cur_exe.parent() else {
            return;
        };
        let wd = dir.join("driveshift-watchdog.exe");
        if !wd.is_file() {
            return;
        }
        let pid_str = std::process::id().to_string();
        let wal_str = drive_core::deep_freeze::default_deep_freeze_wal_path()
            .display()
            .to_string();
        let _ = std::process::Command::new(wd)
            .args([
                "--freeze-guard",
                "--app-pid",
                &pid_str,
                "--wal-path",
                &wal_str,
            ])
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn();
    }
}

#[tauri::command]
pub async fn inspect_deep_freeze_snapshot(
) -> Result<drive_core::deep_freeze::DeepFreezeSnapshot, CommandError> {
    tokio::task::spawn_blocking(drive_core::deep_freeze::inspect_deep_freeze_snapshot)
        .await
        .map_err(|e| CommandError::from(e.to_string()))
}

#[tauri::command]
pub async fn freeze_app_group(
    app_key: String,
) -> Result<drive_core::deep_freeze::DeepFreezeActionResult, CommandError> {
    let res = tokio::task::spawn_blocking(move || drive_core::deep_freeze::freeze_app_group(&app_key))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)?;
    // Arm detached Watchdog Freeze-Guard outside app process tree!
    spawn_detached_freeze_guard_watchdog();
    Ok(res)
}

#[tauri::command]
pub async fn thaw_app_group(
    app_key: String,
) -> Result<drive_core::deep_freeze::DeepFreezeActionResult, CommandError> {
    tokio::task::spawn_blocking(move || drive_core::deep_freeze::thaw_app_group(&app_key))
        .await
        .map_err(|e| CommandError::from(e.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn thaw_all_frozen_apps(
) -> Result<drive_core::deep_freeze::DeepFreezeSnapshot, CommandError> {
    tokio::task::spawn_blocking(|| {
        let _ = drive_core::deep_freeze::thaw_all_frozen_apps();
        drive_core::deep_freeze::inspect_deep_freeze_snapshot()
    })
    .await
    .map_err(|e| CommandError::from(e.to_string()))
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
