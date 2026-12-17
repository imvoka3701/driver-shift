import { formatBytes } from "../../lib/format";
import { api } from "../../lib/tauri";
import type {
  BrowserCleanRequest,
  BrowserCleanResult,
  DevArtifactPurgeResult,
  RecyclePurgeResult,
  UnlockRequest,
  UnlockResult,
} from "../../types";
import {
  extractErrMessage,
  type AppSliceCreator,
  type SystemToolsSlice,
} from "./types";

let spaceDiagSeq = 0;
let devArtSeq = 0;
let recycleSeq = 0;
let unlockSeq = 0;
let startupSeq = 0;
let browserSeq = 0;
let browserAuditSeq = 0;

export const createSystemToolsSlice: AppSliceCreator<SystemToolsSlice> = (
  set,
  get
) => ({
  // Multi-drive Space Diagnosis
  spaceDiagnosis: null,
  spaceDiagnosisBusy: false,

  // Dev Build Artifact Hunter
  devArtifactReport: null,
  devArtifactToken: null,
  devArtifactBusy: false,
  devArtifactPurging: false,
  devArtifactLastResult: null,

  // Recycle Bin Manager
  recycleBinSummary: null,
  recycleBinToken: null,
  recycleBinBusy: false,

  // File Unlocker
  lockReport: null,
  lockToken: null,
  lockInspecting: false,
  lockExecuting: false,
  lockLastResult: null,

  // Windows Startup Optimizer (StartupApproved)
  startupInventory: null,
  startupLoading: false,
  startupBusyId: null,

  // Multi-Browser Cleaner & Audit
  browserReport: null,
  browserToken: null,
  browserScanning: false,
  browserCleaning: false,
  browserLastResult: null,
  browserAudit: null,
  browserAuditLoading: false,

  runSpaceDiagnosis: async (silent = false) => {
    const seq = ++spaceDiagSeq;
    set({ spaceDiagnosisBusy: true });
    try {
      const report = await api.diagnoseAllDrivesFast();
      if (seq !== spaceDiagSeq) return;
      set({ spaceDiagnosis: report });
    } catch (err) {
      if (seq !== spaceDiagSeq) return;
      if (!silent) {
        get().pushToast(
          "error",
          `Chẩn đoán ổ đĩa thất bại: ${extractErrMessage(err)}`
        );
      }
    } finally {
      if (seq === spaceDiagSeq) {
        set({ spaceDiagnosisBusy: false });
      }
    }
  },

  cancelSpaceDiagnosis: async () => {
    try {
      await api.cancelSpaceAudit();
    } catch {
      // ignore
    } finally {
      set({ spaceDiagnosisBusy: false });
    }
  },

  scanDevArtifacts: async (customRoots, minSizeMb = 5) => {
    const seq = ++devArtSeq;
    set({ devArtifactBusy: true, devArtifactToken: null });
    try {
      const signed = await api.scanDevBuildArtifacts(customRoots, minSizeMb);
      if (seq !== devArtSeq) return;
      set({
        devArtifactReport: signed.report,
        devArtifactToken: signed.actionToken,
      });
    } catch (err) {
      if (seq !== devArtSeq) return;
      get().pushToast(
        "error",
        `Quét rác biên dịch thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === devArtSeq) {
        set({ devArtifactBusy: false });
      }
    }
  },

  cancelDevArtifactsScan: async () => {
    try {
      await api.cancelDevArtifactScan();
    } catch {
      // ignore
    } finally {
      set({ devArtifactBusy: false });
    }
  },

  purgeSelectedDevArtifacts: async (
    paths
  ): Promise<DevArtifactPurgeResult | null> => {
    const token = get().devArtifactToken;
    if (!token || paths.length === 0) {
      get().pushToast("warning", "Hãy quét lại trước khi dọn rác biên dịch.");
      return null;
    }
    set({ devArtifactPurging: true, devArtifactToken: null });
    try {
      const res = await api.purgeDevArtifactsFast(paths, token);
      set({ devArtifactLastResult: res });
      get().pushToast(
        res.blockedCount > 0 ? "warning" : "success",
        `Đã dọn siêu tốc ${res.purgedCount} thư mục (+${formatBytes(res.freedBytes)})`
      );
      await Promise.all([
        get().refreshDrives(),
        get().runSpaceDiagnosis(true),
        get().scanDevArtifacts(),
      ]);
      return res;
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể dọn rác biên dịch: ${extractErrMessage(err)}`
      );
      return null;
    } finally {
      set({ devArtifactPurging: false });
    }
  },

  loadRecycleBins: async (silent = false) => {
    const seq = ++recycleSeq;
    set({ recycleBinBusy: true, recycleBinToken: null });
    try {
      const signed = await api.queryRecycleBinsAllDrives();
      if (seq !== recycleSeq) return;
      set({
        recycleBinSummary: signed.summary,
        recycleBinToken: signed.actionToken,
      });
    } catch (err) {
      if (seq !== recycleSeq) return;
      if (!silent) {
        get().pushToast(
          "error",
          `Không đọc được Thùng rác: ${extractErrMessage(err)}`
        );
      }
    } finally {
      if (seq === recycleSeq) {
        set({ recycleBinBusy: false });
      }
    }
  },

  emptyRecycleBin: async (
    driveRoot: string | null
  ): Promise<RecyclePurgeResult | null> => {
    const token = get().recycleBinToken;
    if (!token) {
      get().pushToast("warning", "Hãy làm mới Thùng rác trước khi dọn sạch.");
      return null;
    }
    set({ recycleBinBusy: true, recycleBinToken: null });
    try {
      const res = await api.emptyRecycleBinDrive(driveRoot, token);
      get().pushToast(
        "success",
        res.freedBytes > 0
          ? `Đã dọn sạch Thùng rác ${driveRoot ?? "tất cả ổ đĩa"} (+${formatBytes(res.freedBytes)})`
          : `Thùng rác ${driveRoot ?? "tất cả ổ đĩa"} đã trống.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().loadRecycleBins(true),
        get().runSpaceDiagnosis(true),
      ]);
      return res;
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể dọn Thùng rác: ${extractErrMessage(err)}`
      );
      return null;
    } finally {
      set({ recycleBinBusy: false });
    }
  },

  inspectFileLocks: async (targetPath: string) => {
    const clean = targetPath.trim();
    if (!clean) return;
    const seq = ++unlockSeq;
    set({ lockInspecting: true, lockToken: null, lockLastResult: null });
    try {
      const signed = await api.inspectFileLocksDeep(clean);
      if (seq !== unlockSeq) return;
      set({ lockReport: signed.report, lockToken: signed.actionToken });
    } catch (err) {
      if (seq !== unlockSeq) return;
      get().pushToast(
        "error",
        `Không thể kiểm tra khóa tệp: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === unlockSeq) {
        set({ lockInspecting: false });
      }
    }
  },

  runFileUnlock: async (
    request: UnlockRequest
  ): Promise<UnlockResult | null> => {
    const token = get().lockToken;
    if (!token) {
      get().pushToast("warning", "Hãy quét lại tệp trước khi mở khóa.");
      return null;
    }
    set({ lockExecuting: true, lockToken: null });
    try {
      const res = await api.executeFileUnlock(request, token);
      set({ lockLastResult: res });
      get().pushToast(
        res.remainingLocks > 0 ? "warning" : "success",
        res.followupMessageVi
      );
      if (request.followup.type === "UNLOCK_ONLY") {
        await get().inspectFileLocks(request.targetPath);
      } else if (res.followupApplied) {
        set({ lockReport: null });
      }
      return res;
    } catch (err) {
      get().pushToast("error", `Mở khóa thất bại: ${extractErrMessage(err)}`);
      return null;
    } finally {
      set({ lockExecuting: false });
    }
  },

  loadStartupEntries: async () => {
    const seq = ++startupSeq;
    set({ startupLoading: true });
    try {
      const inv = await api.listStartupEntries();
      if (seq !== startupSeq) return;
      set({ startupInventory: inv });
    } catch (err) {
      if (seq !== startupSeq) return;
      get().pushToast(
        "error",
        `Không đọc được danh sách khởi động: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === startupSeq) {
        set({ startupLoading: false });
      }
    }
  },

  toggleStartupEntry: async (entryId: string, enabled: boolean) => {
    set({ startupBusyId: entryId });
    try {
      await api.setStartupEntryEnabled(entryId, enabled);
      await get().loadStartupEntries();
    } catch (err) {
      get().pushToast(
        "error",
        `Không thay đổi được trạng thái khởi động: ${extractErrMessage(err)}`
      );
    } finally {
      set({ startupBusyId: null });
    }
  },

  restoreAllStartupDefaults: async () => {
    set({ startupLoading: true });
    try {
      const restored = await api.restoreStartupDefaults();
      get().pushToast(
        "success",
        restored > 0
          ? `Đã khôi phục ${restored} mục khởi động về nguyên bản.`
          : "Các mục khởi động đã ở trạng thái ban đầu."
      );
      await get().loadStartupEntries();
    } catch (err) {
      get().pushToast(
        "error",
        `Khôi phục khởi động thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      set({ startupLoading: false });
    }
  },

  scanBrowsers: async () => {
    const seq = ++browserSeq;
    set({ browserScanning: true, browserToken: null });
    try {
      const signed = await api.scanBrowserProfiles();
      if (seq !== browserSeq) return;
      set({
        browserReport: signed.report,
        browserToken: signed.actionToken,
      });
    } catch (err) {
      if (seq !== browserSeq) return;
      get().pushToast(
        "error",
        `Quét trình duyệt thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === browserSeq) {
        set({ browserScanning: false });
      }
    }
  },

  cancelActiveBrowserScan: async () => {
    try {
      await api.cancelBrowserScan();
    } catch {
      // ignore
    } finally {
      set({ browserScanning: false });
    }
  },

  runBrowserClean: async (
    request: BrowserCleanRequest
  ): Promise<BrowserCleanResult | null> => {
    const token = get().browserToken;
    if (!token) {
      get().pushToast("warning", "Hãy quét lại trình duyệt trước khi dọn.");
      return null;
    }
    set({ browserCleaning: true, browserToken: null });
    try {
      const res = await api.executeBrowserClean(request, token);
      set({ browserLastResult: res });
      const saved = res.freedBytes + res.vacuumSavedBytes;
      get().pushToast(
        res.skippedRunning > 0 ? "warning" : "success",
        `Đã dọn ${res.cleanedItems} mục & tối ưu ${res.vacuumedDbs} CSDL (+${formatBytes(saved)})`
      );
      await Promise.all([get().refreshDrives(), get().scanBrowsers()]);
      return res;
    } catch (err) {
      get().pushToast(
        "error",
        `Dọn trình duyệt thất bại: ${extractErrMessage(err)}`
      );
      return null;
    } finally {
      set({ browserCleaning: false });
    }
  },

  runBrowserSecurityAudit: async () => {
    const seq = ++browserAuditSeq;
    set({ browserAuditLoading: true });
    try {
      const audit = await api.auditBrowserExtensionsAndHomepage();
      if (seq !== browserAuditSeq) return;
      set({ browserAudit: audit });
    } catch (err) {
      if (seq !== browserAuditSeq) return;
      get().pushToast(
        "error",
        `Kiểm tra tiện ích thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === browserAuditSeq) {
        set({ browserAuditLoading: false });
      }
    }
  },
});
