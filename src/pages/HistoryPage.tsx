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
import { MascotEmptyState } from "../components/MascotHeroStage";
import { IosSegmentedControl } from "../components/ios/IosPrimitives";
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

function statusColor(status: JobStatus): string {
  switch (status) {
    case "COMPLETED":
      return "text-[var(--ok)]";
    case "SAFETY_HOLD":
      return "text-[var(--warn)]";
    case "REVERTED":
    case "CANCELLED":
      return "text-[var(--text-muted)]";
    case "FAILED_COPY":
    case "FAILED_VERIFY":
    case "BLOCKED":
      return "text-[var(--danger)]";
    default:
      return "text-[var(--accent)]";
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
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <IosSegmentedControl<FilterKey>
          value={filter}
          onChange={setFilter}
          options={[
            { id: "ALL", label: isEn ? "All" : "Tất cả" },
            { id: "COMPLETED", label: isEn ? "Completed" : "Hoàn tất" },
            { id: "REVERTED", label: isEn ? "Reverted" : "Hoàn tác" },
            { id: "ISSUES", label: isEn ? "Issues" : "Lỗi / Chặn" },
          ]}
        />

        <button
          type="button"
          onClick={() => void refreshJobs()}
          className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12.5px] font-medium"
        >
          <RefreshCw className="h-3.5 w-3.5" />
          {isEn ? "Refresh" : "Làm mới"}
        </button>
      </div>

      {sorted.length === 0 ? (
        <MascotEmptyState
          variant="mover"
          title={
            isEn
              ? "No audit log entries yet"
              : "Chưa có nhật ký giao dịch trong mục này"
          }
          description={
            isEn
              ? "Every folder move, BLAKE3 verification, and 1-tap restore is durably recorded in SQLite WAL for full transparency."
              : "Mọi thao tác sao chép, xác minh dấu vân tay BLAKE3 và hoàn tác đều được ghi bền vững trong cơ sở dữ liệu SQLite WAL."
          }
          highlights={
            isEn
              ? ["SQLite WAL crash-safe", "BLAKE3 audit hash", "Zero cloud telemetry"]
              : ["Chống mất điện SQLite WAL", "Lưu kiểm định BLAKE3", "100% cục bộ trên máy"]
          }
        />
      ) : (
        <div className="space-y-2.5">
          {sorted.map((job) => (
            <div
              key={job.id}
              className="surface-card space-y-2 rounded-[12px] p-4"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2.5">
                  {job.status === "COMPLETED" ? (
                    <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--ok)]" />
                  ) : job.status === "REVERTED" || job.status === "CANCELLED" ? (
                    <RotateCcw className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                  ) : job.status === "FAILED_COPY" ||
                    job.status === "FAILED_VERIFY" ||
                    job.status === "BLOCKED" ? (
                    <XCircle className="h-4 w-4 shrink-0 text-[var(--danger)]" />
                  ) : (
                    <Clock className="h-4 w-4 shrink-0 text-[var(--accent)]" />
                  )}

                  <span className="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                    {baseName(job.sourcePath)}
                  </span>

                  <span className="text-[11.5px] text-[var(--text-muted)]">
                    · {modeLabel(job.mode, lang)}
                  </span>

                  {job.verifyLevel === "BLAKE3" && (
                    <span className="inline-flex items-center gap-1 text-[11.5px] font-medium text-[var(--ok)]">
                      <ShieldCheck className="h-3 w-3" />
                      BLAKE3
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-3">
                  <span className="text-[12px] font-medium tabular-nums text-[var(--text-secondary)]">
                    {formatBytes(job.totalBytes)} ·{" "}
                    {job.totalFiles.toLocaleString()} {isEn ? "files" : "tệp"}
                  </span>
                  <span
                    className={cn(
                      "text-[12px] font-semibold",
                      statusColor(job.status)
                    )}
                  >
                    ● {jobStatusLabel(job.status, lang)}
                  </span>
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 text-[11.5px] text-[var(--text-muted)]">
                <div className="flex min-w-0 items-center gap-1.5 font-mono">
                  <span className="max-w-64 truncate">{job.sourcePath}</span>
                  <ArrowRight className="h-3 w-3 shrink-0 text-[var(--accent)]" />
                  <span className="max-w-64 truncate">{job.targetPath}</span>
                </div>
                <span className="shrink-0 tabular-nums">
                  {formatDateTimeVi(job.updatedAt, lang)}
                </span>
              </div>

              {job.errorMessage && (
                <p className="rounded-[8px] bg-[var(--danger-soft)] px-3 py-1.5 text-[12px] text-[var(--danger)]">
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
