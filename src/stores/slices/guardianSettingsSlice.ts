import { api } from "../../lib/tauri";
import {
  extractErrMessage,
  type AppSliceCreator,
  type GuardianSettingsSlice,
} from "./types";

export const createGuardianSettingsSlice: AppSliceCreator<
  GuardianSettingsSlice
> = (set, get) => ({
  activeTab: "autopilot",
  cockpitSubTab: "games",
  toolsMenuOpen: true,
  vaultSubTab: "links",
  commandPaletteOpen: false,
  presetCategoryFilter: "ALL",
  vaultAutoOpenSurvivalKit: false,

  bootstrap: null,
  drives: [],
  targetRoot: "",
  verifyLevel: "BLAKE3",
  keepSafetyBackup: false,

  contextMenuEnabled: false,
  contextMenuDetails: null,
  startupDetails: null,

  autopilotRules: [],
  guardianReport: null,
  guardianEvaluating: false,
  volumeRelinkCandidates: [],

  toasts: [],

  setActiveTab: (activeTab) =>
    set((s) => ({
      activeTab,
      // Returning to Tools tab from another tab resets cleanly to the iOS Master Menu
      toolsMenuOpen: activeTab === "cockpit" ? true : s.toolsMenuOpen,
    })),
  setCockpitSubTab: (cockpitSubTab) =>
    set({ cockpitSubTab, toolsMenuOpen: false }),
  setToolsMenuOpen: (toolsMenuOpen) => set({ toolsMenuOpen }),
  setVaultSubTab: (vaultSubTab) => set({ vaultSubTab }),
  setCommandPaletteOpen: (commandPaletteOpen) => set({ commandPaletteOpen }),
  setPresetCategoryFilter: (presetCategoryFilter) =>
    set({ presetCategoryFilter }),
  setVaultAutoOpenSurvivalKit: (vaultAutoOpenSurvivalKit) =>
    set({ vaultAutoOpenSurvivalKit }),
  setTargetRoot: (targetRoot) => set({ targetRoot }),
  setVerifyLevel: (verifyLevel) => set({ verifyLevel }),
  setKeepSafetyBackup: (keepSafetyBackup) => set({ keepSafetyBackup }),

  pushToast: (tone, text) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-2), { id, tone, text }] }));
    setTimeout(() => {
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    }, 4500);
  },

  dismissToast: (id) =>
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  bootstrapApp: async () => {
    try {
      const [
        info,
        drives,
        relocated,
        jobs,
        interrupted,
        ctxDetails,
        startupDetails,
        pendingShift,
      ] = await Promise.all([
        api.getAppInfo(),
        api.getDrives().catch(() => []),
        api.listRelocated().catch(() => []),
        api.listJobs().catch(() => []),
        api.getInterruptedJobs().catch(() => []),
        api.getContextMenuDetails().catch(() => ({
          enabled: false,
          isEphemeralExe: false,
          exePath: "",
        })),
        api.getWindowsStartupDetails().catch(() => ({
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
        startupDetails,
      });

      if (pendingShift.length > 0) {
        set({
          activeTab: "cockpit",
          cockpitSubTab: "manual",
          toolsMenuOpen: false,
        });
        await get().addDroppedPaths(pendingShift);
      }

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
          ? `Failed to initialize: ${extractErrMessage(err)}`
          : `Không thể khởi tạo dữ liệu: ${extractErrMessage(err)}`
      );
    }
  },

  refreshDrives: async () => {
    try {
      const drives = await api.getDrives();
      set({ drives });
    } catch {
      /* ignore */
    }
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
        get().pushToast("success", isEn ? "Saved." : "Đã lưu cài đặt.");
      }
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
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
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    }
  },

  loadWindowsStartupDetails: async () => {
    try {
      const startupDetails = await api.getWindowsStartupDetails();
      set({ startupDetails });
    } catch {
      /* ignore */
    }
  },

  toggleWindowsStartup: async (enabled) => {
    try {
      await api.setWindowsStartupEnabled(enabled);
      const startupDetails = await api.getWindowsStartupDetails();
      set({ startupDetails });
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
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
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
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
            ? report.alerts.length > 0
              ? `${report.alerts.length} suggestion(s) found.`
              : "Everything looks healthy."
            : report.alerts.length > 0
              ? `Có ${report.alerts.length} gợi ý mới.`
              : "Ổ đĩa của bạn đang rất ổn định."
        );
      }
    } catch (err) {
      set({ guardianEvaluating: false });
      if (!silent) get().pushToast("error", extractErrMessage(err));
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
          ? `Reconnected ${fixed} folder(s) cleanly.`
          : `Đã tự nối lại ${fixed} thư mục thành công.`
      );
      await Promise.all([get().refreshVault(), get().scanVolumeRelink()]);
    } catch (err) {
      get().pushToast("error", extractErrMessage(err));
    }
  },

  handleGuardianReportEvent: (report) => {
    set({
      guardianReport: report,
      volumeRelinkCandidates: report.volumeRelinkCandidates,
    });
  },
});
