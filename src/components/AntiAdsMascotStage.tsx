import { useEffect, useRef } from "react";
import { AnimatePresence, motion, useMotionValue, type MotionValue } from "motion/react";
import { AntiAdsShiftBot3D } from "./AntiAdsShiftBot3D";
import { cn } from "../lib/format";
import { SPRING_FLUID, SPRING_SNAPPY } from "../lib/motionPresets";
import type { AntiAdsLayerState } from "../types";

interface OrbitStar {
  id: number;
  rxRatio: number;
  ryRatio: number;
  tiltDeg: number;
  dir: 1 | -1;
  phase0: number;
  speedMul: number;
  starSize: number;
  kind: "star" | "mote";
}

const GOLDEN_ORBITERS: OrbitStar[] = [
  { id: 0, rxRatio: 0.58, ryRatio: 0.36, tiltDeg: -24, dir: 1, phase0: 0.45, speedMul: 1.04, starSize: 24, kind: "star" },
  { id: 1, rxRatio: 0.58, ryRatio: 0.36, tiltDeg: -24, dir: 1, phase0: 2.55, speedMul: 0.96, starSize: 16, kind: "star" },
  { id: 2, rxRatio: 0.58, ryRatio: 0.36, tiltDeg: -24, dir: 1, phase0: 4.55, speedMul: 1.02, starSize: 10, kind: "mote" },
  { id: 3, rxRatio: 0.56, ryRatio: 0.34, tiltDeg: 28, dir: -1, phase0: 1.15, speedMul: 1.08, starSize: 22, kind: "star" },
  { id: 4, rxRatio: 0.56, ryRatio: 0.34, tiltDeg: 28, dir: -1, phase0: 3.35, speedMul: 0.98, starSize: 18, kind: "star" },
  { id: 5, rxRatio: 0.56, ryRatio: 0.34, tiltDeg: 28, dir: -1, phase0: 5.25, speedMul: 1.05, starSize: 9, kind: "mote" },
  { id: 6, rxRatio: 0.53, ryRatio: 0.24, tiltDeg: -8, dir: 1, phase0: 2.05, speedMul: 0.86, starSize: 19, kind: "star" },
  { id: 7, rxRatio: 0.53, ryRatio: 0.24, tiltDeg: -8, dir: 1, phase0: 5.55, speedMul: 0.88, starSize: 15, kind: "star" },
];

const STAR_PATH_4PT =
  "M12 0.8 C12.9 7.5 16.5 11.1 23.2 12 C16.5 12.9 12.9 16.5 12 23.2 C11.1 16.5 7.5 12.9 0.8 12 C7.5 11.1 11.1 7.5 12 0.8 Z";

const GOLDEN_PALETTE = [
  "#F59E0B",
  "#FBBF24",
  "#FDE047",
  "#F59E0B",
  "#FCD34D",
  "#F97316",
  "#FBBF24",
  "#FDE68A",
];

const BURST_ANGLES = [0, 26, 52, 78, 104, 130, 156, 182, 208, 234, 260, 286, 312, 338];

function ellipsePt(theta: number, rx: number, ry: number, tiltRad: number) {
  const cosT = Math.cos(theta);
  const sinT = Math.sin(theta);
  const lx = rx * cosT;
  const ly = ry * sinT;
  const cosA = Math.cos(tiltRad);
  const sinA = Math.sin(tiltRad);
  return {
    x: lx * cosA - ly * sinA,
    y: lx * sinA + ly * cosA,
    depth: sinT,
  };
}

function layerArcColor(state: AntiAdsLayerState): string {
  switch (state) {
    case "ON":
      return "var(--ok)";
    case "STARTING":
      return "var(--accent)";
    case "DEGRADED":
    case "BLOCKED_UAC":
    case "OVERRIDDEN":
      return "var(--warn)";
    case "ERROR":
      return "var(--danger)";
    default:
      return "var(--border-strong)";
  }
}

/**
 * Anti-Ads v4 Cinema-Grade Chibi ShiftBot Stage:
 * - Zero `mode="wait"` blink: overlapping spring cross-morph & squash-stretch leap between Sad OFF and Happy ON!
 * - Separate entrance wrapper vs. idle float img so idle loops NEVER stutter or snap on activation.
 * - Multi-stage Energy Shield Forcefield Dome deployment: dual shockwaves + iridescent Fresnel Liquid Glass dome
 *   + continuous sweeping specular gleam + dual orbital arcs + 8 golden 4-point 3D-occluded stars with trails.
 * - True translucent Liquid Glass speech bubble anchored cleanly to ShiftBot's helmet.
 */
export function AntiAdsMascotStage({
  master,
  layers,
  speechText,
  celebrationKey = 0,
  dragProgress: externalDragProgress,
  size = 248,
  className,
}: {
  master: AntiAdsLayerState;
  layers: [AntiAdsLayerState, AntiAdsLayerState, AntiAdsLayerState, AntiAdsLayerState];
  speechText?: string;
  celebrationKey?: number;
  dragProgress?: MotionValue<number>;
  size?: number;
  className?: string;
}) {
  const fallbackDrag = useMotionValue(0);
  const dragProgress = externalDragProgress ?? fallbackDrag;
  // Keep Chibi jump-morph, Energy Dome, and orbiting golden stars active even when Windows
  // VisualFXSetting=3 causes WebView2 to report prefers-reduced-motion: reduce (user request).
  const reducedMotion = false;
  const isProtected = master === "ON";
  const isStarting = master === "STARTING";
  const isDegraded =
    master === "DEGRADED" ||
    master === "BLOCKED_UAC" ||
    master === "OVERRIDDEN";
  const showHappyBot = isProtected || isStarting;
  const showForcefield = isProtected || isDegraded;
  const showGoldenStars = isProtected || isStarting;

  const phasesRef = useRef<number[]>(GOLDEN_ORBITERS.map((s) => s.phase0));
  const omegaRef = useRef<number>(1.05);
  const boostRef = useRef<number>(0);
  const starRefs = useRef<(HTMLDivElement | null)[]>([]);
  const trailRefs = useRef<(HTMLSpanElement | null)[]>([]);
  const masterRef = useRef<AntiAdsLayerState>(master);
  masterRef.current = master;

  // Give the orbiting golden stars a joyful acceleration kick whenever shield flips ON!
  useEffect(() => {
    if (celebrationKey > 0 && isProtected) {
      boostRef.current = 3.2;
    }
  }, [celebrationKey, isProtected]);

  useEffect(() => {
    if (reducedMotion || !showGoldenStars) return;
    let rafId = 0;
    let lastTs = performance.now();
    const cx = size / 2;
    const cy = size / 2;

    const tick = (nowTs: number) => {
      if (document.visibilityState !== "visible") {
        lastTs = nowTs;
        rafId = window.requestAnimationFrame(tick);
        return;
      }

      const dt = Math.min(0.05, Math.max(0.001, (nowTs - lastTs) / 1000));
      lastTs = nowTs;
      const cur = masterRef.current;

      // Decay celebration spin boost smoothly
      boostRef.current = Math.max(0, boostRef.current - dt * 2.1);

      const omegaTarget = (cur === "STARTING" ? 4.4 : 1.16) + boostRef.current;
      const accel = omegaTarget > omegaRef.current ? 5.2 : 2.8;
      omegaRef.current +=
        (omegaTarget - omegaRef.current) * Math.min(1, dt * accel);
      const omega = omegaRef.current;
      const speedRatio = Math.max(0, Math.min(1, (omega - 0.9) / 2.6));

      for (let i = 0; i < GOLDEN_ORBITERS.length; i += 1) {
        const s = GOLDEN_ORBITERS[i];
        const nextPhase =
          phasesRef.current[i] + dt * omega * s.speedMul * s.dir;
        phasesRef.current[i] = nextPhase;

        const rx = size * s.rxRatio;
        const ry = size * s.ryRatio;
        const tiltRad = (s.tiltDeg * Math.PI) / 180;
        const pt = ellipsePt(nextPhase, rx, ry, tiltRad);
        const depthNorm = (pt.depth + 1) * 0.5;
        const scale = 0.62 + depthNorm * 0.48;
        const opacity = 0.36 + depthNorm * 0.64;
        const z = pt.depth >= 0 ? 35 : 5;

        const el = starRefs.current[i];
        if (el) {
          el.style.transform = `translate3d(${(cx + pt.x).toFixed(1)}px, ${(cy + pt.y).toFixed(1)}px, 0) translate(-50%, -50%) scale(${scale.toFixed(2)})`;
          el.style.opacity = opacity.toFixed(2);
          el.style.zIndex = String(z);
        }

        const tr = trailRefs.current[i];
        if (tr) {
          if (speedRatio > 0.06) {
            const lagPt = ellipsePt(nextPhase - 0.22 * s.dir, rx, ry, tiltRad);
            tr.style.transform = `translate3d(${(cx + lagPt.x).toFixed(1)}px, ${(cy + lagPt.y).toFixed(1)}px, 0) translate(-50%, -50%) scale(${(scale * 0.58).toFixed(2)})`;
            tr.style.opacity = (opacity * speedRatio * 0.65).toFixed(2);
            tr.style.zIndex = String(z);
          } else {
            tr.style.opacity = "0";
          }
        }
      }

      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [reducedMotion, showGoldenStars, size]);

  // 4-segment halo ring geometry around ShiftBot
  const cx = size / 2;
  const cy = size / 2;
  const rRing = size * 0.445;
  const ringCirc = 2 * Math.PI * rRing;
  const gapPx = 18;
  const segLen = ringCirc / 4 - gapPx;
  const botSize = Math.round(size * 0.78);

  return (
    <div
      className={cn(
        "relative flex shrink-0 select-none items-center justify-center",
        className
      )}
      style={{ width: size, height: size }}
    >
      {/* Floating Optical Liquid Glass Speech Bubble — anchored close above ShiftBot's helmet */}
      {speechText && (
        <AnimatePresence mode="wait">
          <motion.div
            key={speechText}
            initial={reducedMotion ? false : { opacity: 0, y: 8, scale: 0.92 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={reducedMotion ? undefined : { opacity: 0, y: -5, scale: 0.95 }}
            transition={reducedMotion ? { duration: 0 } : SPRING_SNAPPY}
            className="ds-liquid-bubble pointer-events-none absolute -top-7 -left-28 z-40 hidden max-w-[214px] rounded-[16px] px-3.5 py-2.5 text-left text-[11.5px] font-medium leading-[1.38] text-[var(--text-primary)] sm:block"
          >
            {/* Subtle specular top crescent inside speech bubble */}
            <span
              aria-hidden="true"
              className="pointer-events-none absolute inset-x-3 top-0.5 h-[42%] rounded-full bg-[linear-gradient(180deg,rgba(255,255,255,0.68),rgba(255,255,255,0))] dark:bg-[linear-gradient(180deg,rgba(255,255,255,0.16),rgba(255,255,255,0))]"
            />
            <span className="relative z-10">{speechText}</span>
            {/* Seamless glass speech tail aimed directly toward ShiftBot's helmet */}
            <svg
              aria-hidden="true"
              viewBox="0 0 16 10"
              className="absolute -bottom-[9px] right-6 h-[10px] w-[16px] text-white/65 drop-shadow-[0_3px_4px_rgba(38,28,20,0.08)] dark:text-[#1f2636]/75"
            >
              <path
                d="M0 0 L16 0 L11 8.5 C9.5 10.2 7.5 10.2 6 8.5 Z"
                fill="currentColor"
              />
            </svg>
          </motion.div>
        </AnimatePresence>
      )}

      {/* Soft Ambient Backlight Bloom */}
      <motion.div
        aria-hidden="true"
        animate={
          reducedMotion
            ? undefined
            : {
                scale: isProtected ? [0.96, 1.07, 0.96] : [0.96, 1.02, 0.96],
                opacity: isProtected ? [0.9, 1, 0.9] : [0.58, 0.76, 0.58],
              }
        }
        transition={
          reducedMotion
            ? undefined
            : {
                duration: isProtected ? 3.8 : 4.6,
                repeat: Infinity,
                ease: "easeInOut",
              }
        }
        className="pointer-events-none absolute -inset-10 z-0 rounded-full"
        style={{
          background: isProtected
            ? "radial-gradient(circle, rgba(16,185,129,0.26) 0%, rgba(251,191,36,0.18) 42%, rgba(56,189,248,0.08) 60%, transparent 74%)"
            : isDegraded
              ? "radial-gradient(circle, rgba(245,158,11,0.24) 0%, rgba(251,191,36,0.1) 46%, transparent 74%)"
              : "radial-gradient(circle, rgba(234,88,12,0.16) 0%, rgba(251,146,60,0.06) 46%, transparent 72%)",
        }}
      />

      {/* Architectural 4-Segment Halo Ring + Dual Delicate Orbits */}
      <svg
        aria-hidden="true"
        width={size}
        height={size}
        viewBox={`0 0 ${size} ${size}`}
        className="pointer-events-none absolute inset-0 z-10 overflow-visible"
      >
        {layers.map((layerState, idx) => {
          const rotDeg = -84 + idx * 90;
          const isActive =
            layerState === "ON" ||
            layerState === "STARTING" ||
            layerState === "DEGRADED" ||
            layerState === "BLOCKED_UAC" ||
            layerState === "OVERRIDDEN" ||
            layerState === "ERROR";
          return (
            <g key={idx} transform={`rotate(${rotDeg} ${cx} ${cy})`}>
              <circle
                cx={cx}
                cy={cy}
                r={rRing}
                fill="none"
                stroke="var(--border-strong)"
                strokeOpacity={isProtected ? 0.22 : 0.42}
                strokeWidth={1.4}
                strokeLinecap="round"
                strokeDasharray={`${segLen} ${ringCirc - segLen}`}
              />
              <motion.circle
                cx={cx}
                cy={cy}
                r={rRing}
                fill="none"
                stroke={layerArcColor(layerState)}
                strokeWidth={isActive ? 2.8 : 0}
                strokeLinecap="round"
                strokeDasharray={`${segLen} ${ringCirc - segLen}`}
                initial={false}
                animate={{
                  strokeDashoffset: isActive ? 0 : segLen,
                  opacity: isActive ? 0.95 : 0,
                }}
                transition={reducedMotion ? { duration: 0 } : SPRING_FLUID}
              />
            </g>
          );
        })}

        {/* Dual shimmering golden orbital ribbons when ON */}
        {isProtected && (
          <>
            <ellipse
              cx={cx}
              cy={cy}
              rx={size * 0.57}
              ry={size * 0.35}
              transform={`rotate(-24 ${cx} ${cy})`}
              fill="none"
              stroke="#F59E0B"
              strokeOpacity={0.3}
              strokeWidth={1.1}
              strokeDasharray="6 12"
            />
            <ellipse
              cx={cx}
              cy={cy}
              rx={size * 0.55}
              ry={size * 0.33}
              transform={`rotate(28 ${cx} ${cy})`}
              fill="none"
              stroke="#10B981"
              strokeOpacity={0.22}
              strokeWidth={1}
              strokeDasharray="4 14"
            />
          </>
        )}
      </svg>

      {/* Expanding Energy Shield Dome (True Iridescent Liquid Glass Bubble + Sweeping Specular Gleam) */}
      <AnimatePresence>
        {showForcefield && (
          <motion.div
            key="energy-dome"
            aria-hidden="true"
            initial={
              reducedMotion
                ? false
                : { scale: 0.42, opacity: 0 }
            }
            animate={{ scale: 1, opacity: 1 }}
            exit={
              reducedMotion
                ? undefined
                : { scale: 0.72, opacity: 0, transition: { duration: 0.28 } }
            }
            transition={
              reducedMotion
                ? { duration: 0 }
                : {
                    scale: { type: "spring", stiffness: 260, damping: 22, mass: 0.9 },
                    opacity: { duration: 0.35 },
                  }
            }
            className="pointer-events-none absolute inset-[8px] z-[25] overflow-hidden rounded-full"
            style={{
              background: isProtected
                ? "radial-gradient(circle at 28% 22%, rgba(255,255,255,0.52) 0%, rgba(16,185,129,0.06) 36%, rgba(251,191,36,0.12) 72%, rgba(16,185,129,0.28) 100%)"
                : "radial-gradient(circle at 28% 22%, rgba(255,255,255,0.38) 0%, rgba(245,158,11,0.06) 44%, rgba(245,158,11,0.20) 100%)",
              boxShadow: isProtected
                ? "inset 0 2.5px 16px rgba(255,255,255,0.82), inset 0 -12px 28px rgba(245,158,11,0.24), inset 10px 0 24px rgba(16,185,129,0.22), inset -8px 0 22px rgba(56,189,248,0.14), 0 0 34px rgba(251,191,36,0.22), 0 0 0 1.5px rgba(255,255,255,0.82)"
                : "inset 0 2px 12px rgba(255,255,255,0.62), inset 0 -10px 22px rgba(245,158,11,0.22), 0 0 24px rgba(245,158,11,0.18), 0 0 0 1.5px rgba(251,191,36,0.58)",
            }}
          >
            {/* Top-left curved glass lens specular highlight */}
            <div
              className="absolute left-[13%] top-[9%] h-[28%] w-[44%] -rotate-[24deg] rounded-full opacity-85"
              style={{
                background:
                  "linear-gradient(180deg, rgba(255,255,255,0.88) 0%, rgba(255,255,255,0) 100%)",
              }}
            />
            {/* Bottom-right soft caustic bounce crescent */}
            <div
              className="absolute bottom-[9%] right-[14%] h-[18%] w-[38%] -rotate-[24deg] rounded-full opacity-60"
              style={{
                background: isProtected
                  ? "linear-gradient(0deg, rgba(251,191,36,0.55) 0%, rgba(255,255,255,0) 100%)"
                  : "linear-gradient(0deg, rgba(245,158,11,0.4) 0%, rgba(255,255,255,0) 100%)",
              }}
            />
            {/* Continuous silky diagonal sheen gliding across the glass dome */}
            {!reducedMotion && isProtected && (
              <div
                className="ds-dome-sweep absolute -inset-y-6 left-0 w-[44%] opacity-0"
                style={{
                  background:
                    "linear-gradient(90deg, transparent 0%, rgba(255,255,255,0.52) 50%, transparent 100%)",
                }}
              />
            )}
          </motion.div>
        )}
      </AnimatePresence>

      {/* Dual Activation Shockwave Ripples on OFF -> ON */}
      <AnimatePresence>
        {celebrationKey > 0 && isProtected && !reducedMotion && (
          <>
            <motion.span
              key={`pulse1-${celebrationKey}`}
              aria-hidden="true"
              initial={{ scale: 0.4, opacity: 0.85 }}
              animate={{ scale: 1.44, opacity: 0 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.88, ease: [0.22, 1, 0.36, 1] }}
              className="pointer-events-none absolute inset-3 z-20 rounded-full border-2 border-[#10B981]"
            />
            <motion.span
              key={`pulse2-${celebrationKey}`}
              aria-hidden="true"
              initial={{ scale: 0.45, opacity: 0.78 }}
              animate={{ scale: 1.56, opacity: 0 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 1.05, delay: 0.09, ease: [0.22, 1, 0.36, 1] }}
              className="pointer-events-none absolute inset-3 z-20 rounded-full border-[1.5px] border-[#FBBF24]"
            />
          </>
        )}
      </AnimatePresence>

      {/* Radiant Golden Starburst on Activation */}
      <AnimatePresence>
        {celebrationKey > 0 && isProtected && !reducedMotion && (
          <div
            key={`burst-${celebrationKey}`}
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 z-[36]"
          >
            {BURST_ANGLES.map((deg, idx) => {
              const rad = (deg * Math.PI) / 180;
              const dist = size * (idx % 2 === 0 ? 0.62 : 0.49);
              return (
                <motion.span
                  key={deg}
                  initial={{ x: 0, y: 0, scale: 0.35, opacity: 1 }}
                  animate={{
                    x: Math.cos(rad) * dist,
                    y: Math.sin(rad) * dist,
                    scale: 0,
                    opacity: 0,
                  }}
                  transition={{
                    duration: 0.82,
                    delay: idx * 0.012,
                    ease: [0.22, 1, 0.36, 1],
                  }}
                  className="absolute left-1/2 top-1/2 h-2.5 w-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full"
                  style={{
                    backgroundColor:
                      idx % 3 === 0 ? "#FDE047" : idx % 3 === 1 ? "#10B981" : "#F59E0B",
                    boxShadow: "0 0 8px rgba(251,191,36,0.7)",
                  }}
                />
              );
            })}
          </div>
        )}
      </AnimatePresence>

      {/* 8 Live 60fps 3D-Occluded Golden Stars orbiting the Forcefield Dome */}
      {showGoldenStars &&
        GOLDEN_ORBITERS.map((s, idx) => {
          const initPt = ellipsePt(
            s.phase0,
            size * s.rxRatio,
            size * s.ryRatio,
            (s.tiltDeg * Math.PI) / 180
          );
          const initDepth = (initPt.depth + 1) * 0.5;
          const initScale = 0.65 + initDepth * 0.45;
          const initOpacity = 0.44 + initDepth * 0.56;
          const initZ = initPt.depth >= 0 ? 35 : 5;
          const color = GOLDEN_PALETTE[idx % GOLDEN_PALETTE.length];
          return (
            <div
              key={s.id}
              aria-hidden="true"
              className="pointer-events-none absolute inset-0"
            >
              <span
                ref={(el) => {
                  trailRefs.current[idx] = el;
                }}
                className="absolute left-0 top-0 h-1.5 w-1.5 rounded-full opacity-0 will-change-transform"
                style={{ backgroundColor: color }}
              />
              <div
                ref={(el) => {
                  starRefs.current[idx] = el;
                }}
                className="absolute left-0 top-0 will-change-transform"
                style={{
                  width: s.starSize,
                  height: s.starSize,
                  transform: `translate3d(${(cx + initPt.x).toFixed(1)}px, ${(cy + initPt.y).toFixed(1)}px, 0) translate(-50%, -50%) scale(${initScale.toFixed(2)})`,
                  opacity: initOpacity,
                  zIndex: initZ,
                }}
              >
                {s.kind === "star" ? (
                  <svg
                    viewBox="0 0 24 24"
                    className="h-full w-full drop-shadow-[0_2px_8px_rgba(245,158,11,0.65)]"
                  >
                    <path d={STAR_PATH_4PT} fill={color} />
                  </svg>
                ) : (
                  <span
                    className="block h-full w-full rounded-full shadow-[0_0_12px_rgba(251,191,36,0.8)]"
                    style={{ backgroundColor: color }}
                  />
                )}
              </div>
            </div>
          );
        })}

      {/* Grounded Contact Shadow beneath ShiftBot */}
      <motion.div
        aria-hidden="true"
        animate={
          reducedMotion
            ? undefined
            : showHappyBot
              ? { scaleX: [0.74, 0.56, 0.74], opacity: [0.22, 0.12, 0.22] }
              : { scaleX: [0.94, 1.03, 0.94], opacity: [0.24, 0.3, 0.24] }
        }
        transition={
          reducedMotion
            ? undefined
            : {
                duration: showHappyBot ? 2.2 : 4.2,
                repeat: Infinity,
                ease: "easeInOut",
              }
        }
        className="pointer-events-none absolute bottom-5 z-10 h-4 w-28 rounded-full bg-black/25 blur-md dark:bg-black/62"
      />

      {/* 5-Keyframe Studio 3D Pixar Interactive ShiftBot (Live Slider Scrubbing + Choreographed Leap + 3D Mouse Tilt!) */}
      <AntiAdsShiftBot3D
        master={master}
        dragProgress={dragProgress}
        celebrationKey={celebrationKey}
        size={botSize + 20}
      />
    </div>
  );
}
