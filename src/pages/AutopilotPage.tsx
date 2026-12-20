import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion } from "motion/react";
import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  Code2,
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
  ShieldCheck,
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

/** Crisp Unboxed Row Icon (no repetitive square template box around every cleanup item) */
function stepRowIcon(step: AutopilotPlanStep) {
  const cls = "h-[17px] w-[17px] shrink-0 text-[var(--text-muted)]";
  switch (step.kind.type) {
    case "CLEAN_SAFE_CACHE":
      return <Trash2 className={cls} strokeWidth={1.75} />;
    case "CLEAN_LEFTOVER_FOLDER":
      return <FolderX className={cls} strokeWidth={1.75} />;
    case "COMPRESS_FOLDER_LZX":
      return <Archive className={cls} strokeWidth={1.75} />;
    case "HARDLINK_DUPLICATES":
      return <Layers className={cls} strokeWidth={1.75} />;
    case "RELOCATE_FOLDER":
      return <FolderOpen className={cls} strokeWidth={1.75} />;
    case "CLEAN_BROWSER_CACHE":
      return <Globe className={cls} strokeWidth={1.75} />;
    case "PURGE_DEV_ARTIFACT":
      return <Code2 className={cls} strokeWidth={1.75} />;
    case "EMPTY_RECYCLE_BIN":
      return <Trash2 className={cls} strokeWidth={1.75} />;
  }
}

/** Clean Typographic Safety Label (zero pill-box clutter — crisp dot + clear meaning) */
function stepSafetyLabel(
  step: AutopilotPlanStep,
  isEn: boolean,
  permanentDeleteJunk: boolean
) {
  if (step.kind.type === "EMPTY_RECYCLE_BIN") {
    return (
      <span className="inline-flex items-center gap-1 font-medium text-[var(--warn)]">
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--warn)]" />
        {isEn ? "Permanent" : "Xóa vĩnh viễn"}
      </span>
    );
  }
  if (step.requiresAppClose) {
    return (
      <span className="inline-flex items-center gap-1 font-medium text-[var(--warn)]">
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--warn)]" />
        {isEn ? "Close app first" : "Cần đóng app"}
      </span>
    );
  }
  switch (step.kind.type) {
    case "CLEAN_SAFE_CACHE":
    case "CLEAN_BROWSER_CACHE":
      return permanentDeleteJunk ? (
        <span className="inline-flex items-center gap-1 font-medium text-[var(--warn)]">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--warn)]" />
          {isEn ? "Delete directly" : "Xóa sạch ngay"}
        </span>
      ) : (
        <span className="inline-flex items-center gap-1 font-medium text-[var(--ok)]">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--ok)]" />
          {isEn ? "Recycle Bin" : "Thùng rác"}
        </span>
      );
    case "CLEAN_LEFTOVER_FOLDER":
      return (
        <span className="inline-flex items-center gap-1 font-medium text-[var(--ok)]">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--ok)]" />
          {isEn ? "Recycle Bin" : "Thùng rác"}
        </span>
      );
    case "RELOCATE_FOLDER":
      return (
        <span className="inline-flex items-center gap-1 font-medium text-[var(--text-secondary)]">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--text-muted)]" />
          {isEn ? "Move · 1-tap Undo" : "Chuyển ổ · Hoàn tác"}
        </span>
      );
    case "COMPRESS_FOLDER_LZX":
    case "HARDLINK_DUPLICATES":
      return (
        <span className="inline-flex items-center gap-1 font-medium text-[var(--ok)]">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--ok)]" />
          {isEn ? "Lossless" : "Không mất file"}
        </span>
      );
    case "PURGE_DEV_ARTIFACT":
      return (
        <span className="inline-flex items-center gap-1 font-medium text-[var(--text-secondary)]">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--text-muted)]" />
          {isEn ? "Rebuildable" : "Dựng lại được"}
        </span>
      );
  }
}

function isJunkStep(step: AutopilotPlanStep): boolean {
  return (
    step.kind.type === "CLEAN_SAFE_CACHE" ||
    step.kind.type === "CLEAN_BROWSER_CACHE" ||
    step.kind.type === "CLEAN_LEFTOVER_FOLDER" ||
    step.kind.type === "PURGE_DEV_ARTIFACT" ||
    step.kind.type === "EMPTY_RECYCLE_BIN"
  );
}

export function AutopilotPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const bootstrap = useAppStore((s) => s.bootstrap);
  const bootstrapApp = useAppStore((s) => s.bootstrapApp);
  const drives = useAppStore((s) => s.drives);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const setTargetRoot = useAppStore((s) => s.setTargetRoot);
  const sourceDrive = useAppStore((s) => s.autopilotSourceDrive);
  const setSourceDrive = useAppStore((s) => s.setAutopilotSourceDrive);
  const strategy = useAppStore((s) => s.autopilotStrategy);
  const setStrategy = useAppStore((s) => s.setAutopilotStrategy);
  const permanentDeleteJunk = useAppStore(
    (s) => s.autopilotPermanentDeleteJunk
  );
  const setPermanentDeleteJunk = useAppStore(
    (s) => s.setAutopilotPermanentDeleteJunk
  );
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
    if (!bootstrap && drives.length === 0) {
      void bootstrapApp();
    }
  }, [bootstrap, drives.length, bootstrapApp]);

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

  const activeDriveLetter = useMemo(() => {
    const clean = sourceDrive.replace(/[^a-zA-Z]/g, "").slice(0, 1).toUpperCase();
    return clean || sysDrive?.letter || "C";
  }, [sourceDrive, sysDrive]);

  const inspectedDrive = useMemo(
    () =>
      drives.find((d) => d.letter === activeDriveLetter) ?? sysDrive ?? null,
    [drives, activeDriveLetter, sysDrive]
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

  const selectedBreakdown = useMemo(() => {
    let relocateBytes = 0;
    let recycleBytes = 0;
    let inPlaceBytes = 0;
    let directBytes = 0;
    if (!plan) {
      return {
        totalBytes: 0,
        relocateBytes,
        recycleBytes,
        inPlaceBytes,
        directBytes,
      };
    }
    for (const s of plan.steps) {
      if (!selectedSet.has(s.id)) continue;
      switch (s.kind.type) {
        case "RELOCATE_FOLDER":
          relocateBytes += s.reclaimableBytes;
          break;
        case "CLEAN_SAFE_CACHE":
        case "CLEAN_LEFTOVER_FOLDER":
        case "CLEAN_BROWSER_CACHE":
          recycleBytes += s.reclaimableBytes;
          break;
        case "COMPRESS_FOLDER_LZX":
        case "HARDLINK_DUPLICATES":
          inPlaceBytes += s.reclaimableBytes;
          break;
        case "PURGE_DEV_ARTIFACT":
        case "EMPTY_RECYCLE_BIN":
          directBytes += s.reclaimableBytes;
          break;
      }
    }
    return {
      totalBytes: relocateBytes + recycleBytes + inPlaceBytes + directBytes,
      relocateBytes,
      recycleBytes,
      inPlaceBytes,
      directBytes,
    };
  }, [plan, selectedSet]);

  const selectedBytes = selectedBreakdown.totalBytes;

  const junkSteps = useMemo(
    () => (plan?.steps ?? []).filter(isJunkStep),
    [plan]
  );
  const moveSteps = useMemo(
    () => (plan?.steps ?? []).filter((s) => !isJunkStep(s)),
    [plan]
  );
  const selectedJunkIds = useMemo(
    () => junkSteps.filter((s) => selectedSet.has(s.id)).map((s) => s.id),
    [junkSteps, selectedSet]
  );
  const selectedJunkBytes = useMemo(
    () =>
      junkSteps
        .filter((s) => selectedSet.has(s.id))
        .reduce((acc, s) => acc + s.reclaimableBytes, 0),
    [junkSteps, selectedSet]
  );
  const selectedMoveIds = useMemo(
    () => moveSteps.filter((s) => selectedSet.has(s.id)).map((s) => s.id),
    [moveSteps, selectedSet]
  );
  const selectedMoveBytes = useMemo(
    () =>
      moveSteps
        .filter((s) => selectedSet.has(s.id))
        .reduce((acc, s) => acc + s.reclaimableBytes, 0),
    [moveSteps, selectedSet]
  );
  const hasActualRelocate = useMemo(
    () => moveSteps.some((s) => s.kind.type === "RELOCATE_FOLDER"),
    [moveSteps]
  );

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

  const handleDriveSwitch = (letter: string) => {
    if (executing) return;
    const nextDrive = `${letter.toUpperCase()}:`;
    setSourceDrive(nextDrive);
    startVisualScanSweep();
    void solvePlan({ sourceDrive: nextDrive, targetGb: 0 });
  };

  const handleStrategyChange = (next: SolveStrategy) => {
    setStrategy(next);
    startVisualScanSweep();
    void solvePlan({
      sourceDrive: `${activeDriveLetter}:`,
      strategy: next,
      targetGb: 0,
    });
  };

  const handleRescan = () => {
    if (solving || executing) return;
    startVisualScanSweep();
    void solvePlan({ sourceDrive: `${activeDriveLetter}:`, targetGb: 0 });
  };

  const inspectedTotalBytes = inspectedDrive?.totalBytes ?? 1;
  const planMatchesDrive = Boolean(
    plan &&
      plan.sourceDrive
        .toUpperCase()
        .startsWith(activeDriveLetter.toUpperCase())
  );
  const currentFree =
    planMatchesDrive && plan
      ? plan.currentFreeBytes
      : (inspectedDrive?.freeBytes ?? 0);
  const currentUsed = Math.max(0, inspectedTotalBytes - currentFree);
  const activeVaultPath = plan?.targetVaultRoot || targetRoot;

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
    <div className="space-y-6">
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
          reclaimableBytes={planMatchesDrive ? selectedBytes : 0}
          isEn={isEn}
          headerSlot={
            drives.length >= 2 ? (
              <div className="inline-flex items-center gap-0.5 rounded-[7px] bg-[var(--fill-tertiary)] p-[2px]">
                {drives.map((d) => {
                  const active = inspectedDrive.letter === d.letter;
                  const low = lowSpaceDrives.some((x) => x.letter === d.letter);
                  return (
                    <button
                      key={d.letter}
                      type="button"
                      disabled={executing}
                      onClick={() => handleDriveSwitch(d.letter)}
                      className={cn(
                        "inline-flex items-center gap-1 rounded-[5px] px-2 py-0.5 text-[11.5px] font-semibold transition focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50",
                        active
                          ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-[0_1px_2px_rgba(0,0,0,0.1)]"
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
                className="inline-flex items-center gap-1 text-[11.5px] font-semibold text-[var(--warn)] hover:underline focus:outline-none focus-visible:underline transition"
              >
                <AlertTriangle className="h-3.5 w-3.5" />
                <span>
                  {isEn ? "Diagnose" : "Phân tích đầy ổ"}
                </span>
              </button>
            ) : undefined
          }
        />
      )}

      {/* 2. Flagship Hero Panel — Crisp Desktop Geometry (12px radius, clean divider, zero neon) */}
      {!executing ? (
        <section className="surface-hero-glass rounded-[12px]">
          <div className="relative z-10 flex flex-wrap items-center justify-between gap-6 px-6 py-5">
            {/* Left + Center: Live Storage-Ring Volumetric Orb + Estimate & Free-Space Projection */}
            <div className="flex min-w-0 flex-1 items-center gap-6">
              <LivingCareOrb
                state={orbPhase}
                size={114}
                burstKey={orbBurstKey}
                speedFactor={liveSpeedFactor}
                usedRatio={
                  inspectedTotalBytes > 0
                    ? currentUsed / inspectedTotalBytes
                    : 0
                }
                reclaimRatio={
                  planMatchesDrive && inspectedTotalBytes > 0
                    ? selectedBytes / inspectedTotalBytes
                    : 0
                }
                onClick={handleRescan}
                ariaLabel={isEn ? "Rescan storage" : "Quét lại bộ nhớ"}
              />

              <div className="min-w-0 space-y-1.5">
                <p className="flex items-center gap-1.5 text-[12px] font-semibold tracking-[0.005em] text-[var(--text-secondary)]">
                  {isVisualScanning ? (
                    <>
                      <span className="inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
                      <span className="text-[var(--accent)]">
                        {isEn
                          ? `Scanning drive ${activeDriveLetter}:...`
                          : `Đang quét ổ ${activeDriveLetter}:...`}
                      </span>
                    </>
                  ) : isVisualDone ? (
                    <>
                      <CheckCircle2 className="h-3.5 w-3.5 text-[var(--ok)]" />
                      <span className="text-[var(--ok)]">
                        {isEn
                          ? `Drive ${activeDriveLetter}: ready · Estimated reclaim`
                          : `Quét xong ổ ${activeDriveLetter}: · Ước tính giải phóng`}
                      </span>
                    </>
                  ) : (
                    <span>
                      {isEn
                        ? `Estimated reclaim · Drive ${activeDriveLetter}:`
                        : `Ước tính giải phóng · Ổ ${activeDriveLetter}:`}
                    </span>
                  )}
                </p>

                <div className="flex flex-wrap items-baseline gap-2.5">
                  <p className="font-display text-[38px] font-bold leading-none tracking-[-0.025em] text-[var(--text-primary)] tabular-nums">
                    <AnimatedBytesText
                      bytes={selectedBytes}
                      prefix={selectedBytes > 0 ? "~" : ""}
                    />
                  </p>
                  {plan && plan.steps.length > 0 && (
                    <span className="text-[12.5px] font-medium tabular-nums text-[var(--text-muted)]">
                      · {selectedIds.length}/{plan.steps.length}{" "}
                      {isEn ? "items" : "mục"}
                    </span>
                  )}
                </div>

                {/* Customer Q5: Clear Before -> After Free-Space Improvement */}
                <p className="flex flex-wrap items-center gap-1.5 pt-0.5 text-[13px] tabular-nums text-[var(--text-secondary)]">
                  {selectedBytes > 0 ? (
                    <>
                      <span>
                        {isEn ? "Free space:" : "Dung lượng trống:"}{" "}
                        <strong className="font-semibold text-[var(--text-primary)]">
                          {formatBytes(currentFree)}
                        </strong>
                      </span>
                      <span className="text-[var(--text-muted)]">→</span>
                      <strong className="font-semibold text-[var(--ok)]">
                        {formatBytes(currentFree + selectedBytes)}
                      </strong>
                      {currentFree > 0 && (
                        <span className="text-[12px] text-[var(--text-muted)]">
                          (+{Math.round((selectedBytes / currentFree) * 100)}%)
                        </span>
                      )}
                    </>
                  ) : (
                    <span>
                      {isEn
                        ? `Currently ${formatBytes(currentFree)} free on drive ${activeDriveLetter}:`
                        : `Hiện còn trống ${formatBytes(currentFree)} trên ổ ${activeDriveLetter}:`}
                    </span>
                  )}
                </p>
                {/* Crystal-clear 1-line destination breakdown answering "Where does my data go?" */}
                {selectedBytes > 0 && (() => {
                  const shortVault = (activeVaultPath || "D:").replace(
                    /\\DriveShift_Vault$/i,
                    ""
                  );
                  const parts: string[] = [];
                  if (selectedBreakdown.relocateBytes > 0) {
                    parts.push(
                      isEn
                        ? `Move to ${shortVault}: ${formatBytes(selectedBreakdown.relocateBytes)}`
                        : `Chuyển sang ${shortVault}: ${formatBytes(selectedBreakdown.relocateBytes)}`
                    );
                  }
                  if (selectedBreakdown.recycleBytes > 0) {
                    parts.push(
                      permanentDeleteJunk
                        ? isEn
                          ? `Delete junk: ${formatBytes(selectedBreakdown.recycleBytes)}`
                          : `Xóa rác: ${formatBytes(selectedBreakdown.recycleBytes)}`
                        : isEn
                          ? `To Recycle Bin: ${formatBytes(selectedBreakdown.recycleBytes)}`
                          : `Vào Thùng rác: ${formatBytes(selectedBreakdown.recycleBytes)}`
                    );
                  }
                  if (selectedBreakdown.inPlaceBytes > 0) {
                    parts.push(
                      isEn
                        ? `Compress in place: ${formatBytes(selectedBreakdown.inPlaceBytes)}`
                        : `Nén tại chỗ: ${formatBytes(selectedBreakdown.inPlaceBytes)}`
                    );
                  }
                  if (selectedBreakdown.directBytes > 0) {
                    parts.push(
                      isEn
                        ? `Direct clean: ${formatBytes(selectedBreakdown.directBytes)}`
                        : `Dọn trực tiếp: ${formatBytes(selectedBreakdown.directBytes)}`
                    );
                  }
                  if (
                    selectedBreakdown.relocateBytes === 0 &&
                    selectedBreakdown.recycleBytes > 0 &&
                    parts.length === 1
                  ) {
                    parts.push(
                      isEn ? "nothing moved to D:" : "không ghi sang ổ khác"
                    );
                  }
                  return parts.length > 0 ? (
                    <p className="text-[11.5px] tabular-nums text-[var(--text-muted)]">
                      {parts.join(" · ")}
                    </p>
                  ) : null;
                })()}
              </div>
            </div>

            {/* Right: THE Single Luminous Vermilion CTA + Quiet Utility Links */}
            <div className="flex shrink-0 flex-col items-end gap-2">
              <motion.button
                type="button"
                whileHover={
                  solving || selectedIds.length === 0 ? undefined : { scale: 1.015 }
                }
                whileTap={
                  solving || selectedIds.length === 0 ? undefined : { scale: 0.975 }
                }
                disabled={solving || selectedIds.length === 0}
                onClick={() => void executePlan()}
                className="btn-ios-primary inline-flex items-center justify-center px-6 py-2.5 text-[14px] tracking-[-0.01em] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60 focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--bg-card)]"
              >
                <span>
                  {selectedMoveIds.length === 0 && selectedJunkIds.length > 0
                    ? isEn
                      ? "Clean Junk Now"
                      : "Dọn rác ngay"
                    : selectedJunkIds.length === 0 && selectedMoveIds.length > 0
                      ? hasActualRelocate
                        ? isEn
                          ? `Move to ${(activeVaultPath || "D:").replace(/\\DriveShift_Vault$/i, "")}`
                          : `Chuyển sang ${(activeVaultPath || "D:").replace(/\\DriveShift_Vault$/i, "")}`
                        : isEn
                          ? "Optimize In-Place"
                          : "Tối ưu tại chỗ"
                      : isEn
                        ? "Free Space Now"
                        : "Giải phóng tất cả"}
                </span>
              </motion.button>

              <div className="flex items-center gap-2.5 text-[11.5px] text-[var(--text-muted)]">
                <button
                  type="button"
                  disabled={solving || executing}
                  onClick={handleRescan}
                  className="inline-flex items-center gap-1 font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] focus:outline-none focus-visible:underline disabled:opacity-40 transition"
                >
                  <RefreshCw
                    className={cn(
                      "h-3 w-3",
                      isVisualScanning && "animate-spin text-[var(--accent)]"
                    )}
                  />
                  <span>{isEn ? "Rescan" : "Quét lại"}</span>
                </button>
                {!plan?.singleDriveMode &&
                  Boolean(activeVaultPath) &&
                  selectedBreakdown.relocateBytes > 0 && (
                    <>
                      <span className="opacity-35">·</span>
                      <button
                        type="button"
                        onClick={() => void handlePickVault()}
                        title={activeVaultPath}
                        className="max-w-[165px] truncate font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] focus:outline-none focus-visible:underline transition"
                      >
                        {isEn ? "Move to: " : "Chuyển tới: "}
                        {activeVaultPath.replace(/\\DriveShift_Vault$/i, "")}
                      </button>
                    </>
                  )}
              </div>
            </div>
          </div>

          {/* Dedicated Hero Control Bar: Mode Selector + Concise Mode Explanation */}
          <div className="hairline-t relative z-10 flex flex-wrap items-center justify-between gap-3 bg-[var(--bg-elevated)]/45 px-6 py-3">
            <IosSegmentedControl<SolveStrategy>
              value={strategy}
              onChange={handleStrategyChange}
              options={[
                { id: "CONSERVATIVE", label: isEn ? "Quick" : "Nhẹ nhàng" },
                { id: "BALANCED", label: isEn ? "Smart" : "Khuyên dùng" },
                { id: "MAXIMUM", label: isEn ? "Deep" : "Tối đa" },
              ]}
            />
            <p className="text-[12px] text-[var(--text-secondary)]">
              {strategy === "CONSERVATIVE"
                ? isEn
                  ? "Temp caches & leftovers to Recycle Bin only · zero folder moves"
                  : "Chỉ dọn rác tạm vào Thùng rác · không di chuyển thư mục"
                : strategy === "BALANCED"
                  ? isEn
                    ? "Safe clean + relocate heavy dev/app folders with BLAKE3 verify"
                    : "Dọn rác + chuyển thư mục nặng an toàn (kiểm định BLAKE3)"
                  : isEn
                    ? "Deep reclaim · adds in-place NTFS compression, duplicates & Trash"
                    : "Khai thác tối đa · gồm nén tại chỗ không mất file & Thùng rác"}
            </p>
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
        <div className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-[12px] px-5 py-3.5">
          <div className="flex items-center gap-3">
            <CheckCircle2 className="h-5 w-5 shrink-0 text-[var(--ok)]" />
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
              className="btn-ios-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 text-[12.5px]"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              <span>{isEn ? "Undo" : "Hoàn tác"}</span>
            </button>
          )}
        </div>
      )}

      {/* Reassuring Safety Guarantee Strip (Answers Customer Q3 & Q4 before clicking) */}
      <div className="flex items-center gap-2 px-1 text-[12px] text-[var(--text-secondary)]">
        <ShieldCheck className="h-4 w-4 shrink-0 text-[var(--ok)]" />
        <span>
          {isEn
            ? "Personal files, photos & passwords are never deleted · Junk cleaning stays strictly on this drive · Folder moves are BLAKE3-verified & 1-click reversible."
            : "Tài liệu cá nhân, ảnh và mật khẩu tuyệt đối không bị xóa · Dọn rác không ghi sang ổ khác · Chuyển thư mục xác minh BLAKE3 & hoàn tác 1 chạm."}
        </span>
      </div>

      {/* 3A. SECTION 1 — JUNK CLEANUP ONLY (Zero cross-drive moves!) */}
      {!plan && (solving || isVisualScanning) ? (
        <IosSection
          stepNumber="01"
          title={
            isEn
              ? `Junk Cleanup on Drive ${activeDriveLetter}:`
              : `Dọn rác trên ổ ${activeDriveLetter}:`
          }
        >
          <div className="divide-y divide-[var(--border-subtle)]">
            {[0, 1, 2, 3].map((idx) => (
              <div
                key={idx}
                className="flex items-center justify-between gap-4 px-4 py-3.5"
              >
                <div className="flex flex-1 items-center gap-3.5">
                  <span className="h-5 w-5 shrink-0 animate-pulse rounded-md bg-[var(--fill-tertiary)]" />
                  <div className="flex-1 space-y-2">
                    <span className="block h-3.5 w-44 animate-pulse rounded-md bg-[var(--fill-tertiary)]" />
                    <span className="block h-2.5 w-72 max-w-full animate-pulse rounded-md bg-[var(--fill-tertiary)]/75" />
                  </div>
                </div>
                <span className="h-5 w-14 animate-pulse rounded-full bg-[var(--fill-tertiary)]" />
              </div>
            ))}
          </div>
        </IosSection>
      ) : !plan || (junkSteps.length === 0 && moveSteps.length === 0) ? (
        <IosSection
          stepNumber="01"
          title={
            isEn
              ? `Junk Cleanup on Drive ${activeDriveLetter}:`
              : `Dọn rác trên ổ ${activeDriveLetter}:`
          }
        >
          <div className="space-y-3 px-5 py-7 text-center text-[13.5px] text-[var(--text-secondary)]">
            {solving || isVisualScanning ? (
              <p>
                {isEn
                  ? `Scanning drive ${activeDriveLetter}: for safe optimizations...`
                  : `Đang phân tích các mục tối ưu an toàn trên ổ ${activeDriveLetter}:...`}
              </p>
            ) : (
              <>
                <p className="font-medium text-[var(--text-primary)]">
                  {strategy === "CONSERVATIVE"
                    ? isEn
                      ? `Drive ${activeDriveLetter}: has no temporary caches to clean in Quick mode.`
                      : `Ổ ${activeDriveLetter}: hiện không có bộ đệm rác tạm ở mức Nhẹ nhàng.`
                    : isEn
                      ? `Drive ${activeDriveLetter}: looks clean in this mode!`
                      : `Ổ ${activeDriveLetter}: hiện rất gọn gàng ở chế độ này!`}
                </p>
                <div className="flex flex-wrap items-center justify-center gap-2 pt-0.5">
                  {strategy !== "MAXIMUM" && (
                    <button
                      type="button"
                      onClick={() =>
                        handleStrategyChange(
                          strategy === "CONSERVATIVE" ? "BALANCED" : "MAXIMUM"
                        )
                      }
                      className="btn-ios-secondary px-4 py-1.5 text-[12.5px]"
                    >
                      {strategy === "CONSERVATIVE"
                        ? isEn
                          ? "Try Smart mode"
                          : "Thử mức Khuyên dùng"
                        : isEn
                          ? "Try Deep mode"
                          : "Thử mức Tối đa"}
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      setActiveTab("cockpit");
                      setCockpitSubTab("space_diagnosis");
                    }}
                    className="btn-ios-secondary px-4 py-1.5 text-[12.5px]"
                  >
                    {isEn
                      ? `Inspect Drive ${activeDriveLetter}: breakdown`
                      : `Phân tích chi tiết ổ ${activeDriveLetter}:`}
                  </button>
                </div>
              </>
            )}
          </div>
        </IosSection>
      ) : (
        <>
          <IosSection
            stepNumber="01"
            title={
              isEn
                ? `Junk Cleanup on Drive ${activeDriveLetter}:`
                : `Dọn rác trên ổ ${activeDriveLetter}:`
            }
            count={junkSteps.length}
            badge={
              junkSteps.length > 0 ? (
                <span
                  className={cn(
                    "text-[12px] font-semibold",
                    permanentDeleteJunk
                      ? "text-[var(--warn)]"
                      : "text-[var(--ok)]"
                  )}
                >
                  ●{" "}
                  {permanentDeleteJunk
                    ? isEn
                      ? "Direct delete"
                      : "Xóa thẳng"
                    : isEn
                      ? "Recycle Bin"
                      : "Vào Thùng rác"}
                </span>
              ) : undefined
            }
            subtitle={
              junkSteps.length === 0
                ? undefined
                : permanentDeleteJunk
                  ? isEn
                    ? "Temporary OS & browser caches are deleted directly to free space immediately; app leftovers still move to Recycle Bin. Never writes to another drive."
                    : "Bộ đệm tạm (GPU, Temp, trình duyệt) sẽ xóa thẳng để trống ổ tức thì; tàn dư app cũ vẫn đưa vào Thùng rác. Tuyệt đối không ghi sang ổ khác."
                  : isEn
                    ? "Temporary caches & leftovers move safely to Windows Recycle Bin (recoverable anytime). Zero bytes written to another drive."
                    : "Bộ đệm tạm và tàn dư được đưa an toàn vào Thùng rác Windows (khôi phục được bất kỳ lúc nào). Tuyệt đối không ghi dữ liệu sang ổ đĩa khác."
            }
            action={
              junkSteps.length > 0 ? (
                <div className="flex flex-wrap items-center gap-2">
                  {/* Inline Trash vs Permanent Delete mode selector */}
                  <div className="inline-flex items-center rounded-[8px] bg-[var(--fill-tertiary)] p-[2px] text-[12px] font-semibold">
                    <button
                      type="button"
                      disabled={executing}
                      onClick={() => setPermanentDeleteJunk(false)}
                      className={cn(
                        "rounded-[6px] px-2.5 py-1 transition focus:outline-none",
                        !permanentDeleteJunk
                          ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-[0_1px_2px_rgba(0,0,0,0.1)]"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      )}
                    >
                      {isEn ? "Recycle Bin" : "Vào Thùng rác"}
                    </button>
                    <button
                      type="button"
                      disabled={executing}
                      onClick={() => setPermanentDeleteJunk(true)}
                      className={cn(
                        "rounded-[6px] px-2.5 py-1 transition focus:outline-none",
                        permanentDeleteJunk
                          ? "bg-[var(--seg-active)] text-[var(--warn)] shadow-[0_1px_2px_rgba(0,0,0,0.1)]"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      )}
                    >
                      {isEn ? "Delete directly" : "Xóa sạch ngay"}
                    </button>
                  </div>

                  {selectedJunkIds.length > 0 && (
                    <button
                      type="button"
                      disabled={solving || executing}
                      onClick={() =>
                        void executePlan({
                          stepIdsOverride: selectedJunkIds,
                          permanentDeleteJunk,
                        })
                      }
                      className="btn-ios-secondary px-3 py-1.5 text-[12px] tabular-nums disabled:opacity-40"
                    >
                      {isEn
                        ? `Clean junk (${formatBytes(selectedJunkBytes)})`
                        : `Dọn rác (${formatBytes(selectedJunkBytes)})`}
                    </button>
                  )}
                </div>
              ) : undefined
            }
          >
            {junkSteps.length === 0 ? (
              <div className="px-4 py-4 text-[13px] text-[var(--text-secondary)]">
                {isEn
                  ? `Drive ${activeDriveLetter}: has no temporary junk files waiting to be cleaned.`
                  : `Ổ ${activeDriveLetter}: hiện đã sạch, không có tệp rác tạm nào cần dọn.`}
              </div>
            ) : (
              junkSteps.map((step) => {
                const checked = selectedSet.has(step.id);
                return (
                  <IosListRow
                    key={step.id}
                    icon={stepRowIcon(step)}
                    title={isEn ? step.titleEn : step.titleVi}
                    subtitle={
                      <span className="inline-flex min-w-0 max-w-full items-center gap-1.5">
                        {stepSafetyLabel(step, isEn, permanentDeleteJunk)}
                        <span className="opacity-40">·</span>
                        <span className="truncate">
                          {isEn ? step.reasonEn : step.reasonVi}
                        </span>
                      </span>
                    }
                    singleLineSubtitle
                    dimmed={!checked}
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

          {/* 3B. SECTION 2 — RELOCATE TO D: OR LOSSLESS IN-PLACE OPTIMIZE (Never deletes data!) */}
          {moveSteps.length > 0 && (() => {
            const shortVault = (activeVaultPath || "D:").replace(
              /\\DriveShift_Vault$/i,
              ""
            );
            return (
              <IosSection
                stepNumber="02"
                title={
                  hasActualRelocate
                    ? isEn
                      ? `Move Heavy Folders to ${shortVault}`
                      : `Chuyển thư mục nặng sang ${shortVault}`
                    : isEn
                      ? `Lossless In-Place Optimization on Drive ${activeDriveLetter}:`
                      : `Tối ưu tại chỗ trên ổ ${activeDriveLetter}:`
                }
                count={moveSteps.length}
                badge={
                  <span className="text-[12px] font-semibold text-[var(--ok)]">
                    ●{" "}
                    {hasActualRelocate
                      ? isEn
                        ? "Zero deletion"
                        : "Không xóa dữ liệu"
                      : isEn
                        ? "Zero data loss"
                        : "Không mất file"}
                  </span>
                }
                subtitle={
                  hasActualRelocate
                    ? isEn
                      ? `Folders relocate to ${activeVaultPath || "D:\\DriveShift_Vault"} (BLAKE3 byte-verified) with a transparent NTFS Junction — apps keep running and undo in 1 click under Moved.`
                      : `Thư mục chuyển sang ${activeVaultPath || "D:\\DriveShift_Vault"} (xác minh từng byte BLAKE3) kèm liên kết NTFS Junction — app vẫn chạy bình thường và hoàn tác 1 chạm ở mục Đã chuyển.`
                    : isEn
                      ? "Lossless NTFS WOF compression & BLAKE3 hardlinks shrink disk usage right in place without moving or deleting files."
                      : "Nén NTFS WOF trong suốt và gộp bản sao BLAKE3 giúp giảm dung lượng ngay tại chỗ mà không xóa hay di chuyển tệp."
                }
                action={
                  <div className="flex flex-wrap items-center gap-2">
                    {hasActualRelocate && Boolean(activeVaultPath) && (
                      <button
                        type="button"
                        disabled={executing}
                        onClick={() => void handlePickVault()}
                        title={activeVaultPath}
                        className="rounded-[7px] px-2.5 py-1 text-[12px] font-semibold text-[var(--accent)] hover:bg-[var(--accent-soft)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/40 transition"
                      >
                        {isEn
                          ? `Change target (${shortVault})`
                          : `Đổi đích (${shortVault})`}
                      </button>
                    )}
                    {selectedMoveIds.length > 0 && (
                      <button
                        type="button"
                        disabled={solving || executing}
                        onClick={() =>
                          void executePlan({
                            stepIdsOverride: selectedMoveIds,
                            permanentDeleteJunk: false,
                          })
                        }
                        className="btn-ios-secondary px-3 py-1.5 text-[12px] tabular-nums disabled:opacity-40"
                      >
                        {hasActualRelocate
                          ? isEn
                            ? `Move to ${shortVault} (${formatBytes(selectedMoveBytes)})`
                            : `Chuyển sang ${shortVault} (${formatBytes(selectedMoveBytes)})`
                          : isEn
                            ? `Optimize (${formatBytes(selectedMoveBytes)})`
                            : `Tối ưu (${formatBytes(selectedMoveBytes)})`}
                      </button>
                    )}
                  </div>
                }
              >
                {moveSteps.map((step) => {
                  const checked = selectedSet.has(step.id);
                  return (
                    <IosListRow
                      key={step.id}
                      icon={stepRowIcon(step)}
                      title={isEn ? step.titleEn : step.titleVi}
                      subtitle={
                        <span className="inline-flex min-w-0 max-w-full items-center gap-1.5">
                          {stepSafetyLabel(step, isEn, false)}
                          <span className="opacity-40">·</span>
                          <span className="truncate">
                            {isEn ? step.reasonEn : step.reasonVi}
                          </span>
                        </span>
                      }
                      singleLineSubtitle
                      dimmed={!checked}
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
                })}
              </IosSection>
            );
          })()}
        </>
      )}

      {/* 4. Secondary Quick Tools — Level-3 Recessed Surface for Clear Visual Depth */}
      <IosSection
        variant="recessed"
        title={isEn ? "Deep Optimizers" : "Công cụ chuyên sâu"}
      >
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
