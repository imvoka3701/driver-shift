import { AnimatePresence, motion } from "motion/react";
import {
  Check,
  CheckCircle2,
  ChevronDown,
  Pause,
  Play,
  ShieldCheck,
  XCircle,
} from "lucide-react";
import { cn, formatBytes, formatEta, formatSpeed } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";
import type { JobStatus } from "../types";

function stageToStepIndex(stage: JobStatus | null): number {
  switch (stage) {
    case "QUEUED":
    case "PREFLIGHT":
    case "COPYING":
    case "PAUSED":
    case "BLOCKED":
      return 0;
    case "VERIFYING":
      return 1;
    case "SWAPPING":
    case "ROLLING_BACK":
    case "CLEANING":
      return 2;
    case "COMPLETED":
    case "SAFETY_HOLD":
      return 3;
    default:
      return 0;
  }
}

export function ProgressDrawer() {
  const lang = useLanguage();
  const isEn = lang === "en";
  const visible = useAppStore((s) => s.drawerVisible);
  const setVisible = useAppStore((s) => s.setDrawerVisible);
  const isRunning = useAppStore((s) => s.isQueueRunning);
  const stage = useAppStore((s) => s.activeStage);
  const message = useAppStore((s) => s.activeStageMessage);
  const progress = useAppStore((s) => s.activeProgress);
  const pauseActiveJob = useAppStore((s) => s.pauseActiveJob);
  const resumeActiveJob = useAppStore((s) => s.resumeActiveJob);
  const cancelActiveJob = useAppStore((s) => s.cancelActiveJob);

  const steps = isEn
    ? [
        { key: "copy", label: "Copying" },
        { key: "verify", label: "BLAKE3 Verify" },
        { key: "swap", label: "Link Swap" },
        { key: "done", label: "Done" },
      ]
    : [
        { key: "copy", label: "Sao chép" },
        { key: "verify", label: "Xác minh BLAKE3" },
        { key: "swap", label: "Hoán đổi liên kết" },
        { key: "done", label: "Hoàn tất" },
      ];

  const activeIdx = stageToStepIndex(stage);
  const isFinished =
    stage === "COMPLETED" ||
    stage === "SAFETY_HOLD" ||
    stage === "CANCELLED" ||
    stage === "REVERTED" ||
    stage === "FAILED_COPY" ||
    stage === "FAILED_VERIFY";
  const isError = stage === "FAILED_COPY" || stage === "FAILED_VERIFY";
  const isSuccess = stage === "COMPLETED" || stage === "SAFETY_HOLD";
  const isPaused = stage === "PAUSED";

  const totalBytes = progress?.totalBytes ?? 0;
  const activeBytes =
    stage === "VERIFYING"
      ? progress?.verifiedBytes ?? 0
      : progress?.copiedBytes ?? 0;
  const pct = isSuccess
    ? 100
    : totalBytes > 0
      ? Math.min(100, Math.round((activeBytes / totalBytes) * 100))
      : 0;

  return (
    <AnimatePresence>
      {visible && stage && (
        <motion.div
          initial={{ opacity: 0, y: 36 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 36 }}
          transition={{ type: "spring", stiffness: 320, damping: 30 }}
          className="fixed bottom-4 left-4 right-4 md:left-[252px] md:right-6 z-40"
        >
          <div className="mx-auto max-w-5xl rounded-2xl border border-slate-200/90 bg-white/95 p-4 shadow-2xl shadow-slate-900/15 backdrop-blur-xl dark:border-slate-700/80 dark:bg-[#131823]/95 dark:shadow-black/60 space-y-3.5">
            {/* Top Header */}
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-3 min-w-0">
                <div
                  className={cn(
                    "flex h-9 w-9 shrink-0 items-center justify-center rounded-xl",
                    isError
                      ? "bg-rose-500/15 text-rose-600 dark:text-rose-400"
                      : isSuccess
                        ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                        : "bg-blue-500/15 text-blue-600 dark:text-blue-400"
                  )}
                >
                  {isError ? (
                    <XCircle className="h-5 w-5" />
                  ) : isSuccess ? (
                    <CheckCircle2 className="h-5 w-5" />
                  ) : (
                    <ShieldCheck className="h-5 w-5 animate-pulse" />
                  )}
                </div>

                <div className="min-w-0">
                  <p className="truncate text-sm font-semibold text-slate-900 dark:text-white">
                    {message ||
                      (isEn
                        ? "Executing atomic relocation..."
                        : "Đang thực thi giao dịch nguyên tử...")}
                  </p>
                  {progress?.currentFile && !isFinished && (
                    <p className="truncate max-w-lg font-mono text-[11px] text-slate-500 dark:text-slate-400">
                      {progress.currentFile}
                    </p>
                  )}
                </div>
              </div>

              <div className="flex items-center gap-2">
                {!isFinished && !isPaused && isRunning && (
                  <button
                    type="button"
                    onClick={() => void pauseActiveJob()}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-semibold text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 transition"
                  >
                    <Pause className="h-3.5 w-3.5" />
                    {isEn ? "Pause" : "Tạm dừng"}
                  </button>
                )}
                {isPaused && (
                  <button
                    type="button"
                    onClick={() => void resumeActiveJob()}
                    className="inline-flex items-center gap-1.5 rounded-xl bg-blue-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-blue-700 transition"
                  >
                    <Play className="h-3.5 w-3.5" />
                    {isEn ? "Resume" : "Tiếp tục"}
                  </button>
                )}
                {!isFinished && (
                  <button
                    type="button"
                    onClick={() => void cancelActiveJob(true)}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-rose-200 bg-rose-50/70 px-3 py-1.5 text-xs font-semibold text-rose-600 hover:bg-rose-100 dark:border-rose-800/70 dark:bg-rose-950/40 dark:text-rose-400 transition"
                  >
                    {isEn ? "Safe Cancel" : "Hủy an toàn"}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setVisible(false)}
                  className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200 transition"
                  title={isEn ? "Collapse" : "Thu gọn"}
                >
                  <ChevronDown className="h-4 w-4" />
                </button>
              </div>
            </div>

            {/* 4-Step Pipeline */}
            <div className="grid grid-cols-4 gap-2">
              {steps.map((step, i) => {
                const done = i < activeIdx || isSuccess;
                const current = i === activeIdx && !done;
                return (
                  <div
                    key={step.key}
                    className={cn(
                      "flex items-center gap-2 rounded-xl border px-3 py-1.5 text-xs font-semibold transition-colors",
                      done
                        ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                        : current
                          ? "border-blue-500/45 bg-blue-500/10 text-blue-700 dark:text-blue-300"
                          : "border-slate-200/80 bg-slate-50/70 text-slate-400 dark:border-slate-800 dark:bg-slate-900/50"
                    )}
                  >
                    <span
                      className={cn(
                        "flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-full text-[10px] font-bold",
                        done
                          ? "bg-emerald-500 text-white"
                          : current
                            ? "bg-blue-600 text-white"
                            : "bg-slate-200 text-slate-500 dark:bg-slate-800"
                      )}
                    >
                      {done ? <Check className="h-3 w-3 stroke-[3]" /> : i + 1}
                    </span>
                    <span className="truncate">{step.label}</span>
                  </div>
                );
              })}
            </div>

            {/* Shimmer Progress Bar + Tabular Telemetry */}
            <div className="space-y-1.5">
              <div className="relative h-2 w-full overflow-hidden rounded-full bg-slate-200/85 dark:bg-slate-800">
                <div
                  className={cn(
                    "relative h-full overflow-hidden rounded-full transition-all duration-200",
                    isError
                      ? "bg-rose-500"
                      : isSuccess
                        ? "bg-emerald-500"
                        : "bg-gradient-to-r from-blue-600 to-cyan-500"
                  )}
                  style={{ width: `${pct}%` }}
                >
                  {!isFinished && !isPaused && pct > 0 && (
                    <div className="animate-shimmer absolute inset-0 w-1/2 bg-gradient-to-r from-transparent via-white/35 to-transparent" />
                  )}
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] tabular-nums text-slate-500 dark:text-slate-400">
                <span className="font-medium">
                  <strong className="text-slate-800 dark:text-slate-200">
                    {formatBytes(activeBytes)}
                  </strong>{" "}
                  / {formatBytes(totalBytes)} ({pct}%)
                  {progress
                    ? ` • ${(stage === "VERIFYING"
                        ? progress.verifiedFiles
                        : progress.copiedFiles
                      ).toLocaleString()} / ${progress.totalFiles.toLocaleString()} ${isEn ? "files" : "tệp"}`
                    : ""}
                </span>
                {progress && !isFinished && (
                  <div className="flex items-center gap-3 font-semibold text-slate-700 dark:text-slate-300">
                    <span>{formatSpeed(progress.speedBytesPerSec)}</span>
                    <span className="text-slate-400">•</span>
                    <span>
                      {isEn ? "ETA" : "Còn"} {formatEta(progress.etaSeconds, lang)}
                    </span>
                  </div>
                )}
              </div>
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
