import { api } from "../../lib/tauri";
import {
  extractErrMessage,
  type AppSliceCreator,
  type SecurityHealthSlice,
} from "./types";

let dnsReqSeq = 0;
let metricsReqSeq = 0;
let shredReqSeq = 0;

export const createSecurityHealthSlice: AppSliceCreator<SecurityHealthSlice> = (
  set,
  get
) => ({
  safeVaultStatus: null,
  safeVaultLoading: false,
  safeVaultBusy: false,

  shredInspection: null,
  shredToken: null,
  shredInspecting: false,
  shredding: false,
  shredLastResult: null,

  dnsReport: null,
  dnsLoading: false,
  dnsBusy: false,
  dnsLastApply: null,

  driveHealthReport: null,
  driveOptimizeBusyLetter: null,
  driveOptimizeLastResult: null,

  hardwareReport: null,
  driverBackupBusy: false,
  driverBackupLastResult: null,

  liveMetrics: null,
  liveMetricsLoading: false,
  ecoqosBusyPid: null,
  ecoqosEnabledPids: [],

  recycledRecent: [],
  recycledLoading: false,
  recycledRestoringId: null,

  loadSafeVaultStatus: async () => {
    set({ safeVaultLoading: true });
    try {
      set({ safeVaultStatus: await api.getSafeVaultStatus() });
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    } finally {
      set({ safeVaultLoading: false });
    }
  },

  initSafeVault: async (password) => {
    set({ safeVaultBusy: true });
    try {
      const res = await api.initSafeVaultPassword(password);
      await get().loadSafeVaultStatus();
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ safeVaultBusy: false });
    }
  },

  resetSafeVaultWithRecovery: async (recoveryKey, newPassword) => {
    set({ safeVaultBusy: true });
    try {
      const res = await api.resetVaultPasswordWithRecovery(
        recoveryKey,
        newPassword
      );
      get().pushToast(
        "success",
        "Đã đặt lại mật khẩu Két bảo vệ & cấp Mã cứu hộ mới an toàn."
      );
      await get().loadSafeVaultStatus();
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ safeVaultBusy: false });
    }
  },

  quickLockVaultFolder: async (folderPath, password) => {
    set({ safeVaultBusy: true });
    try {
      const entry = await api.quickLockFolder(folderPath, password);
      get().pushToast("success", `Đã khóa nhanh thư mục "${entry.displayName}".`);
      await get().loadSafeVaultStatus();
      return entry;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ safeVaultBusy: false });
    }
  },

  quickUnlockVaultFolder: async (entryId, password) => {
    set({ safeVaultBusy: true });
    try {
      const entry = await api.quickUnlockFolder(entryId, password);
      get().pushToast("success", `Đã mở khóa thư mục "${entry.displayName}".`);
      await get().loadSafeVaultStatus();
      return entry;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ safeVaultBusy: false });
    }
  },

  encryptVaultFile: async (filePath, password, deleteOriginal) => {
    set({ safeVaultBusy: true });
    try {
      const res = await api.encryptFileToVault(
        filePath,
        null,
        password,
        deleteOriginal
      );
      get().pushToast(
        "success",
        `Đã mã hóa ChaCha20-Poly1305 & xác minh BLAKE3 tệp "${res.entry.displayName}".`
      );
      await get().loadSafeVaultStatus();
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ safeVaultBusy: false });
    }
  },

  decryptVaultFile: async (entryId, password, removeVaultFile) => {
    set({ safeVaultBusy: true });
    try {
      const res = await api.decryptFileFromVault(
        entryId,
        password,
        null,
        removeVaultFile
      );
      get().pushToast("success", `Đã giải mã nguyên vẹn về ${res.restoredPath}.`);
      await get().loadSafeVaultStatus();
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ safeVaultBusy: false });
    }
  },

  removeVaultEntryRecord: async (entryId, force = false) => {
    set({ safeVaultBusy: true });
    try {
      await api.deleteVaultEntryRecord(entryId, force);
      await get().loadSafeVaultStatus();
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    } finally {
      set({ safeVaultBusy: false });
    }
  },

  inspectShredPaths: async (paths) => {
    if (paths.length === 0) {
      set({ shredInspection: null, shredToken: null });
      return;
    }
    const seq = ++shredReqSeq;
    set({ shredInspecting: true, shredLastResult: null });
    try {
      const signed = await api.inspectShredTargets(paths);
      if (seq === shredReqSeq) {
        set({
          shredInspection: signed.inspection,
          shredToken: signed.actionToken,
        });
      }
    } catch (err) {
      if (seq === shredReqSeq) get().pushToast("error", extractErrMessage(err));
    } finally {
      if (seq === shredReqSeq) set({ shredInspecting: false });
    }
  },

  clearShredInspection: () =>
    set({ shredInspection: null, shredToken: null, shredLastResult: null }),

  executeShredFiles: async (paths, passes) => {
    const token = get().shredToken;
    if (!token) {
      get().pushToast(
        "warning",
        "Phiên duyệt hủy tệp đã hết hạn — hãy chọn lại tệp."
      );
      return null;
    }
    set({ shredding: true });
    try {
      const res = await api.shredFilesSecure(paths, passes, token);
      set({ shredLastResult: res, shredInspection: null });
      get().pushToast(
        res.failedItems.length > 0 ? "warning" : "success",
        `Đã hủy vĩnh viễn ${res.shreddedFiles} tệp (${res.passesUsed} lượt CSPRNG + đổi tên).`
      );
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ shredding: false, shredToken: null });
    }
  },

  cancelActiveShredder: async () => {
    await api.cancelShredder().catch(() => false);
  },

  loadDnsStatus: async () => {
    const seq = ++dnsReqSeq;
    set({ dnsLoading: true });
    try {
      const report = await api.inspectDnsStatus();
      if (seq === dnsReqSeq) set({ dnsReport: report });
    } catch (err) {
      if (seq === dnsReqSeq) get().pushToast("error", extractErrMessage(err));
    } finally {
      if (seq === dnsReqSeq) set({ dnsLoading: false });
    }
  },

  flushDnsNow: async () => {
    set({ dnsBusy: true });
    try {
      const res = await api.flushDnsCache();
      get().pushToast("success", res.messageVi);
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ dnsBusy: false });
    }
  },

  applyDnsPreset: async (adapterName, preset) => {
    set({ dnsBusy: true });
    try {
      const res = await api.applyCleanDnsPreset(adapterName, preset);
      set({ dnsLastApply: res });
      get().pushToast(
        res.applied ? "success" : res.needsAdmin ? "warning" : "error",
        res.messageVi
      );
      if (res.applied) await get().loadDnsStatus();
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ dnsBusy: false });
    }
  },

  loadSystemHealthBundle: async () => {
    set({ recycledLoading: true });
    try {
      const [driveHealth, hw, recent] = await Promise.all([
        api.inspectDriveDirtyAndHealth().catch(() => null),
        api.inspectHardwareHealth().catch(() => null),
        api.listRecycleBinRecent(30).catch(() => []),
      ]);
      set({
        ...(driveHealth ? { driveHealthReport: driveHealth } : {}),
        ...(hw ? { hardwareReport: hw } : {}),
        recycledRecent: recent,
      });
    } finally {
      set({ recycledLoading: false });
    }
  },

  optimizeDriveNow: async (driveLetter) => {
    set({ driveOptimizeBusyLetter: driveLetter });
    try {
      const res = await api.optimizeDriveSmart(driveLetter);
      set({ driveOptimizeLastResult: res });
      get().pushToast(
        res.succeeded ? "success" : res.needsAdmin ? "warning" : "error",
        res.messageVi
      );
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ driveOptimizeBusyLetter: null });
    }
  },

  backupDriversNow: async (destDir = null) => {
    set({ driverBackupBusy: true });
    try {
      const res = await api.exportDriverBackup(destDir);
      set({ driverBackupLastResult: res });
      get().pushToast(
        res.succeeded ? "success" : res.needsAdmin ? "warning" : "error",
        res.messageVi
      );
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ driverBackupBusy: false });
    }
  },

  sampleLiveMetricsNow: async () => {
    const seq = ++metricsReqSeq;
    set({ liveMetricsLoading: true });
    try {
      const snap = await api.sampleLiveSystemMetrics();
      if (seq === metricsReqSeq) set({ liveMetrics: snap });
    } catch {
      // Quietly tolerate transient polling hiccup
    } finally {
      if (seq === metricsReqSeq) set({ liveMetricsLoading: false });
    }
  },

  toggleProcessEcoqos: async (pid, enable) => {
    set({ ecoqosBusyPid: pid });
    try {
      const res = await api.throttleProcessEcoqos(pid, enable);
      set((s) => ({
        ecoqosEnabledPids: enable
          ? Array.from(new Set([...s.ecoqosEnabledPids, pid]))
          : s.ecoqosEnabledPids.filter((id) => id !== pid),
      }));
      get().pushToast("success", res.messageVi);
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ ecoqosBusyPid: null });
    }
  },

  loadRecycledRecent: async () => {
    set({ recycledLoading: true });
    try {
      set({ recycledRecent: await api.listRecycleBinRecent(30) });
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    } finally {
      set({ recycledLoading: false });
    }
  },

  restoreRecycledNow: async (item) => {
    set({ recycledRestoringId: item.id });
    try {
      const res = await api.restoreRecycledItem(item.iFilePath);
      get().pushToast("success", res.messageVi);
      await get().loadRecycledRecent();
      return res;
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
      return null;
    } finally {
      set({ recycledRestoringId: null });
    }
  },
});
