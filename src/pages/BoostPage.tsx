import { useEffect, useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  Clock,
  Cpu,
  Gauge,
  Power,
  RefreshCw,
  RotateCcw,
  TimerOff,
  Zap,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";
import type { AutoShutdownAction, BoostMode } from "../types";

type TimerPreset = "30m" | "60m" | "120m" | "after_queue";

function formatCountdown(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function BoostPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const boostMode = useAppStore((s) => s.boostMode);
  const boostPlan = useAppStore((s) => s.boostPlan);
  const boostLoading = useAppStore((s) => s.boostLoading);
  const boostBusy = useAppStore((s) => s.boostBusy);
  const activeSession = useAppStore((s) => s.activeBoostSession);
  const loadBoostPreview = useAppStore((s) => s.loadBoostPreview);
  const activateBoost = useAppStore((s) => s.activateBoost);
  const deactivateBoost = useAppStore((s) => s.deactivateBoost);

  const shutdownStatus = useAppStore((s) => s.autoShutdownStatus);
  const shutdownBusy = useAppStore((s) => s.autoShutdownBusy);
  const loadAutoShutdownStatus = useAppStore((s) => s.loadAutoShutdownStatus);
  const armAutoShutdown = useAppStore((s) => s.armAutoShutdown);
  const disarmAutoShutdown = useAppStore((s) => s.disarmAutoShutdown);

  const [selectedPids, setSelectedPids] = useState<number[]>([]);
  const [trimRamOnce, setTrimRamOnce] = useState(false);
  const [shutdownAction, setShutdownAction] =
    useState<AutoShutdownAction>("SLEEP");
  const [timerPreset, setTimerPreset] = useState<TimerPreset>("60m");

  useEffect(() => {
    void loadBoostPreview(boostMode);
    void loadAutoShutdownStatus();
  }, [loadBoostPreview, loadAutoShutdownStatus, boostMode]);

  // Poll countdown cleanly ONLY when timer is armed and page is mounted
  useEffect(() => {
    if (!shutdownStatus?.active) return;
    const id = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        void loadAutoShutdownStatus();
      }
    }, 1000);
    return () => window.clearInterval(id);
  }, [shutdownStatus?.active, loadAutoShutdownStatus]);

  useEffect(() => {
    if (!boostPlan) return;
    setSelectedPids(
      boostPlan.candidates
        .filter((c) => c.recommendedDefault)
        .map((c) => c.pid)
    );
  }, [boostPlan]);

  const selectedPidSet = useMemo(() => new Set(selectedPids), [selectedPids]);

  const togglePid = (pid: number) => {
    setSelectedPids((prev) =>
      prev.includes(pid) ? prev.filter((p) => p !== pid) : [...prev, pid]
    );
  };

  const handleModeChange = (next: BoostMode) => {
    void loadBoostPreview(next);
  };

  const handleToggleBoost = async () => {
    if (activeSession) {
      await deactivateBoost();
    } else {
      await activateBoost({
        mode: boostMode,
        pids: selectedPids,
        trimRamOnce,
      });
    }
  };

  const handleScheduleShutdown = async () => {
    const trigger =
      timerPreset === "after_queue"
        ? ({ type: "AFTER_TRANSFER_QUEUE" } as const)
        : ({
            type: "COUNTDOWN",
            delaySeconds:
              timerPreset === "30m"
                ? 1800
                : timerPreset === "60m"
                  ? 3600
                  : 7200,
          } as const);
    await armAutoShutdown({ action: shutdownAction, trigger });
  };

  const actionLabel = (act: AutoShutdownAction | null) => {
    if (act === "SHUTDOWN") return isEn ? "Shut down PC" : "Tắt máy";
    if (act === "RESTART") return isEn ? "Restart PC" : "Khởi động lại";
    return isEn ? "Sleep PC" : "Đưa máy vào chế độ Ngủ";
  };

  return (
    <div className="space-y-5">
      {/* Prominent Cancellable Auto-Shutdown Active Countdown Banner */}
      {shutdownStatus?.active && (
        <div
          className={cn(
            "surface-card flex flex-wrap items-center justify-between gap-3 rounded-[12px] px-5 py-3.5",
            shutdownStatus.inFinalWarning
              ? "bg-[var(--danger-soft)]"
              : "bg-[var(--warn-soft)]"
          )}
        >
          <div className="flex min-w-0 items-center gap-3">
            <Clock
              className={cn(
                "h-5 w-5 shrink-0",
                shutdownStatus.inFinalWarning
                  ? "text-[var(--danger)]"
                  : "text-[var(--warn)]"
              )}
            />
            <div className="min-w-0">
              <p className="text-[14px] font-bold text-[var(--text-primary)] tabular-nums">
                {actionLabel(shutdownStatus.action)}
                {typeof shutdownStatus.remainingSeconds === "number"
                  ? ` · ${formatCountdown(shutdownStatus.remainingSeconds)}`
                  : isEn
                    ? " · Waiting for transfer queue to finish"
                    : " · Sẽ kích hoạt khi hàng đợi hoàn tất"}
              </p>
              <p className="text-[12px] text-[var(--text-secondary)]">
                {isEn
                  ? "You can cancel immediately at any time with zero data loss."
                  : "Bạn có thể bấm Hủy ngay lập tức bất kỳ lúc nào."}
              </p>
            </div>
          </div>

          <button
            type="button"
            disabled={shutdownBusy}
            onClick={() => void disarmAutoShutdown()}
            className="inline-flex items-center gap-1.5 rounded-[8px] bg-[var(--danger)] px-3.5 py-1.5 text-[12.5px] font-semibold text-white hover:brightness-110 transition"
          >
            <TimerOff className="h-3.5 w-3.5" />
            <span>{isEn ? "Cancel Timer" : "Hủy hẹn giờ"}</span>
          </button>
        </div>
      )}

      {/* Unified ShiftBot Turbo Boost Hero with Orbital Stars */}
      <PageMascotHero
        variant="boost"
        state={
          activeSession ? "running" : boostLoading || boostBusy ? "scanning" : "idle"
        }
        eyebrow={
          activeSession
            ? isEn
              ? `EcoQoS Active (${activeSession.mode}) · ${activeSession.throttledProcesses.length} apps throttled`
              : `Đang bật (${activeSession.mode}) · ${activeSession.throttledProcesses.length} app ở EcoQoS`
            : isEn
              ? `Windows 11 EcoQoS · Power Plan: ${boostPlan?.targetPowerSchemeLabelEn ?? "High Performance"}`
              : `Chuẩn Windows 11 EcoQoS · Gói nguồn: ${boostPlan?.targetPowerSchemeLabelVi ?? "Hiệu năng cao"}`
        }
        title={
          activeSession
            ? isEn
              ? "Focus & Game Boost is Active"
              : "Chế độ Tăng tốc đang bật"
            : isEn
              ? `Ready to Throttle ${selectedPids.length} Background App(s)`
              : `Sẵn sàng đưa ${selectedPids.length} ứng dụng nền vào EcoQoS`
        }
        subtitle={
          isEn
            ? "Zero killed apps. Foreground window, audio & OS core stay shielded — 100% auto-restorable even after power loss."
            : "Không đóng ngang app. Cửa sổ đang dùng, âm thanh và lõi Windows được bảo vệ tuyệt đối — tự hoàn trả nguyên bản 100%."
        }
        actions={
          <>
            <button
              type="button"
              disabled={boostLoading}
              onClick={() => void loadBoostPreview(boostMode)}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
              aria-label={isEn ? "Refresh" : "Quét lại"}
            >
              <RefreshCw
                className={cn("h-3.5 w-3.5", boostLoading && "animate-spin")}
              />
            </button>
            <motion.button
              type="button"
              whileTap={{ scale: 0.97 }}
              disabled={boostBusy}
              onClick={() => void handleToggleBoost()}
              className={cn(
                activeSession
                  ? "btn-ios-secondary inline-flex items-center gap-1.5 rounded-[9px] px-4 py-2 text-[13px] font-semibold"
                  : "btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-4 py-2 text-[13px] font-semibold"
              )}
            >
              {activeSession ? (
                <>
                  <RotateCcw className="h-4 w-4" />
                  <span>
                    {boostBusy
                      ? isEn
                        ? "Restoring..."
                        : "Đang khôi phục..."
                      : isEn
                        ? "Disable & Restore"
                        : "Tắt & Khôi phục"}
                  </span>
                </>
              ) : (
                <>
                  <Zap className="h-4 w-4" />
                  <span>
                    {boostBusy
                      ? isEn
                        ? "Applying..."
                        : "Đang áp dụng..."
                      : isEn
                        ? "Enable Mode Now"
                        : "Bật chế độ ngay"}
                  </span>
                </>
              )}
            </motion.button>
          </>
        }
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <IosSegmentedControl<BoostMode>
            value={boostMode}
            onChange={handleModeChange}
            options={[
              { id: "GAME", label: isEn ? "Gaming" : "Chơi Game" },
              { id: "WORK", label: isEn ? "Work Focus" : "Làm việc" },
              { id: "ECONOMY", label: isEn ? "Battery" : "Tiết kiệm pin" },
            ]}
          />

          <div className="flex items-center gap-2.5 text-[12.5px] text-[var(--text-secondary)]">
            <span>
              {isEn
                ? "One-shot RAM trim (no background loop)"
                : "Dọn gọn RAM 1 lần khi bật"}
            </span>
            <IosSwitch
              checked={trimRamOnce}
              disabled={Boolean(activeSession)}
              onChange={setTrimRamOnce}
              ariaLabel="One-shot RAM trim"
            />
          </div>
        </div>
      </PageMascotHero>

      {/* Background Apps List (EcoQoS Selection) */}
      <IosSection
        title={
          isEn
            ? `Eligible Background Apps (${boostPlan?.candidates.length ?? 0})`
            : `Ứng dụng nền có thể hạ ưu tiên EcoQoS (${boostPlan?.candidates.length ?? 0})`
        }
        footer={
          isEn
            ? "System core, audio drivers, input helpers, and your active foreground app are automatically hidden and never throttled."
            : "Tiến trình lõi Windows, trình điều khiển âm thanh, bàn phím và cửa sổ đang mở được ẩn bảo vệ tuyệt đối."
        }
      >
        {(boostPlan?.candidates ?? []).length === 0 ? (
          <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
            {boostLoading
              ? isEn
                ? "Scanning running user apps..."
                : "Đang quét các ứng dụng nền đang chạy..."
              : isEn
                ? "Your desktop is already lean — no heavy background apps detected."
                : "Máy bạn hiện rất gọn — không có ứng dụng nền nặng nào cần hạ ưu tiên."}
          </div>
        ) : (
          (boostPlan?.candidates ?? []).map((cand) => {
            const checked = selectedPidSet.has(cand.pid);
            return (
              <IosListRow
                key={`${cand.pid}-${cand.name}`}
                icon={
                  <Cpu
                    className={cn(
                      "h-[17px] w-[17px]",
                      checked
                        ? "text-[var(--accent)]"
                        : "text-[var(--text-muted)]"
                    )}
                  />
                }
                title={
                  <div className="flex items-center gap-2">
                    <span className="truncate font-semibold">{cand.name}</span>
                    <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                      PID {cand.pid}
                    </span>
                  </div>
                }
                subtitle={isEn ? cand.categoryEn : cand.categoryVi}
                value={formatBytes(cand.workingSetBytes)}
                onClick={
                  activeSession ? undefined : () => togglePid(cand.pid)
                }
                trailing={
                  <IosSwitch
                    checked={checked}
                    disabled={Boolean(activeSession)}
                    onChange={() => togglePid(cand.pid)}
                    ariaLabel={cand.name}
                  />
                }
              />
            );
          })
        )}
      </IosSection>

      {/* Auto Shutdown / Sleep / Restart Timer Section */}
      <IosSection
        title={
          isEn
            ? "Auto Shutdown & Sleep Timer"
            : "Hẹn giờ tự tắt / ngủ máy (Auto Shutdown)"
        }
        footer={
          isEn
            ? "When triggered after a transfer queue, DriveShift gives a 60-second grace warning so you can always cancel."
            : "Khi đặt chạy theo hàng đợi chuyển dữ liệu, DriveShift luôn đếm ngược cảnh báo 60 giây cuối để bạn kịp hủy nếu đổi ý."
        }
      >
        <div className="p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <Power className="h-[17px] w-[17px] text-[var(--text-secondary)]" />
              <span className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                {isEn ? "Power Action" : "Hành động nguồn"}
              </span>
            </div>
            <IosSegmentedControl<AutoShutdownAction>
              value={shutdownAction}
              onChange={setShutdownAction}
              options={[
                { id: "SLEEP", label: isEn ? "Sleep" : "Ngủ máy" },
                { id: "SHUTDOWN", label: isEn ? "Shut Down" : "Tắt máy" },
                { id: "RESTART", label: isEn ? "Restart" : "Khởi động lại" },
              ]}
            />
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 hairline-t pt-4">
            <div className="flex flex-wrap items-center gap-2">
              {(
                [
                  { id: "30m", label: isEn ? "30 min" : "Sau 30 phút" },
                  { id: "60m", label: isEn ? "60 min" : "Sau 60 phút" },
                  { id: "120m", label: isEn ? "2 hours" : "Sau 2 giờ" },
                  {
                    id: "after_queue",
                    label: isEn ? "After queue finishes" : "Khi xong hàng đợi",
                  },
                ] as { id: TimerPreset; label: string }[]
              ).map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  onClick={() => setTimerPreset(preset.id)}
                  className={cn(
                    "rounded-[8px] px-3 py-1.5 text-[12.5px] font-semibold transition",
                    timerPreset === preset.id
                      ? "bg-[var(--switch-on)] text-[var(--switch-thumb-on)]"
                      : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {preset.label}
                </button>
              ))}
            </div>

            <button
              type="button"
              disabled={shutdownBusy}
              onClick={() => void handleScheduleShutdown()}
              className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
            >
              <Gauge className="h-3.5 w-3.5 text-[var(--accent)]" />
              <span>{isEn ? "Arm Timer" : "Đặt hẹn giờ"}</span>
            </button>
          </div>
        </div>
      </IosSection>
    </div>
  );
}
