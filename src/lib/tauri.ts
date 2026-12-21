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
  AntiAdsDiag,
  AntiAdsDisableOptions,
  AntiAdsDisableResult,
  AntiAdsEnableOptions,
  AntiAdsEnableResult,
  AntiAdsFilterListsMeta,
  AntiAdsFilterListsUpdateResult,
  AntiAdsInventory,
  AntiAdsLocalProxySelfTest,
  AntiAdsStartupRecoveryInfo,
  AntiAdsStatus,
  CleanMediaLaunchResult,
  CleanMediaPlatform,
  RamTrimReport,
  PrivacyShieldAudit,
  PrivacyApplyResult,
  BloatwareRemoveResult,
  WhqlDriverScanReport,
  AppUpdateCheckResult,
  AiCleanMode,
  AiCleanExecutionReport,
  SignedAiFootprintReport,
  AppNetworkXrayReport,
  GameServerProbeReport,
  GameTitle,
  NetBoostEnableOptions,
  NetBoostStatus,
  QosApplyResult,
  DeepFreezeSnapshot,
  DeepFreezeActionResult,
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
  DnsApplyResult,
  DnsFlushResult,
  DnsPreset,
  DnsStatusReport,
  DriveAndSecurityHealthReport,
  DriveInfo,
  DriveOptimizeResult,
  DriverBackupResult,
  DropInspection,
  DuplicateScanReport,
  EcoQosToggleResult,
  GameRelocateRequest,
  GameRelocateResult,
  HardwareDriverReport,
  InstallManifestRecord,
  InstalledAppInfo,
  InstalledAppsReport,
  InterruptedJobInfo,
  JobRequest,
  JobStatus,
  LeftoverCleanupResult,
  LiveSystemSnapshot,
  LockingProcess,
  MoveMode,
  MultiDriveDiagnosisReport,
  ParsedIntent,
  PasswordStrengthReport,
  PhotoResolveRequest,
  PhotoResolveResult,
  PhotoScanRequest,
  PlanExecutionReport,
  PlanRollbackReport,
  PlanSessionRecord,
  PortableVaultInspection,
  ReattachSummary,
  RecoveryAction,
  RecycledItemSummary,
  RecycledRestoreResult,
  RecyclePurgeResult,
  RegistryUndoSnapshot,
  RelocatedItem,
  RuleEvaluationReport,
  SafeCacheCandidate,
  SafeSystemTweak,
  SafeVaultEntry,
  SafeVaultStatus,
  SafetyIssue,
  ScannedCandidate,
  ShellContextMenuEntry,
  ShredResult,
  SignedAutopilotPlan,
  SignedBrowserCleanReport,
  SignedCompressionInspection,
  SignedDevArtifactReport,
  SignedGameDiscoveryReport,
  SignedLeftoverReport,
  SignedLockInspectionReport,
  SignedPhotoScanReport,
  SignedRecycleBinSummary,
  SignedShredInspection,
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
  VaultDecryptResult,
  VaultEncryptResult,
  VaultInitResult,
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

  // DriveShift v5.0 Phase 5.4: Safe Vault, Shredder, DNS Guard, Disk/Driver & Live Monitor
  getSafeVaultStatus: () => invoke<SafeVaultStatus>("get_safe_vault_status"),

  assessVaultPasswordStrength: (password: string) =>
    invoke<PasswordStrengthReport>("assess_vault_password_strength", {
      password,
    }),

  initSafeVaultPassword: (password: string) =>
    invoke<VaultInitResult>("init_safe_vault_password", { password }),

  resetVaultPasswordWithRecovery: (recoveryKey: string, newPassword: string) =>
    invoke<VaultInitResult>("reset_vault_password_with_recovery", {
      recoveryKey,
      newPassword,
    }),

  quickLockFolder: (folderPath: string, password: string) =>
    invoke<SafeVaultEntry>("quick_lock_folder", { folderPath, password }),

  quickUnlockFolder: (entryId: string, password: string) =>
    invoke<SafeVaultEntry>("quick_unlock_folder", { entryId, password }),

  encryptFileToVault: (
    filePath: string,
    vaultDir: string | null,
    password: string,
    deleteOriginal: boolean
  ) =>
    invoke<VaultEncryptResult>("encrypt_file_to_vault", {
      filePath,
      vaultDir,
      password,
      deleteOriginal,
    }),

  cancelVaultOperation: () => invoke<boolean>("cancel_vault_operation"),

  decryptFileFromVault: (
    entryId: string,
    password: string,
    destOverride: string | null,
    removeVaultFile: boolean
  ) =>
    invoke<VaultDecryptResult>("decrypt_file_from_vault", {
      entryId,
      password,
      destOverride,
      removeVaultFile,
    }),

  deleteVaultEntryRecord: (entryId: string, force: boolean) =>
    invoke<void>("delete_vault_entry_record", { entryId, force }),

  inspectShredTargets: (paths: string[]) =>
    invoke<SignedShredInspection>("inspect_shred_targets", { paths }),

  shredFilesSecure: (paths: string[], passes: number, actionToken: string) =>
    invoke<ShredResult>("shred_files_secure", {
      paths,
      passes,
      actionToken,
    }),

  cancelShredder: () => invoke<boolean>("cancel_shredder"),

  inspectDnsStatus: () => invoke<DnsStatusReport>("inspect_dns_status"),

  flushDnsCache: () => invoke<DnsFlushResult>("flush_dns_cache"),

  applyCleanDnsPreset: (adapterName: string, preset: DnsPreset) =>
    invoke<DnsApplyResult>("apply_clean_dns_preset", {
      adapterName,
      preset,
    }),

  inspectDriveDirtyAndHealth: () =>
    invoke<DriveAndSecurityHealthReport>("inspect_drive_dirty_and_health"),

  optimizeDriveSmart: (driveLetter: string) =>
    invoke<DriveOptimizeResult>("optimize_drive_smart", { driveLetter }),

  inspectHardwareHealth: () =>
    invoke<HardwareDriverReport>("inspect_hardware_health"),

  exportDriverBackup: (destDir: string | null) =>
    invoke<DriverBackupResult>("export_driver_backup", { destDir }),

  sampleLiveSystemMetrics: () =>
    invoke<LiveSystemSnapshot>("sample_live_system_metrics"),

  throttleProcessEcoqos: (pid: number, enable: boolean) =>
    invoke<EcoQosToggleResult>("throttle_process_ecoqos", { pid, enable }),

  listRecycleBinRecent: (limit?: number) =>
    invoke<RecycledItemSummary[]>("list_recycle_bin_recent", {
      limit: limit ?? 40,
    }),

  restoreRecycledItem: (iFilePath: string) =>
    invoke<RecycledRestoreResult>("restore_recycled_item", { iFilePath }),

  // DriveShift v4.1.0 Anti-Ads Backend IPC (P0.5–P3 — zero frontend fetch, CSP-compliant)
  antiadsStatus: (): Promise<AntiAdsStatus> => {
    if (!isTauriRuntime()) return Promise.resolve(makePreviewAntiAdsStatus());
    return tauriInvoke<AntiAdsStatus>("antiads_status");
  },

  antiadsEnable: (
    options?: AntiAdsEnableOptions
  ): Promise<AntiAdsEnableResult> => {
    if (!isTauriRuntime()) {
      const status = makePreviewAntiAdsStatus(true);
      return Promise.resolve({
        status,
        elevation: null,
        inventory: makePreviewAntiAdsInventory(true),
        footprint_breakdown: null,
      });
    }
    return tauriInvoke<AntiAdsEnableResult>("antiads_enable", {
      options: options ?? null,
    });
  },

  antiadsDisable: (
    options?: AntiAdsDisableOptions
  ): Promise<AntiAdsDisableResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        status: makePreviewAntiAdsStatus(false),
        elevation: null,
      });
    }
    return tauriInvoke<AntiAdsDisableResult>("antiads_disable", {
      options: options ?? null,
    });
  },

  antiadsInventory: (): Promise<AntiAdsInventory> => {
    if (!isTauriRuntime()) return Promise.resolve(makePreviewAntiAdsInventory());
    return tauriInvoke<AntiAdsInventory>("antiads_inventory");
  },

  antiadsDiag: (): Promise<AntiAdsDiag> => {
    if (!isTauriRuntime()) {
      const status = makePreviewAntiAdsStatus();
      return Promise.resolve({
        status,
        inventory: makePreviewAntiAdsInventory(),
        memory: {
          pid: 0,
          working_set_bytes: 0,
          peak_working_set_bytes: 0,
          private_bytes: 0,
          working_set_mb: 0,
          peak_working_set_mb: 0,
          private_mb: 0,
        },
        footprint_breakdown: null,
        port_53_all_listeners: [],
        network: {
          all_adapters: [],
          eligible_adapters: [],
          skipped_adapters: [],
          warp_service_running: false,
          warp_dns_active: false,
        },
        wal_path: "",
        wal_exists: false,
        wal_snapshot: null,
        last_elevation: null,
        doh_bypass: { bypass_detected: false, warning_vi: null, probes: [] },
        dns_stats: {
          day: new Date().toISOString().slice(0, 10),
          total_blocked: 0,
          by_layer: {},
          by_category: {},
          by_domain: {},
        },
        startup_recovery: null,
      });
    }
    return tauriInvoke<AntiAdsDiag>("antiads_diag");
  },

  antiadsRecoverDns: (
    allowUac = true
  ): Promise<AntiAdsStartupRecoveryInfo> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        wal_found: false,
        wal_path: "",
        wal_pid: 0,
        recovered: false,
        wal_deleted: false,
        needs_uac: false,
        auto_uac_attempted: false,
        blocking_modal: false,
        reason_code: null,
        adapters: [],
        detail: "Preview mode — không có WAL treo",
        pid: 0,
        exe_path: "",
        timestamp: new Date().toISOString(),
      });
    }
    return tauriInvoke<AntiAdsStartupRecoveryInfo>("antiads_recover_dns", {
      allowUac,
    });
  },

  antiadsInstallYoutubeCa: (): Promise<AntiAdsStatus> => {
    if (!isTauriRuntime()) {
      return Promise.resolve(makePreviewAntiAdsStatus(true));
    }
    return tauriInvoke<AntiAdsStatus>("antiads_install_youtube_ca");
  },

  antiadsRemoveYoutubeCa: (): Promise<AntiAdsStatus> => {
    if (!isTauriRuntime()) {
      return Promise.resolve(makePreviewAntiAdsStatus(true));
    }
    return tauriInvoke<AntiAdsStatus>("antiads_remove_youtube_ca");
  },

  antiadsProxySelfTest: (): Promise<AntiAdsLocalProxySelfTest> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        proxy_addr: "127.0.0.1:49217",
        ad_connect_blocked: true,
        ad_connect_status: "HTTP/1.1 403 Forbidden",
        ad_http_blocked: true,
        ad_http_status: "HTTP/1.1 403 Forbidden",
        bank_bypass_verified: true,
        youtube_mitm_eligible: true,
        passed: true,
        detail: "Preview self-test PASS",
      });
    }
    return tauriInvoke<AntiAdsLocalProxySelfTest>("antiads_proxy_self_test");
  },

  antiadsSyncStoreExtension: (
    chromeStoreId?: string | null,
    edgeStoreId?: string | null
  ): Promise<AntiAdsStatus> => {
    if (!isTauriRuntime()) {
      return Promise.resolve(makePreviewAntiAdsStatus(true));
    }
    return tauriInvoke<AntiAdsStatus>("antiads_sync_store_extension", {
      chromeStoreId: chromeStoreId ?? null,
      edgeStoreId: edgeStoreId ?? null,
    });
  },

  antiadsEmergencyRescue: (): Promise<AntiAdsStatus> => {
    if (!isTauriRuntime()) {
      return Promise.resolve(makePreviewAntiAdsStatus(false));
    }
    return tauriInvoke<AntiAdsStatus>("antiads_emergency_rescue");
  },

  antiadsGetListsMeta: (): Promise<AntiAdsFilterListsMeta | null> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        schema_version: 1,
        updated_at: new Date().toISOString(),
        sha256: "preview00000000",
        valid_rules: 142329,
        unique_domains: 97410,
        merged_bytes: 5_200_000,
        source: "local_disk",
        feeds: [],
      });
    }
    return tauriInvoke<AntiAdsFilterListsMeta | null>("antiads_get_lists_meta");
  },

  antiadsUpdateListsNow: (): Promise<AntiAdsFilterListsUpdateResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        ok: true,
        changed: false,
        duration_ms: 420,
        detail: "Preview: bộ lọc đã mới nhất",
        meta: {
          schema_version: 1,
          updated_at: new Date().toISOString(),
          sha256: "preview00000000",
          valid_rules: 142329,
          unique_domains: 97410,
          merged_bytes: 5_200_000,
          source: "online_https_verified",
          feeds: [],
        },
      });
    }
    return tauriInvoke<AntiAdsFilterListsUpdateResult>("antiads_update_lists_now");
  },

  antiadsLaunchCleanMedia: (
    platform: CleanMediaPlatform,
    launch = true,
    createShortcut = false
  ): Promise<CleanMediaLaunchResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        platform,
        url:
          platform === "spotify"
            ? "https://open.spotify.com"
            : platform === "soundcloud"
              ? "https://soundcloud.com"
              : "https://www.youtube.com",
        browser_name: "Google Chrome",
        browser_exe: "chrome.exe",
        launched: launch,
        shortcut_path: createShortcut ? "Desktop\\shortcut.lnk" : null,
        detail: `Preview: đã mở ${platform}`,
      });
    }
    return tauriInvoke<CleanMediaLaunchResult>("antiads_launch_clean_media", {
      platform,
      launch,
      createShortcut,
    });
  },

  trimRamSmart: (): Promise<RamTrimReport> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        ramUsedBeforeBytes: 10_000_000_000,
        ramUsedAfterBytes: 8_800_000_000,
        ramTotalBytes: 16_000_000_000,
        reclaimedBytes: 1_200_000_000,
        trimmedProcesses: 24,
        skippedProtected: 18,
        durationMs: 112,
        messageVi: "Preview: Đã giải phóng 1,144 MB RAM.",
        messageEn: "Preview: Reclaimed 1,144 MB RAM.",
      });
    }
    return tauriInvoke<RamTrimReport>("trim_ram_smart");
  },

  setFloatingPillVisible: (visible: boolean): Promise<boolean> => {
    if (!isTauriRuntime()) return Promise.resolve(visible);
    return tauriInvoke<boolean>("set_floating_pill_visible", { visible });
  },

  getFloatingPillVisible: (): Promise<boolean> => {
    if (!isTauriRuntime()) return Promise.resolve(false);
    return tauriInvoke<boolean>("get_floating_pill_visible");
  },

  focusMainWindow: (): Promise<void> => {
    if (!isTauriRuntime()) return Promise.resolve();
    return tauriInvoke<void>("focus_main_window");
  },

  auditPrivacyShield: (includeBloatware = true): Promise<PrivacyShieldAudit> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        rules: [],
        protectedCount: 0,
        totalCount: 10,
        scorePercent: 0,
        hasUndoBackup: false,
        undoRegPath: null,
        bloatwareApps: [],
        auditedAt: new Date().toISOString(),
      });
    }
    return tauriInvoke<PrivacyShieldAudit>("audit_privacy_shield", {
      includeBloatware,
    });
  },

  applyPrivacyRules: (ruleIds: string[]): Promise<PrivacyApplyResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        appliedCount: ruleIds.length,
        undoRegPath: null,
        audit: {
          rules: [],
          protectedCount: ruleIds.length,
          totalCount: 10,
          scorePercent: ruleIds.length * 10,
          hasUndoBackup: true,
          undoRegPath: null,
          bloatwareApps: [],
          auditedAt: new Date().toISOString(),
        },
        messageVi: `Preview: Đã áp dụng ${ruleIds.length} mục.`,
        messageEn: `Preview: Applied ${ruleIds.length} rules.`,
      });
    }
    return tauriInvoke<PrivacyApplyResult>("apply_privacy_rules", { ruleIds });
  },

  revertPrivacyRule: (ruleId: string): Promise<PrivacyApplyResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        appliedCount: 1,
        undoRegPath: null,
        audit: {
          rules: [],
          protectedCount: 0,
          totalCount: 10,
          scorePercent: 0,
          hasUndoBackup: false,
          undoRegPath: null,
          bloatwareApps: [],
          auditedAt: new Date().toISOString(),
        },
        messageVi: `Preview: Đã tắt bảo vệ ${ruleId}.`,
        messageEn: `Preview: Reverted ${ruleId}.`,
      });
    }
    return tauriInvoke<PrivacyApplyResult>("revert_privacy_rule", { ruleId });
  },

  restorePrivacyDefaults: (): Promise<PrivacyApplyResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        appliedCount: 0,
        undoRegPath: null,
        audit: {
          rules: [],
          protectedCount: 0,
          totalCount: 10,
          scorePercent: 0,
          hasUndoBackup: false,
          undoRegPath: null,
          bloatwareApps: [],
          auditedAt: new Date().toISOString(),
        },
        messageVi: "Preview: Đã khôi phục mặc định Windows.",
        messageEn: "Preview: Restored Windows defaults.",
      });
    }
    return tauriInvoke<PrivacyApplyResult>("restore_privacy_defaults");
  },

  removeCuratedBloatware: (
    packageNames: string[]
  ): Promise<BloatwareRemoveResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        removed: packageNames,
        failed: [],
        messageVi: `Preview: Đã gỡ ${packageNames.length} ứng dụng.`,
        messageEn: `Preview: Removed ${packageNames.length} apps.`,
      });
    }
    return tauriInvoke<BloatwareRemoveResult>("remove_curated_bloatware", {
      packageNames,
    });
  },

  scanWhqlDriverUpdates: (): Promise<WhqlDriverScanReport> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        updates: [],
        totalAvailable: 0,
        scannedAt: new Date().toISOString(),
        source: "Microsoft Windows Update Agent (WHQL)",
        messageVi: "Preview: Tất cả driver đều đã mới nhất.",
        messageEn: "Preview: All WHQL drivers are up to date.",
      });
    }
    return tauriInvoke<WhqlDriverScanReport>("scan_whql_driver_updates");
  },

  openWindowsDriverUpdates: (): Promise<void> => {
    if (!isTauriRuntime()) return Promise.resolve();
    return tauriInvoke<void>("open_windows_driver_updates");
  },

  checkAppUpdate: (): Promise<AppUpdateCheckResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        currentVersion: "4.1.0",
        latestVersion: "4.1.0",
        hasUpdate: false,
        releaseUrl: "https://github.com/imvoka3701/driver-shift/releases/latest",
        releaseName: "DriveShift v4.1.0",
        publishedAt: new Date().toISOString(),
        notesPreview: "",
      });
    }
    return tauriInvoke<AppUpdateCheckResult>("check_app_update");
  },

  scanAiCodingFootprint: (
    customRoots?: string[] | null,
    staleDays?: number | null
  ): Promise<SignedAiFootprintReport> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        report: {
          scanId: "preview-ai-scan",
          scannedRoots: [],
          items: [],
          totalReclaimableBytes: 0,
          greenSafeBytes: 0,
          amberReviewBytes: 0,
          protectedSummary: {
            protectedItemsSkipped: 0,
            activeSessionsProtected: 0,
            redBlockExamples: [],
          },
          durationMs: 0,
          scannedAt: new Date().toISOString(),
        },
        actionToken: "preview-token",
        tokenExpiresInSecs: 300,
      });
    }
    return tauriInvoke<SignedAiFootprintReport>("scan_ai_coding_footprint", {
      customRoots: customRoots ?? null,
      staleDays: staleDays ?? null,
    });
  },

  cancelAiCodingScan: (): Promise<boolean> => {
    if (!isTauriRuntime()) return Promise.resolve(false);
    return tauriInvoke<boolean>("cancel_ai_coding_scan");
  },

  cleanAiCodingItems: (
    paths: string[],
    mode: AiCleanMode,
    actionToken: string
  ): Promise<AiCleanExecutionReport> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        mode,
        cleanedCount: 0,
        blockedCount: 0,
        freedBytes: 0,
        deletedFiles: 0,
        outcomes: [],
        durationMs: 0,
        messageVi: "Preview mode",
        messageEn: "Preview mode",
      });
    }
    return tauriInvoke<AiCleanExecutionReport>("clean_ai_coding_items", {
      paths,
      mode,
      actionToken,
    });
  },

  probeGameServers: (
    gameFilter?: GameTitle | null,
    samples?: number | null
  ): Promise<GameServerProbeReport> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        results: [],
        bestRegionId: null,
        durationMs: 0,
        probedAt: new Date().toISOString(),
      });
    }
    return tauriInvoke<GameServerProbeReport>("probe_game_servers", {
      gameFilter: gameFilter ?? null,
      samples: samples ?? null,
    });
  },

  sampleAppNetworkXray: (): Promise<AppNetworkXrayReport> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        apps: [],
        detectedGames: [],
        backgroundHogCount: 0,
        totalTcpEstablished: 0,
        totalUdpSockets: 0,
        sampledAt: new Date().toISOString(),
      });
    }
    return tauriInvoke<AppNetworkXrayReport>("sample_app_network_xray");
  },

  inspectNetBoostStatus: (): Promise<NetBoostStatus> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        active: false,
        wifiAntiSpikeActive: false,
        wifiNeedsUac: false,
        wifiAdapters: [],
        throttledPids: [],
        throttledNames: [],
        qosPolicy: {
          valorantDscp46: false,
          lolDscp46: false,
          cs2Dscp46: false,
          allApplied: false,
        },
        relayTier2: {
          available: false,
          modeLabel: "LOCAL_PURE_RUST_TIER1",
          noteVi: "Preview",
          noteEn: "Preview",
        },
        walPresent: false,
        detailVi: "Preview",
        detailEn: "Preview",
        updatedAt: new Date().toISOString(),
      });
    }
    return tauriInvoke<NetBoostStatus>("inspect_net_boost_status");
  },

  enableGameNetBoost: (
    options?: NetBoostEnableOptions
  ): Promise<NetBoostStatus> => {
    if (!isTauriRuntime()) return api.inspectNetBoostStatus();
    return tauriInvoke<NetBoostStatus>("enable_game_net_boost", {
      options: options ?? null,
    });
  },

  disableGameNetBoost: (): Promise<NetBoostStatus> => {
    if (!isTauriRuntime()) return api.inspectNetBoostStatus();
    return tauriInvoke<NetBoostStatus>("disable_game_net_boost");
  },

  applyGameQosDscpPolicies: (enable: boolean): Promise<QosApplyResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        requestedEnable: enable,
        status: {
          valorantDscp46: enable,
          lolDscp46: enable,
          cs2Dscp46: enable,
          allApplied: enable,
        },
        uacPrompted: true,
        messageVi: "Preview QoS",
        messageEn: "Preview QoS",
      });
    }
    return tauriInvoke<QosApplyResult>("apply_game_qos_dscp_policies", {
      enable,
    });
  },

  inspectDeepFreezeSnapshot: (): Promise<DeepFreezeSnapshot> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        groups: [],
        frozenGroupCount: 0,
        frozenPidCount: 0,
        totalReclaimedBytes: 0,
        walPath: "",
        sampledAt: new Date().toISOString(),
      });
    }
    return tauriInvoke<DeepFreezeSnapshot>("inspect_deep_freeze_snapshot");
  },

  freezeAppGroup: (appKey: string): Promise<DeepFreezeActionResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        appKey,
        frozen: true,
        affectedPids: 0,
        ramBeforeBytes: 0,
        ramAfterBytes: 0,
        reclaimedBytes: 0,
        snapshot: {
          groups: [],
          frozenGroupCount: 0,
          frozenPidCount: 0,
          totalReclaimedBytes: 0,
          walPath: "",
          sampledAt: new Date().toISOString(),
        },
        messageVi: "Preview freeze",
        messageEn: "Preview freeze",
      });
    }
    return tauriInvoke<DeepFreezeActionResult>("freeze_app_group", { appKey });
  },

  thawAppGroup: (appKey: string): Promise<DeepFreezeActionResult> => {
    if (!isTauriRuntime()) {
      return Promise.resolve({
        appKey,
        frozen: false,
        affectedPids: 0,
        ramBeforeBytes: 0,
        ramAfterBytes: 0,
        reclaimedBytes: 0,
        snapshot: {
          groups: [],
          frozenGroupCount: 0,
          frozenPidCount: 0,
          totalReclaimedBytes: 0,
          walPath: "",
          sampledAt: new Date().toISOString(),
        },
        messageVi: "Preview thaw",
        messageEn: "Preview thaw",
      });
    }
    return tauriInvoke<DeepFreezeActionResult>("thaw_app_group", { appKey });
  },

  thawAllFrozenApps: (): Promise<DeepFreezeSnapshot> => {
    if (!isTauriRuntime()) return api.inspectDeepFreezeSnapshot();
    return tauriInvoke<DeepFreezeSnapshot>("thaw_all_frozen_apps");
  },
};

function makePreviewAntiAdsStatus(enabled = false): AntiAdsStatus {
  return {
    master: enabled ? "ON" : "OFF",
    layer_a: enabled ? "ON" : "OFF",
    layer_b: enabled ? "ON" : "OFF",
    layer_c: "NOT_INSTALLED",
    layer_d: "NOT_INSTALLED",
    dns_owner: enabled ? "AntiAds" : "System",
    reason_code: null,
    detail: enabled
      ? "Preview mode: Lớp A + Lớp B đang hoạt động"
      : "Anti-Ads tắt (chưa bật Lớp A/B)",
    pid: 0,
    exe_path: "driveshift-app.exe",
    timestamp: new Date().toISOString(),
    is_elevated: false,
    blocking_modal: false,
    warnings: [],
    port_53_shared_with: [],
    port_53_probe: null,
    layer_b_bind_v4: enabled ? "127.0.0.1:53" : null,
    layer_b_bind_v6: enabled ? "[::1]:53" : null,
    warp_detected: false,
    doh_bypass_detected: false,
    doh_warning_vi: null,
    extension_status: null,
    active_adapters: enabled ? ["Wi-Fi"] : [],
    skipped_adapters: [],
    recovered_on_startup: null,
    proxy_state: enabled ? "ON" : "OFF",
    proxy_addr: enabled ? "127.0.0.1:49217" : null,
    proxy_system_applied: enabled,
    proxy_stats: {
      requests_total: 0,
      blocked_total: 0,
      tunneled_total: 0,
      bypassed_total: 0,
      youtube_mitm_connections: 0,
      youtube_ads_pruned: 0,
      errors_total: 0,
    },
    proxy_self_test: null,
    youtube_mitm_active: enabled,
    ca_trusted: enabled,
    ca_thumbprint: null,
    ca_declined: false,
    browsers_detected: [],
    pipeline_steps: [],
  };
}

function makePreviewAntiAdsInventory(loaded = false): AntiAdsInventory {
  return {
    pid: 0,
    exe_path: "driveshift-app.exe",
    timestamp: new Date().toISOString(),
    canonical_lists_dir: "%LOCALAPPDATA%\\DriveShift\\antiads\\lists",
    bench_list_path_flag: null,
    lists_missing: false,
    rules_formula: "layer_a_valid_rules + layer_b_unique_hosts",
    layer_a_loaded: loaded,
    layer_a_source_kind: loaded ? "bundled_resource_merged_list" : "unloaded",
    layer_a_list_path: "",
    layer_a_stats: null,
    layer_a_file_valid_rules: loaded ? 142329 : 0,
    layer_a_file_non_comment_lines: loaded ? 147961 : 0,
    layer_b_loaded: loaded,
    layer_b_source_kind: loaded ? "bundled_resource_domain_blocklist" : "unloaded",
    layer_b_list_path: "",
    layer_b_file_planned_unique_hosts: loaded ? 97410 : 0,
    layer_b_file_planned_entries: loaded ? 97410 : 0,
    layer_b_unique_domains: loaded ? 97410 : 0,
    layer_b_hickory_entries: loaded ? 97410 : 0,
    layer_b_silent_drops: 0,
    rules_match_inventory: true,
    rules_loaded_total: loaded ? 239739 : 0,
    rules_planned_total: loaded ? 239739 : 0,
  };
}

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
  onTrayOpenAntiAds?: () => void;
  onAntiAdsStatus?: (status: AntiAdsStatus) => void;
  onAntiAdsRecovered?: (recovery: AntiAdsStartupRecoveryInfo) => void;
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
    listen("tray:open_antiads", () => h.onTrayOpenAntiAds?.()),
    listen<AntiAdsStatus>("antiads://status", (ev) =>
      h.onAntiAdsStatus?.(ev.payload)
    ),
    listen<AntiAdsStartupRecoveryInfo>("antiads://recovered", (ev) =>
      h.onAntiAdsRecovered?.(ev.payload)
    ),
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
