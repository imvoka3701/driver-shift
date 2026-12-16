import { useEffect, useMemo } from "react";
import {
  AlertTriangle,
  Archive,
  ArrowRight,
  CheckCircle2,
  Cpu,
  FolderOpen,
  FolderX,
  HardDrive,
  Layers,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  Square,
  Trash2,
} from "lucide-react";
import { cn, formatBytes, formatEta, formatSpeed } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { AutopilotPlanStep, SolveStrategy } from "../types";

const GOAL_PRESETS_GB = [15, 25, 40, 60, 0];

function stepKindLabel(step: AutopilotPlanStep, isEn: boolean) {
  switch (step.kind.type) {
    case "CLEAN_SAFE_CACHE":
      return {
        label: isEn ? "RECYCLE CACHE" : "DỌN CACHE",
        icon: Trash2,
        tone: "ok" as const,
      };
    case "HARDLINK_DUPLICATES":
      return {
        label: "NTFS HARDLINK",
        icon: Layers,
        tone: "ok" as const,
      };
    case "RELOCATE_FOLDER":
      return {
        label:
          step.kind.mode === "KNOWN_FOLDER"
            ? "KNOWN FOLDER"
            : "NTFS JUNCTION",
        icon: FolderOpen,
        tone: step.requiresAppClose ? ("warn" as const) : ("neutral" as const),
      };
    case "CLEAN_LEFTOVER_FOLDER":
      return {
        label: isEn ? "APP LEFTOVER" : "TÀN DƯ APP",
        icon: FolderX,
        tone: "ok" as const,
      };
    case "COMPRESS_FOLDER_LZX":
      return {
        label: `NTFS ${step.kind.algorithm}`,
        icon: Archive,
        tone: "ok" as const,
      };
  }
}

export function AutopilotPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const drives = useAppStore((s) => s.drives);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const setTargetRoot = useAppStore((s) => s.setTargetRoot);
  const goalGb = useAppStore((s) => s.autopilotGoalGb);
  const setGoalGb = useAppStore((s) => s.setAutopilotGoalGb);
  const strategy = useAppStore((s) => s.autopilotStrategy);
  const setStrategy = useAppStore((s) => s.setAutopilotStrategy);
  const includeDedup = useAppStore((s) => s.autopilotIncludeDedup);
  const setIncludeDedup = useAppStore((s) => s.setAutopilotIncludeDedup);
  const plan = useAppStore((s) => s.autopilotPlan);
  const selectedIds = useAppStore((s) => s.autopilotSelectedStepIds);
  const solving = useAppStore((s) => s.autopilotSolving);
  const executing = useAppStore((s) => s.autopilotExecuting);
  const paused = useAppStore((s) => s.autopilotPaused);
  const rollingBack = useAppStore((s) => s.autopilotRollingBack);
  const progress = useAppStore((s) => s.autopilotProgress);
  const lastReport = useAppStore((s) => s.autopilotLastReport);
  const toggleStep = useAppStore((s) => s.togglePlanStepSelection);
  const solvePlan = useAppStore((s) => s.solveAutopilotPlan);
  const executePlan = useAppStore((s) => s.executeCurrentAutopilotPlan);
  const pausePlan = useAppStore((s) => s.pauseAutopilotPlan);
  const resumePlan = useAppStore((s) => s.resumeAutopilotPlan);
  const cancelPlan = useAppStore((s) => s.cancelAutopilotPlan);
  const rollbackSession = useAppStore((s) => s.rollbackAutopilotSession);
  const setActiveTab = useAppStore((s) => s.setActiveTab);

  // Auto-solve once on initial arrival so user immediately sees real telemetry
  useEffect(() => {
    if (!plan && !solving && drives.length > 0) {
      void solvePlan();
    }
  }, [plan, solving, drives.length, solvePlan]);

  const sysDrive = useMemo(
    () => drives.find((d) => d.isSystemDrive) ?? drives[0] ?? null,
    [drives]
  );

  const selectedBytes = useMemo(() => {
    if (!plan) return 0;
    const set = new Set(selectedIds);
    return plan.steps
      .filter((s) => set.has(s.id))
      .reduce((acc, s) => acc + s.reclaimableBytes, 0);
  }, [plan, selectedIds]);

  const hasCautionSelected = useMemo(() => {
    if (!plan) return false;
    const set = new Set(selectedIds);
    return plan.steps.some((s) => set.has(s.id) && s.requiresAppClose);
  }, [plan, selectedIds]);

  const handlePickVault = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select Target Vault Folder" : "Chọn thư mục Vault đích"
    );
    if (picked) {
      setTargetRoot(picked);
      setTimeout(() => void solvePlan(), 40);
    }
  };

  const totalDiskBytes = sysDrive?.totalBytes ?? 1;
  const currentFree = plan?.currentFreeBytes ?? sysDrive?.freeBytes ?? 0;
  const currentUsed = Math.max(0, totalDiskBytes - currentFree);
  const projectedFree = Math.min(totalDiskBytes, currentFree + selectedBytes);
  const projectedUsed = Math.max(0, totalDiskBytes - projectedFree);
  const currentUsedPct = Math.min(100, (currentUsed / totalDiskBytes) * 100);
  const projectedUsedPct = Math.min(
    100,
    (projectedUsed / totalDiskBytes) * 100
  );
  const reclaimedPct = Math.max(0, currentUsedPct - projectedUsedPct);

  const strategies: { id: SolveStrategy; vi: string; en: string }[] = [
    { id: "CONSERVATIVE", vi: "Bảo thủ", en: "Conservative" },
    { id: "BALANCED", vi: "Cân bằng", en: "Balanced" },
    { id: "MAXIMUM", vi: "Tối đa", en: "Maximum" },
  ];

  return (
    <div className="space-y-5">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--accent)]">
            <Cpu className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? "PURE-RUST DETERMINISTIC ENGINE · 0 TOKENS · OFFLINE"
                : "ĐỘNG CƠ RUST THUẦN · 0 TOKEN · 100% OFFLINE"}
            </span>
          </div>
          <h2 className="mt-1 text-[22px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn ? "Goal-Based Storage Autopilot" : "Autopilot Giải Phóng Theo Mục Tiêu"}
          </h2>
          <p className="mt-0.5 text-[13px] text-[var(--text-secondary)]">
            {isEn
              ? "Pick how much space you need back on C:. Rust computes the safest Dry-Run plan in milliseconds before moving a single byte."
              : "Chọn số GB cần giải phóng trên ổ C:. Lõi Rust tính ra phương án an toàn nhất trong vài trăm mili-giây trước khi đụng bất kỳ byte nào."}
          </p>
        </div>

        <button
          type="button"
          onClick={() => void solvePlan()}
          disabled={solving || executing}
          className="inline-flex items-center gap-2 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-card)] px-3.5 py-2 text-[12.5px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] disabled:opacity-50 transition"
        >
          <RefreshCw className={cn("h-3.5 w-3.5", solving && "animate-spin")} />
          <span>
            {solving
              ? isEn
                ? "Solving..."
                : "Đang tính..."
              : isEn
                ? "Recalculate Plan"
                : "Tính lại kế hoạch"}
          </span>
        </button>
      </div>

      {/* Control Deck: Goal Target + Strategy + Vault Root */}
      <section className="surface-card rounded-xl p-4 space-y-4">
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Left: Goal Free Space */}
          <div className="lg:col-span-6 space-y-2.5">
            <div className="flex items-center justify-between">
              <span className="text-[11.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                {isEn ? "Target Space To Reclaim" : "Mục tiêu dung lượng cần trống thêm"}
              </span>
              <span className="font-mono text-[15px] font-bold tabular-nums text-[var(--accent)]">
                {goalGb === 0
                  ? isEn
                    ? "MAX AVAILABLE"
                    : "TỐI ĐA CÓ THỂ"
                  : `+${goalGb} GB`}
              </span>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {GOAL_PRESETS_GB.map((g) => {
                const active = goalGb === g;
                return (
                  <button
                    key={g}
                    type="button"
                    onClick={() => {
                      setGoalGb(g);
                      void solvePlan({ targetGb: g });
                    }}
                    className={cn(
                      "rounded-md border px-2.5 py-1 font-mono text-[11.5px] font-semibold tabular-nums transition",
                      active
                        ? "border-[var(--accent)] bg-[var(--accent)] text-white"
                        : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    {g === 0 ? "MAX" : `+${g} GB`}
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-3 pt-1">
              <input
                type="range"
                min={5}
                max={120}
                step={5}
                value={goalGb === 0 ? 120 : goalGb}
                onChange={(e) => setGoalGb(Number(e.target.value))}
                onMouseUp={() => void solvePlan()}
                onKeyUp={() => void solvePlan()}
                className="ds-slider w-full"
              />
              <span className="w-14 text-right font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                120 GB
              </span>
            </div>
          </div>

          {/* Right: Strategy + Target Vault */}
          <div className="lg:col-span-6 space-y-3 lg:border-l lg:border-[var(--border-subtle)] lg:pl-4">
            <div className="space-y-1.5">
              <span className="text-[11.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                {isEn ? "Safety Strategy" : "Chiến lược an toàn"}
              </span>
              <div className="grid grid-cols-3 gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-1">
                {strategies.map((st) => {
                  const active = strategy === st.id;
                  return (
                    <button
                      key={st.id}
                      type="button"
                      onClick={() => {
                        setStrategy(st.id);
                        void solvePlan({ strategy: st.id });
                      }}
                      className={cn(
                        "rounded-md py-1.5 text-[12px] font-semibold transition",
                        active
                          ? "bg-[var(--bg-card)] text-[var(--text-primary)] shadow-xs border border-[var(--border-strong)]"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      )}
                    >
                      {isEn ? st.en : st.vi}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="flex items-center justify-between gap-2">
              <div className="min-w-0 flex-1">
                <span className="block text-[10.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                  {isEn ? "Target Vault Destination" : "Thư mục Vault đích"}
                </span>
                <p className="truncate font-mono text-[12px] font-medium text-[var(--text-primary)]">
                  {targetRoot
                    ? targetRoot
                    : isEn
                      ? "Single-Drive Mode (No secondary NTFS drive detected)"
                      : "Chế độ 1 ổ đĩa C: (Chưa có ổ NTFS phụ)"}
                </p>
              </div>
              <button
                type="button"
                onClick={() => void handlePickVault()}
                className="shrink-0 rounded-md border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
              >
                {isEn ? "Change..." : "Đổi ổ đích..."}
              </button>
            </div>

            {plan?.singleDriveMode && (
              <div className="rounded-lg border border-[var(--warn)]/40 bg-[var(--warn-soft)] px-3 py-2 text-[11.5px] text-[var(--warn)]">
                {isEn
                  ? "Single-Drive C: Mode active: combining Safe Caches, Orphaned Leftovers & In-Place NTFS WOF Compression (no secondary drive needed). Plug in an NTFS drive to also unlock app relocations."
                  : "Đang chạy chế độ 1 ổ đĩa C:: kết hợp Dọn Cache an toàn, Dọn Tàn Dư App đã gỡ & Nén trong suốt NTFS WOF tại chỗ (không cần ổ phụ). Cắm thêm ổ NTFS để mở khóa chuyển ứng dụng."}
              </div>
            )}

            <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--text-secondary)]">
              <input
                type="checkbox"
                checked={includeDedup}
                onChange={(e) => {
                  setIncludeDedup(e.target.checked);
                  setTimeout(() => void solvePlan(), 30);
                }}
                className="h-3.5 w-3.5 accent-[var(--accent)]"
              />
              <span>
                {isEn
                  ? "Also scan User Profile for BLAKE3 NTFS Hardlink duplicates"
                  : "Quét thêm tệp trùng BLAKE3 để gộp NTFS Hardlink"}
              </span>
            </label>
          </div>
        </div>

        {/* Hardware Drive Projection Meter */}
        <div className="hairline-t pt-3.5">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[12px]">
            <div className="flex items-center gap-2 font-mono">
              <HardDrive className="h-3.5 w-3.5 text-[var(--accent)]" />
              <span className="font-bold text-[var(--text-primary)]">
                {plan?.sourceDrive ?? `${sysDrive?.letter ?? "C"}:`}
              </span>
              <span className="text-[var(--text-secondary)] tabular-nums">
                {formatBytes(currentFree)} {isEn ? "free" : "trống"}
              </span>
              <ArrowRight className="h-3.5 w-3.5 text-[var(--text-muted)]" />
              <span className="font-bold tabular-nums text-[var(--ok)]">
                {formatBytes(projectedFree)} {isEn ? "projected" : "sau tối ưu"}
              </span>
              <span className="rounded bg-[var(--ok-soft)] px-1.5 py-0.5 text-[11px] font-bold tabular-nums text-[var(--ok)]">
                +{formatBytes(selectedBytes)}
              </span>
            </div>

            {plan && (
              <div className="flex items-center gap-3 font-mono text-[11px] text-[var(--text-muted)]">
                <span>
                  {isEn ? "Solved in" : "Tính xong trong"}{" "}
                  <strong className="text-[var(--text-primary)]">
                    {plan.durationMs} ms
                  </strong>
                </span>
                <span>·</span>
                <span
                  className={cn(
                    "font-semibold",
                    plan.goalMet ? "text-[var(--ok)]" : "text-[var(--warn)]"
                  )}
                >
                  {plan.goalMet
                    ? isEn
                      ? "GOAL REACHED"
                      : "ĐẠT MỤC TIÊU"
                    : isEn
                      ? `MAX ${formatBytes(plan.totalAvailableBytes)} FOUND`
                      : `TÌM THẤY TỐI ĐA ${formatBytes(plan.totalAvailableBytes)}`}
                </span>
              </div>
            )}
          </div>

          {/* Precision Segmented Drive Gauge */}
          <div className="mt-2 flex h-2.5 w-full overflow-hidden rounded-sm bg-[var(--bg-elevated)] border border-[var(--border-subtle)]">
            <div
              className="h-full transition-all duration-300"
              style={{
                width: `${projectedUsedPct}%`,
                backgroundColor:
                  projectedUsedPct > 85 ? "var(--accent)" : "var(--text-secondary)",
              }}
            />
            {reclaimedPct > 0 && (
              <div
                className="h-full transition-all duration-300"
                style={{
                  width: `${reclaimedPct}%`,
                  backgroundColor: "var(--ok)",
                }}
              />
            )}
          </div>
        </div>
      </section>

      {/* Live Autopilot Execution Progress Deck (Real-time %, MB/s, Pause/Resume & Safe Cancel) */}
      {executing && (
        <section className="surface-card rounded-xl border border-[var(--accent)]/40 p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0 space-y-0.5">
              <div className="flex items-center gap-2 font-mono text-[11px] font-bold uppercase tracking-wider text-[var(--accent)]">
                <RefreshCw className={cn("h-3.5 w-3.5", !paused && "animate-spin")} />
                <span>
                  {paused
                    ? isEn
                      ? "PAUSED AT CHECKPOINT"
                      : "ĐÃ TẠM DỪNG TẠI CHECKPOINT"
                    : progress
                      ? `${isEn ? "STEP" : "BƯỚC"} ${progress.stepIndex + 1}/${progress.totalSteps} · ${progress.stage}`
                      : isEn
                        ? "INITIALIZING ATOMIC PLAN..."
                        : "ĐANG KHỞI CHẠY KẾ HOẠCH..."}
                </span>
              </div>
              <p className="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                {progress
                  ? isEn
                    ? progress.stepTitleEn
                    : progress.stepTitleVi
                  : isEn
                    ? "Preparing verified execution..."
                    : "Đang chuẩn bị thực thi có xác minh..."}
              </p>
            </div>

            <div className="flex items-center gap-2">
              {paused ? (
                <button
                  type="button"
                  onClick={() => void resumePlan()}
                  className="inline-flex items-center gap-1.5 rounded-md border border-[var(--ok)]/50 bg-[var(--ok-soft)] px-3 py-1.5 text-[12px] font-semibold text-[var(--ok)] hover:opacity-90 transition"
                >
                  <Play className="h-3.5 w-3.5 fill-current" />
                  <span>{isEn ? "Resume" : "Tiếp tục"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void pausePlan()}
                  className="inline-flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
                >
                  <Pause className="h-3.5 w-3.5" />
                  <span>{isEn ? "Pause" : "Tạm dừng"}</span>
                </button>
              )}

              <button
                type="button"
                onClick={() => void cancelPlan()}
                className="inline-flex items-center gap-1.5 rounded-md border border-[var(--danger)]/40 bg-[var(--danger-soft)] px-3 py-1.5 text-[12px] font-semibold text-[var(--danger)] hover:opacity-90 transition"
              >
                <Square className="h-3 w-3 fill-current" />
                <span>{isEn ? "Cancel Safely" : "Hủy an toàn"}</span>
              </button>
            </div>
          </div>

          {(() => {
            const total = Math.max(1, progress?.overallBytesTotal ?? selectedBytes);
            const done = Math.min(total, progress?.overallBytesDone ?? 0);
            const pct = Math.min(100, Math.round((done / total) * 100));
            return (
              <div className="space-y-1.5">
                <div className="h-2 w-full overflow-hidden rounded-sm bg-[var(--bg-elevated)] border border-[var(--border-subtle)]">
                  <div
                    className="h-full transition-all duration-200"
                    style={{
                      width: `${pct}%`,
                      backgroundColor: paused ? "var(--warn)" : "var(--accent)",
                    }}
                  />
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--text-muted)] tabular-nums">
                  <span>
                    {pct}% · {formatBytes(done)} / {formatBytes(total)}
                  </span>
                  <span>
                    {progress && progress.speedBytesPerSec > 0
                      ? `${formatSpeed(progress.speedBytesPerSec)}${
                          progress.etaSeconds != null
                            ? ` · ETA ${formatEta(progress.etaSeconds, lang)}`
                            : ""
                        }`
                      : paused
                        ? isEn
                          ? "SQLite checkpoint saved"
                          : "Đã lưu checkpoint SQLite"
                        : isEn
                          ? "Verifying..."
                          : "Đang xử lý & xác minh..."}
                  </span>
                </div>
              </div>
            );
          })()}
        </section>
      )}

      {/* Last Execution Outcome Banner (with 1-Click Session Rollback) */}
      {lastReport && !executing && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--ok)]/40 bg-[var(--ok-soft)] px-4 py-3">
          <div className="flex items-center gap-2.5">
            <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--ok)]" />
            <div className="text-[12.5px]">
              <strong className="text-[var(--text-primary)]">
                {lastReport.cancelled
                  ? isEn
                    ? `Cancelled safely: +${formatBytes(lastReport.totalReclaimedBytes)} reclaimed before stop`
                    : `Đã hủy an toàn: thu hồi +${formatBytes(lastReport.totalReclaimedBytes)} trước khi dừng`
                  : isEn
                    ? `Plan completed: +${formatBytes(lastReport.totalReclaimedBytes)} reclaimed`
                    : `Thực thi hoàn tất: đã thu hồi +${formatBytes(lastReport.totalReclaimedBytes)}`}
              </strong>
              <span className="ml-2 font-mono text-[11.5px] text-[var(--text-secondary)]">
                ({lastReport.succeededCount} OK / {lastReport.failedCount} ERR)
              </span>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {lastReport.relocatedIds.length > 0 && (
              <button
                type="button"
                disabled={rollingBack}
                onClick={() => void rollbackSession(lastReport.sessionId)}
                className="inline-flex items-center gap-1.5 rounded-md border border-[var(--warn)]/50 bg-[var(--bg-card)] px-3 py-1 text-[11.5px] font-semibold text-[var(--warn)] hover:opacity-90 disabled:opacity-50 transition"
              >
                <RotateCcw className={cn("h-3 w-3", rollingBack && "animate-spin")} />
                <span>
                  {rollingBack
                    ? isEn
                      ? "Rolling back..."
                      : "Đang hoàn tác..."
                    : isEn
                      ? `Rollback Session (${lastReport.relocatedIds.length})`
                      : `Hoàn tác cả phiên (${lastReport.relocatedIds.length})`}
                </span>
              </button>
            )}
            <button
              type="button"
              onClick={() => setActiveTab("vault")}
              className="rounded-md border border-[var(--ok)]/50 bg-[var(--bg-card)] px-3 py-1 text-[11.5px] font-semibold text-[var(--ok)] hover:opacity-90 transition"
            >
              {isEn
                ? "Open Vault & Run 15s Watchdog"
                : "Mở Vault & Test chạy app 15s"}
            </button>
          </div>
        </div>
      )}

      {/* Dry-Run Execution Plan Table */}
      <section className="surface-card overflow-hidden rounded-xl">
        <div className="hairline-b flex items-center justify-between bg-[var(--bg-elevated)] px-4 py-2.5">
          <div className="flex items-center gap-2 text-[12px] font-semibold text-[var(--text-primary)]">
            <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>
              {solving && !plan
                ? isEn
                  ? "Solving Deterministic Dry-Run Plan..."
                  : "Đang lập kế hoạch thực thi Dry-Run..."
                : isEn
                  ? `Deterministic Dry-Run Plan (${plan?.steps.length ?? 0} candidates)`
                  : `Kế hoạch thực thi Dry-Run (${plan?.steps.length ?? 0} mục tìm thấy)`}
            </span>
          </div>
          <span className="font-mono text-[11px] text-[var(--text-muted)]">
            {isEn
              ? "Order: Recycle Cache → Hardlink → BLAKE3 Junction"
              : "Thứ tự: Cache (Thùng rác) → Hardlink → BLAKE3 Junction"}
          </span>
        </div>

        {solving && !plan ? (
          <div className="flex items-center justify-center gap-2.5 py-14 text-[13px] text-[var(--text-secondary)]">
            <RefreshCw className="h-4 w-4 animate-spin text-[var(--accent)]" />
            <span>
              {isEn
                ? "Scanning safe caches & ecosystems via native Win32..."
                : "Đang quét bộ đệm và hệ sinh thái ứng dụng bằng Win32..."}
            </span>
          </div>
        ) : !plan || plan.steps.length === 0 ? (
          <div className="py-12 text-center">
            <ShieldCheck className="mx-auto h-7 w-7 text-[var(--ok)]" />
            <p className="mt-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
              {isEn
                ? "Your system drive is already super clean!"
                : "Ổ hệ thống của bạn đang rất sạch!"}
            </p>
            <p className="mt-1 text-[12px] text-[var(--text-secondary)]">
              {isEn
                ? "Try switching Strategy to Maximum or open Cockpit to move custom folders manually."
                : "Thử chuyển chiến lược sang Tối đa hoặc mở Cockpit để chọn thư mục thủ công."}
            </p>
          </div>
        ) : (
          <div className="divide-y divide-[var(--border-subtle)]">
            {plan.steps.map((step) => {
              const checked = selectedIds.includes(step.id);
              const meta = stepKindLabel(step, isEn);
              const Icon = meta.icon;
              return (
                <label
                  key={step.id}
                  className={cn(
                    "flex cursor-pointer items-center justify-between gap-4 px-4 py-3 transition",
                    checked
                      ? "bg-[var(--accent-soft)]/50"
                      : "hover:bg-[var(--bg-elevated)]/60"
                  )}
                >
                  <div className="flex min-w-0 items-start gap-3">
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => toggleStep(step.id)}
                      className="mt-0.5 h-4 w-4 shrink-0 accent-[var(--accent)]"
                    />
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                          {isEn ? step.titleEn : step.titleVi}
                        </span>
                        <span
                          className={cn(
                            "inline-flex items-center gap-1 rounded border px-1.5 py-0.5 font-mono text-[10px] font-semibold",
                            meta.tone === "ok" &&
                              "border-[var(--ok)]/30 bg-[var(--ok-soft)] text-[var(--ok)]",
                            meta.tone === "warn" &&
                              "border-[var(--warn)]/40 bg-[var(--warn-soft)] text-[var(--warn)]",
                            meta.tone === "neutral" &&
                              "border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                          )}
                        >
                          <Icon className="h-2.5 w-2.5" />
                          {meta.label}
                        </span>
                        <span className="font-mono text-[10.5px] font-semibold text-[var(--text-muted)]">
                          {step.safetyScore}/100
                        </span>
                      </div>

                      <p className="mt-0.5 truncate font-mono text-[11px] text-[var(--text-muted)]">
                        {step.path}
                      </p>
                      <p className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                        {isEn ? step.reasonEn : step.reasonVi}
                      </p>
                    </div>
                  </div>

                  <div className="shrink-0 text-right">
                    <p className="font-mono text-[13.5px] font-bold tabular-nums text-[var(--text-primary)]">
                      {formatBytes(step.reclaimableBytes)}
                    </p>
                    <p className="font-mono text-[10.5px] text-[var(--text-muted)]">
                      ~{step.estimatedSeconds}s
                    </p>
                  </div>
                </label>
              );
            })}
          </div>
        )}

        {/* Execution Footer Bar */}
        {plan && plan.steps.length > 0 && (
          <div className="hairline-t flex flex-wrap items-center justify-between gap-3 bg-[var(--bg-elevated)] px-4 py-3">
            <div className="space-y-0.5">
              <p className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                {isEn
                  ? `${selectedIds.length} step(s) selected · Reclaim +${formatBytes(selectedBytes)}`
                  : `Đã chọn ${selectedIds.length} bước · Thu hồi +${formatBytes(selectedBytes)}`}
              </p>
              {hasCautionSelected ? (
                <p className="inline-flex items-center gap-1 text-[11.5px] text-[var(--warn)]">
                  <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                  <span>
                    {isEn
                      ? "Close running games/creative apps before executing Caution steps."
                      : "Hãy đóng game/app đang mở trước khi chạy các mục mức Thận trọng."}
                  </span>
                </p>
              ) : (
                <p className="text-[11.5px] text-[var(--text-muted)]">
                  {isEn
                    ? "100% Reversible · Every file verified with BLAKE3 · Session audited in SQLite WAL."
                    : "Hoàn tác được 100% · Mọi tệp đều kiểm tra BLAKE3 · Lưu nhật ký phiên vào SQLite WAL."}
                </p>
              )}
            </div>

            <button
              type="button"
              disabled={executing || solving || selectedIds.length === 0}
              onClick={() => void executePlan()}
              className="btn-vermilion inline-flex items-center gap-2 rounded-lg px-4 py-2.5 text-[13px]"
            >
              {executing ? (
                <RefreshCw className="h-4 w-4 animate-spin" />
              ) : (
                <Play className="h-3.5 w-3.5 fill-current" />
              )}
              <span>
                {executing
                  ? isEn
                    ? "Executing Atomic Plan..."
                    : "Đang thực thi kế hoạch..."
                  : isEn
                    ? "Execute Selected Plan"
                    : "Thực thi kế hoạch ngay"}
              </span>
            </button>
          </div>
        )}
      </section>
    </div>
  );
}
