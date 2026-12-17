import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion } from "motion/react";
import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  FolderOpen,
  FolderX,
  Gamepad2,
  Globe,
  Images,
  Layers,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  Square,
  Trash2,
} from "lucide-react";
import {
  IosGlassIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosStorageBar,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes, formatEta, formatSpeed } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import {
  AnimatedBytesText,
  LivingCareOrb,
  type OrbVisualState,
} from "../lib/motionPresets";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { AutopilotPlanStep, SolveStrategy } from "../types";

function stepGlassIcon(step: AutopilotPlanStep, active: boolean) {
  switch (step.kind.type) {
    case "CLEAN_SAFE_CACHE":
      return (
        <IosGlassIcon active={active}>
          <Trash2 className="h-4 w-4" />
        </IosGlassIcon>
      );
    case "CLEAN_LEFTOVER_FOLDER":
      return (
        <IosGlassIcon active={active}>
          <FolderX className="h-4 w-4" />
        </IosGlassIcon>
      );
    case "COMPRESS_FOLDER_LZX":
      return (
        <IosGlassIcon active={active}>
          <Archive className="h-4 w-4" />
        </IosGlassIcon>
      );
    case "HARDLINK_DUPLICATES":
      return (
        <IosGlassIcon active={active}>
          <Layers className="h-4 w-4" />
        </IosGlassIcon>
      );
    case "RELOCATE_FOLDER":
      return (
        <IosGlassIcon active={active}>
          <FolderOpen className="h-4 w-4" />
        </IosGlassIcon>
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
  const recycleBinSummary = useAppStore((s) => s.recycleBinSummary);
  const loadRecycleBins = useAppStore((s) => s.loadRecycleBins);

  const [inspectedDriveLetter, setInspectedDriveLetter] = useState<string>("");

  // Smooth LivingCareOrb scanning -> done burst choreography
  const [orbPhase, setOrbPhase] = useState<OrbVisualState>("idle");
  const [orbBurstKey, setOrbBurstKey] = useState(0);
  const scanStartRef = useRef<number>(0);
  const prevSolvingRef = useRef<boolean>(false);
  const prevExecutingRef = useRef<boolean>(false);
  const scanFinishTimerRef = useRef<number | null>(null);
  const doneSettleTimerRef = useRef<number | null>(null);

  const clearOrbTimers = useCallback(() => {
    if (scanFinishTimerRef.current !== null) {
      window.clearTimeout(scanFinishTimerRef.current);
      scanFinishTimerRef.current = null;
    }
    if (doneSettleTimerRef.current !== null) {
      window.clearTimeout(doneSettleTimerRef.current);
      doneSettleTimerRef.current = null;
    }
  }, []);

  const triggerDoneBurst = useCallback(() => {
    clearOrbTimers();
    setOrbPhase("done");
    setOrbBurstKey((k) => k + 1);
    doneSettleTimerRef.current = window.setTimeout(() => {
      setOrbPhase("idle");
      doneSettleTimerRef.current = null;
    }, 1850);
  }, [clearOrbTimers]);

  useEffect(() => () => clearOrbTimers(), [clearOrbTimers]);

  useEffect(() => {
    if (executing) {
      clearOrbTimers();
      setOrbPhase("running");
    } else if (prevExecutingRef.current && !executing) {
      triggerDoneBurst();
    }
    prevExecutingRef.current = executing;
  }, [executing, clearOrbTimers, triggerDoneBurst]);

  useEffect(() => {
    if (executing) {
      prevSolvingRef.current = solving;
      return;
    }
    if (solving && !prevSolvingRef.current) {
      clearOrbTimers();
      scanStartRef.current = Date.now();
      setOrbPhase("scanning");
    } else if (!solving && prevSolvingRef.current) {
      const elapsed = Date.now() - scanStartRef.current;
      const minSweepMs = 1350;
      const remaining = Math.max(0, minSweepMs - elapsed);
      if (remaining > 0) {
        scanFinishTimerRef.current = window.setTimeout(() => {
          scanFinishTimerRef.current = null;
          triggerDoneBurst();
        }, remaining);
      } else {
        triggerDoneBurst();
      }
    }
    prevSolvingRef.current = solving;
  }, [solving, executing, clearOrbTimers, triggerDoneBurst]);

  useEffect(() => {
    if (!plan && !solving && drives.length > 0) {
      void solvePlan({ targetGb: 0 });
    }
  }, [plan, solving, drives.length, solvePlan]);

  useEffect(() => {
    if (!recycleBinSummary) {
      void loadRecycleBins(true);
    }
  }, [recycleBinSummary, loadRecycleBins]);

  const sysDrive = useMemo(
    () => drives.find((d) => d.isSystemDrive) ?? drives[0] ?? null,
    [drives]
  );

  const inspectedDrive = useMemo(
    () =>
      drives.find((d) => d.letter === inspectedDriveLetter) ?? sysDrive ?? null,
    [drives, inspectedDriveLetter, sysDrive]
  );

  const lowSpaceDrives = useMemo(
    () =>
      drives.filter((d) => {
        const ratio = d.totalBytes > 0 ? d.freeBytes / d.totalBytes : 1;
        return d.freeBytes < 15 * 1024 ** 3 || ratio < 0.1;
      }),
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

  const startVisualScanSweep = useCallback(() => {
    clearOrbTimers();
    scanStartRef.current = Date.now();
    setOrbPhase("scanning");
  }, [clearOrbTimers]);

  const handleStrategyChange = (next: SolveStrategy) => {
    setStrategy(next);
    startVisualScanSweep();
    void solvePlan({ strategy: next, targetGb: 0 });
  };

  const handleRescan = () => {
    if (solving || executing) return;
    startVisualScanSweep();
    void solvePlan({ targetGb: 0 });
  };

  const inspectedTotalBytes = inspectedDrive?.totalBytes ?? 1;
  const inspectedIsSystem = inspectedDrive?.letter === sysDrive?.letter;
  const currentFree =
    inspectedIsSystem && plan
      ? plan.currentFreeBytes
      : (inspectedDrive?.freeBytes ?? 0);
  const currentUsed = Math.max(0, inspectedTotalBytes - currentFree);

  const progressPct =
    progress && progress.overallBytesTotal > 0
      ? Math.min(
          100,
          Math.round(
            (progress.overallBytesDone / progress.overallBytesTotal) * 100
          )
        )
      : 0;

  const liveSpeedFactor = useMemo(() => {
    if (!executing) return 1.15;
    const mbps = (progress?.speedBytesPerSec ?? 0) / (1024 * 1024);
    // Maps 0..400 MB/s smoothly onto 1.0..2.1 orbital speed multiplier
    return Math.min(2.1, 1.0 + mbps / 360);
  }, [executing, progress?.speedBytesPerSec]);

  const isVisualScanning = orbPhase === "scanning";
  const isVisualDone = orbPhase === "done";

  return (
    <div className="space-y-5">
      {/* 1. Sleek Concept Top Storage Bar with integrated Multi-Drive Switcher */}
      {inspectedDrive && (
        <IosStorageBar
          driveLabel={
            inspectedDrive.label
              ? `${inspectedDrive.label} (${inspectedDrive.letter}:)`
              : `${isEn ? "Local Disk" : "Ổ đĩa"} (${inspectedDrive.letter}:)`
          }
          totalBytes={inspectedTotalBytes}
          usedBytes={currentUsed}
          reclaimableBytes={inspectedIsSystem ? selectedBytes : 0}
          isEn={isEn}
          headerSlot={
            drives.length >= 2 ? (
              <div className="inline-flex items-center gap-1 rounded-full bg-[var(--fill-tertiary)] p-0.5">
                {drives.map((d) => {
                  const active = inspectedDrive.letter === d.letter;
                  const low = lowSpaceDrives.some((x) => x.letter === d.letter);
                  return (
                    <button
                      key={d.letter}
                      type="button"
                      onClick={() => setInspectedDriveLetter(d.letter)}
                      className={cn(
                        "inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11.5px] font-semibold transition focus:outline-none",
                        active
                          ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-xs"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      )}
                    >
                      <span>{d.letter}:</span>
                      {low && (
                        <span
                          aria-label={isEn ? "Low space" : "Sắp đầy"}
                          className="h-1.5 w-1.5 rounded-full bg-[var(--danger)]"
                        />
                      )}
                    </button>
                  );
                })}
              </div>
            ) : undefined
          }
          rightSlot={
            lowSpaceDrives.length > 0 ? (
              <button
                type="button"
                onClick={() => {
                  setActiveTab("cockpit");
                  setCockpitSubTab("space_diagnosis");
                }}
                className="inline-flex items-center gap-1 rounded-full bg-[var(--warn-soft)] px-2.5 py-0.5 text-[11.5px] font-semibold text-[var(--warn)] hover:opacity-85 transition"
              >
                <AlertTriangle className="h-3 w-3" />
                <span>
                  {isEn ? "Diagnose" : "Phân tích đầy ổ"}
                </span>
              </button>
            ) : undefined
          }
        />
      )}

      {/* 2. Centerpiece Liquid Glass Hero Card (Concept v5.0 1:1 Composition) */}
      {!executing ? (
        <section className="surface-hero-glass rounded-2xl px-6 py-6">
          <div className="relative z-10 flex flex-wrap items-center justify-between gap-5">
            {/* Left + Center: Floating Volumetric 3D Orb + Rolling Metric + Strategy Pill */}
            <div className="flex min-w-0 flex-1 items-center gap-5">
              <LivingCareOrb
                state={orbPhase}
                size={128}
                burstKey={orbBurstKey}
                speedFactor={liveSpeedFactor}
                onClick={handleRescan}
                ariaLabel={isEn ? "Rescan storage" : "Quét lại bộ nhớ"}
              />

              <div className="min-w-0 space-y-2.5">
                <div>
                  <p className="text-[36px] font-bold leading-none tracking-tight text-[var(--text-primary)]">
                    <AnimatedBytesText bytes={selectedBytes} />
                  </p>
                  <p className="mt-1.5 flex items-center gap-1.5 text-[13px] font-medium text-[var(--text-secondary)]">
                    {isVisualScanning ? (
                      <>
                        <span className="inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
                        <span>
                          {isEn
                            ? "Scanning storage & safe caches..."
                            : "Đang quét ổ đĩa & bộ đệm an toàn..."}
                        </span>
                      </>
                    ) : isVisualDone ? (
                      <>
                        <CheckCircle2 className="h-3.5 w-3.5 text-[var(--ok)]" />
                        <span className="text-[var(--ok)]">
                          {isEn
                            ? "Scan complete · ready to reclaim"
                            : "Quét xong · sẵn sàng giải phóng"}
                        </span>
                      </>
                    ) : (
                      <span>
                        {isEn
                          ? "Reclaimable space found"
                          : "Dung lượng có thể giải phóng an toàn"}
                      </span>
                    )}
                  </p>
                </div>

                {/* Strategy Segmented Pill directly beneath metric (Concept 1:1) */}
                <IosSegmentedControl<SolveStrategy>
                  value={strategy}
                  onChange={handleStrategyChange}
                  options={[
                    { id: "CONSERVATIVE", label: isEn ? "Quick" : "Nhẹ nhàng" },
                    { id: "BALANCED", label: isEn ? "Smart" : "Khuyên dùng" },
                    { id: "MAXIMUM", label: isEn ? "Deep" : "Tối đa" },
                  ]}
                />
              </div>
            </div>

            {/* Right: Luminous Vermilion Primary CTA + Subtle Rescan / Vault Controls */}
            <div className="flex shrink-0 flex-col items-end gap-2.5">
              <motion.button
                type="button"
                whileHover={{ scale: 1.02 }}
                whileTap={{ scale: 0.97 }}
                disabled={solving || selectedIds.length === 0}
                onClick={() => void executePlan()}
                className="btn-ios-primary inline-flex items-center justify-center px-6 py-3 text-[14.5px] tracking-tight"
              >
                <span>{isEn ? "Free Space Now" : "Giải phóng ngay"}</span>
              </motion.button>

              <div className="flex items-center gap-3 text-[12px] text-[var(--text-muted)]">
                <button
                  type="button"
                  disabled={solving || executing}
                  onClick={handleRescan}
                  className="inline-flex items-center gap-1 font-medium text-[var(--text-secondary)] hover:text-[var(--accent)] disabled:opacity-40 transition"
                >
                  <RefreshCw
                    className={cn(
                      "h-3 w-3",
                      isVisualScanning && "animate-spin text-[var(--accent)]"
                    )}
                  />
                  <span>{isEn ? "Rescan" : "Quét lại"}</span>
                </button>
                {!plan?.singleDriveMode && (
                  <>
                    <span className="opacity-40">·</span>
                    <button
                      type="button"
                      onClick={() => void handlePickVault()}
                      title={targetRoot || "D:\\DriveShift_Vault"}
                      className="max-w-[155px] truncate font-medium text-[var(--text-secondary)] hover:text-[var(--accent)] transition"
                    >
                      {isEn ? "To " : "Lưu: "}
                      {(targetRoot || "D:\\DriveShift_Vault").replace(
                        /\\DriveShift_Vault$/i,
                        ""
                      )}
                    </button>
                  </>
                )}
              </div>
            </div>
          </div>
        </section>
      ) : (
        /* Live Progress Hero Card with Active Running Orb Vortex */
        <section className="surface-hero-glass rounded-2xl px-6 py-5 space-y-4">
          <div className="relative z-10 flex items-center justify-between gap-4">
            <div className="flex min-w-0 items-center gap-4">
              <LivingCareOrb
                state="running"
                size={92}
                burstKey={orbBurstKey}
                speedFactor={liveSpeedFactor}
              />
              <div className="min-w-0">
                <p className="truncate text-[15.5px] font-semibold text-[var(--text-primary)]">
                  {progress
                    ? isEn
                      ? progress.stepTitleEn
                      : progress.stepTitleVi
                    : isEn
                      ? "Freeing space safely..."
                      : "Đang giải phóng dung lượng..."}
                </p>
                <p className="mt-0.5 text-[12.5px] tabular-nums text-[var(--text-secondary)]">
                  {progress
                    ? `${progressPct}% · ${
                        progress.speedBytesPerSec > 0
                          ? formatSpeed(progress.speedBytesPerSec)
                          : isEn
                            ? "Verifying BLAKE3"
                            : "Đang xác minh BLAKE3"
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
            </div>

            <div className="flex shrink-0 items-center gap-2">
              <button
                type="button"
                onClick={() => void (paused ? resumePlan() : pausePlan())}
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

          <div className="relative z-10 h-2 w-full overflow-hidden rounded-full bg-[var(--fill-tertiary)]">
            <div
              className="h-full rounded-full bg-gradient-to-r from-[#ff6c2c] to-[#ea4e17] transition-all duration-300"
              style={{ width: `${Math.max(4, progressPct)}%` }}
            />
          </div>
        </section>
      )}

      {/* Calm Completion Banner with 1-Tap Undo */}
      {lastReport && !executing && (
        <div className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-2xl px-5 py-3.5">
          <div className="flex items-center gap-3">
            <IosGlassIcon active>
              <CheckCircle2 className="h-4 w-4 text-[var(--ok)]" />
            </IosGlassIcon>
            <div>
              <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                {lastReport.cancelled
                  ? isEn
                    ? "Stopped safely"
                    : "Đã dừng an toàn"
                  : isEn
                    ? `Freed ${formatBytes(lastReport.totalReclaimedBytes)}`
                    : `Đã giải phóng ${formatBytes(lastReport.totalReclaimedBytes)}`}
              </p>
              <p className="text-[12px] text-[var(--text-secondary)]">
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
              className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-1.5 text-[12.5px]"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              <span>{isEn ? "Undo" : "Hoàn tác"}</span>
            </button>
          )}
        </div>
      )}

      {/* 3. Concept Monochrome Frosted-Glass Recommendations List */}
      <IosSection
        footer={
          isEn
            ? "Toggle off anything you prefer to keep untouched. Deleted caches always go to Windows Recycle Bin."
            : "Gạt tắt bất kỳ mục nào bạn muốn giữ nguyên. Bộ đệm và rác luôn được đưa vào Thùng rác Windows."
        }
      >
        {!plan || plan.steps.length === 0 ? (
          <div className="px-5 py-7 text-center text-[14px] text-[var(--text-secondary)]">
            {solving || isVisualScanning
              ? isEn
                ? "Scanning safe optimization opportunities..."
                : "Đang phân tích các mục tối ưu an toàn..."
              : isEn
                ? "Your system drive looks super clean!"
                : "Ổ hệ thống của bạn hiện rất gọn gàng!"}
          </div>
        ) : (
          plan.steps.map((step) => {
            const checked = selectedSet.has(step.id);
            return (
              <IosListRow
                key={step.id}
                icon={stepGlassIcon(step, false)}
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

      {/* 4. Quick Everyday Tools — Monochrome Glass Consistency */}
      <IosSection title={isEn ? "Deep Optimizers" : "Công cụ chuyên sâu"}>
        {recycleBinSummary && recycleBinSummary.totalBytes >= 500 * 1024 * 1024 && (
          <IosListRow
            icon={
              <IosGlassIcon>
                <Trash2 className="h-4 w-4" />
              </IosGlassIcon>
            }
            title={
              isEn
                ? "Windows Recycle Bin & Dev Build Caches"
                : "Thùng rác Windows & Rác biên dịch Dev"
            }
            subtitle={
              isEn
                ? `${recycleBinSummary.totalItems.toLocaleString()} item(s) waiting in Recycle Bin`
                : `${recycleBinSummary.totalItems.toLocaleString()} mục đang nằm trong Thùng rác các ổ đĩa`
            }
            value={formatBytes(recycleBinSummary.totalBytes)}
            chevron
            onClick={() => {
              setActiveTab("cockpit");
              setCockpitSubTab("space_diagnosis");
            }}
          />
        )}
        <IosListRow
          icon={
            <IosGlassIcon>
              <Globe className="h-4 w-4" />
            </IosGlassIcon>
          }
          title={
            isEn
              ? "Browser Cleaner & SQLite Speedup"
              : "Dọn Trình duyệt & Tối ưu SQLite"
          }
          subtitle={
            isEn
              ? "Vivaldi, Chrome, Edge, Brave, Firefox — keeps passwords & bookmarks safe"
              : "Vivaldi, Chrome, Edge, Brave, Firefox — bảo vệ tuyệt đối mật khẩu & dấu trang"
          }
          chevron
          onClick={() => {
            setActiveTab("cockpit");
            setCockpitSubTab("browsers");
          }}
        />
        <IosListRow
          icon={
            <IosGlassIcon>
              <Gamepad2 className="h-4 w-4" />
            </IosGlassIcon>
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
            <IosGlassIcon>
              <Images className="h-4 w-4" />
            </IosGlassIcon>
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
            <IosGlassIcon>
              <Archive className="h-4 w-4" />
            </IosGlassIcon>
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
