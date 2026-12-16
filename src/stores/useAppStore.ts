import { create } from "zustand";
import { api } from "../lib/tauri";
import type {
  ActiveTab,
  AppBootstrapInfo,
  AppSettings,
  AutopilotPlan,
  AutopilotRule,
  AutopilotStepProgress,
  CacheCleanResult,
  CockpitSubTab,
  CompressionAlgorithm,
  CompressionInspection,
  CompressionResult,
  ContextMenuDetails,
  DecompressionResult,
  DetectedPreset,
  DraftQueueItem,
  DriveInfo,
  DuplicateScanReport,
  GameDiscoveryReport,
  GameRelocateRequest,
  GameRelocateResult,
  InterruptedJobInfo,
  JobStatus,
  LeftoverCleanupResult,
  LeftoverScanReport,
  LockingProcess,
  MoveMode,
  PhotoDedupAction,
  PhotoResolveResult,
  PhotoScanReport,
  PhotoSimilarityLevel,
  PlanExecutionReport,
  PlanSessionRecord,
  PresetCategory,
  RecoveryAction,
  RelocatedItem,
  RuleEvaluationReport,
  SafeCacheCandidate,
  SafetySeverity,
  ScannedCandidate,
  SolveStrategy,
  StorageGrowthReport,
  TransferJob,
  TransferProgress,
  VaultSubTab,
  VerifyLevel,
  VolumeRelinkCandidate,
  WindowsStartupDetails,
  XrayCleanupResult,
  XrayReport,
} from "../types";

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

interface AppStoreState {
  activeTab: ActiveTab;
  cockpitSubTab: CockpitSubTab;
  vaultSubTab: VaultSubTab;
  commandPaletteOpen: boolean;
  presetCategoryFilter: PresetCategory | "ALL";
  vaultAutoOpenSurvivalKit: boolean;

  bootstrap: AppBootstrapInfo | null;
  drives: DriveInfo[];
  targetRoot: string;
  verifyLevel: VerifyLevel;
  keepSafetyBackup: boolean;

  draftQueue: DraftQueueItem[];
  jobs: TransferJob[];
  relocatedItems: RelocatedItem[];
  interruptedJobs: InterruptedJobInfo[];
  showCrashModal: boolean;

  // Live transfer drawer
  isQueueRunning: boolean;
  activeJobId: string | null;
  activeStage: JobStatus | null;
  activeStageMessage: string;
  activeProgress: TransferProgress | null;
  drawerVisible: boolean;

  // Lock resolution modal
  lockModal: LockModalState | null;

  // Smart Disk Scanner
  activeScanId: string | null;
  isScanning: boolean;
  scanRoot: string;
  scanMinSizeMb: number;
  scanResults: ScannedCandidate[];

  // DriveShift v2.0 Features
  presets: DetectedPreset[];
  presetsLoading: boolean;
  presetsLoadedOnce: boolean;
  dedupReport: DuplicateScanReport | null;
  dedupScanning: boolean;
  growthReport: StorageGrowthReport | null;
  growthCapturing: boolean;
  contextMenuEnabled: boolean;
  contextMenuDetails: ContextMenuDetails | null;
  safeCaches: SafeCacheCandidate[];
  safeCachesLoading: boolean;
  safeCachesCleaning: boolean;

  // DriveShift v3.0 / v4.0 Phase 0 Pure-Rust Autopilot & Guardian State
  autopilotGoalGb: number;
  autopilotStrategy: SolveStrategy;
  autopilotIncludeDedup: boolean;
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
  autopilotRules: AutopilotRule[];
  guardianReport: RuleEvaluationReport | null;
  guardianEvaluating: boolean;
  volumeRelinkCandidates: VolumeRelinkCandidate[];

  // DriveShift v4.0 Phase 1: Deep Disk X-Ray State
  xrayReport: XrayReport | null;
  xrayToken: string | null;
  xrayScanning: boolean;
  xrayCleaning: boolean;

  // DriveShift v4.0 Phase 2: Perceptual Photo Deduplicator State
  photoReport: PhotoScanReport | null;
  photoToken: string | null;
  photoScanning: boolean;
  photoResolving: boolean;
  photoSimilarityLevel: PhotoSimilarityLevel;

  // DriveShift v4.0 Phase 3: Orphaned App Leftovers & NTFS WOF LZX Compactor State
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

  // DriveShift v4.0 Phase 4: Game-Aware Native Relocator & Windows Startup State
  gameReport: GameDiscoveryReport | null;
  gameToken: string | null;
  gameBusy: boolean;
  gameLastResult: GameRelocateResult | null;
  gameFilterQuery: string;
  startupDetails: WindowsStartupDetails | null;

  // Toast feedback
  toasts: ToastMessage[];

  // Actions
  setActiveTab: (tab: ActiveTab) => void;
  setCockpitSubTab: (sub: CockpitSubTab) => void;
  setVaultSubTab: (sub: VaultSubTab) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setPresetCategoryFilter: (cat: PresetCategory | "ALL") => void;
  setVaultAutoOpenSurvivalKit: (open: boolean) => void;
  setTargetRoot: (path: string) => void;
  setVerifyLevel: (v: VerifyLevel) => void;
  setKeepSafetyBackup: (v: boolean) => void;
  setShowCrashModal: (v: boolean) => void;
  setDrawerVisible: (v: boolean) => void;
  openLockModal: (state: LockModalState | null) => void;
  pushToast: (tone: ToastMessage["tone"], text: string) => void;
  dismissToast: (id: string) => void;

  bootstrapApp: () => Promise<void>;
  refreshDrives: () => Promise<void>;
  refreshVault: () => Promise<void>;
  refreshJobs: () => Promise<void>;
  refreshInterrupted: () => Promise<void>;

  addDroppedPaths: (paths: string[], overrideTargetRoot?: string) => Promise<void>;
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
  recoverInterrupted: (jobId: string, action: RecoveryAction) => Promise<void>;
  purgeSafetyBackup: (jobId: string) => Promise<void>;
  relinkVaultItem: (relocatedId: string, newTarget: string) => Promise<void>;
  restoreVaultItem: (relocatedId: string) => Promise<void>;

  startScan: (root: string, minSizeMb: number) => Promise<void>;
  cancelActiveScan: () => Promise<void>;
  saveSettings: (
    settings: AppSettings,
    options?: { silent?: boolean }
  ) => Promise<void>;

  // v2.0 Actions
  loadPresets: (minSizeMb?: number) => Promise<void>;
  runDuplicateScan: (rootPath: string, minSizeMb: number) => Promise<void>;
  captureGrowthSnapshot: (scanRoot: string, minFolderMb?: number) => Promise<void>;
  loadGrowthDiff: (scanRoot: string) => Promise<void>;
  toggleExplorerContextMenu: (enabled: boolean) => Promise<void>;
  loadSafeCaches: () => Promise<void>;
  runCleanSafeCaches: (
    cacheIds: string[],
    useRecycleBin: boolean
  ) => Promise<CacheCleanResult | null>;
  handleForwardedShiftPaths: (paths: string[]) => Promise<void>;

  // v3.0 Autopilot & Guardian Actions
  setAutopilotGoalGb: (gb: number) => void;
  setAutopilotStrategy: (strategy: SolveStrategy) => void;
  setAutopilotIncludeDedup: (include: boolean) => void;
  togglePlanStepSelection: (stepId: string) => void;
  solveAutopilotPlan: (overrides?: {
    targetGb?: number;
    sourceDrive?: string;
    strategy?: SolveStrategy;
    excludeTerms?: string[];
  }) => Promise<void>;
  executeCurrentAutopilotPlan: () => Promise<void>;
  pauseAutopilotPlan: () => Promise<void>;
  resumeAutopilotPlan: () => Promise<void>;
  cancelAutopilotPlan: () => Promise<void>;
  rollbackAutopilotSession: (sessionId: string) => Promise<void>;
  handleAutopilotProgress: (progress: AutopilotStepProgress) => void;
  handleAutopilotLocked: (sourcePath: string, processes: LockingProcess[]) => void;
  loadPlanSessions: () => Promise<void>;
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

  // v4.0 Phase 1: File X-Ray Actions
  runXrayScan: (rootPath: string, includeAds?: boolean) => Promise<void>;
  cancelActiveXrayScan: () => Promise<void>;
  recycleSelectedXrayItems: (paths: string[]) => Promise<XrayCleanupResult | null>;

  // v4.0 Phase 2: Perceptual Photo Deduplicator Actions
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

  // v4.0 Phase 3: Orphaned Leftovers & NTFS WOF LZX Compactor Actions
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

  // v4.0 Phase 4: Game Relocator & Windows Startup Actions
  setGameFilterQuery: (query: string) => void;
  discoverGames: () => Promise<void>;
  cancelActiveGameOp: () => Promise<void>;
  relocateGame: (
    request: GameRelocateRequest
  ) => Promise<GameRelocateResult | null>;
  loadWindowsStartupDetails: () => Promise<void>;
  toggleWindowsStartup: (enabled: boolean) => Promise<void>;

  // Event handlers
  handleDropSizeUpdated: (sourcePath: string, sizeBytes: number, fileCount: number) => void;
  handleDropLocksUpdated: (sourcePath: string, lockingProcesses: LockingProcess[]) => void;
  handleStageChanged: (jobId: string, toStage: JobStatus, message: string) => void;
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
  handleScannerCompleted: (scanId: string, scanRoot: string, candidates: ScannedCandidate[]) => void;
  handleScannerCancelled: (scanId: string) => void;
  handleScannerError: (scanId: string, message: string) => void;
}

function normalizeWin(p: string): string {
  return p.replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();
}

function aggregateSeverity(issues: { severity: SafetySeverity }[]): SafetySeverity {
  if (issues.some((i) => i.severity === "BLOCKED")) return "BLOCKED";
  if (issues.some((i) => i.severity === "WARNING")) return "WARNING";
  return "OK";
}

export const useAppStore = create<AppStoreState>((set, get) => ({
  activeTab: "autopilot",
  cockpitSubTab: "manual",
  vaultSubTab: "links",
  commandPaletteOpen: false,
  presetCategoryFilter: "ALL",
  vaultAutoOpenSurvivalKit: false,
  bootstrap: null,
  drives: [],
  targetRoot: "",
  verifyLevel: "BLAKE3",
  keepSafetyBackup: false,

  draftQueue: [],
  jobs: [],
  relocatedItems: [],
  interruptedJobs: [],
  showCrashModal: false,

  isQueueRunning: false,
  activeJobId: null,
  activeStage: null,
  activeStageMessage: "",
  activeProgress: null,
  drawerVisible: false,

  lockModal: null,

  activeScanId: null,
  isScanning: false,
  scanRoot: "",
  scanMinSizeMb: 200,
  scanResults: [],

  presets: [],
  presetsLoading: false,
  presetsLoadedOnce: false,
  dedupReport: null,
  dedupScanning: false,
  growthReport: null,
  growthCapturing: false,
  contextMenuEnabled: false,
  contextMenuDetails: null,
  safeCaches: [],
  safeCachesLoading: false,
  safeCachesCleaning: false,

  autopilotGoalGb: 25,
  autopilotStrategy: "BALANCED",
  autopilotIncludeDedup: false,
  autopilotPlan: null,
  autopilotToken: null,
  autopilotSelectedStepIds: [],
  autopilotSolving: false,
  autopilotExecuting: false,
  autopilotPaused: false,
  autopilotRollingBack: false,
  autopilotProgress: null,
  autopilotLastReport: null,
  planSessions: [],
  autopilotRules: [],
  guardianReport: null,
  guardianEvaluating: false,
  volumeRelinkCandidates: [],
  xrayReport: null,
  xrayToken: null,
  xrayScanning: false,
  xrayCleaning: false,
  photoReport: null,
  photoToken: null,
  photoScanning: false,
  photoResolving: false,
  photoSimilarityLevel: "NEAR_DUPLICATE",
  leftoverReport: null,
  leftoverToken: null,
  leftoverScanning: false,
  leftoverCleaning: false,
  compactorInspection: null,
  compactorToken: null,
  compactorAlgorithm: "XPRESS8K",
  compactorVerifyBlake3: true,
  compactorBusy: false,
  compactorLastResult: null,
  compactorLastDecompress: null,
  gameReport: null,
  gameToken: null,
  gameBusy: false,
  gameLastResult: null,
  gameFilterQuery: "",
  startupDetails: null,

  toasts: [],

  setActiveTab: (activeTab) => set({ activeTab }),
  setCockpitSubTab: (cockpitSubTab) => set({ cockpitSubTab }),
  setVaultSubTab: (vaultSubTab) => set({ vaultSubTab }),
  setCommandPaletteOpen: (commandPaletteOpen) => set({ commandPaletteOpen }),
  setPresetCategoryFilter: (presetCategoryFilter) =>
    set({ presetCategoryFilter }),
  setVaultAutoOpenSurvivalKit: (vaultAutoOpenSurvivalKit) =>
    set({ vaultAutoOpenSurvivalKit }),
  setTargetRoot: (targetRoot) => set({ targetRoot }),
  setVerifyLevel: (verifyLevel) => set({ verifyLevel }),
  setKeepSafetyBackup: (keepSafetyBackup) => set({ keepSafetyBackup }),
  setShowCrashModal: (showCrashModal) => set({ showCrashModal }),
  setDrawerVisible: (drawerVisible) => set({ drawerVisible }),
  openLockModal: (lockModal) => set({ lockModal }),

  pushToast: (tone, text) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { id, tone, text }] }));
    setTimeout(() => {
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    }, 5200);
  },

  dismissToast: (id) =>
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  bootstrapApp: async () => {
    try {
      const [info, drives, relocated, jobs, interrupted, ctxDetails, pendingShift] =
        await Promise.all([
          api.getAppInfo(),
          api.getDrives(),
          api.listRelocated(),
          api.listJobs(),
          api.getInterruptedJobs(),
          api.getContextMenuDetails().catch(() => ({
            enabled: false,
            isEphemeralExe: false,
            exePath: "",
          })),
          api.takePendingShiftPaths().catch(() => [] as string[]),
        ]);
      set({
        bootstrap: info,
        drives,
        relocatedItems: relocated,
        jobs,
        interruptedJobs: interrupted,
        showCrashModal: interrupted.length > 0,
        targetRoot: info.settings.defaultTargetRoot,
        verifyLevel: info.settings.defaultVerifyLevel,
        keepSafetyBackup: info.settings.defaultKeepSafetyBackup,
        scanRoot: info.userProfilePath,
        contextMenuEnabled: ctxDetails.enabled,
        contextMenuDetails: ctxDetails,
      });

      // If launched via Windows Explorer right-click ("--shift <path>"), auto-enqueue!
      if (pendingShift.length > 0) {
        set({ activeTab: "cockpit", cockpitSubTab: "manual" });
        await get().addDroppedPaths(pendingShift);
      }

      // Load initial growth timeline, v3.0 rules, plan sessions & USB relink scan silently
      void Promise.all([
        get().loadGrowthDiff(info.userProfilePath),
        get().loadAutopilotRules(),
        get().loadPlanSessions(),
        get().scanVolumeRelink(),
      ]);
    } catch (err) {
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Failed to initialize system data: ${String(err)}`
          : `Không thể khởi tạo dữ liệu hệ thống: ${String(err)}`
      );
    }
  },

  loadPresets: async (minSizeMb = 20) => {
    set({ presetsLoading: true });
    try {
      const presets = await api.discoverPresets(minSizeMb);
      set({ presets, presetsLoading: false, presetsLoadedOnce: true });
    } catch (err) {
      set({ presetsLoading: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Preset discovery error: ${String(err)}`
          : `Lỗi quét gợi ý ứng dụng: ${String(err)}`
      );
    }
  },

  runDuplicateScan: async (rootPath, minSizeMb) => {
    set({ dedupScanning: true });
    try {
      const report = await api.scanDuplicates(rootPath, minSizeMb, 200);
      set({ dedupReport: report, dedupScanning: false });
    } catch (err) {
      set({ dedupScanning: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Duplicate scan error: ${String(err)}`
          : `Lỗi quét tệp trùng lặp: ${String(err)}`
      );
    }
  },

  captureGrowthSnapshot: async (scanRoot, minFolderMb = 50) => {
    set({ growthCapturing: true });
    try {
      await api.captureStorageSnapshot(scanRoot, minFolderMb);
      const diff = await api.getGrowthDiff(scanRoot);
      set({ growthReport: diff, growthCapturing: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "success",
        isEn
          ? "Captured new storage snapshot into SQLite."
          : "Đã chụp mốc dung lượng mới vào SQLite."
      );
    } catch (err) {
      set({ growthCapturing: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Snapshot capture error: ${String(err)}`
          : `Lỗi chụp mốc dung lượng: ${String(err)}`
      );
    }
  },

  loadGrowthDiff: async (scanRoot) => {
    try {
      const diff = await api.getGrowthDiff(scanRoot);
      set({ growthReport: diff });
    } catch {
      /* ignore */
    }
  },

  toggleExplorerContextMenu: async (enabled) => {
    try {
      const lang = get().bootstrap?.settings.language ?? "vi";
      const label =
        lang === "en" ? "Move with DriveShift" : "Di chuyển với DriveShift";
      const next = await api.setContextMenuEnabled(enabled, label);
      const details = await api.getContextMenuDetails().catch(() => null);
      set({
        contextMenuEnabled: next,
        contextMenuDetails: details ?? get().contextMenuDetails,
      });
      get().pushToast(
        "success",
        next
          ? lang === "en"
            ? "Added DriveShift to Windows Explorer right-click menu."
            : "Đã bật mục \"Di chuyển với DriveShift\" trong menu chuột phải Explorer."
          : lang === "en"
            ? "Removed DriveShift from Windows Explorer right-click menu."
            : "Đã gỡ DriveShift khỏi menu chuột phải Windows Explorer."
      );
    } catch (err) {
      const lang = get().bootstrap?.settings.language ?? "vi";
      get().pushToast(
        "error",
        lang === "en"
          ? `Failed to update Explorer context menu: ${String(err)}`
          : `Không thể cập nhật menu chuột phải: ${String(err)}`
      );
    }
  },

  loadSafeCaches: async () => {
    set({ safeCachesLoading: true });
    try {
      const safeCaches = await api.discoverSafeCaches();
      set({ safeCaches, safeCachesLoading: false });
    } catch (err) {
      set({ safeCachesLoading: false });
      const lang = get().bootstrap?.settings.language ?? "vi";
      get().pushToast(
        "error",
        lang === "en"
          ? `Failed to scan safe caches: ${String(err)}`
          : `Lỗi quét cache an toàn: ${String(err)}`
      );
    }
  },

  runCleanSafeCaches: async (cacheIds, useRecycleBin) => {
    if (cacheIds.length === 0) return null;
    set({ safeCachesCleaning: true });
    try {
      const res = await api.cleanSafeCaches(cacheIds, useRecycleBin);
      const lang = get().bootstrap?.settings.language ?? "vi";
      const mb = (res.cleanedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        lang === "en"
          ? `Cleaned ${mb} MB (${res.deletedEntries} items${res.skippedLocked > 0 ? `, ${res.skippedLocked} in-use skipped` : ""}).`
          : `Đã dọn ${mb} MB (${res.deletedEntries} mục${res.skippedLocked > 0 ? `, bỏ qua ${res.skippedLocked} tệp đang dùng` : ""}).`
      );
      await Promise.all([get().loadSafeCaches(), get().refreshDrives()]);
      set({ safeCachesCleaning: false });
      return res;
    } catch (err) {
      set({ safeCachesCleaning: false });
      const lang = get().bootstrap?.settings.language ?? "vi";
      get().pushToast(
        "error",
        lang === "en"
          ? `Cache cleanup error: ${String(err)}`
          : `Lỗi dọn cache an toàn: ${String(err)}`
      );
      return null;
    }
  },

  handleForwardedShiftPaths: async (paths) => {
    if (paths.length === 0) return;
    set({ activeTab: "cockpit", cockpitSubTab: "manual" });
    await get().addDroppedPaths(paths);
    const lang = get().bootstrap?.settings.language ?? "vi";
    get().pushToast(
      "info",
      lang === "en"
        ? `Received ${paths.length} folder(s) from Windows Explorer.`
        : `Đã nhận ${paths.length} thư mục từ menu chuột phải Explorer.`
    );
  },

  setAutopilotGoalGb: (autopilotGoalGb) => set({ autopilotGoalGb }),
  setAutopilotStrategy: (autopilotStrategy) => set({ autopilotStrategy }),
  setAutopilotIncludeDedup: (autopilotIncludeDedup) =>
    set({ autopilotIncludeDedup }),

  togglePlanStepSelection: (stepId) => {
    set((s) => {
      const exists = s.autopilotSelectedStepIds.includes(stepId);
      const next = exists
        ? s.autopilotSelectedStepIds.filter((id) => id !== stepId)
        : [...s.autopilotSelectedStepIds, stepId];
      return { autopilotSelectedStepIds: next };
    });
  },

  solveAutopilotPlan: async (overrides) => {
    const state = get();
    const targetGb = overrides?.targetGb ?? state.autopilotGoalGb;
    const strategy = overrides?.strategy ?? state.autopilotStrategy;
    const sysDrive = state.drives.find((d) => d.isSystemDrive);
    const sourceDrive =
      overrides?.sourceDrive ??
      (sysDrive ? `${sysDrive.letter.toUpperCase()}:` : "C:");
    const includeDedupRoot =
      state.autopilotIncludeDedup && state.bootstrap?.userProfilePath
        ? state.bootstrap.userProfilePath
        : null;

    set({
      autopilotGoalGb: targetGb,
      autopilotStrategy: strategy,
      autopilotSolving: true,
      autopilotLastReport: null,
    });
    try {
      const signed = await api.solveStorageGoal({
        sourceDrive,
        targetVaultRoot: state.targetRoot,
        targetFreeBytes: Math.round(targetGb * 1024 * 1024 * 1024),
        strategy,
        includeDedupRoot,
        excludeTerms: overrides?.excludeTerms ?? [],
      });
      set({
        autopilotPlan: signed.plan,
        autopilotToken: signed.executionToken,
        autopilotSelectedStepIds: signed.plan.steps
          .filter((s) => s.selected)
          .map((s) => s.id),
        autopilotSolving: false,
      });
    } catch (err) {
      set({ autopilotSolving: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Goal Solver failed: ${String(err)}`
          : `Lỗi lập kế hoạch Autopilot: ${String(err)}`
      );
    }
  },

  executeCurrentAutopilotPlan: async () => {
    const state = get();
    const plan = state.autopilotPlan;
    const token = state.autopilotToken;
    if (!plan || !token || state.autopilotSelectedStepIds.length === 0) return;
    set({
      autopilotExecuting: true,
      autopilotPaused: false,
      autopilotProgress: null,
    });
    try {
      const report = await api.executeAutopilotPlan(
        plan,
        state.autopilotSelectedStepIds,
        token
      );
      set({
        autopilotExecuting: false,
        autopilotPaused: false,
        autopilotProgress: null,
        autopilotToken: null,
        autopilotLastReport: report,
      });
      const isEn = get().bootstrap?.settings.language === "en";
      if (report.cancelled) {
        get().pushToast(
          "info",
          isEn
            ? `Autopilot cancelled cleanly after ${report.succeededCount} step(s).`
            : `Đã hủy an toàn Autopilot sau ${report.succeededCount} bước hoàn tất.`
        );
      } else {
        get().pushToast(
          report.failedCount === 0 ? "success" : "warning",
          isEn
            ? `Autopilot executed ${report.succeededCount} step(s), ${report.failedCount} failed.`
            : `Autopilot hoàn tất ${report.succeededCount} bước (${report.failedCount} lỗi).`
        );
      }
      await Promise.all([
        get().refreshDrives(),
        get().refreshVault(),
        get().refreshJobs(),
        get().loadPlanSessions(),
      ]);
      // Re-solve fresh state & issue a new single-use execution token
      await get().solveAutopilotPlan();
    } catch (err: unknown) {
      set({
        autopilotExecuting: false,
        autopilotPaused: false,
        autopilotProgress: null,
      });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Autopilot execution failed: ${msg}`
          : `Lỗi thực thi Autopilot: ${msg}`
      );
    }
  },

  pauseAutopilotPlan: async () => {
    await api.pauseAutopilotPlan();
    set({ autopilotPaused: true });
    const isEn = get().bootstrap?.settings.language === "en";
    get().pushToast(
      "info",
      isEn
        ? "Pausing Autopilot at safe checkpoint..."
        : "Đang tạm dừng Autopilot tại điểm checkpoint an toàn..."
    );
  },

  resumeAutopilotPlan: async () => {
    await api.resumeAutopilotPlan();
    set({ autopilotPaused: false });
  },

  cancelAutopilotPlan: async () => {
    await api.cancelAutopilotPlan();
    set({ autopilotPaused: false });
    const isEn = get().bootstrap?.settings.language === "en";
    get().pushToast(
      "info",
      isEn
        ? "Cancelling Autopilot safely — original files untouched."
        : "Đang hủy an toàn Autopilot — giữ nguyên bản gốc."
    );
  },

  rollbackAutopilotSession: async (sessionId) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ autopilotRollingBack: true });
    try {
      const report = await api.rollbackPlanSession(sessionId);
      set({ autopilotRollingBack: false });
      get().pushToast(
        report.failedCount === 0 ? "success" : "warning",
        isEn
          ? `Session rollback finished: restored ${report.restoredCount} item(s) back to C:.`
          : `Hoàn tác phiên hoàn tất: đã trả ${report.restoredCount} mục nguyên vẹn về ổ C:.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().refreshVault(),
        get().refreshJobs(),
        get().loadPlanSessions(),
      ]);
      await get().solveAutopilotPlan();
    } catch (err: unknown) {
      set({ autopilotRollingBack: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Session rollback failed: ${msg}` : `Hoàn tác phiên thất bại: ${msg}`
      );
    }
  },

  handleAutopilotProgress: (progress) => {
    set({
      autopilotProgress: progress,
      autopilotPaused: progress.paused,
    });
  },

  handleAutopilotLocked: (sourcePath, processes) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({
      lockModal: { sourcePath, jobId: null, processes },
    });
    get().pushToast(
      "warning",
      isEn
        ? `${processes.length} running app(s) locked "${sourcePath}". Close them to continue.`
        : `Có ${processes.length} ứng dụng đang khóa "${sourcePath}". Hãy đóng để tiếp tục.`
    );
  },

  loadPlanSessions: async () => {
    try {
      const planSessions = await api.listPlanSessions(25);
      set({ planSessions });
    } catch {
      /* ignore */
    }
  },

  loadAutopilotRules: async () => {
    try {
      const autopilotRules = await api.listAutopilotRules();
      set({ autopilotRules });
    } catch {
      /* ignore */
    }
  },

  updateAutopilotRule: async (
    ruleId,
    enabled,
    thresholdBytes,
    minAgeDays,
    targetRoot
  ) => {
    try {
      const autopilotRules = await api.updateAutopilotRule(
        ruleId,
        enabled,
        thresholdBytes,
        minAgeDays,
        targetRoot
      );
      set({ autopilotRules });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "success",
        isEn ? "Autopilot rule updated." : "Đã cập nhật luật Autopilot."
      );
    } catch (err) {
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Failed to update rule: ${String(err)}`
          : `Lỗi cập nhật luật: ${String(err)}`
      );
    }
  },

  evaluateGuardianNow: async (silent = false) => {
    set({ guardianEvaluating: true });
    try {
      const report = await api.evaluateAutopilotRules();
      set({
        guardianReport: report,
        volumeRelinkCandidates: report.volumeRelinkCandidates,
        guardianEvaluating: false,
      });
      if (!silent) {
        const isEn = get().bootstrap?.settings.language === "en";
        get().pushToast(
          report.alerts.length > 0 ? "info" : "success",
          isEn
            ? `Guardian evaluated ${report.enabledRuleCount} rules: ${report.alerts.length} alert(s).`
            : `Guardian đã kiểm tra ${report.enabledRuleCount} luật: ${report.alerts.length} cảnh báo.`
        );
      }
    } catch (err) {
      set({ guardianEvaluating: false });
      if (!silent) {
        get().pushToast("error", String(err));
      }
    }
  },

  scanVolumeRelink: async () => {
    try {
      const volumeRelinkCandidates = await api.scanVolumeRelink();
      set({ volumeRelinkCandidates });
    } catch {
      /* ignore */
    }
  },

  applyVolumeRelinkAll: async () => {
    const candidates = get().volumeRelinkCandidates;
    if (candidates.length === 0) return;
    try {
      const fixed = await api.applyVolumeRelink(candidates);
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "success",
        isEn
          ? `Auto-relinked ${fixed} vault link(s) via Win32 Volume Serial.`
          : `Đã tự nối lại ${fixed} liên kết Vault qua Win32 Volume Serial.`
      );
      await Promise.all([get().refreshVault(), get().scanVolumeRelink()]);
    } catch (err) {
      get().pushToast("error", String(err));
    }
  },

  handleGuardianReportEvent: (report) => {
    set({
      guardianReport: report,
      volumeRelinkCandidates: report.volumeRelinkCandidates,
    });
  },

  runXrayScan: async (rootPath, includeAds = true) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ xrayScanning: true });
    try {
      const signed = await api.scanDiskXray({
        rootPath,
        minFileBytes: 1024 * 1024,
        includeAds,
        maxResultsPerBucket: 150,
      });
      set({
        xrayReport: signed.report,
        xrayToken: signed.actionToken,
        xrayScanning: false,
      });
      get().pushToast(
        "success",
        isEn
          ? `X-Ray scanned ${signed.report.totalFiles.toLocaleString()} files in ${signed.report.durationMs} ms.`
          : `X-Ray quét xong ${signed.report.totalFiles.toLocaleString()} tệp trong ${signed.report.durationMs} ms.`
      );
    } catch (err: unknown) {
      set({ xrayScanning: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      const isCancelled = msg.toLowerCase().includes("cancel");
      get().pushToast(
        isCancelled ? "info" : "error",
        isCancelled
          ? isEn
            ? "X-Ray scan cancelled."
            : "Đã hủy quét X-Ray."
          : isEn
            ? `X-Ray scan failed: ${msg}`
            : `Lỗi quét X-Ray: ${msg}`
      );
    }
  },

  cancelActiveXrayScan: async () => {
    await api.cancelXrayScan();
  },

  recycleSelectedXrayItems: async (paths) => {
    const token = get().xrayToken;
    const report = get().xrayReport;
    if (!token || !report || paths.length === 0) return null;
    const isEn = get().bootstrap?.settings.language === "en";
    set({ xrayCleaning: true });
    try {
      const res = await api.recycleXrayItems(paths, token);
      set({ xrayCleaning: false });
      const mb = (res.cleanedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        isEn
          ? `Moved ${res.recycledCount} item(s) (${mb} MB) to Recycle Bin${res.blockedCount > 0 ? `, ${res.blockedCount} protected skipped` : ""}.`
          : `Đã đưa ${res.recycledCount} mục (${mb} MB) vào Thùng rác${res.blockedCount > 0 ? `, giữ nguyên ${res.blockedCount} mục bảo vệ` : ""}.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().runXrayScan(report.rootPath, true),
      ]);
      return res;
    } catch (err: unknown) {
      set({ xrayCleaning: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Recycle failed: ${msg}` : `Không thể đưa vào Thùng rác: ${msg}`
      );
      return null;
    }
  },

  setPhotoSimilarityLevel: (photoSimilarityLevel) =>
    set({ photoSimilarityLevel }),

  runPhotoScan: async (rootPath, overrideLevel) => {
    const isEn = get().bootstrap?.settings.language === "en";
    const level = overrideLevel ?? get().photoSimilarityLevel;
    set({ photoScanning: true, photoSimilarityLevel: level });
    try {
      const signed = await api.scanSimilarPhotos({
        rootPath,
        similarityLevel: level,
        minFileBytes: 8 * 1024,
        maxGroups: 80,
        includeThumbnails: true,
      });
      set({
        photoReport: signed.report,
        photoToken: signed.actionToken,
        photoScanning: false,
      });
      const mb = (signed.report.totalReclaimableBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        "success",
        isEn
          ? `Scanned ${signed.report.scannedImages} photos in ${signed.report.durationMs} ms: ${signed.report.groups.length} duplicate group(s) (${mb} MB).`
          : `Quét xong ${signed.report.scannedImages} ảnh trong ${signed.report.durationMs} ms: tìm thấy ${signed.report.groups.length} nhóm trùng (${mb} MB).`
      );
    } catch (err: unknown) {
      set({ photoScanning: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      const isCancelled = msg.toLowerCase().includes("cancel");
      get().pushToast(
        isCancelled ? "info" : "error",
        isCancelled
          ? isEn
            ? "Photo scan cancelled."
            : "Đã hủy quét ảnh."
          : isEn
            ? `Photo scan failed: ${msg}`
            : `Lỗi quét ảnh trùng: ${msg}`
      );
    }
  },

  cancelActivePhotoScan: async () => {
    await api.cancelPhotoScan();
  },

  resolveSelectedPhotos: async (keepPath, duplicatePaths, action) => {
    const token = get().photoToken;
    const report = get().photoReport;
    if (!token || !report || duplicatePaths.length === 0) return null;
    const isEn = get().bootstrap?.settings.language === "en";
    set({ photoResolving: true });
    try {
      const res = await api.resolvePhotoDuplicates(
        { keepPath, duplicatePaths, action },
        token
      );
      set({ photoResolving: false });
      const mb = (res.reclaimedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        action === "HARDLINK"
          ? isEn
            ? `Hardlinked ${res.processedCount} photo(s) and reclaimed ${mb} MB.`
            : `Đã gộp Hardlink ${res.processedCount} ảnh và giải phóng ${mb} MB.`
          : isEn
            ? `Moved ${res.processedCount} photo(s) (${mb} MB) to Recycle Bin.`
            : `Đã đưa ${res.processedCount} ảnh (${mb} MB) vào Thùng rác (khôi phục được).`
      );
      await Promise.all([
        get().refreshDrives(),
        get().runPhotoScan(report.rootPath, report.similarityLevel),
      ]);
      return res;
    } catch (err: unknown) {
      set({ photoResolving: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Photo cleanup failed: ${msg}` : `Lỗi xử lý ảnh trùng: ${msg}`
      );
      return null;
    }
  },

  runLeftoverScan: async (minSizeMb = 5, minStaleDays = 14) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ leftoverScanning: true });
    try {
      const signed = await api.discoverOrphanedLeftovers(minSizeMb, minStaleDays);
      set({
        leftoverReport: signed.report,
        leftoverToken: signed.actionToken,
        leftoverScanning: false,
      });
      const mb = (signed.report.totalReclaimableBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        "success",
        isEn
          ? `Found ${signed.report.candidates.length} orphaned leftover folder(s) (${mb} MB) in ${signed.report.durationMs} ms.`
          : `Tìm thấy ${signed.report.candidates.length} thư mục tàn dư (${mb} MB) trong ${signed.report.durationMs} ms.`
      );
    } catch (err: unknown) {
      set({ leftoverScanning: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      const isCancelled = msg.toLowerCase().includes("cancel");
      get().pushToast(
        isCancelled ? "info" : "error",
        isCancelled
          ? isEn
            ? "Leftover scan cancelled."
            : "Đã hủy quét tàn dư ứng dụng."
          : isEn
            ? `Leftover scan failed: ${msg}`
            : `Lỗi quét tàn dư: ${msg}`
      );
    }
  },

  cancelActiveLeftoverScan: async () => {
    await api.cancelLeftoverScan();
  },

  recycleSelectedLeftovers: async (paths) => {
    const token = get().leftoverToken;
    if (!token || paths.length === 0) return null;
    const isEn = get().bootstrap?.settings.language === "en";
    set({ leftoverCleaning: true });
    try {
      const res = await api.recycleLeftoverFolders(paths, token);
      set({ leftoverCleaning: false });
      const mb = (res.cleanedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        isEn
          ? `Moved ${res.recycledCount} leftover folder(s) (${mb} MB) to Recycle Bin.`
          : `Đã đưa ${res.recycledCount} thư mục tàn dư (${mb} MB) vào Thùng rác (khôi phục được).`
      );
      await Promise.all([get().refreshDrives(), get().runLeftoverScan()]);
      return res;
    } catch (err: unknown) {
      set({ leftoverCleaning: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Leftover cleanup failed: ${msg}` : `Không thể dọn tàn dư: ${msg}`
      );
      return null;
    }
  },

  setCompactorAlgorithm: (compactorAlgorithm) => set({ compactorAlgorithm }),
  setCompactorVerifyBlake3: (compactorVerifyBlake3) =>
    set({ compactorVerifyBlake3 }),

  inspectCompactorFolder: async (folderPath) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({
      compactorBusy: true,
      compactorLastResult: null,
      compactorLastDecompress: null,
    });
    try {
      const signed = await api.inspectCompressionCandidate(folderPath);
      set({
        compactorInspection: signed.inspection,
        compactorToken: signed.actionToken,
        compactorBusy: false,
      });
      const estMb = (
        signed.inspection.estimatedAdditionalSavingsBytes /
        (1024 * 1024)
      ).toFixed(1);
      get().pushToast(
        "info",
        isEn
          ? `Inspected ${signed.inspection.totalFiles} files in ${signed.inspection.durationMs} ms (est. ~${estMb} MB savings).`
          : `Đã phân tích ${signed.inspection.totalFiles} tệp trong ${signed.inspection.durationMs} ms (ước tiết kiệm ~${estMb} MB).`
      );
    } catch (err: unknown) {
      set({ compactorBusy: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Inspection failed: ${msg}` : `Không thể phân tích thư mục: ${msg}`
      );
    }
  },

  runCompressFolder: async (folderPath) => {
    const token = get().compactorToken;
    const algorithm = get().compactorAlgorithm;
    const verifyBlake3 = get().compactorVerifyBlake3;
    const isEn = get().bootstrap?.settings.language === "en";
    if (!token) {
      get().pushToast(
        "warning",
        isEn
          ? "Please inspect the folder first so Rust can issue a signed compression token."
          : "Vui lòng phân tích thư mục trước để lõi Rust cấp mã xác thực nén."
      );
      return null;
    }
    set({ compactorBusy: true, compactorLastDecompress: null });
    try {
      const res = await api.compressFolderInPlace(
        folderPath,
        algorithm,
        verifyBlake3,
        token
      );
      set({
        compactorBusy: false,
        compactorToken: null,
        compactorLastResult: res,
      });
      const savedMb = (res.bytesSaved / (1024 * 1024)).toFixed(1);
      get().pushToast(
        "success",
        isEn
          ? `Compressed ${res.compressedFiles} files (${algorithm}) and freed ${savedMb} MB on disk.`
          : `Đã nén trong suốt ${res.compressedFiles} tệp (${algorithm}), tiết kiệm thật ${savedMb} MB trên ổ đĩa.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().inspectCompactorFolder(folderPath),
      ]);
      return res;
    } catch (err: unknown) {
      set({ compactorBusy: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Compression failed: ${msg}` : `Lỗi nén NTFS WOF: ${msg}`
      );
      return null;
    }
  },

  runDecompressFolder: async (folderPath) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ compactorBusy: true, compactorLastResult: null });
    try {
      const res = await api.decompressFolderInPlace(folderPath);
      set({ compactorBusy: false, compactorLastDecompress: res });
      get().pushToast(
        "success",
        isEn
          ? `Restored ${res.decompressedFiles} file(s) to raw uncompressed NTFS storage.`
          : `Đã giải nén ${res.decompressedFiles} tệp về trạng thái NTFS nguyên bản.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().inspectCompactorFolder(folderPath),
      ]);
      return res;
    } catch (err: unknown) {
      set({ compactorBusy: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Decompression failed: ${msg}` : `Lỗi giải nén NTFS: ${msg}`
      );
      return null;
    }
  },

  cancelActiveCompactor: async () => {
    await api.cancelCompactor();
  },

  setGameFilterQuery: (gameFilterQuery) => set({ gameFilterQuery }),

  discoverGames: async () => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ gameBusy: true });
    try {
      const signed = await api.discoverInstalledGames();
      set({
        gameReport: signed.report,
        gameToken: signed.actionToken,
        gameBusy: false,
      });
      const gb = (signed.report.totalBytes / 1024 ** 3).toFixed(1);
      get().pushToast(
        "success",
        isEn
          ? `Discovered ${signed.report.games.length} installed game(s) (${gb} GB) in ${signed.report.durationMs} ms.`
          : `Phát hiện ${signed.report.games.length} game đã cài (${gb} GB) trong ${signed.report.durationMs} ms.`
      );
    } catch (err: unknown) {
      set({ gameBusy: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Game discovery failed: ${msg}` : `Lỗi quét game: ${msg}`
      );
    }
  },

  cancelActiveGameOp: async () => {
    await api.cancelGameOperation();
  },

  relocateGame: async (request) => {
    const token = get().gameToken;
    const isEn = get().bootstrap?.settings.language === "en";
    if (!token) {
      get().pushToast(
        "warning",
        isEn
          ? "Please scan installed games first to obtain a signed relocation token."
          : "Vui lòng quét danh sách game trước để lõi Rust cấp mã xác thực di chuyển."
      );
      return null;
    }
    set({ gameBusy: true, gameLastResult: null });
    try {
      const res = await api.relocateGameNative(request, token);
      set({ gameBusy: false, gameLastResult: res });
      const gb = (res.bytesMoved / 1024 ** 3).toFixed(2);
      get().pushToast(
        "success",
        isEn
          ? `Moved game natively (${gb} GB, ${res.filesVerifiedBlake3} files BLAKE3 verified) & synced launcher manifest!`
          : `Đã chuyển game gốc (${gb} GB, khớp BLAKE3 ${res.filesVerifiedBlake3} tệp) và đồng bộ manifest launcher thành công!`
      );
      await Promise.all([get().refreshDrives(), get().discoverGames()]);
      return res;
    } catch (err: unknown) {
      set({ gameBusy: false });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Game relocation failed: ${msg}` : `Không thể chuyển game: ${msg}`
      );
      return null;
    }
  },

  loadWindowsStartupDetails: async () => {
    try {
      const details = await api.getWindowsStartupDetails();
      set({ startupDetails: details });
    } catch {
      /* ignore */
    }
  },

  toggleWindowsStartup: async (enabled) => {
    const isEn = get().bootstrap?.settings.language === "en";
    try {
      await api.setWindowsStartupEnabled(enabled);
      const details = await api.getWindowsStartupDetails();
      set({ startupDetails: details });
      get().pushToast(
        "success",
        enabled
          ? isEn
            ? "Enabled silent startup with Windows (HKCU Run --minimized)."
            : "Đã bật tự khởi động thu gọn cùng Windows (chạy ngầm ở khay hệ thống)."
          : isEn
            ? "Disabled Windows startup."
            : "Đã tắt tự khởi động cùng Windows."
      );
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Startup setting failed: ${msg}` : `Không thể cập nhật tự khởi động: ${msg}`
      );
    }
  },

  refreshDrives: async () => {
    try {
      const drives = await api.getDrives();
      set({ drives });
    } catch {
      /* ignore transient refresh errors */
    }
  },

  refreshVault: async () => {
    try {
      const relocatedItems = await api.listRelocated();
      set({ relocatedItems });
    } catch {
      /* ignore */
    }
  },

  refreshJobs: async () => {
    try {
      const jobs = await api.listJobs();
      set({ jobs });
    } catch {
      /* ignore */
    }
  },

  refreshInterrupted: async () => {
    try {
      const interruptedJobs = await api.getInterruptedJobs();
      set({ interruptedJobs });
    } catch {
      /* ignore */
    }
  },

  addDroppedPaths: async (paths, overrideTargetRoot) => {
    const state = get();
    const existingSources = new Set(
      state.draftQueue.map((i) => normalizeWin(i.sourcePath))
    );
    const freshPaths = paths.filter((p) => !existingSources.has(normalizeWin(p)));
    if (freshPaths.length === 0) {
      const isEn = state.bootstrap?.settings.language === "en";
      state.pushToast(
        "info",
        isEn
          ? "Selected item(s) are already in the queue."
          : "Các mục này đã có sẵn trong hàng đợi."
      );
      return;
    }

    const root = overrideTargetRoot ?? state.targetRoot;
    const existingTargets = state.draftQueue.map((i) => i.targetPath);

    try {
      const inspections = await api.inspectDropFast(freshPaths, root, existingTargets);
      const newItems: DraftQueueItem[] = inspections.map((insp) => ({
        id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
        sourcePath: insp.sourcePath,
        targetPath: insp.suggestedTargetPath,
        isDir: insp.isDir,
        mode: insp.suggestedMode,
        allowedModes: insp.allowedModes,
        knownFolderGuid: insp.knownFolderGuid,
        knownFolderName: insp.knownFolderName,
        sizeBytes: insp.sizeBytes,
        fileCount: insp.fileCount,
        sizeCalculating: insp.isDir && insp.sizeBytes === null,
        safetyStatus: insp.safetyStatus,
        issues: insp.issues,
        lockingProcesses: [],
        warningAcknowledged: insp.safetyStatus !== "WARNING",
      }));

      set((s) => ({ draftQueue: [...s.draftQueue, ...newItems] }));
      const blockedCount = newItems.filter((i) => i.safetyStatus === "BLOCKED").length;
      if (blockedCount > 0) {
        const isEn = get().bootstrap?.settings.language === "en";
        get().pushToast(
          "warning",
          isEn
            ? `${blockedCount} item(s) blocked by safety rules (protected zone).`
            : `${blockedCount} mục bị bộ bảo vệ chặn do nằm trong vùng cấm an toàn.`
        );
      }
    } catch (err) {
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Failed to inspect path: ${String(err)}`
          : `Không thể kiểm tra đường dẫn: ${String(err)}`
      );
    }
  },

  removeDraftItem: (id) =>
    set((s) => ({ draftQueue: s.draftQueue.filter((i) => i.id !== id) })),

  clearDraftQueue: () => set({ draftQueue: [] }),

  updateDraftMode: async (id, mode) => {
    const item = get().draftQueue.find((i) => i.id === id);
    if (!item) return;
    try {
      const issues = await api.reEvaluateItem(item.sourcePath, item.targetPath, mode);
      const safetyStatus = aggregateSeverity(issues);
      set((s) => ({
        draftQueue: s.draftQueue.map((i) =>
          i.id === id
            ? {
                ...i,
                mode,
                issues,
                safetyStatus,
                warningAcknowledged: safetyStatus !== "WARNING",
              }
            : i
        ),
      }));
    } catch (err) {
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Failed to evaluate mode: ${String(err)}`
          : `Lỗi kiểm tra chế độ: ${String(err)}`
      );
    }
  },

  updateDraftTarget: async (id, newTarget) => {
    const item = get().draftQueue.find((i) => i.id === id);
    if (!item) return;
    try {
      const issues = await api.reEvaluateItem(item.sourcePath, newTarget, item.mode);
      const safetyStatus = aggregateSeverity(issues);
      set((s) => ({
        draftQueue: s.draftQueue.map((i) =>
          i.id === id
            ? {
                ...i,
                targetPath: newTarget,
                issues,
                safetyStatus,
                warningAcknowledged: safetyStatus !== "WARNING",
              }
            : i
        ),
      }));
    } catch (err) {
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Failed to validate new target: ${String(err)}`
          : `Lỗi kiểm tra đích mới: ${String(err)}`
      );
    }
  },

  retargetAllDraftItems: async (newTargetRoot) => {
    const state = get();
    set({ targetRoot: newTargetRoot });
    if (state.draftQueue.length === 0) return;

    const cleanRoot = newTargetRoot.replace(/[\\/]+$/, "");
    const targetLetter = cleanRoot.slice(0, 1).toUpperCase();

    const updated = await Promise.all(
      state.draftQueue.map(async (item) => {
        const srcLetter = item.sourcePath.slice(0, 1).toUpperCase();
        // Don't forcibly break Junction items whose source is on the clicked drive itself
        if (srcLetter === targetLetter && item.mode === "JUNCTION") {
          return item;
        }
        const cleanedSrc = item.sourcePath.replace(/[\\/]+$/, "");
        const name = cleanedSrc.split(/[\\/]/).pop() || "MovedItem";
        const nextTarget = `${cleanRoot}\\${name}`;
        try {
          const issues = await api.reEvaluateItem(
            item.sourcePath,
            nextTarget,
            item.mode
          );
          const safetyStatus = aggregateSeverity(issues);
          return {
            ...item,
            targetPath: nextTarget,
            issues,
            safetyStatus,
            warningAcknowledged: safetyStatus !== "WARNING",
          };
        } catch {
          return item;
        }
      })
    );

    set({ draftQueue: updated });
    const isEn = get().bootstrap?.settings.language === "en";
    get().pushToast(
      "info",
      isEn
        ? `Retargeted queue destination to ${cleanRoot}`
        : `Đã chuyển đích hàng đợi sang ${cleanRoot}`
    );
  },

  acknowledgeDraftWarning: (id) =>
    set((s) => ({
      draftQueue: s.draftQueue.map((i) =>
        i.id === id ? { ...i, warningAcknowledged: true } : i
      ),
    })),

  startTransferQueue: async () => {
    const state = get();
    const isEn = state.bootstrap?.settings.language === "en";
    const runnable = state.draftQueue.filter((i) => i.safetyStatus !== "BLOCKED");
    if (runnable.length === 0) {
      state.pushToast(
        "warning",
        isEn
          ? "No valid items in the queue to relocate."
          : "Không có mục hợp lệ nào trong hàng đợi để di chuyển."
      );
      return;
    }

    const unacked = runnable.filter(
      (i) => i.safetyStatus === "WARNING" && !i.warningAcknowledged
    );
    if (unacked.length > 0) {
      state.pushToast(
        "warning",
        isEn
          ? `Please acknowledge the amber warning on ${unacked.length} item(s) before starting.`
          : `Vui lòng xác nhận cảnh báo an toàn cho ${unacked.length} mục màu vàng trước khi chạy.`
      );
      return;
    }

    try {
      const requests = runnable.map((item) => ({
        sourcePath: item.sourcePath,
        targetPath: item.targetPath,
        mode: item.mode,
        verifyLevel: state.verifyLevel,
        keepSafetyBackup: state.keepSafetyBackup,
        knownFolderGuid: item.knownFolderGuid,
      }));
      const created = await api.enqueueJobs(requests);
      set((s) => ({
        draftQueue: s.draftQueue.filter((i) => i.safetyStatus === "BLOCKED"),
        isQueueRunning: true,
        drawerVisible: true,
        activeJobId: created[0]?.id ?? null,
        activeStage: "PREFLIGHT",
        activeStageMessage: isEn
          ? "Starting relocation queue..."
          : "Đang khởi chạy hàng đợi di chuyển...",
        activeProgress: null,
      }));
      await api.startQueue();
      await get().refreshJobs();
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast("error", msg);
    }
  },

  pauseActiveJob: async () => {
    const id = get().activeJobId;
    if (!id) return;
    await api.pauseJob(id);
    const isEn = get().bootstrap?.settings.language === "en";
    get().pushToast(
      "info",
      isEn
        ? "Pausing and saving SQLite checkpoint..."
        : "Đang tạm dừng và lưu checkpoint..."
    );
  },

  resumeActiveJob: async () => {
    const id = get().activeJobId;
    if (!id) return;
    set({ isQueueRunning: true, activeStage: "COPYING" });
    await api.resumeJob(id);
  },

  cancelActiveJob: async (cleanupPartial) => {
    const id = get().activeJobId;
    if (!id) return;
    await api.cancelJob(id, cleanupPartial);
    const isEn = get().bootstrap?.settings.language === "en";
    set({
      isQueueRunning: false,
      activeStage: "CANCELLED",
      activeStageMessage: isEn
        ? "Safely cancelled — original data untouched."
        : "Đã hủy an toàn — bản gốc còn nguyên vẹn.",
    });
    get().pushToast(
      "info",
      isEn
        ? "Safely cancelled. Original data was not modified."
        : "Đã hủy an toàn. Dữ liệu gốc không bị ảnh hưởng."
    );
    await Promise.all([get().refreshJobs(), get().refreshDrives()]);
  },

  recoverInterrupted: async (jobId, action) => {
    const isEn = get().bootstrap?.settings.language === "en";
    try {
      set({
        drawerVisible: true,
        activeJobId: jobId,
        activeStage: action === "RESUME" ? "COPYING" : "ROLLING_BACK",
        activeStageMessage:
          action === "RESUME"
            ? isEn
              ? "Resuming interrupted job..."
              : "Đang tiếp tục tác vụ bị gián đoạn..."
            : isEn
              ? "Rolling back safely to source..."
              : "Đang hoàn tác an toàn về bản gốc...",
      });
      await api.recoverInterruptedJob(jobId, action);
      get().pushToast(
        "success",
        action === "RESUME"
          ? isEn
            ? "Recovered and completed interrupted job."
            : "Đã phục hồi và hoàn tất tác vụ bị gián đoạn."
          : isEn
            ? "Cleanly rolled back to original state."
            : "Đã hoàn tác sạch sẽ về trạng thái gốc."
      );
      await Promise.all([
        get().refreshInterrupted(),
        get().refreshJobs(),
        get().refreshVault(),
        get().refreshDrives(),
      ]);
      if (get().interruptedJobs.length === 0) {
        set({ showCrashModal: false });
      }
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Recovery failed: ${msg}` : `Phục hồi thất bại: ${msg}`
      );
    }
  },

  purgeSafetyBackup: async (jobId) => {
    const isEn = get().bootstrap?.settings.language === "en";
    try {
      const freed = await api.purgeSafetyBackup(jobId);
      get().pushToast(
        "success",
        isEn
          ? `Purged 24h backup and freed ${(freed / 1048576).toFixed(1)} MB.`
          : `Đã dọn bản dự phòng 24h và giải phóng ${(freed / 1048576).toFixed(1)} MB.`
      );
      await Promise.all([get().refreshJobs(), get().refreshDrives()]);
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Failed to purge backup: ${msg}` : `Không thể dọn bản dự phòng: ${msg}`
      );
    }
  },

  relinkVaultItem: async (relocatedId, newTarget) => {
    const isEn = get().bootstrap?.settings.language === "en";
    try {
      await api.relinkRelocatedItem(relocatedId, newTarget);
      get().pushToast(
        "success",
        isEn
          ? "Successfully relinked to the new target location."
          : "Đã cập nhật liên kết trỏ tới vị trí mới thành công."
      );
      await get().refreshVault();
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Relink failed: ${msg}` : `Cập nhật liên kết thất bại: ${msg}`
      );
    }
  },

  restoreVaultItem: async (relocatedId) => {
    const isEn = get().bootstrap?.settings.language === "en";
    try {
      set({
        drawerVisible: true,
        isQueueRunning: true,
        activeStage: "COPYING",
        activeStageMessage: isEn
          ? "Restoring data back to source with BLAKE3 verification..."
          : "Đang hoàn tác dữ liệu về ổ gốc kèm xác minh BLAKE3...",
        activeProgress: null,
      });
      await api.restoreItem(relocatedId);
      set({
        isQueueRunning: false,
        activeStage: "COMPLETED",
        activeStageMessage: isEn
          ? "100% atomic restore to original drive completed!"
          : "Hoàn tác 100% về vị trí ban đầu thành công!",
      });
      get().pushToast(
        "success",
        isEn
          ? "Restored intact back to the original drive."
          : "Đã hoàn tác nguyên vẹn về ổ đĩa ban đầu."
      );
      await Promise.all([
        get().refreshVault(),
        get().refreshDrives(),
        get().refreshJobs(),
      ]);
    } catch (err: unknown) {
      set({ isQueueRunning: false, activeStage: "FAILED_COPY" });
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      get().pushToast(
        "error",
        isEn ? `Restore failed: ${msg}` : `Hoàn tác thất bại: ${msg}`
      );
    }
  },

  startScan: async (root, minSizeMb) => {
    try {
      set({
        isScanning: true,
        scanRoot: root,
        scanMinSizeMb: minSizeMb,
        scanResults: [],
      });
      const scanId = await api.scanDrive(root, minSizeMb);
      set({ activeScanId: scanId });
    } catch (err) {
      set({ isScanning: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn ? `Unable to scan drive: ${String(err)}` : `Không thể quét ổ đĩa: ${String(err)}`
      );
    }
  },

  cancelActiveScan: async () => {
    const id = get().activeScanId;
    if (id) {
      await api.cancelScan(id);
    }
    set({ isScanning: false, activeScanId: null });
  },

  saveSettings: async (settings, options) => {
    try {
      const prev = get().bootstrap?.settings;
      const updated = await api.updateSettings(settings);
      set((s) => ({
        targetRoot:
          prev && updated.defaultTargetRoot !== prev.defaultTargetRoot
            ? updated.defaultTargetRoot
            : s.targetRoot,
        verifyLevel:
          prev && updated.defaultVerifyLevel !== prev.defaultVerifyLevel
            ? updated.defaultVerifyLevel
            : s.verifyLevel,
        keepSafetyBackup:
          prev &&
          updated.defaultKeepSafetyBackup !== prev.defaultKeepSafetyBackup
            ? updated.defaultKeepSafetyBackup
            : s.keepSafetyBackup,
        bootstrap: s.bootstrap ? { ...s.bootstrap, settings: updated } : null,
      }));
      if (!options?.silent) {
        const isEn = updated.language === "en";
        get().pushToast(
          "success",
          isEn ? "Settings saved." : "Đã lưu cài đặt vào SQLite."
        );
      }
    } catch (err) {
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Failed to save settings: ${String(err)}`
          : `Lỗi lưu cài đặt: ${String(err)}`
      );
    }
  },

  handleDropSizeUpdated: (sourcePath, sizeBytes, fileCount) => {
    const key = normalizeWin(sourcePath);
    set((s) => ({
      draftQueue: s.draftQueue.map((item) =>
        normalizeWin(item.sourcePath) === key
          ? { ...item, sizeBytes, fileCount, sizeCalculating: false }
          : item
      ),
    }));
  },

  handleDropLocksUpdated: (sourcePath, lockingProcesses) => {
    const key = normalizeWin(sourcePath);
    set((s) => ({
      draftQueue: s.draftQueue.map((item) =>
        normalizeWin(item.sourcePath) === key ? { ...item, lockingProcesses } : item
      ),
    }));
  },

  handleStageChanged: (jobId, toStage, message) => {
    set({
      activeJobId: jobId,
      activeStage: toStage,
      activeStageMessage: message,
      drawerVisible: true,
    });
  },

  handleProgress: (progress) => {
    set({
      activeJobId: progress.jobId,
      activeStage: progress.stage,
      activeProgress: progress,
      drawerVisible: true,
    });
  },

  handleTransferBlocked: (jobId, sourcePath, reason, processes) => {
    set({
      activeJobId: jobId,
      activeStage: "BLOCKED",
      activeStageMessage: reason,
      lockModal: { sourcePath, jobId, processes },
    });
    get().pushToast("warning", reason);
    void get().refreshJobs();
  },

  handleTransferCompleted: (job) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({
      activeJobId: job.id,
      activeStage: job.status,
      activeStageMessage:
        job.status === "SAFETY_HOLD"
          ? isEn
            ? "Relocation complete — 24h safety backup kept on source."
            : "Đã chuyển xong & đang giữ bản dự phòng 24h."
          : isEn
            ? "Relocation & BLAKE3 disk verification completed!"
            : "Hoàn tất di chuyển và xác minh toàn vẹn!",
    });
    if (job.status === "COMPLETED") {
      get().pushToast(
        "success",
        isEn
          ? `Successfully relocated "${job.sourcePath}".`
          : `Đã di chuyển xong "${job.sourcePath}".`
      );
    } else if (job.status === "SAFETY_HOLD") {
      get().pushToast(
        "info",
        isEn
          ? "Relocation complete! Open Link Vault to purge the 24h backup once verified."
          : "Hoàn tất chuyển đổi! Mở tab Kho liên kết để dọn bản dự phòng sau khi kiểm tra app."
      );
    }
    void Promise.all([
      get().refreshDrives(),
      get().refreshVault(),
      get().refreshJobs(),
    ]);
  },

  handleTransferFailed: (jobId, message) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({
      activeJobId: jobId,
      activeStage: "FAILED_VERIFY",
      activeStageMessage: message,
    });
    get().pushToast(
      "error",
      isEn
        ? `Job safely halted (original data untouched): ${message}`
        : `Tác vụ dừng an toàn (giữ nguyên bản gốc): ${message}`
    );
    void get().refreshJobs();
  },

  handleQueueFinished: () => {
    set({ isQueueRunning: false });
    void Promise.all([
      get().refreshDrives(),
      get().refreshVault(),
      get().refreshJobs(),
    ]);
  },

  handleScannerCompleted: (scanId, scanRoot, candidates) => {
    if (get().activeScanId && get().activeScanId !== scanId) return;
    const isEn = get().bootstrap?.settings.language === "en";
    set({
      isScanning: false,
      activeScanId: null,
      scanRoot,
      scanResults: candidates,
    });
    get().pushToast(
      "success",
      isEn
        ? `Scan finished: found ${candidates.length} large items.`
        : `Quét xong: tìm thấy ${candidates.length} mục lớn có thể giải phóng.`
    );
  },

  handleScannerCancelled: (scanId) => {
    if (get().activeScanId === scanId) {
      set({ isScanning: false, activeScanId: null });
    }
  },

  handleScannerError: (scanId, message) => {
    if (get().activeScanId === scanId) {
      set({ isScanning: false, activeScanId: null });
    }
    const isEn = get().bootstrap?.settings.language === "en";
    get().pushToast(
      "error",
      isEn ? `Drive scan error: ${message}` : `Lỗi quét ổ đĩa: ${message}`
    );
  },
}));
