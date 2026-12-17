import { useEffect, useId, useRef, useState } from "react";
import {
  AnimatePresence,
  motion,
  useReducedMotion,
  useSpring,
} from "motion/react";
import { Check } from "lucide-react";
import heroOrbImg from "../assets/visuals/hero-orb.jpg";
import { cn, formatBytes } from "./format";

/** DriveShift v5.0 Unified Spring Physics Presets (60fps GPU-only) */
export const SPRING_SNAPPY = {
  type: "spring" as const,
  stiffness: 460,
  damping: 32,
  mass: 0.8,
};

export const SPRING_FLUID = {
  type: "spring" as const,
  stiffness: 280,
  damping: 28,
  mass: 0.9,
};

export const SPRING_GENTLE = {
  type: "spring" as const,
  stiffness: 160,
  damping: 24,
  mass: 1.0,
};

/**
 * Smooth rolling byte counter (`+0.0 GB -> +27.2 GB`) driven by spring interpolation.
 * Keeps tabular-nums width rock-steady.
 */
export function AnimatedBytesText({
  bytes,
  prefix = "+",
  className,
}: {
  bytes: number;
  prefix?: string;
  className?: string;
}) {
  const reduced = useReducedMotion();
  const spring = useSpring(bytes, { stiffness: 210, damping: 28, mass: 0.7 });
  const [display, setDisplay] = useState(bytes);

  useEffect(() => {
    if (reduced) {
      setDisplay(bytes);
      return;
    }
    spring.set(bytes);
  }, [bytes, reduced, spring]);

  useEffect(() => {
    if (reduced) return;
    return spring.on("change", (latest) => {
      setDisplay(Math.max(0, Math.round(latest)));
    });
  }, [reduced, spring]);

  const text = display > 0 ? `${prefix}${formatBytes(display)}` : "0 MB";
  return <span className={cn("tabular-nums", className)}>{text}</span>;
}

export type OrbVisualState = "idle" | "scanning" | "running" | "done";

interface OrbitStarSpec {
  id: number;
  rxRatio: number;
  ryRatio: number;
  tiltDeg: number;
  dir: 1 | -1;
  phase0: number;
  speedMul: number;
  starSize: number;
  tint: string;
}

/**
 * 8 sparkling 4-point stars distributed across the 3 tilted 3D elliptical orbits
 * (`-28°`, `+34°`, `+86°`). Each star smoothly integrates angular velocity (`omega`)
 * with true 3D front/back occlusion around the luminous core and a 3-bead curved
 * comet tail that stretches proportionally to scan speed!
 */
const ORBIT_STARS: OrbitStarSpec[] = [
  // Orbit A (-28 deg)
  { id: 0, rxRatio: 0.825, ryRatio: 0.325, tiltDeg: -28, dir: 1, phase0: 0.2, speedMul: 1.06, starSize: 14, tint: "#FFF7DE" },
  { id: 1, rxRatio: 0.825, ryRatio: 0.325, tiltDeg: -28, dir: 1, phase0: 2.35, speedMul: 0.96, starSize: 11, tint: "#FFD39A" },
  { id: 2, rxRatio: 0.825, ryRatio: 0.325, tiltDeg: -28, dir: 1, phase0: 4.45, speedMul: 1.02, starSize: 12, tint: "#FFA45E" },
  // Orbit B (+34 deg, counter-orbiting)
  { id: 3, rxRatio: 0.788, ryRatio: 0.3, tiltDeg: 34, dir: -1, phase0: 0.9, speedMul: 1.12, starSize: 13, tint: "#FFF2CE" },
  { id: 4, rxRatio: 0.788, ryRatio: 0.3, tiltDeg: 34, dir: -1, phase0: 3.1, speedMul: 0.98, starSize: 10.5, tint: "#FFB470" },
  { id: 5, rxRatio: 0.788, ryRatio: 0.3, tiltDeg: 34, dir: -1, phase0: 5.15, speedMul: 1.05, starSize: 11.5, tint: "#FFDCA8" },
  // Orbit C (+86 deg, steep halo orbit)
  { id: 6, rxRatio: 0.725, ryRatio: 0.25, tiltDeg: 86, dir: 1, phase0: 1.5, speedMul: 1.18, starSize: 11.5, tint: "#FFEBC2" },
  { id: 7, rxRatio: 0.725, ryRatio: 0.25, tiltDeg: 86, dir: 1, phase0: 4.65, speedMul: 1.08, starSize: 10, tint: "#FFA45B" },
];

const BURST_ANGLES = [0, 30, 60, 90, 120, 150, 180, 210, 240, 270, 300, 330];

const STAR_PATH_4PT =
  "M12 0.8 C12.9 7.5 16.5 11.1 23.2 12 C16.5 12.9 12.9 16.5 12 23.2 C11.1 16.5 7.5 12.9 0.8 12 C7.5 11.1 11.1 7.5 12 0.8 Z";

function computeEllipsePoint(
  theta: number,
  rx: number,
  ry: number,
  tiltRad: number
) {
  const cosT = Math.cos(theta);
  const sinT = Math.sin(theta);
  const lx = rx * cosT;
  const ly = ry * sinT;
  const cosA = Math.cos(tiltRad);
  const sinA = Math.sin(tiltRad);
  return {
    x: lx * cosA - ly * sinA,
    y: lx * sinA + ly * cosA,
    depth: sinT, // -1 (behind core) .. +1 (in front of core)
  };
}

/**
 * DriveShift v5.0 Volumetric Living Care Orb (Concept 1:1 — zero circular box frame).
 *
 * Uses a dedicated native `requestAnimationFrame` loop (zero React re-renders per frame,
 * cleaned up automatically on unmount) so the 8 four-point stars ALWAYS glide smoothly
 * along the 3 tilted 3D elliptical tracks, accelerate dynamically with scan/transfer speed
 * leaving curved comet trails until scanning finishes, and coast cleanly back after the
 * 12-star shockwave completion burst!
 */
export function LivingCareOrb({
  state = "idle",
  size = 132,
  burstKey = 0,
  speedFactor = 1,
  usedRatio,
  reclaimRatio,
  onClick,
  ariaLabel,
  className,
}: {
  state?: OrbVisualState;
  size?: number;
  burstKey?: number;
  /** Optional dynamic multiplier (1.0 .. 2.2) driven by live scan/transfer speed */
  speedFactor?: number;
  /** Optional live drive used fraction (0..1) mapped onto precision outer storage ring */
  usedRatio?: number;
  /** Optional live reclaimable fraction (0..1) highlighted in Vermilion along the ring */
  reclaimRatio?: number;
  onClick?: () => void;
  ariaLabel?: string;
  className?: string;
}) {
  const uid = useId().replace(/:/g, "");
  const isScanning = state === "scanning";
  const isRunning = state === "running";
  const isActive = isScanning || isRunning;
  const isDone = state === "done";

  const corePx = Math.round(size * 0.54);
  const burstRadius = Math.round(size * 0.56);
  const hasGauge = typeof usedRatio === "number";
  const gaugeRadius = size * 0.455;
  const gaugeCirc = 2 * Math.PI * gaugeRadius;
  const clampedUsed = Math.max(0, Math.min(1, usedRatio ?? 0));
  const clampedReclaim = Math.max(0, Math.min(clampedUsed, reclaimRatio ?? 0));
  const keepRatio = Math.max(0, clampedUsed - clampedReclaim);
  const keepArc = gaugeCirc * keepRatio;
  const reclaimArc = gaugeCirc * clampedReclaim;

  // Continuous physics state (refs -> 0 React re-renders per frame!)
  const phasesRef = useRef<number[]>(ORBIT_STARS.map((s) => s.phase0));
  const omegaRef = useRef<number>(0.68);
  const starRefs = useRef<(HTMLDivElement | null)[]>([]);
  const trail1Refs = useRef<(HTMLSpanElement | null)[]>([]);
  const trail2Refs = useRef<(HTMLSpanElement | null)[]>([]);
  const trail3Refs = useRef<(HTMLSpanElement | null)[]>([]);
  const stateRef = useRef<OrbVisualState>(state);
  const speedRef = useRef<number>(speedFactor);
  stateRef.current = state;
  speedRef.current = Math.max(0.6, Math.min(2.4, speedFactor));

  // Dedicated native requestAnimationFrame loop (always smooth 60/120fps on Windows WebView2)
  useEffect(() => {
    let rafId = 0;
    let lastTs = performance.now();
    const half = size / 2;

    const tick = (nowTs: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (nowTs - lastTs) / 1000));
      lastTs = nowTs;

      const curState = stateRef.current;
      const sp = speedRef.current;

      // Target angular velocity (rad/s): ramps up smoothly on scan/run, coasts down smoothly on done/idle
      const omegaTarget =
        curState === "running"
          ? 6.4 * sp
          : curState === "scanning"
            ? 5.0 * sp
            : curState === "done"
              ? 1.35
              : 0.68;

      const accelRate = omegaTarget > omegaRef.current ? 5.8 : 2.6;
      omegaRef.current +=
        (omegaTarget - omegaRef.current) * Math.min(1, dt * accelRate);

      const omega = omegaRef.current;
      // Excitement 0 (idle) -> 1 (full scan speed) controls comet tail length & brightness
      const speedIntensity = Math.max(0, Math.min(1, (omega - 0.9) / 3.6));

      for (let i = 0; i < ORBIT_STARS.length; i++) {
        const star = ORBIT_STARS[i];
        const nextTheta =
          phasesRef.current[i] + star.dir * omega * star.speedMul * dt;
        phasesRef.current[i] = nextTheta;

        const rx = half * star.rxRatio;
        const ry = half * star.ryRatio;
        const tiltRad = (star.tiltDeg * Math.PI) / 180;

        const pt = computeEllipsePoint(nextTheta, rx, ry, tiltRad);
        const depthNorm = (pt.depth + 1) * 0.5;
        const twinkle =
          0.84 +
          0.22 * Math.sin(nowTs * 0.0085 + star.id * 1.7) +
          0.2 * speedIntensity;
        const sc = (0.62 + 0.56 * depthNorm) * (0.95 + 0.24 * speedIntensity);
        const rotDeg =
          (nowTs * (0.045 + 0.16 * speedIntensity) * star.dir + star.id * 45) %
          360;

        const el = starRefs.current[i];
        if (el) {
          el.style.transform = `translate3d(${pt.x.toFixed(2)}px, ${pt.y.toFixed(2)}px, 0) scale(${sc.toFixed(3)}) rotate(${rotDeg.toFixed(1)}deg)`;
          el.style.opacity = Math.min(
            1,
            (0.4 + 0.6 * depthNorm) * twinkle
          ).toFixed(3);
          el.style.zIndex = pt.depth >= 0 ? "22" : "6";
        }

        // 3-bead curved comet tail strictly hugging the elliptical orbit behind each star!
        const trails = [
          { ref: trail1Refs.current[i], lagBase: 0.11, lagGain: 0.14, opMul: 0.85, scMul: 0.92, zFront: "21", zBack: "5" },
          { ref: trail2Refs.current[i], lagBase: 0.23, lagGain: 0.27, opMul: 0.58, scMul: 0.72, zFront: "20", zBack: "4" },
          { ref: trail3Refs.current[i], lagBase: 0.36, lagGain: 0.41, opMul: 0.34, scMul: 0.54, zFront: "19", zBack: "3" },
        ];

        for (const tr of trails) {
          if (!tr.ref) continue;
          if (speedIntensity > 0.03) {
            const lag = star.dir * (tr.lagBase + tr.lagGain * speedIntensity);
            const tp = computeEllipsePoint(nextTheta - lag, rx, ry, tiltRad);
            const td = (tp.depth + 1) * 0.5;
            const tsc =
              (0.55 + 0.45 * td) * tr.scMul * (0.72 + 0.42 * speedIntensity);
            tr.ref.style.transform = `translate3d(${tp.x.toFixed(2)}px, ${tp.y.toFixed(2)}px, 0) scale(${tsc.toFixed(3)})`;
            tr.ref.style.opacity = (
              speedIntensity *
              tr.opMul *
              (0.32 + 0.68 * td)
            ).toFixed(3);
            tr.ref.style.zIndex = tp.depth >= 0 ? tr.zFront : tr.zBack;
          } else {
            tr.ref.style.opacity = "0";
          }
        }
      }

      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [size]);

  const innerContent = (
    <div
      className={cn(
        "relative inline-flex shrink-0 items-center justify-center select-none overflow-visible",
        className
      )}
      style={{ width: size, height: size }}
    >
      {/* 1. Ambient Volumetric Warm Backplate Halo (Restrained Softness) */}
      <motion.div
        aria-hidden
        className="pointer-events-none absolute inset-[-14%] z-0 rounded-full"
        style={{
          background:
            "radial-gradient(circle, rgba(238,104,46,0.28) 0%, rgba(223,74,22,0.1) 44%, transparent 72%)",
        }}
        animate={
          isDone
            ? { scale: [1, 1.24, 1.04], opacity: [0.6, 0.95, 0.65] }
            : isActive
              ? { scale: [0.96, 1.18, 0.96], opacity: [0.55, 0.9, 0.55] }
              : { scale: [0.95, 1.05, 0.95], opacity: [0.42, 0.62, 0.42] }
        }
        transition={
          isDone
            ? { duration: 0.85, ease: "easeOut" }
            : {
                duration: isActive ? 1.3 : 4.2,
                repeat: Infinity,
                ease: "easeInOut",
              }
        }
      />

      {/* 1.5. Functional Live Storage Gauge Ring connecting Orb directly to real drive usage */}
      {hasGauge && (
        <svg
          aria-hidden
          width={size}
          height={size}
          viewBox={`0 0 ${size} ${size}`}
          className="pointer-events-none absolute inset-0 z-[4] -rotate-90"
        >
          <circle
            cx={size / 2}
            cy={size / 2}
            r={gaugeRadius}
            fill="none"
            stroke="var(--border-subtle)"
            strokeWidth={3.5}
          />
          {keepArc > 0.5 && (
            <circle
              cx={size / 2}
              cy={size / 2}
              r={gaugeRadius}
              fill="none"
              stroke="var(--storage-used)"
              strokeOpacity={0.42}
              strokeWidth={3.5}
              strokeLinecap="round"
              strokeDasharray={`${keepArc.toFixed(1)} ${gaugeCirc.toFixed(1)}`}
              style={{ transition: "stroke-dasharray 500ms ease" }}
            />
          )}
          {reclaimArc > 0.5 && (
            <circle
              cx={size / 2}
              cy={size / 2}
              r={gaugeRadius}
              fill="none"
              stroke="var(--accent)"
              strokeWidth={4}
              strokeLinecap="round"
              strokeDasharray={`${reclaimArc.toFixed(1)} ${gaugeCirc.toFixed(1)}`}
              strokeDashoffset={(-keepArc).toFixed(1)}
              style={{
                transition:
                  "stroke-dasharray 500ms ease, stroke-dashoffset 500ms ease",
              }}
            />
          )}
        </svg>
      )}

      {/* 2. SCANNING / RUNNING: Staggered Concentric Vermilion Sonar Pulse Waves */}
      <AnimatePresence>
        {isActive && (
          <>
            {[0, 0.46, 0.92].map((delay, idx) => (
              <motion.span
                key={`sonar-${idx}`}
                aria-hidden
                className="pointer-events-none absolute z-[2] rounded-full"
                style={{
                  width: corePx * 1.15,
                  height: corePx * 1.15,
                  border:
                    idx === 0
                      ? "1.5px solid rgba(255, 148, 78, 0.82)"
                      : "1px solid rgba(255, 90, 31, 0.56)",
                  boxShadow: "0 0 14px rgba(255, 90, 31, 0.35)",
                }}
                initial={{ scale: 0.72, opacity: 0.84 }}
                animate={{ scale: 2.08, opacity: 0 }}
                exit={{ opacity: 0, transition: { duration: 0.25 } }}
                transition={{
                  duration: isRunning ? 1.15 : 1.42,
                  delay,
                  repeat: Infinity,
                  ease: "easeOut",
                }}
              />
            ))}
          </>
        )}
      </AnimatePresence>

      {/* 3. SCANNING / RUNNING: Rotating 360° Conic Radar Scanner Sweep */}
      <AnimatePresence>
        {isActive && (
          <motion.div
            key="radar-sweep"
            aria-hidden
            className="pointer-events-none absolute z-[3] rounded-full"
            style={{
              width: size * 0.96,
              height: size * 0.96,
              background: isRunning
                ? "conic-gradient(from 0deg, transparent 0deg, rgba(255,180,104,0.58) 52deg, transparent 105deg, transparent 180deg, rgba(255,90,31,0.5) 232deg, transparent 285deg)"
                : "conic-gradient(from 0deg, transparent 0deg, rgba(255,152,78,0.55) 48deg, transparent 96deg)",
              WebkitMaskImage:
                "radial-gradient(circle, transparent 34%, black 52%, black 66%, transparent 72%)",
              maskImage:
                "radial-gradient(circle, transparent 34%, black 52%, black 66%, transparent 72%)",
            }}
            initial={{ opacity: 0, rotate: 0 }}
            animate={{ opacity: 1, rotate: 360 }}
            exit={{ opacity: 0, transition: { duration: 0.25 } }}
            transition={{
              opacity: { duration: 0.22 },
              rotate: {
                duration: isRunning ? 1.05 : 1.55,
                repeat: Infinity,
                ease: "linear",
              },
            }}
          />
        )}
      </AnimatePresence>

      {/* 4. 3 Fixed Tilted Luminous SVG Orbital Tracks (stars race directly ON these paths!) */}
      <svg
        aria-hidden
        viewBox="0 0 160 160"
        className="pointer-events-none absolute inset-0 z-[10] h-full w-full overflow-visible"
      >
        <defs>
          <linearGradient id={`orbTrackA-${uid}`} x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#FFE1B6" stopOpacity={isActive ? "0.95" : "0.72"} />
            <stop offset="50%" stopColor="#FF6B2B" stopOpacity={isActive ? "0.78" : "0.48"} />
            <stop offset="100%" stopColor="#EA4E17" stopOpacity="0.16" />
          </linearGradient>
          <linearGradient id={`orbTrackB-${uid}`} x1="100%" y1="0%" x2="0%" y2="100%">
            <stop offset="0%" stopColor="#FFC88E" stopOpacity={isActive ? "0.9" : "0.62"} />
            <stop offset="55%" stopColor="#FF5A1F" stopOpacity={isActive ? "0.68" : "0.38"} />
            <stop offset="100%" stopColor="#FF5A1F" stopOpacity="0.12" />
          </linearGradient>
        </defs>
        <g transform="rotate(-28 80 80)">
          <ellipse
            cx="80"
            cy="80"
            rx="66"
            ry="26"
            fill="none"
            stroke={`url(#orbTrackA-${uid})`}
            strokeWidth={isActive ? 1.9 : 1.45}
            className="transition-all duration-300"
          />
        </g>
        <g transform="rotate(34 80 80)">
          <ellipse
            cx="80"
            cy="80"
            rx="63"
            ry="24"
            fill="none"
            stroke={`url(#orbTrackB-${uid})`}
            strokeWidth={isActive ? 1.75 : 1.3}
            className="transition-all duration-300"
          />
        </g>
        <g transform="rotate(86 80 80)">
          <ellipse
            cx="80"
            cy="80"
            rx="58"
            ry="20"
            fill="none"
            stroke={isActive ? "rgba(255, 168, 98, 0.52)" : "rgba(255, 146, 78, 0.28)"}
            strokeWidth={isActive ? 1.5 : 1.1}
            className="transition-all duration-300"
          />
        </g>
      </svg>

      {/* 5. 8 Sparkling 4-Point Stars + 3-Bead Curved Velocity Comet Trails */}
      <div
        aria-hidden
        className="pointer-events-none absolute inset-0 overflow-visible"
      >
        {ORBIT_STARS.map((star, idx) => {
          const s1 = Math.max(4.5, star.starSize * 0.46);
          const s2 = Math.max(3.5, star.starSize * 0.36);
          const s3 = Math.max(2.5, star.starSize * 0.26);
          return (
            <div key={star.id} className="contents">
              {/* Comet Tail Bead 3 (farthest ember) */}
              <span
                ref={(el) => {
                  trail3Refs.current[idx] = el;
                }}
                data-orb-trail="3"
                className="pointer-events-none absolute left-1/2 top-1/2 rounded-full opacity-0"
                style={{
                  width: s3,
                  height: s3,
                  marginLeft: -s3 / 2,
                  marginTop: -s3 / 2,
                  backgroundColor: "#EA4E17",
                  boxShadow: "0 0 8px 1px rgba(234, 78, 23, 0.85)",
                  willChange: "transform, opacity",
                }}
              />
              {/* Comet Tail Bead 2 (mid glow) */}
              <span
                ref={(el) => {
                  trail2Refs.current[idx] = el;
                }}
                data-orb-trail="2"
                className="pointer-events-none absolute left-1/2 top-1/2 rounded-full opacity-0"
                style={{
                  width: s2,
                  height: s2,
                  marginLeft: -s2 / 2,
                  marginTop: -s2 / 2,
                  backgroundColor: "#FF7834",
                  boxShadow: "0 0 9px 1.5px rgba(255, 108, 42, 0.9)",
                  willChange: "transform, opacity",
                }}
              />
              {/* Comet Tail Bead 1 (bright gold near star) */}
              <span
                ref={(el) => {
                  trail1Refs.current[idx] = el;
                }}
                data-orb-trail="1"
                className="pointer-events-none absolute left-1/2 top-1/2 rounded-full opacity-0"
                style={{
                  width: s1,
                  height: s1,
                  marginLeft: -s1 / 2,
                  marginTop: -s1 / 2,
                  backgroundColor: "#FFD699",
                  boxShadow: "0 0 11px 2px rgba(255, 152, 72, 0.95)",
                  willChange: "transform, opacity",
                }}
              />
              {/* Crisp 4-Point Sparkling Orbit Star */}
              <div
                ref={(el) => {
                  starRefs.current[idx] = el;
                }}
                data-orb-star={star.id}
                className="pointer-events-none absolute left-1/2 top-1/2 flex items-center justify-center"
                style={{
                  width: star.starSize,
                  height: star.starSize,
                  marginLeft: -star.starSize / 2,
                  marginTop: -star.starSize / 2,
                  filter: "drop-shadow(0 0 6px rgba(255, 152, 72, 0.95))",
                  willChange: "transform, opacity",
                }}
              >
                <svg viewBox="0 0 24 24" className="h-full w-full overflow-visible">
                  <path d={STAR_PATH_4PT} fill={star.tint} />
                  <circle cx="12" cy="12" r="2.7" fill="#FFFFFF" />
                </svg>
              </div>
            </div>
          );
        })}
      </div>

      {/* 6. COMPLETION BURST: Double Shockwave + 12 Sparkling 4-Point Stars */}
      {burstKey > 0 && (
        <div
          key={`burst-${burstKey}`}
          aria-hidden
          className="pointer-events-none absolute inset-0 z-[26] flex items-center justify-center overflow-visible"
        >
          {/* Primary Vermilion-Gold Shockwave */}
          <motion.span
            className="absolute rounded-full"
            style={{
              width: corePx * 1.05,
              height: corePx * 1.05,
              border: "2px solid rgba(255, 188, 114, 0.95)",
              boxShadow:
                "0 0 22px rgba(255, 95, 31, 0.78), inset 0 0 12px rgba(255, 210, 135, 0.55)",
            }}
            initial={{ scale: 0.62, opacity: 0.95 }}
            animate={{ scale: 2.22, opacity: 0 }}
            transition={{ duration: 0.86, ease: [0.16, 1, 0.3, 1] }}
          />
          {/* Secondary Warm Afterglow Ring */}
          <motion.span
            className="absolute rounded-full"
            style={{
              width: corePx,
              height: corePx,
              border: "1.5px solid rgba(255, 90, 31, 0.75)",
            }}
            initial={{ scale: 0.72, opacity: 0.78 }}
            animate={{ scale: 1.88, opacity: 0 }}
            transition={{
              duration: 0.8,
              delay: 0.11,
              ease: [0.16, 1, 0.3, 1],
            }}
          />
          {/* 12 Radiating 4-Point Star Celebration Burst */}
          {BURST_ANGLES.map((deg, idx) => {
            const rad = (deg * Math.PI) / 180;
            const dist = burstRadius * (idx % 2 === 0 ? 1.12 : 0.84);
            const tx = Math.cos(rad) * dist;
            const ty = Math.sin(rad) * dist;
            const starPx = idx % 2 === 0 ? 11.5 : 8.5;
            return (
              <motion.svg
                key={deg}
                viewBox="0 0 24 24"
                className="absolute overflow-visible"
                style={{
                  width: starPx,
                  height: starPx,
                  filter: "drop-shadow(0 0 6px rgba(255, 148, 66, 0.92))",
                }}
                initial={{ x: 0, y: 0, scale: 0.2, opacity: 1, rotate: 0 }}
                animate={{
                  x: tx,
                  y: ty,
                  scale: [0.2, 1.32, 0],
                  opacity: [1, 1, 0],
                  rotate: idx % 2 === 0 ? 90 : -90,
                }}
                transition={{
                  duration: 0.92,
                  delay: (idx % 3) * 0.03,
                  ease: [0.16, 1, 0.3, 1],
                }}
              >
                <path
                  d={STAR_PATH_4PT}
                  fill={idx % 3 === 0 ? "#FFF4D4" : "#FF8740"}
                />
              </motion.svg>
            );
          })}
        </div>
      )}

      {/* 7. Floating Volumetric 3D Glass Core Sphere (zIndex 15 -> sits between back & front stars!) */}
      <motion.div
        className="relative z-[15] flex items-center justify-center rounded-full"
        style={{
          width: corePx,
          height: corePx,
          background:
            "radial-gradient(circle at 34% 28%, #FFE7C2 0%, #FFA35C 24%, #FF5E1F 56%, #C8320A 86%, #6B1705 100%)",
          boxShadow: isDone
            ? "0 0 36px rgba(255, 134, 56, 0.82), inset 0 -10px 20px rgba(255, 200, 128, 0.56), inset 0 6px 14px rgba(255, 250, 235, 0.6)"
            : isActive
              ? "0 0 32px rgba(255, 96, 31, 0.76), inset 0 -8px 18px rgba(255, 168, 96, 0.5), inset 0 4px 12px rgba(255, 245, 225, 0.5)"
              : "0 10px 26px rgba(234, 78, 23, 0.44), inset 0 -8px 16px rgba(255, 152, 82, 0.36), inset 0 4px 10px rgba(255, 244, 224, 0.38)",
        }}
        animate={
          isDone
            ? { scale: [0.92, 1.14, 0.98, 1.03, 1], y: 0 }
            : isActive
              ? { scale: [1, 1.07, 0.98, 1.04, 1], y: [0, -2, 0] }
              : { y: [0, -4, 0], scale: [1, 1.02, 1] }
        }
        transition={
          isDone
            ? { duration: 0.72, ease: [0.22, 1, 0.36, 1] }
            : {
                duration: isActive ? 1.2 : 4.2,
                repeat: Infinity,
                ease: "easeInOut",
              }
        }
      >
        {/* Soft feathered 3D studio texture blend inside the luminous glass sphere */}
        <img
          src={heroOrbImg}
          alt=""
          draggable={false}
          className="pointer-events-none h-full w-full rounded-full object-cover opacity-55 mix-blend-screen"
          style={{
            WebkitMaskImage:
              "radial-gradient(circle, black 46%, transparent 74%)",
            maskImage: "radial-gradient(circle, black 46%, transparent 74%)",
          }}
        />
        {/* Crisp liquid-glass top specular crescent */}
        <span
          aria-hidden
          className="pointer-events-none absolute left-[18%] top-[12%] h-[28%] w-[44%] -rotate-18 rounded-full bg-gradient-to-b from-white/75 to-transparent blur-[1.5px]"
        />
        {/* Brief completion flash across the core */}
        {burstKey > 0 && (
          <motion.span
            key={`core-flash-${burstKey}`}
            aria-hidden
            className="pointer-events-none absolute inset-0 rounded-full bg-[#FFF2D6]"
            initial={{ opacity: 0.78, scale: 0.85 }}
            animate={{ opacity: 0, scale: 1.25 }}
            transition={{ duration: 0.55, ease: "easeOut" }}
          />
        )}
      </motion.div>

      {/* 8. Floating Celebration Check Spark Badge when scan / cleanup completes */}
      <AnimatePresence>
        {isDone && (
          <motion.span
            key={`done-badge-${burstKey}`}
            initial={{ opacity: 0, scale: 0.3, y: 6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.5, y: 4 }}
            transition={SPRING_SNAPPY}
            className="pointer-events-none absolute bottom-[11%] right-[11%] z-[28] inline-flex h-6 w-6 items-center justify-center rounded-full bg-[#10B981] text-white shadow-[0_4px_14px_rgba(16,185,129,0.55)] ring-2 ring-[var(--bg-card)]"
          >
            <Check className="h-3.5 w-3.5 stroke-[3]" />
          </motion.span>
        )}
      </AnimatePresence>
    </div>
  );

  if (onClick) {
    return (
      <motion.button
        type="button"
        onClick={onClick}
        aria-label={ariaLabel}
        whileHover={{ scale: 1.04 }}
        whileTap={{ scale: 0.96 }}
        className="relative inline-flex shrink-0 cursor-pointer items-center justify-center rounded-full bg-transparent p-0 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60"
      >
        {innerContent}
      </motion.button>
    );
  }

  return innerContent;
}
