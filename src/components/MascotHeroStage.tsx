import { useEffect, useId, useRef, type ReactNode } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { Check } from "lucide-react";
import botBoostImg from "../assets/mascots/bot-boost.jpg";
import botBrowserImg from "../assets/mascots/bot-browser.jpg";
import botGamesImg from "../assets/mascots/bot-games.jpg";
import botGuardianImg from "../assets/mascots/bot-guardian.jpg";
import botMoverImg from "../assets/mascots/bot-mover.jpg";
import botNetworkImg from "../assets/mascots/bot-network.jpg";
import botOptimizeImg from "../assets/mascots/bot-optimize.jpg";
import botPhotosImg from "../assets/mascots/bot-photos.jpg";
import botRepairImg from "../assets/mascots/bot-repair.jpg";
import botStartupImg from "../assets/mascots/bot-startup.jpg";
import botUnlockerImg from "../assets/mascots/bot-unlocker.jpg";
import botVaultImg from "../assets/mascots/bot-vault.jpg";
import botWelcomeImg from "../assets/mascots/bot-welcome.jpg";
import botXrayImg from "../assets/mascots/bot-xray.jpg";
import { cn } from "../lib/format";
import { SPRING_SNAPPY, type OrbVisualState } from "../lib/motionPresets";

export type MascotVariant =
  | "welcome"
  | "vault"
  | "games"
  | "boost"
  | "startup"
  | "optimize"
  | "xray"
  | "browser"
  | "photos"
  | "unlocker"
  | "repair"
  | "network"
  | "mover"
  | "guardian";

const MASCOT_ART: Record<MascotVariant, string> = {
  welcome: botWelcomeImg,
  vault: botVaultImg,
  games: botGamesImg,
  boost: botBoostImg,
  startup: botStartupImg,
  optimize: botOptimizeImg,
  xray: botXrayImg,
  browser: botBrowserImg,
  photos: botPhotosImg,
  unlocker: botUnlockerImg,
  repair: botRepairImg,
  network: botNetworkImg,
  mover: botMoverImg,
  guardian: botGuardianImg,
};

interface MiniOrbitStar {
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
 * 6 sparkling 4-point stars racing across 2 tilted 3D elliptical orbits around ShiftBot
 * with true front/back depth occlusion + curved 2-bead comet tails during scanning/active states!
 */
const MASCOT_STARS: MiniOrbitStar[] = [
  { id: 0, rxRatio: 0.96, ryRatio: 0.34, tiltDeg: -24, dir: 1, phase0: 0.35, speedMul: 1.05, starSize: 14, tint: "#FF6B2B" },
  { id: 1, rxRatio: 0.96, ryRatio: 0.34, tiltDeg: -24, dir: 1, phase0: 2.45, speedMul: 0.96, starSize: 11.5, tint: "#FFB44C" },
  { id: 2, rxRatio: 0.96, ryRatio: 0.34, tiltDeg: -24, dir: 1, phase0: 4.55, speedMul: 1.02, starSize: 12.5, tint: "#EA4E17" },
  { id: 3, rxRatio: 0.91, ryRatio: 0.31, tiltDeg: 30, dir: -1, phase0: 1.1, speedMul: 1.12, starSize: 13, tint: "#FF8438" },
  { id: 4, rxRatio: 0.91, ryRatio: 0.31, tiltDeg: 30, dir: -1, phase0: 3.35, speedMul: 0.98, starSize: 11, tint: "#FFC970" },
  { id: 5, rxRatio: 0.91, ryRatio: 0.31, tiltDeg: 30, dir: -1, phase0: 5.3, speedMul: 1.08, starSize: 12, tint: "#F95C22" },
];

const STAR_PATH_4PT =
  "M12 0.8 C12.9 7.5 16.5 11.1 23.2 12 C16.5 12.9 12.9 16.5 12 23.2 C11.1 16.5 7.5 12.9 0.8 12 C7.5 11.1 11.1 7.5 12 0.8 Z";

const BURST_ANGLES = [0, 36, 72, 108, 144, 180, 216, 252, 288, 324];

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

/**
 * ShiftBot Orbital Medallion Stage:
 * Renders the bespoke DriveShift Chibi Bot mascot inside a seamless glowing studio orb
 * wrapped by 6 live 60fps 3D-occluded sparkling orbital stars that accelerate with scan/action
 * speed and trigger a celebration burst on completion — zero React re-renders per frame!
 */
export function ShiftBotStage({
  variant,
  state = "idle",
  size = 96,
  burstKey = 0,
  className,
}: {
  variant: MascotVariant;
  state?: OrbVisualState;
  size?: number;
  burstKey?: number;
  className?: string;
}) {
  const uid = useId().replace(/:/g, "");
  const reducedMotion = useReducedMotion();
  const isActive = state === "scanning" || state === "running";
  const isDone = state === "done";
  const medallionPx = Math.round(size * 0.78);

  const phasesRef = useRef<number[]>(MASCOT_STARS.map((s) => s.phase0));
  const omegaRef = useRef<number>(0.65);
  const starRefs = useRef<(HTMLDivElement | null)[]>([]);
  const trail1Refs = useRef<(HTMLSpanElement | null)[]>([]);
  const trail2Refs = useRef<(HTMLSpanElement | null)[]>([]);
  const stateRef = useRef<OrbVisualState>(state);
  stateRef.current = state;

  useEffect(() => {
    let rafId = 0;
    let lastTs = performance.now();
    const half = size / 2;

    const tick = (nowTs: number) => {
      if (document.visibilityState !== "visible") {
        lastTs = nowTs;
        rafId = window.requestAnimationFrame(tick);
        return;
      }

      const dt = Math.min(0.05, Math.max(0.001, (nowTs - lastTs) / 1000));
      lastTs = nowTs;
      const cur = stateRef.current;

      const omegaTarget =
        cur === "running"
          ? 5.8
          : cur === "scanning"
            ? 4.6
            : cur === "done"
              ? 1.35
              : 0.65;
      const rate = omegaTarget > omegaRef.current ? 5.2 : 2.5;
      omegaRef.current += (omegaTarget - omegaRef.current) * Math.min(1, dt * rate);

      const omega = omegaRef.current;
      const speedIntensity = Math.max(0, Math.min(1, (omega - 0.85) / 3.4));

      for (let i = 0; i < MASCOT_STARS.length; i++) {
        const star = MASCOT_STARS[i];
        const nextTheta =
          phasesRef.current[i] + star.dir * omega * star.speedMul * dt;
        phasesRef.current[i] = nextTheta;

        const rx = half * star.rxRatio;
        const ry = half * star.ryRatio;
        const tiltRad = (star.tiltDeg * Math.PI) / 180;

        const pt = ellipsePt(nextTheta, rx, ry, tiltRad);
        const depthNorm = (pt.depth + 1) * 0.5;
        const twinkle =
          0.84 +
          0.2 * Math.sin(nowTs * 0.008 + star.id * 1.9) +
          0.18 * speedIntensity;
        const sc = (0.62 + 0.52 * depthNorm) * (0.94 + 0.22 * speedIntensity);
        const rotDeg =
          (nowTs * (0.04 + 0.14 * speedIntensity) * star.dir + star.id * 52) % 360;

        const el = starRefs.current[i];
        if (el) {
          el.style.transform = `translate3d(${pt.x.toFixed(2)}px, ${pt.y.toFixed(2)}px, 0) scale(${sc.toFixed(3)}) rotate(${rotDeg.toFixed(1)}deg)`;
          el.style.opacity = Math.min(
            1,
            (0.42 + 0.58 * depthNorm) * twinkle
          ).toFixed(3);
          el.style.zIndex = pt.depth >= 0 ? "22" : "5";
        }

        // Curved 2-bead comet tail when scanning / working
        const trails = [
          { ref: trail1Refs.current[i], lag: 0.14 + 0.14 * speedIntensity, op: 0.82, scMul: 0.86, zF: "21", zB: "4" },
          { ref: trail2Refs.current[i], lag: 0.28 + 0.28 * speedIntensity, op: 0.48, scMul: 0.62, zF: "20", zB: "3" },
        ];
        for (const tr of trails) {
          if (!tr.ref) continue;
          if (speedIntensity > 0.04) {
            const tp = ellipsePt(nextTheta - star.dir * tr.lag, rx, ry, tiltRad);
            const td = (tp.depth + 1) * 0.5;
            const tsc = (0.55 + 0.45 * td) * tr.scMul;
            tr.ref.style.transform = `translate3d(${tp.x.toFixed(2)}px, ${tp.y.toFixed(2)}px, 0) scale(${tsc.toFixed(3)})`;
            tr.ref.style.opacity = (
              speedIntensity *
              tr.op *
              (0.35 + 0.65 * td)
            ).toFixed(3);
            tr.ref.style.zIndex = tp.depth >= 0 ? tr.zF : tr.zB;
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

  return (
    <div
      className={cn(
        "relative inline-flex shrink-0 items-center justify-center select-none overflow-visible",
        className
      )}
      style={{ width: size, height: size }}
    >
      {/* 1. Ambient Soft Vermilion-Apricot Glow Halo */}
      <motion.div
        aria-hidden
        className="pointer-events-none absolute inset-[-12%] z-0 rounded-full"
        style={{
          background:
            "radial-gradient(circle, rgba(234,78,23,0.22) 0%, rgba(255,156,74,0.08) 46%, transparent 72%)",
        }}
        animate={
          reducedMotion
            ? undefined
            : isActive
              ? { scale: [0.96, 1.15, 0.96], opacity: [0.55, 0.95, 0.55] }
              : { scale: [0.97, 1.05, 0.97], opacity: [0.42, 0.65, 0.42] }
        }
        transition={{
          duration: isActive ? 1.25 : 4.0,
          repeat: Infinity,
          ease: "easeInOut",
        }}
      />

      {/* 2. Active Sonar Pulse Rings when scanning / running */}
      <AnimatePresence>
        {isActive && !reducedMotion && (
          <>
            {[0, 0.52].map((delay, idx) => (
              <motion.span
                key={`pulse-${idx}`}
                aria-hidden
                className="pointer-events-none absolute z-[2] rounded-full"
                style={{
                  width: medallionPx * 0.96,
                  height: medallionPx * 0.96,
                  border: "1.5px solid rgba(234, 78, 23, 0.62)",
                }}
                initial={{ scale: 0.86, opacity: 0.8 }}
                animate={{ scale: 1.56, opacity: 0 }}
                exit={{ opacity: 0 }}
                transition={{
                  duration: 1.35,
                  delay,
                  repeat: Infinity,
                  ease: "easeOut",
                }}
              />
            ))}
          </>
        )}
      </AnimatePresence>

      {/* 3. Two Luminous Tilted Orbital Tracks */}
      <svg
        aria-hidden
        viewBox="0 0 120 120"
        className="pointer-events-none absolute inset-0 z-[8] h-full w-full overflow-visible"
      >
        <defs>
          <linearGradient id={`botOrbitA-${uid}`} x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#FFE1B6" stopOpacity={isActive ? "0.95" : "0.68"} />
            <stop offset="55%" stopColor="#EA4E17" stopOpacity={isActive ? "0.75" : "0.42"} />
            <stop offset="100%" stopColor="#EA4E17" stopOpacity="0.1" />
          </linearGradient>
          <linearGradient id={`botOrbitB-${uid}`} x1="100%" y1="0%" x2="0%" y2="100%">
            <stop offset="0%" stopColor="#FFD29B" stopOpacity={isActive ? "0.88" : "0.55"} />
            <stop offset="55%" stopColor="#FF6B2B" stopOpacity={isActive ? "0.65" : "0.32"} />
            <stop offset="100%" stopColor="#EA4E17" stopOpacity="0.08" />
          </linearGradient>
        </defs>
        <g transform="rotate(-24 60 60)">
          <ellipse
            cx="60"
            cy="60"
            rx="57"
            ry="20"
            fill="none"
            stroke={`url(#botOrbitA-${uid})`}
            strokeWidth={isActive ? 1.65 : 1.2}
          />
        </g>
        <g transform="rotate(30 60 60)">
          <ellipse
            cx="60"
            cy="60"
            rx="54"
            ry="18.5"
            fill="none"
            stroke={`url(#botOrbitB-${uid})`}
            strokeWidth={isActive ? 1.45 : 1.05}
          />
        </g>
      </svg>

      {/* 4. 6 Live 3D-Occluded Sparkling Orbit Stars + Comet Trails (always visible like LivingCareOrb) */}
      <div
        aria-hidden
        className="pointer-events-none absolute inset-0 overflow-visible"
      >
        {MASCOT_STARS.map((star, idx) => {
          const s1 = Math.max(4, star.starSize * 0.44);
          const s2 = Math.max(2.8, star.starSize * 0.3);
          return (
            <div key={star.id} className="contents">
              <span
                ref={(el) => {
                  trail2Refs.current[idx] = el;
                }}
                className="pointer-events-none absolute left-1/2 top-1/2 rounded-full opacity-0"
                style={{
                  width: s2,
                  height: s2,
                  marginLeft: -s2 / 2,
                  marginTop: -s2 / 2,
                  backgroundColor: "#EA4E17",
                  boxShadow: "0 0 7px rgba(234, 78, 23, 0.85)",
                  willChange: "transform, opacity",
                }}
              />
              <span
                ref={(el) => {
                  trail1Refs.current[idx] = el;
                }}
                className="pointer-events-none absolute left-1/2 top-1/2 rounded-full opacity-0"
                style={{
                  width: s1,
                  height: s1,
                  marginLeft: -s1 / 2,
                  marginTop: -s1 / 2,
                  backgroundColor: "#FFD79A",
                  boxShadow: "0 0 9px rgba(255, 146, 68, 0.92)",
                  willChange: "transform, opacity",
                }}
              />
              <div
                ref={(el) => {
                  starRefs.current[idx] = el;
                }}
                data-mascot-star={star.id}
                className="pointer-events-none absolute left-1/2 top-1/2 flex items-center justify-center"
                style={{
                  width: star.starSize,
                  height: star.starSize,
                  marginLeft: -star.starSize / 2,
                  marginTop: -star.starSize / 2,
                  filter: "drop-shadow(0 0 4px rgba(234, 78, 23, 0.72))",
                  willChange: "transform, opacity",
                }}
              >
                <svg viewBox="0 0 24 24" className="h-full w-full overflow-visible">
                  <path d={STAR_PATH_4PT} fill={star.tint} />
                  <circle cx="12" cy="12" r="2.7" fill="#FFFDF5" />
                </svg>
              </div>
            </div>
          );
        })}
      </div>

      {/* 5. Completion Star Celebration Burst */}
      {burstKey > 0 && (
        <div
          key={`mascot-burst-${burstKey}`}
          aria-hidden
          className="pointer-events-none absolute inset-0 z-[26] flex items-center justify-center overflow-visible"
        >
          {BURST_ANGLES.map((deg, idx) => {
            const rad = (deg * Math.PI) / 180;
            const dist = size * (idx % 2 === 0 ? 0.62 : 0.48);
            return (
              <motion.svg
                key={deg}
                viewBox="0 0 24 24"
                className="absolute overflow-visible"
                style={{
                  width: idx % 2 === 0 ? 10 : 7.5,
                  height: idx % 2 === 0 ? 10 : 7.5,
                  filter: "drop-shadow(0 0 5px rgba(255, 148, 66, 0.9))",
                }}
                initial={{ x: 0, y: 0, scale: 0.2, opacity: 1 }}
                animate={{
                  x: Math.cos(rad) * dist,
                  y: Math.sin(rad) * dist,
                  scale: [0.2, 1.25, 0],
                  opacity: [1, 1, 0],
                }}
                transition={{ duration: 0.82, ease: [0.16, 1, 0.3, 1] }}
              >
                <path
                  d={STAR_PATH_4PT}
                  fill={idx % 2 === 0 ? "#FFF4D4" : "#FF7D36"}
                />
              </motion.svg>
            );
          })}
        </div>
      )}

      {/* 6. ShiftBot Seamless Studio Medallion (zIndex 14 -> stars orbit smoothly behind & in front!) */}
      <motion.div
        className="relative z-[14] overflow-hidden rounded-full ring-2 ring-[#FFF5E8] shadow-[0_8px_22px_rgba(234,78,23,0.16),0_2px_6px_rgba(24,22,19,0.08)] dark:ring-[#FF6B2B]/40 dark:shadow-[0_10px_28px_rgba(0,0,0,0.6),0_0_24px_rgba(255,107,43,0.28)]"
        style={{ width: medallionPx, height: medallionPx }}
        animate={
          reducedMotion
            ? undefined
            : isActive
              ? { y: [0, -3.5, 0], scale: [1, 1.035, 1] }
              : { y: [0, -2.5, 0] }
        }
        whileHover={reducedMotion ? undefined : { scale: 1.05, rotate: -2 }}
        transition={{
          duration: isActive ? 1.45 : 3.8,
          repeat: Infinity,
          ease: "easeInOut",
        }}
      >
        <img
          src={MASCOT_ART[variant]}
          alt="DriveShift ShiftBot"
          draggable={false}
          className="h-full w-full scale-[1.06] object-cover dark:brightness-[0.92] dark:contrast-[1.05]"
        />
        {/* Subtle dark-mode warm edge vignette so medallion blends softly into dark cards */}
        <span
          aria-hidden
          className="pointer-events-none absolute inset-0 hidden rounded-full shadow-[inset_0_0_16px_rgba(20,16,14,0.45)] dark:block"
        />
        {/* Crisp top studio specular glass sheen */}
        <span
          aria-hidden
          className="pointer-events-none absolute inset-x-3 top-1 h-4 rounded-full bg-gradient-to-b from-white/55 to-transparent blur-[1px] dark:from-white/30"
        />
      </motion.div>

      {/* 7. Done Check Badge */}
      <AnimatePresence>
        {isDone && (
          <motion.span
            initial={{ opacity: 0, scale: 0.3 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.4 }}
            transition={SPRING_SNAPPY}
            className="pointer-events-none absolute bottom-[8%] right-[8%] z-[26] inline-flex h-5 w-5 items-center justify-center rounded-full bg-[var(--ok)] text-white shadow-md ring-2 ring-[var(--bg-card)]"
          >
            <Check className="h-3 w-3 stroke-[3]" />
          </motion.span>
        )}
      </AnimatePresence>
    </div>
  );
}

/**
 * Unified DriveShift v5.0 Hero Header featuring ShiftBot + Live Orbital Stars.
 * Eliminates legacy v2–v4 headers, mismatched widths, and pasted dark boxes across all 21 pages.
 */
export function PageMascotHero({
  variant,
  title,
  subtitle,
  eyebrow,
  meta,
  state = "idle",
  burstKey = 0,
  actions,
  bottomBar,
  children,
  className,
}: {
  variant: MascotVariant;
  title: string;
  subtitle: string;
  eyebrow?: string;
  meta?: ReactNode;
  state?: OrbVisualState;
  burstKey?: number;
  actions?: ReactNode;
  bottomBar?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  const footerContent = bottomBar ?? children;
  return (
    <div className={cn("mascot-hero-surface rounded-[14px] p-5", className)}>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex min-w-0 flex-1 items-center gap-4">
          <ShiftBotStage
            variant={variant}
            state={state}
            size={92}
            burstKey={burstKey}
          />
          <div className="min-w-0 flex-1">
            {eyebrow && (
              <p className="text-[12px] font-semibold tracking-[0.005em] text-[var(--accent)]">
                ● {eyebrow}
              </p>
            )}
            <h1 className="mt-0.5 text-[22px] font-bold leading-snug tracking-[-0.02em] text-[var(--text-primary)]">
              {title}
            </h1>
            <p className="mt-1 text-[13px] leading-relaxed text-[var(--text-secondary)]">
              {subtitle}
            </p>
            {meta && <div className="mt-1.5">{meta}</div>}
          </div>
        </div>

        {actions && (
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            {actions}
          </div>
        )}
      </div>

      {footerContent && (
        <div className="mt-4 border-t border-[var(--border-subtle)] pt-4">
          {footerContent}
        </div>
      )}
    </div>
  );
}

/**
 * Inviting ShiftBot Empty State replacing barren empty rectangles across tool pages.
 */
export function MascotEmptyState({
  variant,
  title,
  description,
  highlights,
  action,
  state = "idle",
  className,
}: {
  variant: MascotVariant;
  title: string;
  description: string;
  highlights?: string[];
  action?: ReactNode;
  state?: OrbVisualState;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "surface-card flex flex-col items-center justify-center rounded-[14px] px-6 py-10 text-center",
        className
      )}
    >
      <ShiftBotStage variant={variant} state={state} size={108} />
      <h3 className="mt-3 text-[16px] font-bold tracking-tight text-[var(--text-primary)]">
        {title}
      </h3>
      <p className="mt-1 max-w-lg text-[13px] leading-relaxed text-[var(--text-secondary)]">
        {description}
      </p>
      {highlights && highlights.length > 0 && (
        <div className="mt-4 flex flex-wrap items-center justify-center gap-x-5 gap-y-1.5 text-[12px] text-[var(--text-muted)]">
          {highlights.map((h) => (
            <span key={h} className="inline-flex items-center gap-1.5">
              <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
              {h}
            </span>
          ))}
        </div>
      )}
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}
