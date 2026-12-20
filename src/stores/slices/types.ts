import type { StateCreator } from "zustand";
import type {
  ActiveTab,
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
  BoostSessionRecord,
  BrowserCleanReport,
  BrowserCleanRequest,
  BrowserCleanResult,
  BrowserSecurityAudit,
  CacheCleanResult,
  CockpitSubTab,
  CompressionAlgorithm,
  CompressionInspection,
  CompressionResult,
  ContextMenuDetails,
  DecompressionResult,
  DetectedPreset,
  DevArtifactPurgeResult,
  DevArtifactScanReport,
  DnsApplyResult,
  DnsFlushResult,
  DnsPreset,
  DnsStatusReport,
  DraftQueueItem,
  DriveAndSecurityHealthReport,
  DriveInfo,
  DriveOptimizeResult,
  DriverBackupResult,
  DuplicateScanReport,
  EcoQosToggleResult,
  GameDiscoveryReport,
  GameRelocateRequest,
  GameRelocateResult,
  HardwareDriverReport,
  InstallManifestRecord,
  InstalledAppInfo,
  InstalledAppsReport,
  InterruptedJobInfo,
  JobStatus,
  LeftoverCleanupResult,
  LeftoverScanReport,
  LiveSystemSnapshot,
  LockInspectionReport,
  LockingProcess,
  MoveMode,
  MultiDriveDiagnosisReport,
  PhotoDedupAction,
  PhotoResolveResult,
  PhotoScanReport,
  PhotoSimilarityLevel,
  PlanExecutionReport,
  PlanSessionRecord,
  PresetCategory,
  RecoveryAction,
  RecycleBinSummary,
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
  SafetySeverity,
  ScannedCandidate,
  ShellContextMenuEntry,
  ShredInspection,
  ShredResult,
  SoftwareUpdateExecution,
  SoftwareUpdateReport,
  SolveStrategy,
  StartupInventory,
  StorageGrowthReport,
  SurgicalRepairReport,
  SurgicalRepairResult,
  TransferJob,
  TransferProgress,
  UninstallFollowupReport,
  UninstallLeftoverCleanResult,
  UnlockRequest,
  UnlockResult,
  VaultDecryptResult,
  VaultEncryptResult,
  VaultInitResult,
  VaultSubTab,
  VerifyLevel,
  VolumeRelinkCandidate,
  WindowsStartupDetails,
  XrayCleanupResult,
  XrayReport,
} from "../../types";

export interface LockModalState {
  sourcePath: string;
  jobId: string | null;
  processes: LockingProcess[];
}

export interface ToastMessage {
  id: string;
  tone: "info" | "success" | "warning" | "error";
  text: string;
}

export interface AutopilotSlice {
  autopilotGoalGb: number;
  autopilotSourceDrive: string;
  autopilotStrategy: SolveStrategy;
  autopilotIncludeDedup: boolean;
  autopilotPermanentDeleteJunk: boolean;
  autopilotPlan: AutopilotPlan | null;
  autopilotToken: string | null;
  autopilotSelectedStepIds: string[];
  autopilotSolving: boolean;
  autopilotExecuting: boolean;
  autopilotPaused: boolean;
  autopilotRollingBack: boolean;
  autopilotProgress: AutopilotStepProgress | null;
  autopilotLastReport: PlanExecutionReport | null;
  planSessions: PlanSessionRecord[];

  setAutopilotGoalGb: (gb: number) => void;
  setAutopilotSourceDrive: (drive: string) => void;
  setAutopilotStrategy: (strategy: SolveStrategy) => void;
  setAutopilotIncludeDedup: (include: boolean) => void;
  setAutopilotPermanentDeleteJunk: (permanent: boolean) => void;
  togglePlanStepSelection: (stepId: string) => void;
  solveAutopilotPlan: (overrides?: {
    targetGb?: number;
    sourceDrive?: string;
    strategy?: SolveStrategy;
    excludeTerms?: string[];
    preserveLastReport?: boolean;
  }) => Promise<void>;
  executeCurrentAutopilotPlan: (options?: {
    stepIdsOverride?: string[];
    permanentDeleteJunk?: boolean;
  }) => Promise<void>;
  pauseAutopilotPlan: () => Promise<void>;
  resumeAutopilotPlan: () => Promise<void>;
  cancelAutopilotPlan: () => Promise<void>;
  rollbackAutopilotSession: (sessionId: string) => Promise<void>;
  handleAutopilotProgress: (progress: AutopilotStepProgress) => void;
  handleAutopilotLocked: (
    sourcePath: string,
    processes: LockingProcess[]
  ) => void;
  loadPlanSessions: () => Promise<void>;
}

export interface XrayMediaSlice {
  xrayReport: XrayReport | null;
  xrayToken: string | null;
  xrayScanning: boolean;
  xrayCleaning: boolean;

  photoReport: PhotoScanReport | null;
  photoToken: string | null;
  photoScanning: boolean;
  photoResolving: boolean;
  photoSimilarityLevel: PhotoSimilarityLevel;

  leftoverReport: LeftoverScanReport | null;
  leftoverToken: string | null;
  leftoverScanning: boolean;
  leftoverCleaning: boolean;

  compactorInspection: CompressionInspection | null;
  compactorToken: string | null;
  compactorAlgorithm: CompressionAlgorithm;
  compactorVerifyBlake3: boolean;
  compactorBusy: boolean;
  compactorLastResult: CompressionResult | null;
  compactorLastDecompress: DecompressionResult | null;

  gameReport: GameDiscoveryReport | null;
  gameToken: string | null;
  gameBusy: boolean;
  gameMovingId: string | null;
  gameLastResult: GameRelocateResult | null;
  gameLastError: string | null;
  gameFilterQuery: string;

  runXrayScan: (rootPath: string, includeAds?: boolean) => Promise<void>;
  cancelActiveXrayScan: () => Promise<void>;
  recycleSelectedXrayItems: (
    paths: string[]
  ) => Promise<XrayCleanupResult | null>;

  setPhotoSimilarityLevel: (level: PhotoSimilarityLevel) => void;
  runPhotoScan: (
    rootPath: string,
    similarityLevel?: PhotoSimilarityLevel
  ) => Promise<void>;
  cancelActivePhotoScan: () => Promise<void>;
  resolveSelectedPhotos: (
    keepPath: string,
    duplicatePaths: string[],
    action: PhotoDedupAction
  ) => Promise<PhotoResolveResult | null>;

  runLeftoverScan: (minSizeMb?: number, minStaleDays?: number) => Promise<void>;
  cancelActiveLeftoverScan: () => Promise<void>;
  recycleSelectedLeftovers: (
    paths: string[]
  ) => Promise<LeftoverCleanupResult | null>;

  setCompactorAlgorithm: (algorithm: CompressionAlgorithm) => void;
  setCompactorVerifyBlake3: (verify: boolean) => void;
  inspectCompactorFolder: (folderPath: string) => Promise<void>;
  runCompressFolder: (folderPath: string) => Promise<CompressionResult | null>;
  runDecompressFolder: (
    folderPath: string
  ) => Promise<DecompressionResult | null>;
  cancelActiveCompactor: () => Promise<void>;

  setGameFilterQuery: (query: string) => void;
  discoverGames: () => Promise<void>;
  cancelActiveGameOp: () => Promise<void>;
  relocateGame: (
    request: GameRelocateRequest
  ) => Promise<GameRelocateResult | null>;
}

export interface VaultTransferSlice {
  draftQueue: DraftQueueItem[];
  jobs: TransferJob[];
  relocatedItems: RelocatedItem[];
  interruptedJobs: InterruptedJobInfo[];
  showCrashModal: boolean;

  isQueueRunning: boolean;
  activeJobId: string | null;
  activeStage: JobStatus | null;
  activeStageMessage: string;
  activeProgress: TransferProgress | null;
  drawerVisible: boolean;
  lockModal: LockModalState | null;

  activeScanId: string | null;
  isScanning: boolean;
  scanRoot: string;
  scanMinSizeMb: number;
  scanResults: ScannedCandidate[];

  presets: DetectedPreset[];
  presetsLoading: boolean;
  presetsLoadedOnce: boolean;
  dedupReport: DuplicateScanReport | null;
  dedupScanning: boolean;
  growthReport: StorageGrowthReport | null;
  growthCapturing: boolean;
  safeCaches: SafeCacheCandidate[];
  safeCachesLoading: boolean;
  safeCachesCleaning: boolean;

  setShowCrashModal: (v: boolean) => void;
  setDrawerVisible: (v: boolean) => void;
  openLockModal: (state: LockModalState | null) => void;

  refreshVault: () => Promise<void>;
  refreshJobs: () => Promise<void>;
  refreshInterrupted: () => Promise<void>;

  addDroppedPaths: (
    paths: string[],
    overrideTargetRoot?: string
  ) => Promise<void>;
  removeDraftItem: (id: string) => void;
  clearDraftQueue: () => void;
  updateDraftMode: (id: string, mode: MoveMode) => Promise<void>;
  updateDraftTarget: (id: string, newTarget: string) => Promise<void>;
  retargetAllDraftItems: (newTargetRoot: string) => Promise<void>;
  acknowledgeDraftWarning: (id: string) => void;

  startTransferQueue: () => Promise<void>;
  pauseActiveJob: () => Promise<void>;
  resumeActiveJob: () => Promise<void>;
  cancelActiveJob: (cleanupPartial: boolean) => Promise<void>;
  recoverInterrupted: (
    jobId: string,
    action: RecoveryAction
  ) => Promise<void>;
  purgeSafetyBackup: (jobId: string) => Promise<void>;
  relinkVaultItem: (relocatedId: string, newTarget: string) => Promise<void>;
  restoreVaultItem: (relocatedId: string) => Promise<void>;

  startScan: (root: string, minSizeMb: number) => Promise<void>;
  cancelActiveScan: () => Promise<void>;

  loadPresets: (minSizeMb?: number) => Promise<void>;
  runDuplicateScan: (rootPath: string, minSizeMb: number) => Promise<void>;
  captureGrowthSnapshot: (
    scanRoot: string,
    minFolderMb?: number
  ) => Promise<void>;
  loadGrowthDiff: (scanRoot: string) => Promise<void>;
  loadSafeCaches: () => Promise<void>;
  runCleanSafeCaches: (
    cacheIds: string[],
    useRecycleBin: boolean
  ) => Promise<CacheCleanResult | null>;
  handleForwardedShiftPaths: (paths: string[]) => Promise<void>;

  handleDropSizeUpdated: (
    sourcePath: string,
    sizeBytes: number,
    fileCount: number
  ) => void;
  handleDropLocksUpdated: (
    sourcePath: string,
    lockingProcesses: LockingProcess[]
  ) => void;
  handleStageChanged: (
    jobId: string,
    toStage: JobStatus,
    message: string
  ) => void;
  handleProgress: (progress: TransferProgress) => void;
  handleTransferBlocked: (
    jobId: string,
    sourcePath: string,
    reason: string,
    processes: LockingProcess[]
  ) => void;
  handleTransferCompleted: (job: TransferJob) => void;
  handleTransferFailed: (jobId: string, message: string) => void;
  handleQueueFinished: () => void;
  handleScannerCompleted: (
    scanId: string,
    scanRoot: string,
    candidates: ScannedCandidate[]
  ) => void;
  handleScannerCancelled: (scanId: string) => void;
  handleScannerError: (scanId: string, message: string) => void;
}

export interface GuardianSettingsSlice {
  activeTab: ActiveTab;
  cockpitSubTab: CockpitSubTab;
  toolsMenuOpen: boolean;
  vaultSubTab: VaultSubTab;
  commandPaletteOpen: boolean;
  presetCategoryFilter: PresetCategory | "ALL";
  vaultAutoOpenSurvivalKit: boolean;

  bootstrap: AppBootstrapInfo | null;
  drives: DriveInfo[];
  targetRoot: string;
  verifyLevel: VerifyLevel;
  keepSafetyBackup: boolean;

  contextMenuEnabled: boolean;
  contextMenuDetails: ContextMenuDetails | null;
  startupDetails: WindowsStartupDetails | null;

  autopilotRules: AutopilotRule[];
  guardianReport: RuleEvaluationReport | null;
  guardianEvaluating: boolean;
  volumeRelinkCandidates: VolumeRelinkCandidate[];

  toasts: ToastMessage[];

  setActiveTab: (tab: ActiveTab) => void;
  setCockpitSubTab: (sub: CockpitSubTab) => void;
  setToolsMenuOpen: (open: boolean) => void;
  setVaultSubTab: (sub: VaultSubTab) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setPresetCategoryFilter: (cat: PresetCategory | "ALL") => void;
  setVaultAutoOpenSurvivalKit: (open: boolean) => void;
  setTargetRoot: (path: string) => void;
  setVerifyLevel: (v: VerifyLevel) => void;
  setKeepSafetyBackup: (v: boolean) => void;
  pushToast: (tone: ToastMessage["tone"], text: string) => void;
  dismissToast: (id: string) => void;

  bootstrapApp: () => Promise<void>;
  refreshDrives: () => Promise<void>;
  saveSettings: (
    settings: AppSettings,
    options?: { silent?: boolean }
  ) => Promise<void>;
  toggleExplorerContextMenu: (enabled: boolean) => Promise<void>;
  loadWindowsStartupDetails: () => Promise<void>;
  toggleWindowsStartup: (enabled: boolean) => Promise<void>;

  loadAutopilotRules: () => Promise<void>;
  updateAutopilotRule: (
    ruleId: string,
    enabled: boolean,
    thresholdBytes: number,
    minAgeDays: number,
    targetRoot: string
  ) => Promise<void>;
  evaluateGuardianNow: (silent?: boolean) => Promise<void>;
  scanVolumeRelink: () => Promise<void>;
  applyVolumeRelinkAll: () => Promise<void>;
  handleGuardianReportEvent: (report: RuleEvaluationReport) => void;
}

export interface SystemToolsSlice {
  spaceDiagnosis: MultiDriveDiagnosisReport | null;
  spaceDiagnosisBusy: boolean;

  devArtifactReport: DevArtifactScanReport | null;
  devArtifactToken: string | null;
  devArtifactBusy: boolean;
  devArtifactPurging: boolean;
  devArtifactLastResult: DevArtifactPurgeResult | null;

  recycleBinSummary: RecycleBinSummary | null;
  recycleBinToken: string | null;
  recycleBinBusy: boolean;

  lockReport: LockInspectionReport | null;
  lockToken: string | null;
  lockInspecting: boolean;
  lockExecuting: boolean;
  lockLastResult: UnlockResult | null;

  startupInventory: StartupInventory | null;
  startupLoading: boolean;
  startupBusyId: string | null;

  browserReport: BrowserCleanReport | null;
  browserToken: string | null;
  browserScanning: boolean;
  browserCleaning: boolean;
  browserLastResult: BrowserCleanResult | null;
  browserAudit: BrowserSecurityAudit | null;
  browserAuditLoading: boolean;

  runSpaceDiagnosis: (silent?: boolean) => Promise<void>;
  cancelSpaceDiagnosis: () => Promise<void>;
  scanDevArtifacts: (customRoots?: string[], minSizeMb?: number) => Promise<void>;
  cancelDevArtifactsScan: () => Promise<void>;
  purgeSelectedDevArtifacts: (paths: string[]) => Promise<DevArtifactPurgeResult | null>;
  loadRecycleBins: (silent?: boolean) => Promise<void>;
  emptyRecycleBin: (driveRoot: string | null) => Promise<RecyclePurgeResult | null>;
  inspectFileLocks: (targetPath: string) => Promise<void>;
  runFileUnlock: (request: UnlockRequest) => Promise<UnlockResult | null>;
  loadStartupEntries: () => Promise<void>;
  toggleStartupEntry: (entryId: string, enabled: boolean) => Promise<void>;
  restoreAllStartupDefaults: () => Promise<void>;
  scanBrowsers: () => Promise<void>;
  cancelActiveBrowserScan: () => Promise<void>;
  runBrowserClean: (request: BrowserCleanRequest) => Promise<BrowserCleanResult | null>;
  runBrowserSecurityAudit: () => Promise<void>;
}

export interface BoostRepairSlice {
  boostMode: BoostMode;
  boostPlan: BoostPlan | null;
  boostLoading: boolean;
  boostBusy: boolean;
  activeBoostSession: BoostSessionRecord | null;

  autoShutdownStatus: AutoShutdownStatus | null;
  autoShutdownBusy: boolean;

  shellContextMenus: ShellContextMenuEntry[];
  shellContextLoading: boolean;
  shellContextBusyId: string | null;

  surgicalReport: SurgicalRepairReport | null;
  surgicalToken: string | null;
  surgicalScanning: boolean;
  surgicalApplying: boolean;
  surgicalLastResult: SurgicalRepairResult | null;
  regSnapshots: RegistryUndoSnapshot[];
  regRestoringId: string | null;

  safeTweaks: SafeSystemTweak[];
  safeTweaksLoading: boolean;
  safeTweakBusyId: string | null;

  loadBoostPreview: (mode?: BoostMode) => Promise<void>;
  activateBoost: (req: BoostApplyRequest) => Promise<void>;
  deactivateBoost: () => Promise<void>;
  loadAutoShutdownStatus: () => Promise<void>;
  armAutoShutdown: (req: AutoShutdownRequest) => Promise<void>;
  disarmAutoShutdown: () => Promise<void>;

  loadShellContextMenus: () => Promise<void>;
  toggleShellContextMenu: (entryId: string, enabled: boolean) => Promise<void>;
  runSurgicalRepairScan: () => Promise<void>;
  applySelectedSurgicalRepairs: (
    selectedIds: string[]
  ) => Promise<SurgicalRepairResult | null>;
  restoreRegBackupSnapshot: (snapshotId: string) => Promise<void>;
  loadSafeSystemTweaks: () => Promise<void>;
  toggleSafeSystemTweak: (tweakId: string, enabled: boolean) => Promise<void>;
}

export interface AppsUpdateSlice {
  installedAppsReport: InstalledAppsReport | null;
  installedAppsLoading: boolean;
  uninstallingAppId: string | null;
  uninstallFollowup: UninstallFollowupReport | null;
  uninstallLeftoverToken: string | null;
  uninstallCleaningLeftovers: boolean;

  installManifests: InstallManifestRecord[];
  installManifestsLoading: boolean;
  installMonitorRunning: boolean;

  wingetReport: SoftwareUpdateReport | null;
  wingetToken: string | null;
  wingetChecking: boolean;
  wingetUpgrading: boolean;
  wingetLastExecution: SoftwareUpdateExecution | null;

  loadInstalledApps: () => Promise<void>;
  uninstallAppAndScanLeftovers: (app: InstalledAppInfo) => Promise<void>;
  clearUninstallFollowup: () => void;
  recycleFollowupLeftovers: (
    paths: string[]
  ) => Promise<UninstallLeftoverCleanResult | null>;

  loadInstallManifests: () => Promise<void>;
  runMonitoredInstaller: (
    installerPath: string,
    appNameHint?: string
  ) => Promise<void>;
  removeInstallManifest: (manifestId: string) => Promise<void>;

  checkAppUpdates: () => Promise<void>;
  cancelWingetOp: () => Promise<void>;
  upgradeSelectedApps: (
    packageIds: string[]
  ) => Promise<SoftwareUpdateExecution | null>;
}

export interface SecurityHealthSlice {
  safeVaultStatus: SafeVaultStatus | null;
  safeVaultLoading: boolean;
  safeVaultBusy: boolean;

  shredInspection: ShredInspection | null;
  shredToken: string | null;
  shredInspecting: boolean;
  shredding: boolean;
  shredLastResult: ShredResult | null;

  dnsReport: DnsStatusReport | null;
  dnsLoading: boolean;
  dnsBusy: boolean;
  dnsLastApply: DnsApplyResult | null;

  driveHealthReport: DriveAndSecurityHealthReport | null;
  driveOptimizeBusyLetter: string | null;
  driveOptimizeLastResult: DriveOptimizeResult | null;

  hardwareReport: HardwareDriverReport | null;
  driverBackupBusy: boolean;
  driverBackupLastResult: DriverBackupResult | null;

  liveMetrics: LiveSystemSnapshot | null;
  liveMetricsLoading: boolean;
  ecoqosBusyPid: number | null;
  ecoqosEnabledPids: number[];

  recycledRecent: RecycledItemSummary[];
  recycledLoading: boolean;
  recycledRestoringId: string | null;

  loadSafeVaultStatus: () => Promise<void>;
  initSafeVault: (password: string) => Promise<VaultInitResult | null>;
  resetSafeVaultWithRecovery: (
    recoveryKey: string,
    newPassword: string
  ) => Promise<VaultInitResult | null>;
  quickLockVaultFolder: (
    folderPath: string,
    password: string
  ) => Promise<SafeVaultEntry | null>;
  quickUnlockVaultFolder: (
    entryId: string,
    password: string
  ) => Promise<SafeVaultEntry | null>;
  encryptVaultFile: (
    filePath: string,
    password: string,
    deleteOriginal: boolean
  ) => Promise<VaultEncryptResult | null>;
  decryptVaultFile: (
    entryId: string,
    password: string,
    removeVaultFile: boolean
  ) => Promise<VaultDecryptResult | null>;
  removeVaultEntryRecord: (entryId: string, force?: boolean) => Promise<void>;

  inspectShredPaths: (paths: string[]) => Promise<void>;
  clearShredInspection: () => void;
  executeShredFiles: (
    paths: string[],
    passes: number
  ) => Promise<ShredResult | null>;
  cancelActiveShredder: () => Promise<void>;

  loadDnsStatus: () => Promise<void>;
  flushDnsNow: () => Promise<DnsFlushResult | null>;
  applyDnsPreset: (
    adapterName: string,
    preset: DnsPreset
  ) => Promise<DnsApplyResult | null>;

  loadSystemHealthBundle: () => Promise<void>;
  optimizeDriveNow: (driveLetter: string) => Promise<DriveOptimizeResult | null>;
  backupDriversNow: (destDir?: string | null) => Promise<DriverBackupResult | null>;
  sampleLiveMetricsNow: () => Promise<void>;
  toggleProcessEcoqos: (
    pid: number,
    enable: boolean
  ) => Promise<EcoQosToggleResult | null>;
  loadRecycledRecent: () => Promise<void>;
  restoreRecycledNow: (
    item: RecycledItemSummary
  ) => Promise<RecycledRestoreResult | null>;
}

export type AppStoreState = AutopilotSlice &
  XrayMediaSlice &
  VaultTransferSlice &
  GuardianSettingsSlice &
  SystemToolsSlice &
  BoostRepairSlice &
  AppsUpdateSlice &
  SecurityHealthSlice;

export type AppSliceCreator<T> = StateCreator<AppStoreState, [], [], T>;

export function normalizeWin(p: string): string {
  return p.replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();
}

export function aggregateSeverity(
  issues: { severity: SafetySeverity }[]
): SafetySeverity {
  if (issues.some((i) => i.severity === "BLOCKED")) return "BLOCKED";
  if (issues.some((i) => i.severity === "WARNING")) return "WARNING";
  return "OK";
}

export function extractErrMessage(err: unknown): string {
  return typeof err === "object" && err && "message" in err
    ? String((err as { message: unknown }).message)
    : String(err);
}
