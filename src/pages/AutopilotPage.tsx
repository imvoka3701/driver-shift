import { useEffect, useMemo } from "react";
import {
  Archive,
  CheckCircle2,
  FolderOpen,
  FolderX,
  Gamepad2,
  Images,
  Layers,
  Pause,
  Play,
  RotateCcw,
  Sparkles,
  Square,
  Trash2,
} from "lucide-react";
import {
  IosAppIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosStorageBar,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { formatBytes, formatEta, formatSpeed } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { AutopilotPlanStep, SolveStrategy } from "../types";

function stepIcon(step: AutopilotPlanStep) {
  switch (step.kind.type) {
    case "CLEAN_SAFE_CACHE":
      return (
        <IosAppIcon color="orange">
          <Trash2 className="h-4 w-4" />
        </IosAppIcon>
      );
    case "CLEAN_LEFTOVER_FOLDER":
      return (
        <IosAppIcon color="red">
          <FolderX className="h-4 w-4" />
        </IosAppIcon>
      );
    case "COMPRESS_FOLDER_LZX":
      return (
        <IosAppIcon color="teal">
          <Archive className="h-4 w-4" />
        </IosAppIcon>
      );
    case "HARDLINK_DUPLICATES":
      return (
        <IosAppIcon color="green">
          <Layers className="h-4 w-4" />
        </IosAppIcon>
      );
    case "RELOCATE_FOLDER":
      return (
        <IosAppIcon color="blue">
          <FolderOpen className="h-4 w-4" />
        </IosAppIcon>
      );
  }
}

export function AutopilotPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const drives = useAppStore((s) => s.drives);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const setTargetRoot = useAppStore((s) => s.setTargetRoot);
  const strategy = useAppStore((s) => s.autopilotStrategy);
  const setStrategy = useAppStore((s) => s.setAutopilotStrategy);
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
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);

  useEffect(() => {
    if (!plan && !solving && drives.length > 0) {
      void solvePlan({ targetGb: 0 });
    }
  }, [plan, solving, drives.length, solvePlan]);

  const sysDrive = useMemo(
    () => drives.find((d) => d.isSystemDrive) ?? drives[0] ?? null,
    [drives]
  );

  const otherDrives = useMemo(
    () => drives.filter((d) => !d.isSystemDrive),
    [drives]
  );

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const selectedBytes = useMemo(() => {
    if (!plan) return 0;
    return plan.steps
      .filter((s) => selectedSet.has(s.id))
      .reduce((acc, s) => acc + s.reclaimableBytes, 0);
  }, [plan, selectedSet]);

  const handlePickVault = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Choose Destination Folder" : "Chọn thư mục lưu dữ liệu"
    );
    if (picked) {
      setTargetRoot(picked);
      setTimeout(() => void solvePlan({ targetGb: 0 }), 40);
    }
  };

  const handleStrategyChange = (next: SolveStrategy) => {
    setStrategy(next);
    void solvePlan({ strategy: next, targetGb: 0 });
  };

  const totalDiskBytes = sysDrive?.totalBytes ?? 1;
  const currentFree = plan?.currentFreeBytes ?? sysDrive?.freeBytes ?? 0;
  const currentUsed = Math.max(0, totalDiskBytes - currentFree);

  const progressPct =
    progress && progress.overallBytesTotal > 0
      ? Math.min(
          100,
          Math.round(
            (progress.overallBytesDone / progress.overallBytesTotal) * 100
          )
        )
      : 0;

  return (
    <div className="space-y-6">
      {/* Large Apple iOS Navigation Title */}
      <div className="flex items-end justify-between gap-4">
        <div>
          <h1 className="text-[28px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn ? "Storage" : "Bộ nhớ"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Safe, reversible space cleanup without reinstalling your apps."
              : "Giải phóng dung lượng an toàn, không cần cài lại ứng dụng."}
          </p>
        </div>

        <button
          type="button"
          disabled={solving || executing}
          onClick={() => void solvePlan({ targetGb: 0 })}
          className="text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 disabled:opacity-40 transition"
        >
          {solving
            ? isEn
              ? "Scanning..."
              : "Đang quét..."
            : isEn
              ? "Refresh"
              : "Quét lại"}
        </button>
      </div>

      {/* Apple iPhone Storage Multi-Segment Capacity Bar */}
      {sysDrive && (
        <div className="space-y-2">
          <IosStorageBar
            driveLabel={
              sysDrive.label
                ? `${sysDrive.label} (${sysDrive.letter}:)`
                : `${isEn ? "System Drive" : "Ổ hệ thống"} (${sysDrive.letter}:)`
            }
            totalBytes={totalDiskBytes}
            usedBytes={currentUsed}
            reclaimableBytes={selectedBytes}
            isEn={isEn}
          />
          {otherDrives.length > 0 && (
            <div className="flex flex-wrap items-center gap-x-4 gap-y-1 px-2 text-[12.5px] text-[var(--text-muted)]">
              {otherDrives.map((d) => (
                <span key={d.letter} className="tabular-nums">
                  {isEn ? "Drive" : "Ổ"} {d.letter}:{" "}
                  <strong className="font-medium text-[var(--text-secondary)]">
                    {formatBytes(d.freeBytes)} {isEn ? "free" : "trống"}
                  </strong>
                </span>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Single Calm Hero Action Card — 1 Clear Primary Button */}
      {!executing ? (
        <section className="surface-card rounded-2xl p-6 space-y-5">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-1">
              <p className="text-[13px] font-medium text-[var(--text-muted)]">
                {isEn ? "Ready to free safely" : "Sẵn sàng giải phóng an toàn"}
              </p>
              <p className="text-[32px] font-bold leading-none tracking-tight tabular-nums text-[var(--text-primary)]">
                {selectedBytes > 0 ? `+${formatBytes(selectedBytes)}` : "0 MB"}
              </p>
            </div>

            <button
              type="button"
              disabled={solving || selectedIds.length === 0}
              onClick={() => void executePlan()}
              className="btn-ios-primary inline-flex items-center gap-2 px-6 py-3 text-[15px]"
            >
              <Sparkles className="h-4 w-4" />
              <span>{isEn ? "Free Space Now" : "Giải phóng ngay"}</span>
            </button>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 hairline-t pt-4">
            <IosSegmentedControl<SolveStrategy>
              value={strategy}
              onChange={handleStrategyChange}
              options={[
                { id: "CONSERVATIVE", label: isEn ? "Light" : "Nhẹ nhàng" },
                { id: "BALANCED", label: isEn ? "Recommended" : "Khuyên dùng" },
                { id: "MAXIMUM", label: isEn ? "Maximum" : "Tối đa" },
              ]}
            />

            <div className="text-[12.5px] text-[var(--text-secondary)]">
              {plan?.singleDriveMode ? (
                <span>
                  {isEn
                    ? "Single-drive mode (in-place compression)"
                    : "Chế độ 1 ổ đĩa (nén tại chỗ)"}
                </span>
              ) : (
                <span>
                  {isEn ? "Saving to" : "Lưu sang"}{" "}
                  <span className="font-medium text-[var(--text-primary)]">
                    {targetRoot || "D:\\DriveShift_Vault"}
                  </span>{" "}
                  ·{" "}
                  <button
                    type="button"
                    onClick={() => void handlePickVault()}
                    className="font-medium text-[var(--accent)] hover:underline"
                  >
                    {isEn ? "Change" : "Đổi"}
                  </button>
                </span>
              )}
            </div>
          </div>
        </section>
      ) : (
        /* Live Progress Card while running */
        <section className="surface-card rounded-2xl p-6 space-y-4">
          <div className="flex items-center justify-between gap-3">
            <div className="min-w-0">
              <p className="text-[15px] font-semibold text-[var(--text-primary)]">
                {progress
                  ? isEn
                    ? progress.stepTitleEn
                    : progress.stepTitleVi
                  : isEn
                    ? "Freeing space..."
                    : "Đang giải phóng dung lượng..."}
              </p>
              <p className="mt-0.5 text-[12.5px] tabular-nums text-[var(--text-secondary)]">
                {progress
                  ? `${progressPct}% · ${
                      progress.speedBytesPerSec > 0
                        ? formatSpeed(progress.speedBytesPerSec)
                        : isEn
                          ? "Verifying"
                          : "Đang xác minh"
                    }${
                      progress.etaSeconds
                        ? ` · ${formatEta(progress.etaSeconds)}`
                        : ""
                    }`
                  : isEn
                    ? "Preparing..."
                    : "Đang chuẩn bị..."}
              </p>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() =>
                  void (paused ? resumePlan() : pausePlan())
                }
                className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
              >
                {paused ? (
                  <>
                    <Play className="h-3.5 w-3.5" />
                    <span>{isEn ? "Resume" : "Tiếp tục"}</span>
                  </>
                ) : (
                  <>
                    <Pause className="h-3.5 w-3.5" />
                    <span>{isEn ? "Pause" : "Tạm dừng"}</span>
                  </>
                )}
              </button>
              <button
                type="button"
                onClick={() => void cancelPlan()}
                className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger-soft)] px-4 py-2 text-[13px] font-semibold text-[var(--danger)] hover:opacity-90 transition"
              >
                <Square className="h-3.5 w-3.5" />
                <span>{isEn ? "Stop" : "Dừng"}</span>
              </button>
            </div>
          </div>

          <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--fill-tertiary)]">
            <div
              className="h-full rounded-full bg-[var(--accent)] transition-all duration-300"
              style={{ width: `${Math.max(4, progressPct)}%` }}
            />
          </div>
        </section>
      )}

      {/* Calm Completion Banner with 1-Tap Undo */}
      {lastReport && !executing && (
        <div className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-2xl px-5 py-4">
          <div className="flex items-center gap-3">
            <IosAppIcon color="green">
              <CheckCircle2 className="h-4 w-4" />
            </IosAppIcon>
            <div>
              <p className="text-[14.5px] font-semibold text-[var(--text-primary)]">
                {lastReport.cancelled
                  ? isEn
                    ? "Stopped safely"
                    : "Đã dừng an toàn"
                  : isEn
                    ? `Freed ${formatBytes(lastReport.totalReclaimedBytes)}`
                    : `Đã giải phóng ${formatBytes(lastReport.totalReclaimedBytes)}`}
              </p>
              <p className="text-[12.5px] text-[var(--text-secondary)]">
                {isEn
                  ? `${lastReport.succeededCount} completed · all data verified`
                  : `Hoàn tất ${lastReport.succeededCount} mục · dữ liệu nguyên vẹn`}
              </p>
            </div>
          </div>

          {lastReport.relocatedIds.length > 0 && (
            <button
              type="button"
              disabled={rollingBack}
              onClick={() => void rollbackSession(lastReport.sessionId)}
              className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              <span>{isEn ? "Undo" : "Hoàn tác"}</span>
            </button>
          )}
        </div>
      )}

      {/* iOS Inset Grouped Recommendations List */}
      <IosSection
        title={isEn ? "Recommendations" : "Đề xuất dọn dẹp"}
        footer={
          isEn
            ? "Toggle off anything you prefer to keep untouched. Deleted caches always go to Windows Recycle Bin."
            : "Bạn có thể gạt tắt bất kỳ mục nào không muốn đụng tới. Bộ đệm và rác luôn được đưa vào Thùng rác Windows."
        }
      >
        {!plan || plan.steps.length === 0 ? (
          <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
            {solving
              ? isEn
                ? "Checking your storage..."
                : "Đang phân tích bộ nhớ máy tính..."
              : isEn
                ? "Your system drive looks clean!"
                : "Ổ C: của bạn hiện rất gọn gàng!"}
          </div>
        ) : (
          plan.steps.map((step) => {
            const checked = selectedSet.has(step.id);
            return (
              <IosListRow
                key={step.id}
                icon={stepIcon(step)}
                title={isEn ? step.titleEn : step.titleVi}
                subtitle={isEn ? step.reasonEn : step.reasonVi}
                value={formatBytes(step.reclaimableBytes)}
                onClick={() => toggleStep(step.id)}
                trailing={
                  <IosSwitch
                    checked={checked}
                    onChange={() => toggleStep(step.id)}
                    ariaLabel={step.titleVi}
                  />
                }
              />
            );
          })
        )}
      </IosSection>

      {/* Quick Everyday Tools — Direct Chevron Navigation */}
      <IosSection title={isEn ? "More Ways to Free Space" : "Giải phóng chuyên sâu"}>
        <IosListRow
          icon={
            <IosAppIcon color="indigo">
              <Gamepad2 className="h-4 w-4" />
            </IosAppIcon>
          }
          title={isEn ? "Move PC Games Safely" : "Chuyển Game sang ổ khác"}
          subtitle={
            isEn
              ? "VALORANT, League, Steam, Epic, Genshin — Anti-Cheat stays safe on C:"
              : "VALORANT, Liên Minh, Steam, Epic, Genshin — giữ nguyên Anti-Cheat"
          }
          chevron
          onClick={() => {
            setActiveTab("cockpit");
            setCockpitSubTab("games");
          }}
        />
        <IosListRow
          icon={
            <IosAppIcon color="pink">
              <Images className="h-4 w-4" />
            </IosAppIcon>
          }
          title={isEn ? "Clean Similar & Blurry Photos" : "Lọc Ảnh trùng & Ảnh mờ"}
          subtitle={
            isEn
              ? "Automatically keeps the sharpest original photo"
              : "Tự giữ lại ảnh gốc nét nhất, chuyển bản thừa vào Thùng rác"
          }
          chevron
          onClick={() => {
            setActiveTab("cockpit");
            setCockpitSubTab("photos");
          }}
        />
        <IosListRow
          icon={
            <IosAppIcon color="teal">
              <Archive className="h-4 w-4" />
            </IosAppIcon>
          }
          title={
            isEn
              ? "Compress Folders In-Place & Clean Leftovers"
              : "Nén gọn tại chỗ & Dọn tàn dư app"
          }
          subtitle={
            isEn
              ? "Shrink heavy folders directly on C: without a second drive"
              : "Tiết kiệm dung lượng ngay trên ổ C:, hoàn tác 1 chạm"
          }
          chevron
          onClick={() => {
            setActiveTab("cockpit");
            setCockpitSubTab("optimize");
          }}
        />
      </IosSection>
    </div>
  );
}
