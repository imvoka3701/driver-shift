import { api } from "../../lib/tauri";
import {
  extractErrMessage,
  type AppSliceCreator,
  type AutopilotSlice,
} from "./types";

let autopilotSolveSeq = 0;

export const createAutopilotSlice: AppSliceCreator<AutopilotSlice> = (
  set,
  get
) => ({
  autopilotGoalGb: 25,
  autopilotSourceDrive: "",
  autopilotStrategy: "BALANCED",
  autopilotIncludeDedup: false,
  autopilotPermanentDeleteJunk: false,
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

  setAutopilotGoalGb: (autopilotGoalGb) => set({ autopilotGoalGb }),
  setAutopilotSourceDrive: (autopilotSourceDrive) =>
    set({ autopilotSourceDrive }),
  setAutopilotStrategy: (autopilotStrategy) => set({ autopilotStrategy }),
  setAutopilotIncludeDedup: (autopilotIncludeDedup) =>
    set({ autopilotIncludeDedup }),
  setAutopilotPermanentDeleteJunk: (autopilotPermanentDeleteJunk) =>
    set({ autopilotPermanentDeleteJunk }),

  togglePlanStepSelection: (stepId) =>
    set((s) => {
      const exists = s.autopilotSelectedStepIds.includes(stepId);
      const next = exists
        ? s.autopilotSelectedStepIds.filter((id) => id !== stepId)
        : [...s.autopilotSelectedStepIds, stepId];
      return { autopilotSelectedStepIds: next };
    }),

  solveAutopilotPlan: async (overrides) => {
    const reqSeq = ++autopilotSolveSeq;
    // Self-heal if store was recreated (e.g., dev HMR) before bootstrap hydrated drives & targetRoot
    if (!get().bootstrap || get().drives.length === 0) {
      await get().bootstrapApp();
      if (reqSeq !== autopilotSolveSeq) return;
    }
    const state = get();
    const targetGb = overrides?.targetGb ?? state.autopilotGoalGb;
    const strategy = overrides?.strategy ?? state.autopilotStrategy;
    const sysDrive =
      state.drives.find((d) => d.isSystemDrive)?.letter ?? "C";
    const rawDrive =
      overrides?.sourceDrive ?? (state.autopilotSourceDrive || `${sysDrive}:`);
    const normalizedLetter =
      rawDrive.trim().replace(/[^a-zA-Z]/g, "").slice(0, 1).toUpperCase() ||
      sysDrive;
    const sourceDrive = `${normalizedLetter}:`;
    const includeDedupRoot = state.autopilotIncludeDedup
      ? (state.bootstrap?.userProfilePath ?? null)
      : null;

    set((s) => ({
      autopilotGoalGb: targetGb,
      autopilotSourceDrive: sourceDrive,
      autopilotStrategy: strategy,
      autopilotSolving: true,
      autopilotLastReport: overrides?.preserveLastReport
        ? s.autopilotLastReport
        : null,
    }));
    try {
      const signed = await api.solveStorageGoal({
        sourceDrive,
        targetVaultRoot: state.targetRoot,
        targetFreeBytes: Math.round(targetGb * 1024 * 1024 * 1024),
        strategy,
        includeDedupRoot,
        excludeTerms: overrides?.excludeTerms ?? [],
      });
      if (reqSeq !== autopilotSolveSeq) return;
      set({
        autopilotPlan: signed.plan,
        autopilotToken: signed.executionToken,
        autopilotSelectedStepIds: signed.plan.steps
          .filter((s) => s.selected)
          .map((s) => s.id),
        autopilotSolving: false,
      });
    } catch (err) {
      if (reqSeq !== autopilotSolveSeq) return;
      set({ autopilotSolving: false });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Goal Solver failed: ${extractErrMessage(err)}`
          : `Không thể lập kế hoạch: ${extractErrMessage(err)}`
      );
    }
  },

  executeCurrentAutopilotPlan: async (options) => {
    const state = get();
    const plan = state.autopilotPlan;
    const token = state.autopilotToken;
    const targetStepIds =
      options?.stepIdsOverride ?? state.autopilotSelectedStepIds;
    const permanentDeleteJunk =
      options?.permanentDeleteJunk ?? state.autopilotPermanentDeleteJunk;
    if (!plan || !token || targetStepIds.length === 0) return;
    set({
      autopilotExecuting: true,
      autopilotPaused: false,
      autopilotProgress: null,
    });
    try {
      const report = await api.executeAutopilotPlan(
        plan,
        targetStepIds,
        token,
        permanentDeleteJunk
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
            ? "Cancelled safely — untouched data remains intact."
            : "Đã dừng an toàn — dữ liệu còn lại hoàn toàn nguyên vẹn."
        );
      } else {
        const gb = (report.totalReclaimedBytes / 1024 ** 3).toFixed(2);
        get().pushToast(
          report.failedCount === 0 ? "success" : "warning",
          isEn
            ? `Done! Freed ${gb} GB across ${report.succeededCount} step(s).`
            : `Hoàn tất! Đã giải phóng ${gb} GB qua ${report.succeededCount} mục.`
        );
      }
      await Promise.all([
        get().refreshDrives(),
        get().refreshVault(),
        get().refreshJobs(),
        get().loadPlanSessions(),
      ]);
      await get().solveAutopilotPlan({ preserveLastReport: true });
    } catch (err) {
      set({
        autopilotExecuting: false,
        autopilotPaused: false,
        autopilotProgress: null,
      });
      const isEn = get().bootstrap?.settings.language === "en";
      get().pushToast(
        "error",
        isEn
          ? `Execution failed: ${extractErrMessage(err)}`
          : `Lỗi thực thi: ${extractErrMessage(err)}`
      );
    }
  },

  pauseAutopilotPlan: async () => {
    await api.pauseAutopilotPlan();
    set({ autopilotPaused: true });
    const isEn = get().bootstrap?.settings.language === "en";
    get().pushToast(
      "info",
      isEn ? "Pausing safely..." : "Đang tạm dừng an toàn..."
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
        ? "Cancelling safely — original files untouched."
        : "Đang hủy an toàn — giữ nguyên bản gốc."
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
          ? `Restored ${report.restoredCount} item(s) back to C:.`
          : `Đã hoàn tác ${report.restoredCount} mục nguyên vẹn về ổ C:.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().refreshVault(),
        get().refreshJobs(),
        get().loadPlanSessions(),
      ]);
      await get().solveAutopilotPlan({ preserveLastReport: true });
    } catch (err) {
      set({ autopilotRollingBack: false });
      get().pushToast(
        "error",
        isEn
          ? `Rollback failed: ${extractErrMessage(err)}`
          : `Hoàn tác thất bại: ${extractErrMessage(err)}`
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
        ? `${processes.length} app(s) are using this folder. Close them to continue.`
        : `Có ${processes.length} ứng dụng đang mở thư mục này. Hãy đóng để tiếp tục.`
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
});
