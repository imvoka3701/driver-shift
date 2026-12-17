import { formatBytes } from "../../lib/format";
import { api } from "../../lib/tauri";
import type {
  AutoShutdownRequest,
  BoostApplyRequest,
  BoostMode,
  SurgicalRepairResult,
} from "../../types";
import {
  extractErrMessage,
  type AppSliceCreator,
  type BoostRepairSlice,
} from "./types";

let boostSeq = 0;
let ctxSeq = 0;
let repairSeq = 0;
let tweakSeq = 0;

export const createBoostRepairSlice: AppSliceCreator<BoostRepairSlice> = (
  set,
  get
) => ({
  boostMode: "GAME",
  boostPlan: null,
  boostLoading: false,
  boostBusy: false,
  activeBoostSession: null,

  autoShutdownStatus: null,
  autoShutdownBusy: false,

  shellContextMenus: [],
  shellContextLoading: false,
  shellContextBusyId: null,

  surgicalReport: null,
  surgicalToken: null,
  surgicalScanning: false,
  surgicalApplying: false,
  surgicalLastResult: null,
  regSnapshots: [],
  regRestoringId: null,

  safeTweaks: [],
  safeTweaksLoading: false,
  safeTweakBusyId: null,

  loadBoostPreview: async (mode?: BoostMode) => {
    const targetMode = mode ?? get().boostMode;
    const seq = ++boostSeq;
    set({ boostMode: targetMode, boostLoading: true });
    try {
      const plan = await api.previewBoostProfile(targetMode);
      if (seq !== boostSeq) return;
      set({
        boostPlan: plan,
        activeBoostSession: plan.activeSession,
      });
    } catch (err) {
      if (seq !== boostSeq) return;
      get().pushToast(
        "error",
        `Không thể quét tiến trình nền: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === boostSeq) set({ boostLoading: false });
    }
  },

  activateBoost: async (req: BoostApplyRequest) => {
    set({ boostBusy: true });
    try {
      const session = await api.applyBoostProfile(req);
      set({ activeBoostSession: session, boostMode: req.mode });
      const ramMsg =
        session.trimmedRamBytes > 0
          ? ` · giải phóng tạm ${formatBytes(session.trimmedRamBytes)} RAM`
          : "";
      get().pushToast(
        "success",
        `Đã bật chế độ tối ưu (${session.throttledProcesses.length} ứng dụng nền vào EcoQoS${ramMsg})`
      );
      await get().loadBoostPreview(req.mode);
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể bật Boost: ${extractErrMessage(err)}`
      );
    } finally {
      set({ boostBusy: false });
    }
  },

  deactivateBoost: async () => {
    const session = get().activeBoostSession;
    if (!session) return;
    set({ boostBusy: true });
    try {
      const rep = await api.restoreBoostSession(session.id);
      set({ activeBoostSession: null });
      get().pushToast(
        "success",
        `Đã khôi phục nguyên bản (${rep.restoredProcessCount} ứng dụng & gói nguồn Windows).`
      );
      await get().loadBoostPreview(get().boostMode);
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể khôi phục Boost: ${extractErrMessage(err)}`
      );
    } finally {
      set({ boostBusy: false });
    }
  },

  loadAutoShutdownStatus: async () => {
    try {
      const st = await api.getAutoShutdownStatus();
      set({ autoShutdownStatus: st });
    } catch {
      // ignore silent poll
    }
  },

  armAutoShutdown: async (req: AutoShutdownRequest) => {
    set({ autoShutdownBusy: true });
    try {
      const st = await api.scheduleAutoShutdown(req);
      set({ autoShutdownStatus: st });
      get().pushToast("info", "Đã bật hẹn giờ nguồn máy — bạn có thể hủy bất kỳ lúc nào.");
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể đặt hẹn giờ: ${extractErrMessage(err)}`
      );
    } finally {
      set({ autoShutdownBusy: false });
    }
  },

  disarmAutoShutdown: async () => {
    set({ autoShutdownBusy: true });
    try {
      await api.cancelAutoShutdown();
      const st = await api.getAutoShutdownStatus();
      set({ autoShutdownStatus: st });
      get().pushToast("success", "Đã hủy hẹn giờ tắt/ngủ máy an toàn.");
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể hủy hẹn giờ: ${extractErrMessage(err)}`
      );
    } finally {
      set({ autoShutdownBusy: false });
    }
  },

  loadShellContextMenus: async () => {
    const seq = ++ctxSeq;
    set({ shellContextLoading: true });
    try {
      const entries = await api.listShellContextMenuEntries();
      if (seq !== ctxSeq) return;
      set({ shellContextMenus: entries });
    } catch (err) {
      if (seq !== ctxSeq) return;
      get().pushToast(
        "error",
        `Không đọc được menu chuột phải: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === ctxSeq) set({ shellContextLoading: false });
    }
  },

  toggleShellContextMenu: async (entryId: string, enabled: boolean) => {
    set({ shellContextBusyId: entryId });
    try {
      await api.setShellContextMenuEnabled(entryId, enabled);
      await get().loadShellContextMenus();
    } catch (err) {
      get().pushToast(
        "error",
        `Không thay đổi được menu chuột phải: ${extractErrMessage(err)}`
      );
    } finally {
      set({ shellContextBusyId: null });
    }
  },

  runSurgicalRepairScan: async () => {
    const seq = ++repairSeq;
    set({ surgicalScanning: true, surgicalToken: null });
    try {
      const [signed, snaps] = await Promise.all([
        api.scanSurgicalRepairs(),
        api.listRegistryUndoSnapshots(),
      ]);
      if (seq !== repairSeq) return;
      set({
        surgicalReport: signed.report,
        surgicalToken: signed.actionToken,
        regSnapshots: snaps,
      });
    } catch (err) {
      if (seq !== repairSeq) return;
      get().pushToast(
        "error",
        `Quét lỗi nhẹ thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === repairSeq) set({ surgicalScanning: false });
    }
  },

  applySelectedSurgicalRepairs: async (
    selectedIds: string[]
  ): Promise<SurgicalRepairResult | null> => {
    const token = get().surgicalToken;
    if (!token || selectedIds.length === 0) {
      get().pushToast("warning", "Hãy quét lại trước khi áp dụng sửa lỗi.");
      return null;
    }
    set({ surgicalApplying: true, surgicalToken: null });
    try {
      const res = await api.applySurgicalRepairs(selectedIds, token);
      set({ surgicalLastResult: res });
      get().pushToast(
        "success",
        `Đã xử lý ${res.repairedShortcuts} lối tắt & ${res.repairedRegistryKeys} khóa Registry (đã tự sao lưu .reg).`
      );
      await get().runSurgicalRepairScan();
      return res;
    } catch (err) {
      get().pushToast(
        "error",
        `Không thể sửa lỗi: ${extractErrMessage(err)}`
      );
      return null;
    } finally {
      set({ surgicalApplying: false });
    }
  },

  restoreRegBackupSnapshot: async (snapshotId: string) => {
    set({ regRestoringId: snapshotId });
    try {
      const restored = await api.restoreRegistrySnapshot(snapshotId);
      get().pushToast(
        "success",
        `Đã hoàn tác ${restored} khóa Registry từ bản sao lưu .reg.`
      );
      await get().runSurgicalRepairScan();
    } catch (err) {
      get().pushToast(
        "error",
        `Hoàn tác Registry thất bại: ${extractErrMessage(err)}`
      );
    } finally {
      set({ regRestoringId: null });
    }
  },

  loadSafeSystemTweaks: async () => {
    const seq = ++tweakSeq;
    set({ safeTweaksLoading: true });
    try {
      const list = await api.readSafeSystemTweaks();
      if (seq !== tweakSeq) return;
      set({ safeTweaks: list });
    } catch (err) {
      if (seq !== tweakSeq) return;
      get().pushToast(
        "error",
        `Không đọc được tùy chỉnh Windows: ${extractErrMessage(err)}`
      );
    } finally {
      if (seq === tweakSeq) set({ safeTweaksLoading: false });
    }
  },

  toggleSafeSystemTweak: async (tweakId: string, enabled: boolean) => {
    set({ safeTweakBusyId: tweakId });
    try {
      const updated = await api.applySafeSystemTweak(tweakId, enabled);
      set({ safeTweaks: updated });
    } catch (err) {
      get().pushToast(
        "error",
        `Không áp dụng được tùy chỉnh: ${extractErrMessage(err)}`
      );
    } finally {
      set({ safeTweakBusyId: null });
    }
  },
});
