import { motion } from "motion/react";
import { AlertOctagon, Play, RotateCcw, X } from "lucide-react";
import { baseName, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";

export function CrashRecoveryModal() {
  const isEn = useLanguage() === "en";
  const show = useAppStore((s) => s.showCrashModal);
  const setShow = useAppStore((s) => s.setShowCrashModal);
  const interrupted = useAppStore((s) => s.interruptedJobs);
  const recoverInterrupted = useAppStore((s) => s.recoverInterrupted);

  if (!show || interrupted.length === 0) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/60 p-4 backdrop-blur-sm">
      <motion.div
        initial={{ opacity: 0, scale: 0.96, y: 8 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={{ duration: 0.18 }}
        className="surface-card w-full max-w-xl rounded-2xl !border-amber-300/80 p-5 shadow-2xl dark:!border-amber-700/70"
      >
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-amber-500/15 text-amber-600 dark:text-amber-400">
              <AlertOctagon className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-slate-900 dark:text-white">
                {isEn
                  ? `${interrupted.length} Interrupted Job(s) Detected`
                  : `Phát hiện ${interrupted.length} tác vụ bị gián đoạn`}
              </h3>
              <p className="text-xs text-slate-500 dark:text-slate-400">
                {isEn
                  ? "SQLite WAL (FULL) protected your original data — safely resume or roll back below."
                  : "Nhật ký SQLite WAL (FULL) đã bảo vệ dữ liệu gốc — chọn Tiếp tục hoặc Hoàn tác an toàn."}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={() => setShow(false)}
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-4 max-h-72 space-y-3 overflow-y-auto pr-1">
          {interrupted.map((info) => (
            <div
              key={info.job.id}
              className="rounded-xl border border-slate-200/80 bg-slate-50/80 p-3.5 dark:border-slate-700/70 dark:bg-slate-900/60 space-y-2"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-sm font-bold text-slate-900 dark:text-white">
                  {baseName(info.job.sourcePath)}{" "}
                  <span className="font-normal text-slate-500 tabular-nums">
                    ({formatBytes(info.job.totalBytes)})
                  </span>
                </span>
                <span className="rounded-full bg-amber-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-amber-700 dark:text-amber-300">
                  {info.job.status} • {info.detectedFsState}
                </span>
              </div>
              <p className="text-xs leading-relaxed text-slate-600 dark:text-slate-300">
                {info.explanation}
              </p>
              <p className="truncate font-mono text-[11px] text-slate-400">
                {info.job.sourcePath} → {info.job.targetPath}
              </p>
              <div className="flex items-center justify-end gap-2 pt-1">
                <button
                  type="button"
                  onClick={() => void recoverInterrupted(info.job.id, "ROLLBACK")}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  {isEn ? "Roll Back to Source" : "Hoàn tác về gốc"}
                </button>
                <button
                  type="button"
                  onClick={() => void recoverInterrupted(info.job.id, "RESUME")}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-blue-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-blue-700"
                >
                  <Play className="h-3.5 w-3.5" />
                  {isEn ? "Resume Safely" : "Tiếp tục an toàn"}
                </button>
              </div>
            </div>
          ))}
        </div>
      </motion.div>
    </div>
  );
}
