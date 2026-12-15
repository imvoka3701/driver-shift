import { useEffect, useMemo, useState } from "react";
import {
  ArrowRight,
  CheckCircle2,
  Clock,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  XCircle,
} from "lucide-react";
import {
  baseName,
  cn,
  formatBytes,
  formatDateTimeVi,
  jobStatusLabel,
  modeLabel,
} from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";
import type { JobStatus } from "../types";

type FilterKey = "ALL" | "COMPLETED" | "REVERTED" | "ISSUES";

function statusTone(status: JobStatus): string {
  switch (status) {
    case "COMPLETED":
      return "bg-emerald-500/12 text-emerald-700 dark:text-emerald-300";
    case "SAFETY_HOLD":
      return "bg-amber-500/15 text-amber-700 dark:text-amber-300";
    case "REVERTED":
    case "CANCELLED":
      return "bg-slate-200/80 text-slate-700 dark:bg-slate-800 dark:text-slate-300";
    case "FAILED_COPY":
    case "FAILED_VERIFY":
    case "BLOCKED":
      return "bg-rose-500/15 text-rose-700 dark:text-rose-300";
    default:
      return "bg-blue-500/12 text-blue-700 dark:text-blue-300";
  }
}

export function HistoryPage() {
  const lang = useLanguage();
  const isEn = lang === "en";
  const jobs = useAppStore((s) => s.jobs);
  const refreshJobs = useAppStore((s) => s.refreshJobs);
  const [filter, setFilter] = useState<FilterKey>("ALL");

  useEffect(() => {
    void refreshJobs();
  }, [refreshJobs]);

  const sorted = useMemo(() => {
    const rev = [...jobs].reverse();
    return rev.filter((j) => {
      if (filter === "ALL") return true;
      if (filter === "COMPLETED")
        return j.status === "COMPLETED" || j.status === "SAFETY_HOLD";
      if (filter === "REVERTED")
        return j.status === "REVERTED" || j.status === "CANCELLED";
      return (
        j.status === "FAILED_COPY" ||
        j.status === "FAILED_VERIFY" ||
        j.status === "BLOCKED"
      );
    });
  }, [jobs, filter]);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="text-xl font-bold tracking-tight text-slate-900 dark:text-white">
            {isEn ? "History & Transaction Audit Log" : "Lịch sử & Nhật ký giao dịch"}
          </h2>
          <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
            {isEn
              ? "Every copy, BLAKE3 verification, and restore is durably logged in SQLite WAL."
              : "Mọi thao tác sao chép, xác minh BLAKE3 và hoàn tác đều được ghi kiểm toán bền vững trong SQLite WAL."}
          </p>
        </div>

        <button
          type="button"
          onClick={() => void refreshJobs()}
          className="surface-card inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-slate-800 transition"
        >
          <RefreshCw className="h-3.5 w-3.5" />
          {isEn ? "Refresh" : "Làm mới"}
        </button>
      </div>

      {/* Filter pills */}
      <div className="inline-flex items-center gap-1 rounded-xl bg-slate-200/70 p-1 dark:bg-slate-900/80">
        {(
          [
            { key: "ALL", label: isEn ? "All" : "Tất cả" },
            { key: "COMPLETED", label: isEn ? "Completed" : "Hoàn tất" },
            { key: "REVERTED", label: isEn ? "Reverted / Cancelled" : "Hoàn tác / Hủy" },
            { key: "ISSUES", label: isEn ? "Blocked / Failed" : "Bị chặn / Lỗi" },
          ] as const
        ).map((tab) => (
          <button
            key={tab.key}
            type="button"
            onClick={() => setFilter(tab.key)}
            className={cn(
              "rounded-lg px-3 py-1.5 text-xs font-semibold transition",
              filter === tab.key
                ? "bg-white text-blue-700 shadow-xs dark:bg-[#1e2636] dark:text-blue-300"
                : "text-slate-600 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-200"
            )}
          >
            {tab.label}
          </button>
        ))}
      </div>

      {sorted.length === 0 ? (
        <div className="surface-card rounded-2xl px-6 py-14 text-center space-y-1.5">
          <p className="text-sm font-semibold text-slate-700 dark:text-slate-200">
            {isEn ? "No transactions in this filter" : "Chưa có giao dịch nào trong mục này"}
          </p>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            {isEn
              ? "Detailed audit entries appear automatically once you relocate or restore folders."
              : "Nhật ký chi tiết sẽ tự động xuất hiện sau khi bạn thực hiện di chuyển hoặc hoàn tác."}
          </p>
        </div>
      ) : (
        <div className="space-y-2.5">
          {sorted.map((job) => (
            <div
              key={job.id}
              className="surface-card rounded-2xl p-4 space-y-2.5"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2.5 min-w-0">
                  {job.status === "COMPLETED" ? (
                    <CheckCircle2 className="h-4.5 w-4.5 shrink-0 text-emerald-500" />
                  ) : job.status === "REVERTED" || job.status === "CANCELLED" ? (
                    <RotateCcw className="h-4.5 w-4.5 shrink-0 text-slate-400" />
                  ) : job.status === "FAILED_COPY" ||
                    job.status === "FAILED_VERIFY" ||
                    job.status === "BLOCKED" ? (
                    <XCircle className="h-4.5 w-4.5 shrink-0 text-rose-500" />
                  ) : (
                    <Clock className="h-4.5 w-4.5 shrink-0 text-blue-500" />
                  )}

                  <span className="truncate text-sm font-bold text-slate-900 dark:text-white">
                    {baseName(job.sourcePath)}
                  </span>

                  <span className="rounded-md bg-slate-100 px-2 py-0.5 text-[10px] font-semibold text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                    {modeLabel(job.mode, lang)}
                  </span>

                  {job.verifyLevel === "BLAKE3" && (
                    <span className="inline-flex items-center gap-1 rounded-md bg-emerald-500/10 px-2 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-400">
                      <ShieldCheck className="h-3 w-3" />
                      BLAKE3
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-2.5">
                  <span className="text-xs font-semibold tabular-nums text-slate-700 dark:text-slate-200">
                    {formatBytes(job.totalBytes)} •{" "}
                    {job.totalFiles.toLocaleString()} {isEn ? "files" : "tệp"}
                  </span>
                  <span
                    className={cn(
                      "rounded-full px-2.5 py-0.5 text-[11px] font-semibold",
                      statusTone(job.status)
                    )}
                  >
                    {jobStatusLabel(job.status, lang)}
                  </span>
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-500 dark:text-slate-400">
                <div className="flex items-center gap-1.5 min-w-0 font-mono">
                  <span className="truncate max-w-64">{job.sourcePath}</span>
                  <ArrowRight className="h-3 w-3 shrink-0 text-blue-500" />
                  <span className="truncate max-w-64">{job.targetPath}</span>
                </div>
                <span className="shrink-0 tabular-nums">
                  {formatDateTimeVi(job.updatedAt, lang)}
                </span>
              </div>

              {job.errorMessage && (
                <p className="rounded-xl bg-rose-500/10 px-3 py-1.5 text-xs text-rose-700 dark:text-rose-300">
                  {job.errorMessage}
                </p>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
