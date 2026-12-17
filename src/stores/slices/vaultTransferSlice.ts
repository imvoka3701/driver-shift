import { api } from "../../lib/tauri";
import type { DraftQueueItem } from "../../types";
import {
  aggregateSeverity,
  extractErrMessage,
  normalizeWin,
  type AppSliceCreator,
  type VaultTransferSlice,
} from "./types";

export const createVaultTransferSlice: AppSliceCreator<VaultTransferSlice> = (
  set,
  get
) => ({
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
  safeCaches: [],
  safeCachesLoading: false,
  safeCachesCleaning: false,

  setShowCrashModal: (showCrashModal) => set({ showCrashModal }),
  setDrawerVisible: (drawerVisible) => set({ drawerVisible }),
  openLockModal: (lockModal) => set({ lockModal }),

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
          ? `Preset scan failed: ${extractErrMessage(err)}`
          : `Lỗi quét gợi ý: ${extractErrMessage(err)}`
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
          ? `Duplicate scan failed: ${extractErrMessage(err)}`
          : `Lỗi quét tệp trùng: ${extractErrMessage(err)}`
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
        isEn ? "Captured storage snapshot." : "Đã lưu mốc dung lượng mới."
      );
    } catch (err) {
      set({ growthCapturing: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Snapshot failed: ${extractErrMessage(err)}`
          : `Lỗi chụp mốc: ${extractErrMessage(err)}`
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

  loadSafeCaches: async () => {
    set({ safeCachesLoading: true });
    try {
      const safeCaches = await api.discoverSafeCaches();
      set({ safeCaches, safeCachesLoading: false });
    } catch (err) {
      set({ safeCachesLoading: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Cache scan failed: ${extractErrMessage(err)}`
          : `Lỗi quét cache: ${extractErrMessage(err)}`
      );
    }
  },

  runCleanSafeCaches: async (cacheIds, useRecycleBin) => {
    if (cacheIds.length === 0) return null;
    set({ safeCachesCleaning: true });
    try {
      const res = await api.cleanSafeCaches(cacheIds, useRecycleBin);
      const isEn = get().bootstrap?.settings.language === "en";
      const mb = (res.cleanedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        isEn
          ? `Cleaned ${mb} MB (${res.deletedEntries} items).`
          : `Đã dọn ${mb} MB (${res.deletedEntries} mục vào Thùng rác).`
      );
      await Promise.all([get().loadSafeCaches(), get().refreshDrives()]);
      set({ safeCachesCleaning: false });
      return res;
    } catch (err) {
      set({ safeCachesCleaning: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Cache cleanup failed: ${extractErrMessage(err)}`
          : `Lỗi dọn cache: ${extractErrMessage(err)}`
      );
      return null;
    }
  },

  handleForwardedShiftPaths: async (paths) => {
    if (paths.length === 0) return;
    set({ activeTab: "cockpit", cockpitSubTab: "manual", toolsMenuOpen: false });
    await get().addDroppedPaths(paths);
    const isEn = get().bootstrap?.settings.language === "en";
    get().pushToast(
      "info",
      isEn
        ? `Added ${paths.length} folder(s) from Explorer.`
        : `Đã nhận ${paths.length} thư mục từ File Explorer.`
    );
  },

  addDroppedPaths: async (paths, overrideTargetRoot) => {
    const state = get();
    const existingSources = new Set(
      state.draftQueue.map((i) => normalizeWin(i.sourcePath))
    );
    const freshPaths = paths.filter(
      (p) => !existingSources.has(normalizeWin(p))
    );
    if (freshPaths.length === 0) {
      const isEn = state.bootstrap?.settings.language === "en";
      state.pushToast(
        "info",
        isEn ? "Already in queue." : "Mục này đã có sẵn trong danh sách."
      );
      return;
    }

    const root = overrideTargetRoot ?? state.targetRoot;
    const existingTargets = state.draftQueue.map((i) => i.targetPath);

    try {
      const inspections = await api.inspectDropFast(
        freshPaths,
        root,
        existingTargets
      );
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
      const blockedCount = newItems.filter(
        (i) => i.safetyStatus === "BLOCKED"
      ).length;
      if (blockedCount > 0) {
        const isEn = get().bootstrap?.settings.language === "en";
        get().pushToast(
          "warning",
          isEn
            ? `${blockedCount} protected item(s) blocked for safety.`
            : `${blockedCount} mục thuộc vùng hệ thống đã được giữ nguyên an toàn.`
        );
      }
    } catch (err) {
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Failed to inspect path: ${extractErrMessage(err)}`
          : `Không thể kiểm tra đường dẫn: ${extractErrMessage(err)}`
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
      const issues = await api.reEvaluateItem(
        item.sourcePath,
        item.targetPath,
        mode
      );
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
      get().pushToast("error", extractErrMessage(err));
    }
  },

  updateDraftTarget: async (id, newTarget) => {
    const item = get().draftQueue.find((i) => i.id === id);
    if (!item) return;
    try {
      const issues = await api.reEvaluateItem(
        item.sourcePath,
        newTarget,
        item.mode
      );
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
      get().pushToast("error", extractErrMessage(err));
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
    const runnable = state.draftQueue.filter(
      (i) => i.safetyStatus !== "BLOCKED"
    );
    if (runnable.length === 0) return;

    const unacked = runnable.filter(
      (i) => i.safetyStatus === "WARNING" && !i.warningAcknowledged
    );
    if (unacked.length > 0) {
      state.pushToast(
        "warning",
        isEn
          ? `Please confirm warning on ${unacked.length} item(s) first.`
          : `Vui lòng xác nhận cảnh báo cho ${unacked.length} mục trước khi chạy.`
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
          ? "Starting safe relocation..."
          : "Đang bắt đầu chuyển dữ liệu an toàn...",
        activeProgress: null,
      }));
      await api.startQueue();
      await get().refreshJobs();
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    }
  },

  pauseActiveJob: async () => {
    const id = get().activeJobId;
    if (!id) return;
    await api.pauseJob(id);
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
        ? "Cancelled safely — original files untouched."
        : "Đã hủy an toàn — giữ nguyên bản gốc.",
    });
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
              ? "Resuming interrupted transfer..."
              : "Đang tiếp tục phiên bị gián đoạn..."
            : isEn
              ? "Rolling back safely..."
              : "Đang hoàn tác an toàn...",
      });
      await api.recoverInterruptedJob(jobId, action);
      get().pushToast(
        "success",
        isEn ? "Recovery completed." : "Phục hồi hoàn tất."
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
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    }
  },

  purgeSafetyBackup: async (jobId) => {
    const isEn = get().bootstrap?.settings.language === "en";
    try {
      const freed = await api.purgeSafetyBackup(jobId);
      get().pushToast(
        "success",
        isEn
          ? `Purged backup and freed ${(freed / 1048576).toFixed(1)} MB.`
          : `Đã dọn bản dự phòng, trống thêm ${(freed / 1048576).toFixed(1)} MB.`
      );
      await Promise.all([get().refreshJobs(), get().refreshDrives()]);
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    }
  },

  relinkVaultItem: async (relocatedId, newTarget) => {
    const isEn = get().bootstrap?.settings.language === "en";
    try {
      await api.relinkRelocatedItem(relocatedId, newTarget);
      get().pushToast(
        "success",
        isEn ? "Relinked cleanly." : "Đã nối lại liên kết thành công."
      );
      await get().refreshVault();
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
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
          ? "Restoring folder back to C:..."
          : "Đang trả dữ liệu về ổ gốc...",
        activeProgress: null,
      });
      await api.restoreItem(relocatedId);
      set({
        isQueueRunning: false,
        activeStage: "COMPLETED",
        activeStageMessage: isEn
          ? "Restored intact back to original drive."
          : "Đã trả nguyên vẹn về ổ đĩa ban đầu.",
      });
      get().pushToast(
        "success",
        isEn
          ? "Restored back to original drive."
          : "Đã trả nguyên vẹn về ổ gốc."
      );
      await Promise.all([
        get().refreshVault(),
        get().refreshDrives(),
        get().refreshJobs(),
      ]);
    } catch (err) {
      set({ isQueueRunning: false, activeStage: "FAILED_COPY" });
      get().pushToast("error", extractErrMessage(err));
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
      get().pushToast("error", extractErrMessage(err));
    }
  },

  cancelActiveScan: async () => {
    const id = get().activeScanId;
    if (id) await api.cancelScan(id);
    set({ isScanning: false, activeScanId: null });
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
        normalizeWin(item.sourcePath) === key
          ? { ...item, lockingProcesses }
          : item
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
            ? "Done — 24h safety copy kept on source."
            : "Hoàn tất — đang giữ bản dự phòng 24 giờ."
          : isEn
            ? "Relocation completed & verified."
            : "Đã chuyển xong và kiểm tra toàn vẹn.",
    });
    if (job.status === "COMPLETED") {
      get().pushToast(
        "success",
        isEn
          ? `Moved "${job.sourcePath}".`
          : `Đã chuyển xong "${job.sourcePath}".`
      );
    }
    void Promise.all([
      get().refreshDrives(),
      get().refreshVault(),
      get().refreshJobs(),
    ]);
  },

  handleTransferFailed: (jobId, message) => {
    set({
      activeJobId: jobId,
      activeStage: "FAILED_VERIFY",
      activeStageMessage: message,
    });
    get().pushToast("error", message);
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
    set({
      isScanning: false,
      activeScanId: null,
      scanRoot,
      scanResults: candidates,
    });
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
    get().pushToast("error", message);
  },
});
