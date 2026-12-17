import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { invokePreviewFallback, isTauriRuntime } from "./previewFallback";

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    return invokePreviewFallback<T>(cmd, args);
  }
  return tauriInvoke<T>(cmd, args);
}
import type {
  AppBootstrapInfo,
  AppSettings,
  AutoShutdownRequest,
  AutoShutdownStatus,
  AutopilotPlan,
  AutopilotRule,
  AutopilotStepProgress,
  BoostApplyRequest,
  BoostMode,
  BoostPlan,
  BoostRestoreReport,
  BoostSessionRecord,
  BrowserCleanRequest,
  BrowserCleanResult,
  BrowserSecurityAudit,
  CacheCleanResult,
  CloseResult,
  CompressionAlgorithm,
  CompressionResult,
  ContextMenuDetails,
  DecompressionResult,
  DedupResolutionRequest,
  DedupResolutionResult,
  DetectedPreset,
  DevArtifactPurgeResult,
  DriveInfo,
  DropInspection,
  DuplicateScanReport,
  GameRelocateRequest,
  GameRelocateResult,
  InstallManifestRecord,
  InstalledAppInfo,
  InstalledAppsReport,
  InterruptedJobInfo,
  JobRequest,
  JobStatus,
  LeftoverCleanupResult,
  LockingProcess,
  MoveMode,
  MultiDriveDiagnosisReport,
  ParsedIntent,
  PhotoResolveRequest,
  PhotoResolveResult,
  PhotoScanRequest,
  PlanExecutionReport,
  PlanRollbackReport,
  PlanSessionRecord,
  PortableVaultInspection,
  ReattachSummary,
  RecoveryAction,
  RecyclePurgeResult,
  RegistryUndoSnapshot,
  RelocatedItem,
  RuleEvaluationReport,
  SafeCacheCandidate,
  SafeSystemTweak,
  SafetyIssue,
  ScannedCandidate,
  ShellContextMenuEntry,
  SignedAutopilotPlan,
  SignedBrowserCleanReport,
  SignedCompressionInspection,
  SignedDevArtifactReport,
  SignedGameDiscoveryReport,
  SignedLeftoverReport,
  SignedLockInspectionReport,
  SignedPhotoScanReport,
  SignedRecycleBinSummary,
  SignedSoftwareUpdateReport,
  SignedSurgicalRepairReport,
  SignedUninstallFollowupReport,
  SignedXrayReport,
  SoftwareUpdateExecution,
  SolveGoalRequest,
  StartupEntry,
  StartupInventory,
  StorageGrowthReport,
  StorageSnapshotSummary,
  SurgicalRepairResult,
  TransferJob,
  TransferProgress,
  UninstallLeftoverCleanResult,
  UnlockRequest,
  UnlockResult,
  VolumeRelinkCandidate,
  WatchdogReport,
  WindowsStartupDetails,
  XrayCleanupResult,
  XrayScanRequest,
} from "../types";

export const api = {
  getAppInfo: () => invoke<AppBootstrapInfo>("get_app_info"),
  getDrives: () => invoke<DriveInfo[]>("get_drives"),

  inspectDropFast: (
    paths: string[],
    targetRoot: string,
    existingTargets: string[]
  ) =>
    invoke<DropInspection[]>("inspect_drop_fast", {
      paths,
      targetRoot,
      existingTargets,
    }),

  reEvaluateItem: (sourcePath: string, targetPath: string, mode: MoveMode) =>
    invoke<SafetyIssue[]>("re_evaluate_item", {
      sourcePath,
      targetPath,
      mode,
    }),

  checkLocks: (path: string) => invoke<LockingProcess[]>("check_locks", { path }),

  closeLockingApps: (pids: number[], force: boolean) =>
    invoke<CloseResult[]>("close_locking_apps", { pids, force }),

  enqueueJobs: (items: JobRequest[]) =>
    invoke<TransferJob[]>("enqueue_jobs", { items }),

  listJobs: () => invoke<TransferJob[]>("list_jobs"),

  removeJob: (jobId: string) => invoke<boolean>("remove_job", { jobId }),

  startQueue: () => invoke<void>("start_queue"),

  pauseJob: (jobId: string) => invoke<void>("pause_job", { jobId }),

  resumeJob: (jobId: string) => invoke<void>("resume_job", { jobId }),

  cancelJob: (jobId: string, cleanupPartial: boolean) =>
    invoke<void>("cancel_job", { jobId, cleanupPartial }),

  getInterruptedJobs: () => invoke<InterruptedJobInfo[]>("get_interrupted_jobs"),

  recoverInterruptedJob: (jobId: string, action: RecoveryAction) =>
    invoke<TransferJob>("recover_interrupted_job", { jobId, action }),

  purgeSafetyBackup: (jobId: string) =>
    invoke<number>("purge_safety_backup", { jobId }),

  listRelocated: () => invoke<RelocatedItem[]>("list_relocated"),

  relinkRelocatedItem: (relocatedId: string, newTargetPath: string) =>
    invoke<RelocatedItem>("relink_relocated_item", {
      relocatedId,
      newTargetPath,
    }),

  restoreItem: (relocatedId: string) =>
    invoke<TransferJob>("restore_item", { relocatedId }),

  scanDrive: (scanRoot: string, minSizeMb: number) =>
    invoke<string>("scan_drive", { scanRoot, minSizeMb }),

  cancelScan: (scanId: string) => invoke<void>("cancel_scan", { scanId }),

  getSettings: () => invoke<AppSettings>("get_settings"),

  updateSettings: (settings: AppSettings) =>
    invoke<AppSettings>("update_settings", { settings }),

  openPathInExplorer: (path: string) =>
    invoke<void>("open_path_in_explorer", { path }),

  // DriveShift v2.0 IPC
  discoverPresets: (minSizeMb: number) =>
    invoke<DetectedPreset[]>("discover_presets", { minSizeMb }),

  scanDuplicates: (rootPath: string, minSizeMb: number, maxGroups: number) =>
    invoke<DuplicateScanReport>("scan_duplicates", {
      rootPath,
      minSizeMb,
      maxGroups,
    }),

  resolveDuplicates: (request: DedupResolutionRequest) =>
    invoke<DedupResolutionResult>("resolve_duplicates", { request }),

  inspectPortableVault: (vaultRoot: string) =>
    invoke<PortableVaultInspection>("inspect_portable_vault", { vaultRoot }),

  reattachPortableVault: (vaultRoot: string, entryIds: string[]) =>
    invoke<ReattachSummary>("reattach_portable_vault", { vaultRoot, entryIds }),

  exportPortableVaultManifest: (vaultRoot: string) =>
    invoke<string>("export_portable_vault_manifest", { vaultRoot }),

  captureStorageSnapshot: (scanRoot: string, minFolderMb: number) =>
    invoke<StorageSnapshotSummary>("capture_storage_snapshot", {
      scanRoot,
      minFolderMb,
    }),

  getGrowthDiff: (scanRoot: string) =>
    invoke<StorageGrowthReport>("get_growth_diff", { scanRoot }),

  getContextMenuStatus: () => invoke<boolean>("get_context_menu_status"),

  getContextMenuDetails: () =>
    invoke<ContextMenuDetails>("get_context_menu_details"),

  setContextMenuEnabled: (enabled: boolean, label?: string) =>
    invoke<boolean>("set_context_menu_enabled", { enabled, label }),

  takePendingShiftPaths: () => invoke<string[]>("take_pending_shift_paths"),

  discoverSafeCaches: () =>
    invoke<SafeCacheCandidate[]>("discover_safe_caches"),

  cleanSafeCaches: (cacheIds: string[], useRecycleBin: boolean) =>
    invoke<CacheCleanResult>("clean_safe_caches", { cacheIds, useRecycleBin }),

  // DriveShift v3.0 / v4.0 Phase 0 Pure-Rust Autopilot & Guardian IPC
  parseIntent: (query: string) =>
    invoke<ParsedIntent>("parse_intent", { query }),

  solveStorageGoal: (request: SolveGoalRequest) =>
    invoke<SignedAutopilotPlan>("solve_storage_goal", { request }),

  executeAutopilotPlan: (
    plan: AutopilotPlan,
    selectedStepIds: string[],
    executionToken: string,
    permanentDeleteJunk?: boolean
  ) =>
    invoke<PlanExecutionReport>("execute_autopilot_plan", {
      plan,
      selectedStepIds,
      executionToken,
      permanentDeleteJunk: Boolean(permanentDeleteJunk),
    }),

  pauseAutopilotPlan: () => invoke<boolean>("pause_autopilot_plan"),

  resumeAutopilotPlan: () => invoke<boolean>("resume_autopilot_plan"),

  cancelAutopilotPlan: () => invoke<boolean>("cancel_autopilot_plan"),

  rollbackPlanSession: (sessionId: string) =>
    invoke<PlanRollbackReport>("rollback_plan_session", { sessionId }),

  listPlanSessions: (limit?: number) =>
    invoke<PlanSessionRecord[]>("list_plan_sessions", { limit }),

  listAutopilotRules: () => invoke<AutopilotRule[]>("list_autopilot_rules"),

  updateAutopilotRule: (
    ruleId: string,
    enabled: boolean,
    thresholdBytes: number,
    minAgeDays: number,
    targetRoot: string
  ) =>
    invoke<AutopilotRule[]>("update_autopilot_rule", {
      ruleId,
      enabled,
      thresholdBytes,
      minAgeDays,
      targetRoot,
    }),

  evaluateAutopilotRules: () =>
    invoke<RuleEvaluationReport>("evaluate_autopilot_rules"),

  scanVolumeRelink: () =>
    invoke<VolumeRelinkCandidate[]>("scan_volume_relink"),

  applyVolumeRelink: (candidates: VolumeRelinkCandidate[]) =>
    invoke<number>("apply_volume_relink", { candidates }),

  discoverRelocatedExe: (folderPath: string) =>
    invoke<string | null>("discover_relocated_exe", { folderPath }),

  runCrashWatchdog: (exePath: string, watchSeconds?: number) =>
    invoke<WatchdogReport>("run_crash_watchdog", { exePath, watchSeconds }),

  // DriveShift v4.0 Phase 1: Deep Disk X-Ray, Hidden Files & NTFS ADS IPC
  scanDiskXray: (request: XrayScanRequest) =>
    invoke<SignedXrayReport>("scan_disk_xray", { request }),

  cancelXrayScan: () => invoke<boolean>("cancel_xray_scan"),

  recycleXrayItems: (paths: string[], actionToken: string) =>
    invoke<XrayCleanupResult>("recycle_xray_items", { paths, actionToken }),

  // DriveShift v4.0 Phase 2: Perceptual Photo & Visual Media Deduplicator IPC
  scanSimilarPhotos: (request: PhotoScanRequest) =>
    invoke<SignedPhotoScanReport>("scan_similar_photos", { request }),

  cancelPhotoScan: () => invoke<boolean>("cancel_photo_scan"),

  resolvePhotoDuplicates: (
    request: PhotoResolveRequest,
    actionToken: string
  ) =>
    invoke<PhotoResolveResult>("resolve_photo_duplicates", {
      request,
      actionToken,
    }),

  // DriveShift v4.0 Phase 3: Orphaned App Leftovers & NTFS WOF LZX Compactor IPC
  discoverOrphanedLeftovers: (minSizeMb?: number, minStaleDays?: number) =>
    invoke<SignedLeftoverReport>("discover_orphaned_leftovers", {
      minSizeMb,
      minStaleDays,
    }),

  cancelLeftoverScan: () => invoke<boolean>("cancel_leftover_scan"),

  recycleLeftoverFolders: (paths: string[], actionToken: string) =>
    invoke<LeftoverCleanupResult>("recycle_leftover_folders", {
      paths,
      actionToken,
    }),

  inspectCompressionCandidate: (folderPath: string) =>
    invoke<SignedCompressionInspection>("inspect_compression_candidate", {
      folderPath,
    }),

  compressFolderInPlace: (
    folderPath: string,
    algorithm: CompressionAlgorithm,
    verifyBlake3: boolean,
    actionToken: string
  ) =>
    invoke<CompressionResult>("compress_folder_in_place", {
      folderPath,
      algorithm,
      verifyBlake3,
      actionToken,
    }),

  decompressFolderInPlace: (folderPath: string) =>
    invoke<DecompressionResult>("decompress_folder_in_place", { folderPath }),

  cancelCompactor: () => invoke<boolean>("cancel_compactor"),

  // DriveShift v4.0 Phase 4: Game-Aware Native Relocator, Startup & DPAPI Audit
  discoverInstalledGames: () =>
    invoke<SignedGameDiscoveryReport>("discover_installed_games"),

  cancelGameOperation: () => invoke<boolean>("cancel_game_operation"),

  relocateGameNative: (request: GameRelocateRequest, actionToken: string) =>
    invoke<GameRelocateResult>("relocate_game_native", {
      request,
      actionToken,
    }),

  getWindowsStartupDetails: () =>
    invoke<WindowsStartupDetails>("get_windows_startup_details"),

  setWindowsStartupEnabled: (enabled: boolean) =>
    invoke<boolean>("set_windows_startup_enabled", { enabled }),

  verifyVaultDbIntegrity: () =>
    invoke<string[]>("verify_vault_db_integrity"),

  // DriveShift v5.0 Phase 5.1: Multi-Drive Diagnosis, Dev Artifacts, Recycle Bin,
  // File Unlocker, Startup Optimizer & Multi-Browser Cleaner
  diagnoseAllDrivesFast: () =>
    invoke<MultiDriveDiagnosisReport>("diagnose_all_drives_fast"),

  cancelSpaceAudit: () => invoke<boolean>("cancel_space_audit"),

  scanDevBuildArtifacts: (customRoots?: string[], minSizeMb?: number) =>
    invoke<SignedDevArtifactReport>("scan_dev_build_artifacts", {
      customRoots,
      minSizeMb,
    }),

  cancelDevArtifactScan: () => invoke<boolean>("cancel_dev_artifact_scan"),

  purgeDevArtifactsFast: (paths: string[], actionToken: string) =>
    invoke<DevArtifactPurgeResult>("purge_dev_artifacts_fast", {
      paths,
      actionToken,
    }),

  queryRecycleBinsAllDrives: () =>
    invoke<SignedRecycleBinSummary>("query_recycle_bins_all_drives"),

  emptyRecycleBinDrive: (driveRoot: string | null, actionToken: string) =>
    invoke<RecyclePurgeResult>("empty_recycle_bin_drive", {
      driveRoot,
      actionToken,
    }),

  inspectFileLocksDeep: (targetPath: string) =>
    invoke<SignedLockInspectionReport>("inspect_file_locks_deep", {
      targetPath,
    }),

  executeFileUnlock: (request: UnlockRequest, actionToken: string) =>
    invoke<UnlockResult>("execute_file_unlock", { request, actionToken }),

  listStartupEntries: () => invoke<StartupInventory>("list_startup_entries"),

  setStartupEntryEnabled: (entryId: string, enabled: boolean) =>
    invoke<StartupEntry>("set_startup_entry_enabled", { entryId, enabled }),

  restoreStartupDefaults: () => invoke<number>("restore_startup_defaults"),

  scanBrowserProfiles: () =>
    invoke<SignedBrowserCleanReport>("scan_browser_profiles"),

  cancelBrowserScan: () => invoke<boolean>("cancel_browser_scan"),

  executeBrowserClean: (request: BrowserCleanRequest, actionToken: string) =>
    invoke<BrowserCleanResult>("execute_browser_clean", {
      request,
      actionToken,
    }),

  auditBrowserExtensionsAndHomepage: () =>
    invoke<BrowserSecurityAudit>("audit_browser_extensions_and_homepage"),

  // DriveShift v5.0 Phase 5.2: Focus / Game Boost (EcoQoS), Auto Shutdown,
  // Context Menu Manager (LegacyDisable), Surgical Repair & Win 11 Safe Tweaks
  previewBoostProfile: (mode: BoostMode) =>
    invoke<BoostPlan>("preview_boost_profile", { mode }),

  applyBoostProfile: (request: BoostApplyRequest) =>
    invoke<BoostSessionRecord>("apply_boost_profile", { request }),

  restoreBoostSession: (sessionId: string) =>
    invoke<BoostRestoreReport>("restore_boost_session", { sessionId }),

  scheduleAutoShutdown: (request: AutoShutdownRequest) =>
    invoke<AutoShutdownStatus>("schedule_auto_shutdown", { request }),

  cancelAutoShutdown: () => invoke<boolean>("cancel_auto_shutdown"),

  getAutoShutdownStatus: () =>
    invoke<AutoShutdownStatus>("get_auto_shutdown_status"),

  listShellContextMenuEntries: () =>
    invoke<ShellContextMenuEntry[]>("list_shell_context_menu_entries"),

  setShellContextMenuEnabled: (entryId: string, enabled: boolean) =>
    invoke<ShellContextMenuEntry>("set_shell_context_menu_enabled", {
      entryId,
      enabled,
    }),

  scanSurgicalRepairs: () =>
    invoke<SignedSurgicalRepairReport>("scan_surgical_repairs"),

  applySurgicalRepairs: (selectedIds: string[], actionToken: string) =>
    invoke<SurgicalRepairResult>("apply_surgical_repairs", {
      selectedIds,
      actionToken,
    }),

  listRegistryUndoSnapshots: () =>
    invoke<RegistryUndoSnapshot[]>("list_registry_undo_snapshots"),

  restoreRegistrySnapshot: (snapshotId: string) =>
    invoke<number>("restore_registry_snapshot", { snapshotId }),

  readSafeSystemTweaks: () =>
    invoke<SafeSystemTweak[]>("read_safe_system_tweaks"),

  applySafeSystemTweak: (tweakId: string, enabled: boolean) =>
    invoke<SafeSystemTweak[]>("apply_safe_system_tweak", {
      tweakId,
      enabled,
    }),

  openWindowsDefaultApps: () => invoke<void>("open_windows_default_apps"),

  // DriveShift v5.0 Phase 5.3: Clean App Uninstaller, Install Monitor & winget Updater
  listInstalledApps: () => invoke<InstalledAppsReport>("list_installed_apps"),

  runMonitoredUninstall: (app: InstalledAppInfo) =>
    invoke<SignedUninstallFollowupReport>("run_monitored_uninstall", { app }),

  recycleUninstallLeftovers: (paths: string[], actionToken: string) =>
    invoke<UninstallLeftoverCleanResult>("recycle_uninstall_leftovers", {
      paths,
      actionToken,
    }),

  launchMonitoredInstaller: (installerPath: string, appNameHint?: string) =>
    invoke<InstallManifestRecord>("launch_monitored_installer", {
      installerPath,
      appNameHint: appNameHint ?? null,
    }),

  listInstallManifests: () =>
    invoke<InstallManifestRecord[]>("list_install_manifests"),

  deleteInstallManifest: (manifestId: string) =>
    invoke<void>("delete_install_manifest", { manifestId }),

  checkWingetUpdates: () =>
    invoke<SignedSoftwareUpdateReport>("check_winget_updates"),

  cancelWingetOperation: () => invoke<boolean>("cancel_winget_operation"),

  runWingetUpgrades: (packageIds: string[], actionToken: string) =>
    invoke<SoftwareUpdateExecution>("run_winget_upgrades", {
      packageIds,
      actionToken,
    }),
};

export async function pickFolders(title?: string): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  const res = await open({
    directory: true,
    multiple: true,
    title: title ?? "Chọn thư mục cần di chuyển",
  });
  if (!res) return [];
  return Array.isArray(res) ? res : [res];
}

export async function pickFiles(title?: string): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  const res = await open({
    directory: false,
    multiple: true,
    title: title ?? "Chọn tệp cần di chuyển",
  });
  if (!res) return [];
  return Array.isArray(res) ? res : [res];
}

export async function pickSingleFolder(title: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const res = await open({
    directory: true,
    multiple: false,
    title,
  });
  if (!res || Array.isArray(res)) return null;
  return res;
}

export function onNativeDragDrop(handlers: {
  onEnter?: () => void;
  onLeave?: () => void;
  onDrop: (paths: string[]) => void;
}): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return Promise.resolve(() => {});
  return getCurrentWebview().onDragDropEvent((event) => {
    const payload = event.payload;
    if (payload.type === "enter" || payload.type === "over") {
      handlers.onEnter?.();
    } else if (payload.type === "leave") {
      handlers.onLeave?.();
    } else if (payload.type === "drop") {
      handlers.onLeave?.();
      if (payload.paths.length > 0) {
        handlers.onDrop(payload.paths);
      }
    }
  });
}

export interface EventHandlers {
  onDropSizeUpdated: (e: {
    sourcePath: string;
    sizeBytes: number;
    fileCount: number;
  }) => void;
  onDropLocksUpdated: (e: {
    sourcePath: string;
    lockingProcesses: LockingProcess[];
  }) => void;
  onStageChanged: (e: {
    jobId: string;
    fromStage: JobStatus;
    toStage: JobStatus;
    message: string;
  }) => void;
  onProgress: (e: TransferProgress) => void;
  onBlocked: (e: {
    jobId: string;
    sourcePath: string;
    code: string;
    reason: string;
    lockingProcesses: LockingProcess[];
  }) => void;
  onCompleted: (e: { job: TransferJob }) => void;
  onFailed: (e: { jobId: string; code: string; message: string }) => void;
  onQueueFinished: () => void;
  onScannerCompleted: (e: {
    scanId: string;
    scanRoot: string;
    candidates: ScannedCandidate[];
  }) => void;
  onScannerCancelled: (scanId: string) => void;
  onScannerError: (e: { scanId: string; message: string }) => void;
  onShiftPathsForwarded?: (paths: string[]) => void;
  onGuardianReport?: (report: RuleEvaluationReport) => void;
  onTrayQuickPlan?: (targetGb: number) => void;
  onTrayOpenGuardian?: () => void;
  onAutopilotProgress?: (progress: AutopilotStepProgress) => void;
  onAutopilotLocked?: (e: {
    stepId: string;
    sourcePath: string;
    lockingProcesses: LockingProcess[];
  }) => void;
}

export async function subscribeCoreEvents(
  h: EventHandlers
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  const unlisteners = await Promise.all([
    listen<{ sourcePath: string; sizeBytes: number; fileCount: number }>(
      "drop:size_updated",
      (ev) => h.onDropSizeUpdated(ev.payload)
    ),
    listen<{ sourcePath: string; lockingProcesses: LockingProcess[] }>(
      "drop:locks_updated",
      (ev) => h.onDropLocksUpdated(ev.payload)
    ),
    listen<{
      jobId: string;
      fromStage: JobStatus;
      toStage: JobStatus;
      message: string;
    }>("transfer:stage_changed", (ev) => h.onStageChanged(ev.payload)),
    listen<TransferProgress>("transfer:progress", (ev) =>
      h.onProgress(ev.payload)
    ),
    listen<{
      jobId: string;
      sourcePath: string;
      code: string;
      reason: string;
      lockingProcesses: LockingProcess[];
    }>("transfer:blocked", (ev) => h.onBlocked(ev.payload)),
    listen<{ job: TransferJob }>("transfer:completed", (ev) =>
      h.onCompleted(ev.payload)
    ),
    listen<{ jobId: string; code: string; message: string }>(
      "transfer:failed",
      (ev) => h.onFailed(ev.payload)
    ),
    listen("queue:finished", () => h.onQueueFinished()),
    listen<{
      scanId: string;
      scanRoot: string;
      candidates: ScannedCandidate[];
    }>("scanner:completed", (ev) => h.onScannerCompleted(ev.payload)),
    listen<string>("scanner:cancelled", (ev) =>
      h.onScannerCancelled(ev.payload)
    ),
    listen<{ scanId: string; message: string }>("scanner:error", (ev) =>
      h.onScannerError(ev.payload)
    ),
    listen<string[]>("app:shift_paths", (ev) =>
      h.onShiftPathsForwarded?.(ev.payload)
    ),
    listen<RuleEvaluationReport>("guardian:report", (ev) =>
      h.onGuardianReport?.(ev.payload)
    ),
    listen<number>("tray:quick_plan", (ev) =>
      h.onTrayQuickPlan?.(ev.payload)
    ),
    listen("tray:open_guardian", () => h.onTrayOpenGuardian?.()),
    listen<AutopilotStepProgress>("autopilot:progress", (ev) =>
      h.onAutopilotProgress?.(ev.payload)
    ),
    listen<{
      stepId: string;
      sourcePath: string;
      lockingProcesses: LockingProcess[];
    }>("autopilot:locked", (ev) => h.onAutopilotLocked?.(ev.payload)),
  ]);

  return () => {
    for (const u of unlisteners) u();
  };
}
