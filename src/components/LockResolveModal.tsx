import { useState } from "react";
import { motion } from "motion/react";
import { AlertTriangle, Lock, RefreshCw, ShieldAlert, X } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { api } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { CloseResult } from "../types";

export function LockResolveModal() {
  const isEn = useLanguage() === "en";
  const lockModal = useAppStore((s) => s.lockModal);
  const openLockModal = useAppStore((s) => s.openLockModal);
  const handleDropLocksUpdated = useAppStore((s) => s.handleDropLocksUpdated);
  const pushToast = useAppStore((s) => s.pushToast);
  const resumeActiveJob = useAppStore((s) => s.resumeActiveJob);

  const [busy, setBusy] = useState(false);
  const [results, setResults] = useState<Record<number, CloseResult>>({});

  if (!lockModal) return null;

  const refreshLocks = async () => {
    setBusy(true);
    try {
      const fresh = await api.checkLocks(lockModal.sourcePath);
      handleDropLocksUpdated(lockModal.sourcePath, fresh);
      if (fresh.length === 0) {
        pushToast(
          "success",
          isEn
            ? "No processes are locking this folder anymore!"
            : "Không còn tiến trình nào giữ khóa thư mục này!"
        );
        const jobId = lockModal.jobId;
        openLockModal(null);
        if (jobId) {
          await resumeActiveJob();
        }
      } else {
        openLockModal({ ...lockModal, processes: fresh });
      }
    } finally {
      setBusy(false);
    }
  };

  const handleClose = async (pids: number[], force: boolean) => {
    setBusy(true);
    try {
      const res = await api.closeLockingApps(pids, force);
      const next: Record<number, CloseResult> = { ...results };
      for (const r of res) next[r.pid] = r;
      setResults(next);
      await refreshLocks();
    } catch (err) {
      pushToast(
        "error",
        isEn
          ? `Unable to close process: ${String(err)}`
          : `Không thể đóng tiến trình: ${String(err)}`
      );
    } finally {
      setBusy(false);
    }
  };

  const stillRunningPids = lockModal.processes
    .filter((p) => results[p.pid]?.outcome === "STILL_RUNNING")
    .map((p) => p.pid);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/55 p-4 backdrop-blur-sm">
      <motion.div
        initial={{ opacity: 0, scale: 0.96, y: 8 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={{ duration: 0.18 }}
        className="surface-card w-full max-w-lg rounded-2xl p-5 shadow-2xl"
      >
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-amber-500/15 text-amber-600 dark:text-amber-400">
              <Lock className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-slate-900 dark:text-white">
                {isEn
                  ? "Processes Locking This Folder"
                  : "Tiến trình đang giữ khóa thư mục"}
              </h3>
              <p className="truncate max-w-sm font-mono text-[11px] text-slate-500 dark:text-slate-400">
                {lockModal.sourcePath}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={() => openLockModal(null)}
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-4 max-h-60 space-y-2 overflow-y-auto pr-1">
          {lockModal.processes.map((proc) => {
            const r = results[proc.pid];
            return (
              <div
                key={proc.pid}
                className="rounded-xl border border-slate-200/80 bg-slate-50/80 p-3 dark:border-slate-700/70 dark:bg-slate-900/60"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <p className="truncate text-sm font-semibold text-slate-900 dark:text-white">
                      {proc.name}{" "}
                      <span className="font-mono text-xs font-normal text-slate-400">
                        PID {proc.pid}
                      </span>
                    </p>
                    {proc.executablePath && (
                      <p className="truncate font-mono text-[11px] text-slate-500">
                        {proc.executablePath}
                      </p>
                    )}
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleClose([proc.pid], false)}
                      className="rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-xs font-semibold text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
                    >
                      {isEn ? "Close" : "Đóng mềm"}
                    </button>
                    {r?.outcome === "STILL_RUNNING" && (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void handleClose([proc.pid], true)}
                        className="rounded-lg bg-rose-600 px-2.5 py-1 text-xs font-semibold text-white hover:bg-rose-700"
                      >
                        {isEn ? "Force Close" : "Đóng cưỡng bức"}
                      </button>
                    )}
                  </div>
                </div>
                {r && (
                  <p className="mt-1.5 flex items-center gap-1.5 text-[11px] text-amber-700 dark:text-amber-300">
                    <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                    {r.message}
                  </p>
                )}
              </div>
            );
          })}
        </div>

        <div className="mt-5 flex flex-wrap items-center justify-between gap-2 border-t border-slate-200/80 pt-3.5 dark:border-slate-700/70">
          <button
            type="button"
            disabled={busy}
            onClick={() => void refreshLocks()}
            className="inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} />
            {isEn ? "Recheck" : "Kiểm tra lại"}
          </button>

          <div className="flex items-center gap-2">
            {stillRunningPids.length > 0 && (
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleClose(stillRunningPids, true)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-rose-700"
              >
                <ShieldAlert className="h-3.5 w-3.5" />
                {isEn ? "Force Close All" : "Đóng cưỡng bức tất cả"}
              </button>
            )}
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void handleClose(
                  lockModal.processes.map((p) => p.pid),
                  false
                )
              }
              className="rounded-xl bg-blue-600 px-4 py-2 text-xs font-semibold text-white shadow-sm shadow-blue-600/25 hover:bg-blue-700 disabled:opacity-50"
            >
              {isEn ? "Close Gracefully & Continue" : "Đóng an toàn & Tiếp tục"}
            </button>
          </div>
        </div>
      </motion.div>
    </div>
  );
}
