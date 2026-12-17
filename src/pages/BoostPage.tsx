import { useEffect, useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  Clock,
  Cpu,
  Gauge,
  Power,
  RotateCcw,
  ShieldCheck,
  TimerOff,
  Zap,
} from "lucide-react";
import gameBoostImg from "../assets/visuals/game-boost.jpg";
import {
  IosGlassIcon,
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
    <div className="space-y-6">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="text-[26px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn ? "Focus & Game Boost" : "Chế độ Tập trung & Chơi Game"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Puts noisy background apps into Windows 11 EcoQoS without closing your open work — 100% auto-restorable."
              : "Đưa ứng dụng nền vào chế độ tiết kiệm CPU (EcoQoS) mà không đóng mất dữ liệu đang mở — hoàn trả nguyên bản 100%."}
          </p>
        </div>
        <div className="shrink-0 pt-1.5">
          <button
            type="button"
            disabled={boostLoading}
            onClick={() => void loadBoostPreview(boostMode)}
            className="text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 disabled:opacity-40 transition"
          >
            {boostLoading
              ? isEn
                ? "Scanning..."
                : "Đang quét..."
              : isEn
                ? "Refresh"
                : "Quét lại"}
          </button>
        </div>
      </div>

      {/* Prominent Cancellable Auto-Shutdown Active Countdown Banner */}
      {shutdownStatus?.active && (
        <div
          className={cn(
            "surface-card flex flex-wrap items-center justify-between gap-3 rounded-2xl px-5 py-3.5",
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
            className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger)] px-4 py-1.5 text-[13px] font-semibold text-white hover:opacity-90 transition"
          >
            <TimerOff className="h-3.5 w-3.5" />
            <span>{isEn ? "Cancel Timer" : "Hủy hẹn giờ"}</span>
          </button>
        </div>
      )}

      {/* Studio 3D Game & Focus Boost Visual Header */}
      <div className="surface-hero-glass relative h-[116px] w-full overflow-hidden rounded-2xl bg-[#13161E]">
        <img
          src={gameBoostImg}
          alt=""
          draggable={false}
          className="h-full w-full object-cover object-center opacity-88"
        />
        <div className="absolute inset-0 bg-gradient-to-r from-[#0C0E13]/92 via-[#0C0E13]/62 to-transparent" />
        <div className="absolute inset-0 flex items-center px-6">
          <div className="max-w-md space-y-1">
            <span className="inline-flex items-center gap-1.5 rounded-full bg-white/12 px-2.5 py-0.5 text-[11px] font-semibold text-white backdrop-blur-md">
              <ShieldCheck className="h-3.5 w-3.5 text-[#FF5A1F]" />
              <span>
                {isEn
                  ? "Windows 11 EcoQoS · Crash-Safe Auto Restore"
                  : "Chuẩn Windows 11 EcoQoS · Tự khôi phục sau mất điện"}
              </span>
            </span>
            <p className="text-[15px] font-bold text-white leading-snug">
              {isEn
                ? "Zero killed apps. Foreground window, audio & OS core stay shielded."
                : "Không tắt ngang app. Cửa sổ đang dùng, âm thanh & lõi Windows luôn được bảo vệ."}
            </p>
          </div>
        </div>
      </div>

      {/* Centerpiece Boost Mode Hero Card with Ambient Focus Aura */}
      <section
        className={cn(
          "surface-hero-glass rounded-2xl p-6 space-y-5 transition-shadow duration-300",
          activeSession &&
            "shadow-[0_14px_38px_rgba(255,90,31,0.24),inset_0_-2px_0_rgba(255,114,52,0.8)]"
        )}
      >
        <div className="relative z-10 flex flex-wrap items-center justify-between gap-4">
          <div className="space-y-1.5">
            <div className="flex items-center gap-2">
              <span
                className={cn(
                  "inline-flex h-2.5 w-2.5 rounded-full",
                  activeSession
                    ? "animate-pulse bg-[var(--accent)] shadow-[0_0_10px_rgba(255,90,31,0.9)]"
                    : "bg-[var(--fill-secondary)]"
                )}
              />
              <span className="text-[13px] font-semibold text-[var(--text-secondary)]">
                {activeSession
                  ? isEn
                    ? `Active (${activeSession.mode}) · ${activeSession.throttledProcesses.length} background app(s) in EcoQoS`
                    : `Đang hoạt động (${activeSession.mode}) · ${activeSession.throttledProcesses.length} ứng dụng nền ở EcoQoS`
                  : isEn
                    ? `Target Power Plan: ${boostPlan?.targetPowerSchemeLabelEn ?? "High Performance"}`
                    : `Gói nguồn mục tiêu: ${boostPlan?.targetPowerSchemeLabelVi ?? "Hiệu năng cao"}`}
              </span>
            </div>
            <p className="text-[22px] font-bold tracking-tight text-[var(--text-primary)]">
              {activeSession
                ? isEn
                  ? "Focus & Game Boost is Active"
                  : "Chế độ Tăng tốc đang bật"
                : isEn
                  ? `${selectedPids.length} background app(s) ready for EcoQoS`
                  : `Sẵn sàng đưa ${selectedPids.length} ứng dụng nền vào EcoQoS`}
            </p>
          </div>

          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            disabled={boostBusy}
            onClick={() => void handleToggleBoost()}
            className={cn(
              activeSession
                ? "btn-ios-secondary inline-flex items-center gap-2 px-5 py-3 text-[14px]"
                : "btn-ios-primary inline-flex items-center gap-2 px-6 py-3 text-[14.5px]"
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
                      : "Tắt & Khôi phục nguyên bản"}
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
        </div>

        <div className="relative z-10 flex flex-wrap items-center justify-between gap-3 hairline-t pt-4">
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
      </section>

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
                  <IosGlassIcon active={checked}>
                    <Cpu className="h-4 w-4" />
                  </IosGlassIcon>
                }
                title={
                  <div className="flex items-center gap-2">
                    <span className="truncate font-semibold">{cand.name}</span>
                    <span className="rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 text-[10.5px] tabular-nums text-[var(--text-muted)]">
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
            <div className="flex items-center gap-3">
              <IosGlassIcon>
                <Power className="h-4 w-4" />
              </IosGlassIcon>
              <span className="text-[14px] font-semibold text-[var(--text-primary)]">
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
                    "rounded-full px-3.5 py-1.5 text-[12.5px] font-semibold transition",
                    timerPreset === preset.id
                      ? "bg-[var(--accent)] text-white shadow-xs"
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
