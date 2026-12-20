import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { motion, useMotionValue, useTransform, animate, type MotionValue } from "motion/react";
import {
  ChevronLeft,
  ChevronRight,
  Loader2,
  Power,
  RefreshCw,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { cn } from "../lib/format";
import { SPRING_SNAPPY } from "../lib/motionPresets";
import type { AntiAdsLayerState } from "../types";

interface AntiAdsSlideControlProps {
  master: AntiAdsLayerState;
  busy: boolean;
  reasonCode: string | null;
  isEn: boolean;
  dragProgress?: MotionValue<number>;
  onEnable: () => void;
  onDisable: () => void;
  onRefresh: () => void;
}

const KNOB_SIZE = 44;
const TRACK_PAD = 5;
const TRIGGER_RATIO = 0.7;

/**
 * Tactile 2026 Optical Liquid Glass Slide Control:
 * - True frosted translucent Liquid Glass rail (`.ds-liquid-rail`) with sweeping light beam & curved specular arc.
 * - Continuously animated directional chevrons (`.ds-chev-r-*` / `.ds-chev-l-*`) that physically glide in the drag direction.
 * - Soft breathing orb halo (`.ds-orb-ring`) inviting pointer interaction when resting.
 * - Supports 3 truthful states:
 *   • OFF: Knob LEFT → drag RIGHT to activate shield.
 *   • ON:  Knob RIGHT → drag LEFT to turn off & restore DNS.
 *   • DEGRADED / BLOCKED_UAC / OVERRIDDEN: Knob CENTER (strictly AMBER — never fake green!)
 *     Drag LEFT to turn off, drag RIGHT to retry DNS (UAC) or re-check WARP.
 */
export function AntiAdsSlideControl({
  master,
  busy,
  reasonCode,
  isEn,
  dragProgress,
  onEnable,
  onDisable,
  onRefresh,
}: AntiAdsSlideControlProps) {
  // Keep Anti-Ads slider chase/spring animations active even when Windows VisualFXSetting=3
  // causes WebView2 to report prefers-reduced-motion: reduce (explicitly requested by user).
  const reducedMotion = false;
  const trackRef = useRef<HTMLDivElement | null>(null);

  const isStarting = master === "STARTING";
  const isDisabled = busy || isStarting;
  const isProtected = master === "ON";
  const isDegraded =
    master === "DEGRADED" ||
    master === "BLOCKED_UAC" ||
    master === "OVERRIDDEN";
  const isOverridden =
    master === "OVERRIDDEN" || reasonCode === "DNS_OVERRIDDEN_BY_WARP";
  const mode: "off" | "on" | "degraded" = isProtected
    ? "on"
    : isDegraded
      ? "degraded"
      : "off";

  const [maxTravel, setMaxTravel] = useState(276);
  const [dragging, setDragging] = useState(false);
  const [dragSide, setDragSide] = useState<"none" | "left" | "right">("none");
  const [dragArmed, setDragArmed] = useState(false);
  const [hintPulse, setHintPulse] = useState(false);

  const x = useMotionValue(0);
  const dragMetaRef = useRef<{
    pointerId: number;
    startClientX: number;
    startX: number;
    moved: boolean;
  } | null>(null);

  useLayoutEffect(() => {
    const el = trackRef.current;
    if (!el) return;
    const measure = () => {
      const inner = el.clientWidth - TRACK_PAD * 2 - KNOB_SIZE;
      setMaxTravel(Math.max(120, inner));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [mode]);

  const restX = useCallback(
    (m: "off" | "on" | "degraded", travel: number) => {
      if (m === "on") return travel;
      if (m === "degraded") return travel / 2;
      return 0;
    },
    []
  );

  useEffect(() => {
    if (dragging) return;
    const target = restX(mode, maxTravel);
    if (reducedMotion) {
      x.set(target);
    } else {
      animate(x, target, { ...SPRING_SNAPPY, stiffness: 380, damping: 32 });
    }
  }, [mode, maxTravel, dragging, reducedMotion, restX, x]);

  const progress = useTransform(x, (val) => (maxTravel > 0 ? val / maxTravel : 0));
  const labelOpacity = useTransform(x, (val) => {
    const r = restX(mode, maxTravel);
    const dist = Math.abs(val - r);
    const span = mode === "degraded" ? maxTravel * 0.24 : maxTravel * 0.35;
    return Math.max(0.15, 1 - dist / Math.max(1, span));
  });
  const offFillWidth = useTransform(x, (val) => `${Math.max(0, val + KNOB_SIZE + 4)}px`);
  const onFillLeft = useTransform(x, (val) => `${Math.max(0, val - 2)}px`);
  const degradedLeftTint = useTransform(progress, [0, 0.45, 0.5], [0.3, 0.04, 0]);
  const degradedRightTint = useTransform(progress, [0.5, 0.55, 1], [0, 0.04, 0.3]);

  const triggerHintNudge = useCallback(() => {
    if (isDisabled) return;
    setHintPulse(true);
    window.setTimeout(() => setHintPulse(false), 680);
    if (reducedMotion) return;
    const r = restX(mode, maxTravel);
    if (mode === "off") {
      animate(x, [r, r + 32, r], { duration: 0.52, ease: "easeInOut" });
    } else if (mode === "on") {
      animate(x, [r, r - 32, r], { duration: 0.52, ease: "easeInOut" });
    } else {
      animate(x, [r, r - 24, r + 24, r], { duration: 0.66, ease: "easeInOut" });
    }
  }, [isDisabled, reducedMotion, restX, mode, maxTravel, x]);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (isDisabled || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragMetaRef.current = {
      pointerId: e.pointerId,
      startClientX: e.clientX,
      startX: x.get(),
      moved: false,
    };
    setDragging(true);
    setDragSide("none");
    setDragArmed(false);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const meta = dragMetaRef.current;
    if (!meta || meta.pointerId !== e.pointerId) return;
    const dx = e.clientX - meta.startClientX;
    if (Math.abs(dx) > 4) meta.moved = true;

    const next = Math.max(0, Math.min(maxTravel, meta.startX + dx));
    x.set(next);

    if (mode === "off") {
      const ratio = next / maxTravel;
      dragProgress?.set(ratio);
      setDragSide(ratio > 0.08 ? "right" : "none");
      setDragArmed(ratio >= TRIGGER_RATIO);
    } else if (mode === "on") {
      const ratio = 1 - next / maxTravel;
      dragProgress?.set(-ratio);
      setDragSide(ratio > 0.08 ? "left" : "none");
      setDragArmed(ratio >= TRIGGER_RATIO);
    } else {
      const center = maxTravel / 2;
      const offset = (next - center) / center;
      dragProgress?.set(offset);
      if (offset < -0.1) {
        setDragSide("left");
        setDragArmed(Math.abs(offset) >= TRIGGER_RATIO);
      } else if (offset > 0.1) {
        setDragSide("right");
        setDragArmed(Math.abs(offset) >= TRIGGER_RATIO);
      } else {
        setDragSide("none");
        setDragArmed(false);
      }
    }
  };

  const finishDrag = (e: React.PointerEvent<HTMLDivElement>, cancelled = false) => {
    const meta = dragMetaRef.current;
    if (!meta || meta.pointerId !== e.pointerId) return;
    dragMetaRef.current = null;
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      // ignore if already released
    }

    const finalX = x.get();
    setDragging(false);
    setDragSide("none");
    setDragArmed(false);
    dragProgress?.set(0);

    if (cancelled) {
      animate(x, restX(mode, maxTravel), { ...SPRING_SNAPPY });
      return;
    }

    if (!meta.moved) {
      triggerHintNudge();
      return;
    }

    if (mode === "off") {
      if (finalX / maxTravel >= TRIGGER_RATIO) {
        animate(x, maxTravel, { ...SPRING_SNAPPY });
        onEnable();
      } else {
        animate(x, 0, { ...SPRING_SNAPPY });
      }
    } else if (mode === "on") {
      if (1 - finalX / maxTravel >= TRIGGER_RATIO) {
        animate(x, 0, { ...SPRING_SNAPPY });
        onDisable();
      } else {
        animate(x, maxTravel, { ...SPRING_SNAPPY });
      }
    } else {
      const center = maxTravel / 2;
      const offset = (finalX - center) / center;
      if (offset <= -TRIGGER_RATIO) {
        animate(x, 0, { ...SPRING_SNAPPY });
        onDisable();
      } else if (offset >= TRIGGER_RATIO) {
        animate(x, maxTravel, { ...SPRING_SNAPPY });
        if (isOverridden) {
          onRefresh();
        } else {
          onEnable();
        }
      } else {
        animate(x, center, { ...SPRING_SNAPPY });
      }
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (isDisabled) return;
    if (mode === "off" && (e.key === "ArrowRight" || e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      onEnable();
    } else if (mode === "on" && (e.key === "ArrowLeft" || e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      onDisable();
    } else if (mode === "degraded") {
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        onDisable();
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        if (isOverridden) onRefresh();
        else onEnable();
      }
    }
  };

  const knobGradient = (() => {
    if (mode === "degraded" && dragArmed && dragSide === "left") {
      return "linear-gradient(180deg,#8b95a5 0%,#64748b 100%)";
    }
    if (mode === "degraded" && dragArmed && dragSide === "right") {
      return isOverridden
        ? "linear-gradient(180deg,#f59e0b 0%,#d97706 100%)"
        : "linear-gradient(180deg,#f56f3b 0%,#df4a16 100%)";
    }
    if (mode === "on") {
      return dragArmed
        ? "linear-gradient(180deg,#8b95a5 0%,#64748b 100%)"
        : "linear-gradient(180deg,#1dd493 0%,#0b875e 100%)";
    }
    if (mode === "degraded") {
      return "linear-gradient(180deg,#fcd34d 0%,#d97706 100%)";
    }
    return "linear-gradient(180deg,#ff7e47 0%,#e24e19 56%,#c93b0b 100%)";
  })();

  const orbPulseColor =
    mode === "on"
      ? "rgba(16,185,129,0.55)"
      : mode === "degraded"
        ? "rgba(245,158,11,0.55)"
        : "rgba(234,88,12,0.5)";

  const trackTintBorder =
    mode === "on"
      ? "ring-emerald-400/35 dark:ring-emerald-400/25"
      : mode === "degraded"
        ? "ring-amber-400/40 dark:ring-amber-400/28"
        : "ring-white/85 dark:ring-white/20";

  const statusWidthClass = mode === "degraded" ? "w-full max-w-[378px]" : "w-full max-w-[336px]";

  const ariaLabel =
    mode === "off"
      ? isEn
        ? "Slide right to activate Anti-Ads shield"
        : "Kéo trượt sang phải để bật khiên bảo vệ"
      : mode === "on"
        ? isEn
          ? "Protected. Slide left to disable Anti-Ads shield"
          : "Đang bảo vệ. Kéo trượt sang trái để tắt khiên"
        : isEn
          ? "Limited mode. Slide left to turn off or right to retry DNS"
          : "Hoạt động giới hạn. Kéo trái để tắt hoặc kéo phải để thử bật DNS";

  return (
    <div className={cn("relative mx-auto flex flex-col items-center gap-2.5", statusWidthClass)}>
      {/* True Optical Liquid Glass Outer Rail */}
      <div
        ref={trackRef}
        role="slider"
        tabIndex={isDisabled ? -1 : 0}
        aria-label={ariaLabel}
        aria-valuemin={mode === "degraded" ? -100 : 0}
        aria-valuemax={100}
        aria-valuenow={mode === "on" ? 100 : 0}
        aria-disabled={isDisabled}
        onKeyDown={handleKeyDown}
        onClick={(e) => {
          if (e.target === e.currentTarget && !dragging && !isDisabled) {
            triggerHintNudge();
          }
        }}
        className={cn(
          "ds-liquid-rail relative flex h-[54px] w-full select-none items-center overflow-hidden rounded-full p-[5px] ring-1 transition-shadow duration-300 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/55",
          trackTintBorder,
          isDisabled && "opacity-75"
        )}
        style={{ touchAction: "none" }}
      >
        {/* Top glossy curved Liquid Glass meniscus reflection */}
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-4 top-[1.5px] z-[2] h-[44%] rounded-full bg-[linear-gradient(180deg,rgba(255,255,255,0.78)_0%,rgba(255,255,255,0.08)_75%,rgba(255,255,255,0)_100%)] dark:bg-[linear-gradient(180deg,rgba(255,255,255,0.18)_0%,rgba(255,255,255,0.02)_80%,rgba(255,255,255,0)_100%)]"
        />

        {/* Inner Optical Cavity + Traveling Shimmer Beam + Dynamic Drag Fill */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-[5px] overflow-hidden rounded-full bg-white/30 shadow-[inset_0_2px_6px_rgba(23,21,18,0.07),inset_0_-1px_0_rgba(255,255,255,0.75)] dark:bg-[#0d121c]/55 dark:shadow-[inset_0_2px_7px_rgba(0,0,0,0.48)]"
        >
          {/* Traveling directional glass shimmer sweep */}
          {!reducedMotion && !isDisabled && !dragging && mode === "off" && (
            <div
              className="ds-rail-sheen-r absolute inset-y-0 left-0 w-[38%]"
              style={{
                background:
                  "linear-gradient(90deg, transparent 0%, rgba(255,255,255,0.78) 45%, rgba(251,146,60,0.34) 65%, transparent 100%)",
              }}
            />
          )}
          {!reducedMotion && !isDisabled && !dragging && mode === "on" && (
            <div
              className="ds-rail-sheen-l absolute inset-y-0 left-0 w-[38%]"
              style={{
                background:
                  "linear-gradient(270deg, transparent 0%, rgba(255,255,255,0.74) 45%, rgba(16,185,129,0.32) 65%, transparent 100%)",
              }}
            />
          )}

          {/* Dynamic Drag Progress Fill */}
          {mode === "off" && (
            <motion.div
              className="absolute inset-y-0 left-0 rounded-full bg-[linear-gradient(90deg,rgba(223,74,22,0.28),rgba(251,146,60,0.18))]"
              style={{ width: offFillWidth }}
            />
          )}
          {mode === "on" && (
            <motion.div
              className="absolute inset-y-0 right-0 rounded-full bg-[linear-gradient(270deg,rgba(16,185,129,0.28),rgba(52,211,153,0.1))]"
              style={{ left: onFillLeft }}
            />
          )}
          {mode === "degraded" && (
            <>
              <motion.div
                className="absolute inset-y-0 left-0 w-1/2 bg-[linear-gradient(90deg,rgba(100,116,139,0.44),transparent)]"
                style={{ opacity: degradedLeftTint }}
              />
              <motion.div
                className="absolute inset-y-0 right-0 w-1/2 bg-[linear-gradient(270deg,rgba(223,74,22,0.44),transparent)]"
                style={{ opacity: degradedRightTint }}
              />
            </>
          )}
        </div>

        {/* Center / Directional Labels with TRUE Traveling Chevron Animations */}
        {isDisabled ? (
          <div className="pointer-events-none relative z-10 flex w-full items-center justify-center gap-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
            <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" />
            <span>
              {isEn ? "Applying shield state..." : "Đang cập nhật khiên..."}
            </span>
          </div>
        ) : mode === "off" ? (
          <motion.div
            style={{ opacity: labelOpacity }}
            className="pointer-events-none relative z-10 flex w-full items-center justify-between pl-[58px] pr-4"
          >
            <span className="flex items-center gap-2 text-[13.5px] font-semibold tracking-[-0.01em] text-[var(--text-primary)]">
              <span>
                {dragArmed
                  ? isEn
                    ? "Release to activate"
                    : "Thả tay để bật"
                  : isEn
                    ? "Slide to activate"
                    : "Trượt để bật khiên"}
              </span>
              <span
                className={cn(
                  "inline-flex items-center text-[var(--accent)]",
                  hintPulse && "translate-x-1 transition-transform"
                )}
              >
                <span className="ds-chev-r-1 -mr-2.5">
                  <ChevronRight className="h-4 w-4 stroke-[2.6]" />
                </span>
                <span className="ds-chev-r-2 -mr-2.5">
                  <ChevronRight className="h-4 w-4 stroke-[2.6]" />
                </span>
                <span className="ds-chev-r-3">
                  <ChevronRight className="h-4 w-4 stroke-[2.6]" />
                </span>
              </span>
            </span>
            <Shield className="h-4 w-4 text-[var(--accent)]/60" />
          </motion.div>
        ) : mode === "on" ? (
          <motion.div
            style={{ opacity: labelOpacity }}
            className="pointer-events-none relative z-10 flex w-full items-center justify-between pl-4 pr-[58px]"
          >
            <Power className="h-4 w-4 text-[var(--text-muted)]" />
            <span className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
              <span
                className={cn(
                  "inline-flex items-center text-[var(--ok)]",
                  hintPulse && "-translate-x-1 transition-transform"
                )}
              >
                <span className="ds-chev-l-3 -mr-2.5">
                  <ChevronLeft className="h-4 w-4 stroke-[2.6]" />
                </span>
                <span className="ds-chev-l-2 -mr-2.5">
                  <ChevronLeft className="h-4 w-4 stroke-[2.6]" />
                </span>
                <span className="ds-chev-l-1">
                  <ChevronLeft className="h-4 w-4 stroke-[2.6]" />
                </span>
              </span>
              <strong className="font-semibold">
                {dragArmed
                  ? isEn
                    ? "Release to turn off"
                    : "Thả tay để tắt"
                  : isEn
                    ? "Protected · Slide off"
                    : "Đang bảo vệ · Trượt tắt"}
              </strong>
            </span>
          </motion.div>
        ) : (
          /* DEGRADED / BLOCKED_UAC / OVERRIDDEN -> Bidirectional Flowing Chevrons */
          <div className="pointer-events-none relative z-10 flex w-full items-center justify-between px-3.5 text-[12px] font-semibold">
            <span
              className={cn(
                "flex items-center gap-1 transition-all duration-150",
                dragSide === "left" && dragArmed
                  ? "scale-[1.05] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)]",
                dragSide === "right" && "opacity-25"
              )}
            >
              <span className="inline-flex items-center">
                <span className="ds-chev-dl-2 -mr-2.5">
                  <ChevronLeft className="h-3.5 w-3.5 stroke-[2.6]" />
                </span>
                <span className="ds-chev-dl-1">
                  <ChevronLeft className="h-3.5 w-3.5 stroke-[2.6]" />
                </span>
              </span>
              <span>
                {dragSide === "left" && dragArmed
                  ? isEn
                    ? "Release"
                    : "Thả tắt"
                  : isEn
                    ? "Turn off"
                    : "Tắt khiên"}
              </span>
            </span>

            <span
              className={cn(
                "flex items-center gap-1 transition-all duration-150",
                dragSide === "right" && dragArmed
                  ? isOverridden
                    ? "scale-[1.05] text-[var(--warn)]"
                    : "scale-[1.05] text-[var(--accent)]"
                  : isOverridden
                    ? "text-[var(--warn)]"
                    : "text-[var(--accent)]",
                dragSide === "left" && "opacity-25"
              )}
            >
              <span>
                {dragSide === "right" && dragArmed
                  ? isOverridden
                    ? isEn
                      ? "Release"
                      : "Thả kiểm"
                    : isEn
                      ? "Release"
                      : "Thả bật"
                  : isOverridden
                    ? isEn
                      ? "Re-check"
                      : "Kiểm tra"
                    : isEn
                      ? "Enable DNS"
                      : "Bật DNS"}
              </span>
              <span className="inline-flex items-center">
                <span className="ds-chev-dr-1 -mr-2.5">
                  <ChevronRight className="h-3.5 w-3.5 stroke-[2.6]" />
                </span>
                <span className="ds-chev-dr-2">
                  <ChevronRight className="h-3.5 w-3.5 stroke-[2.6]" />
                </span>
              </span>
            </span>
          </div>
        )}

        {/* Draggable Optical 3D Liquid Glass Orb + Subtle Breathing Invite Pulse */}
        <motion.div
          role="presentation"
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={(e) => finishDrag(e, false)}
          onPointerCancel={(e) => finishDrag(e, true)}
          whileHover={
            isDisabled || dragging || reducedMotion ? undefined : { scale: 1.07 }
          }
          style={{
            x,
            width: KNOB_SIZE,
            height: KNOB_SIZE,
            background: knobGradient,
          }}
          className={cn(
            "absolute left-[5px] top-[5px] z-20 flex items-center justify-center rounded-full text-white shadow-[0_8px_18px_rgba(23,21,18,0.24),inset_0_1.5px_1.5px_rgba(255,255,255,0.62),inset_0_-2px_6px_rgba(0,0,0,0.18)]",
            isDisabled ? "cursor-wait" : dragging ? "cursor-grabbing scale-[1.05]" : "cursor-grab"
          )}
        >
          {/* Breathing invite ring around the draggable orb */}
          {!reducedMotion && !isDisabled && !dragging && (
            <span
              aria-hidden="true"
              className="ds-orb-ring pointer-events-none absolute -inset-1 rounded-full border"
              style={{ borderColor: orbPulseColor }}
            />
          )}
          {/* Specular curved glass highlight across top of orb */}
          <span
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-1.5 top-[2px] h-[42%] rounded-full bg-[linear-gradient(180deg,rgba(255,255,255,0.52),rgba(255,255,255,0))]"
          />
          <span className="relative z-10 flex items-center justify-center">
            {isDisabled ? (
              <Loader2 className="h-[18px] w-[18px] animate-spin" />
            ) : mode === "on" ? (
              dragArmed ? (
                <Power className="h-[18px] w-[18px]" />
              ) : (
                <ShieldCheck className="h-[19px] w-[19px]" />
              )
            ) : mode === "degraded" ? (
              dragSide === "left" && dragArmed ? (
                <Power className="h-[18px] w-[18px]" />
              ) : dragSide === "right" && dragArmed ? (
                isOverridden ? (
                  <RefreshCw className="h-[18px] w-[18px]" />
                ) : (
                  <ShieldCheck className="h-[19px] w-[19px]" />
                )
              ) : (
                <ShieldAlert className="h-[19px] w-[19px]" />
              )
            ) : (
              <span className="relative inline-flex items-center justify-center">
                <Shield className="h-[18px] w-[18px] stroke-[2.2]" />
                <Sparkles className="absolute -right-1.5 -top-1 h-2.5 w-2.5 text-amber-200" />
              </span>
            )}
          </span>
        </motion.div>
      </div>

      {/* Crisp single-line micro-caption */}
      <p className="min-w-0 max-w-[560px] text-center text-[11.5px] leading-snug text-[var(--text-muted)] sm:whitespace-nowrap">
        {dragging && dragSide === "left" && dragArmed
          ? isEn
            ? "Release to turn off Anti-Ads & restore original Windows proxy"
            : "Thả tay để tắt khiên và khôi phục cài đặt mạng gốc"
          : dragging && dragSide === "right" && dragArmed
            ? isEn
              ? "Release to activate 1-click protection (Web + YouTube + Watchdog)"
              : "Thả tay để tự động bật chặn quảng cáo Web + YouTube"
            : mode === "degraded"
              ? isEn
                ? "Limited mode · Slide left to turn off, right to retry setup"
                : "Hoạt động giới hạn · Kéo trái tắt khiên, kéo phải thử bật lại"
              : mode === "off"
                ? isEn
                  ? "1-slide auto setup · Zero Admin · Independent Watchdog guards your network"
                  : "1 cú trượt tự cài mọi thứ · Không cần Admin · Watchdog chống mất mạng tự động"
                : isEn
                  ? "Guarding Chrome, Edge, Brave, Cốc Cốc & YouTube · Banking stays 100% direct"
                  : "Đang bảo vệ Chrome, Edge, Brave, Cốc Cốc & YouTube · Ngân hàng đi thẳng 100%"}
      </p>
    </div>
  );
}
