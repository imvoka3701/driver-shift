import { formatBytes } from "../../lib/format";
import { api } from "../../lib/tauri";
import type {
  InstalledAppInfo,
  SoftwareUpdateExecution,
  UninstallLeftoverCleanResult,
} from "../../types";
import {
  extractErrMessage,
  type AppSliceCreator,
  type AppsUpdateSlice,
} from "./types";

let appsSeq = 0;
let manifestsSeq = 0;
let wingetSeq = 0;

export const createAppsUpdateSlice: AppSliceCreator<AppsUpdateSlice> = (
  set,
  get
) => ({
  installedAppsReport: null,
  installedAppsLoading: false,
  uninstallingAppId: null,
  uninstallFollowup: null,
  uninstallLeftoverToken: null,
  uninstallCleaningLeftovers: false,

  installManifests: [],
  installManifestsLoading: false,
  installMonitorRunning: false,

  wingetReport: null,
  wingetToken: null,
  wingetChecking: false,
  wingetUpgrading: false,
  wingetLastExecution: null,

  loadInstalledApps: async () => {
    const seq = ++appsSeq;
    set({ installedAppsLoading: true });
    try {
      const report = await api.listInstalledApps();
      if (seq !== appsSeq) return;
      set({ installedAppsReport: report });
    } catch (err) {
      if (seq !== appsSeq) return;
      get().pushToast(
        "error",
        `Không đọc được danh sách ứng dụng: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === appsSeq) set({ installedAppsLoading: false });
    }
  },

  uninstallAppAndScanLeftovers: async (app: InstalledAppInfo) => {
    set({
      uninstallingAppId: app.id,
      uninstallFollowup: null,
      uninstallLeftoverToken: null,
    });
    try {
      const signed = await api.runMonitoredUninstall(app);
      set({
        uninstallFollowup: signed.report,
        uninstallLeftoverToken: signed.actionToken,
      });
      get().pushToast("info", signed.report.messageVi);
      await get().loadInstalledApps();
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể gỡ ${app.name}: ${extractErrMessage(err)}`
      );
    } finally {
      set({ uninstallingAppId: null });
    }
  },

  clearUninstallFollowup: () =>
    set({ uninstallFollowup: null, uninstallLeftoverToken: null }),

  recycleFollowupLeftovers: async (
    paths: string[]
  ): Promise<UninstallLeftoverCleanResult | null> => {
    const token = get().uninstallLeftoverToken;
    if (!token || paths.length === 0) {
      get().pushToast("warning", "Chưa có danh sách tàn dư hợp lệ để dọn.");
      return null;
    }
    set({ uninstallCleaningLeftovers: true, uninstallLeftoverToken: null });
    try {
      const res = await api.recycleUninstallLeftovers(paths, token);
      get().pushToast(
        res.blockedCount > 0 ? "warning" : "success",
        `Đã chuyển ${res.recycledCount} mục tàn dư vào Thùng rác (+${formatBytes(res.freedBytes)})`
      );
      set({ uninstallFollowup: null });
      await get().refreshDrives();
      return res;
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể dọn tàn dư: ${extractErrMessage(err)}`
      );
      return null;
    } finally {
      set({ uninstallCleaningLeftovers: false });
    }
  },

  loadInstallManifests: async () => {
    const seq = ++manifestsSeq;
    set({ installManifestsLoading: true });
    try {
      const list = await api.listInstallManifests();
      if (seq !== manifestsSeq) return;
      set({ installManifests: list });
    } catch (err) {
      if (seq !== manifestsSeq) return;
      get().pushToast(
        "error",
        `Không đọc được lịch sử Install Monitor: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === manifestsSeq) set({ installManifestsLoading: false });
    }
  },

  runMonitoredInstaller: async (
    installerPath: string,
    appNameHint?: string
  ) => {
    set({ installMonitorRunning: true });
    try {
      const rec = await api.launchMonitoredInstaller(
        installerPath,
        appNameHint
      );
      get().pushToast(
        "success",
        `Đã giám sát xong ${rec.appName}: ghi nhận ${rec.createdDirs.length} thư mục, ${rec.createdShortcuts.length} lối tắt, ${rec.createdRegKeys.length} khóa Registry.`
      );
      await Promise.all([
        get().loadInstallManifests(),
        get().loadInstalledApps(),
      ]);
    } catch (err) {
      get().pushToast(
        "error",
        `Giám sát cài đặt thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      set({ installMonitorRunning: false });
    }
  },

  removeInstallManifest: async (manifestId: string) => {
    try {
      await api.deleteInstallManifest(manifestId);
      await get().loadInstallManifests();
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể xóa hồ sơ giám sát: ${extractErrMessage(err)}`
      );
    }
  },

  checkAppUpdates: async () => {
    const seq = ++wingetSeq;
    set({ wingetChecking: true, wingetToken: null });
    try {
      const signed = await api.checkWingetUpdates();
      if (seq !== wingetSeq) return;
      set({
        wingetReport: signed.report,
        wingetToken: signed.actionToken,
      });
    } catch (err) {
      if (seq !== wingetSeq) return;
      get().pushToast(
        "error",
        `Kiểm tra cập nhật thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === wingetSeq) set({ wingetChecking: false });
    }
  },

  cancelWingetOp: async () => {
    try {
      await api.cancelWingetOperation();
    } catch {
      // ignore
    } finally {
      set({ wingetChecking: false, wingetUpgrading: false });
    }
  },

  upgradeSelectedApps: async (
    packageIds: string[]
  ): Promise<SoftwareUpdateExecution | null> => {
    const token = get().wingetToken;
    if (!token || packageIds.length === 0) {
      get().pushToast("warning", "Hãy kiểm tra lại trước khi cập nhật.");
      return null;
    }
    set({ wingetUpgrading: true, wingetToken: null });
    try {
      const res = await api.runWingetUpgrades(packageIds, token);
      set({ wingetLastExecution: res });
      get().pushToast(
        res.failedCount > 0 ? "warning" : "success",
        `Đã cập nhật ${res.upgradedCount}/${packageIds.length} ứng dụng qua Microsoft winget.`
      );
      await get().checkAppUpdates();
      return res;
    } catch (err) {
      get().pushToast(
        "error",
        `Cập nhật ứng dụng thất bại: ${extractErrMessage(err)}`
      );
      return null;
    } finally {
      set({ wingetUpgrading: false });
    }
  },
});
