import { useEffect, useRef, useState } from "react";
import {
  motion,
  useMotionValue,
  useSpring,
  useTransform,
  type MotionValue,
} from "motion/react";
import botSadBase from "../assets/mascots/bot-antiads-sad-base.webp";
import botSadEyes from "../assets/mascots/bot-antiads-sad-eyes.webp";
import botWakeBase from "../assets/mascots/bot-antiads-wake-base.webp";
import botWakeEyes from "../assets/mascots/bot-antiads-wake-eyes.webp";
import botCrouchBase from "../assets/mascots/bot-antiads-crouch-base.webp";
import botCrouchEyes from "../assets/mascots/bot-antiads-crouch-eyes.webp";
import botLeapBase from "../assets/mascots/bot-antiads-leap-base.webp";
import botLeapEyes from "../assets/mascots/bot-antiads-leap-eyes.webp";
import botHappyBase from "../assets/mascots/bot-antiads-happy-base.webp";
import botHappyEyes from "../assets/mascots/bot-antiads-happy-eyes.webp";
import type { AntiAdsLayerState } from "../types";

export interface AntiAdsShiftBot3DProps {
  master: AntiAdsLayerState;
  /** Live slider drag ratio: -1 (left/off), 0 (rest), +1 (right/activate). */
  dragProgress: MotionValue<number>;
  /** Incremented on OFF -> ON transition to trigger choreographed leap sequence. */
  celebrationKey?: number;
  size?: number;
}

type FrameKey = "sad" | "wake" | "crouch" | "leap" | "happy";

interface ShiftBotFrameSpec {
  key: FrameKey;
  baseSrc: string;
  eyesSrc: string;
  alt: string;
  /** Exact obsidian glass inner clip-path on the 460×460 normalized sprite so moving eyes stay 100% inside visor. */
  visorClip: string;
  /** Exact midpoint of the eyes on the 460×460 canvas (used as transform-origin for natural blinking). */
  eyeOrigin: string;
  /** Normalized visor center (0..1) inside the sprite rect for parallax eye-tracking math. */
  visorCenterX: number;
  visorCenterY: number;
}

const FRAME_LIST: ShiftBotFrameSpec[] = [
  {
    key: "sad",
    baseSrc: botSadBase,
    eyesSrc: botSadEyes,
    alt: "ShiftBot resting sad with shield lowered",
    visorClip: "inset(19.5% 33.0% 53.5% 27.0% round 12%)",
    eyeOrigin: "47.9% 34.6%",
    visorCenterX: 0.47,
    visorCenterY: 0.33,
  },
  {
    key: "wake",
    baseSrc: botWakeBase,
    eyesSrc: botWakeEyes,
    alt: "ShiftBot waking up attentively",
    visorClip: "inset(19.5% 33.0% 53.5% 27.0% round 12%)",
    eyeOrigin: "48.3% 33.2%",
    visorCenterX: 0.47,
    visorCenterY: 0.33,
  },
  {
    key: "crouch",
    baseSrc: botCrouchBase,
    eyesSrc: botCrouchEyes,
    alt: "ShiftBot crouching and charging shield",
    visorClip: "inset(21.2% 33.2% 51.8% 27.0% round 12%)",
    eyeOrigin: "48.2% 33.7%",
    visorCenterX: 0.47,
    visorCenterY: 0.35,
  },
  {
    key: "leap",
    baseSrc: botLeapBase,
    eyesSrc: botLeapEyes,
    alt: "ShiftBot leaping joyfully with glowing shield",
    visorClip: "inset(14.0% 40.0% 58.5% 21.5% round 12%)",
    eyeOrigin: "41.4% 26.7%",
    visorCenterX: 0.41,
    visorCenterY: 0.28,
  },
  {
    key: "happy",
    baseSrc: botHappyBase,
    eyesSrc: botHappyEyes,
    alt: "ShiftBot floating happily with active shield",
    visorClip: "inset(15.2% 39.4% 57.4% 21.5% round 12%)",
    eyeOrigin: "42.3% 28.2%",
    visorCenterX: 0.41,
    visorCenterY: 0.29,
  },
];

const FRAME_BY_KEY: Record<FrameKey, ShiftBotFrameSpec> = FRAME_LIST.reduce(
  (acc, item) => {
    acc[item.key] = item;
    return acc;
  },
  {} as Record<FrameKey, ShiftBotFrameSpec>
);

/**
 * 5-Keyframe Studio 3D Pixar Interactive ShiftBot (`AntiAdsShiftBot3D`):
 * - 100% authentic original 3D Pixar ShiftBot character split cleanly into:
 *     (1) glossy ceramic body + stationary obsidian glass visor reflections (`*-base.webp`), and
 *     (2) real glowing amber 3D Pixar LED eyes (`*-eyes.webp`).
 * - **Steady body, live tracking eyes**: moving the mouse cursor anywhere across the app smoothly
 *   glides ONLY the glowing LED eyes inside the black obsidian visor (clipped cleanly to the glass)
 *   with natural periodic blinking — ZERO whole-body mouse wobble!
 * - Real-time slider scrubbing: dragging the Liquid Glass slider smoothly progresses ShiftBot
 *   through `sad` → `wake` → `crouch`, then plays `crouch` → `leap` → `happy` on activation.
 */
export function AntiAdsShiftBot3D({
  master,
  dragProgress,
  celebrationKey = 0,
  size = 224,
}: AntiAdsShiftBot3DProps) {
  const rootRef = useRef<HTMLDivElement | null>(null);
  const prevMasterRef = useRef<AntiAdsLayerState>(master);

  const isOn = master === "ON";
  const isStarting = master === "STARTING";
  const isDegraded =
    master === "DEGRADED" ||
    master === "BLOCKED_UAC" ||
    master === "OVERRIDDEN";

  // Choreographed timeline phase override (`null` means driven live by state + slider drag)
  const [seqFrame, setSeqFrame] = useState<FrameKey | null>(null);
  const [seqMotion, setSeqMotion] = useState<"none" | "launch" | "land" | "peek">("none");
  const [dragFrame, setDragFrame] = useState<FrameKey | null>(null);
  const [isBlinking, setIsBlinking] = useState(false);
  const timersRef = useRef<number[]>([]);

  const clearTimers = () => {
    for (const id of timersRef.current) window.clearTimeout(id);
    timersRef.current = [];
  };

  // Resolve active 3D Pixar frame cleanly (priority: choreographed sequence > live slider drag > state rest)
  const restFrame: FrameKey = isOn
    ? "happy"
    : isStarting
      ? "crouch"
      : isDegraded
        ? "wake"
        : "sad";
  const activeFrame: FrameKey = seqFrame ?? dragFrame ?? restFrame;
  const activeSpecRef = useRef<ShiftBotFrameSpec>(FRAME_BY_KEY[activeFrame]);
  activeSpecRef.current = FRAME_BY_KEY[activeFrame];

  // Smooth spring following live slider drag ONLY (zero cursor wobble!)
  const smoothDrag = useSpring(dragProgress, { stiffness: 320, damping: 28 });
  const dragLiftY = useTransform(smoothDrag, [-1, 0, 0.5, 0.92, 1], [5, 0, 4, 8, -6]);
  const dragScaleX = useTransform(smoothDrag, [-1, 0, 0.65, 1], [0.985, 1, 1.04, 0.97]);
  const dragScaleY = useTransform(smoothDrag, [-1, 0, 0.65, 1], [0.99, 1, 0.96, 1.045]);

  // Eye-ONLY cursor tracking inside the black obsidian visor (scales proportionally with `size`)
  const scaleFactor = size / 224;
  const rawEyeX = useMotionValue(0);
  const rawEyeY = useMotionValue(0);
  const eyeX = useSpring(rawEyeX, { stiffness: 280, damping: 24, mass: 0.65 });
  const eyeY = useSpring(rawEyeY, { stiffness: 280, damping: 24, mass: 0.65 });

  useEffect(() => {
    const updateEyesFromPoint = (clientX: number, clientY: number) => {
      const el = rootRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      const spec = activeSpecRef.current;
      const cx = rect.left + rect.width * spec.visorCenterX;
      const cy = rect.top + rect.height * spec.visorCenterY;
      const dx = clientX - cx;
      const dy = clientY - cy;

      // Smooth asymptotic saturation (atan-like feel so eyes track smoothly both near & far corners)
      const nx = Math.max(-1, Math.min(1, dx / 260));
      const ny = Math.max(-1, Math.min(1, dy / 220));

      // Slight asymmetry matches ShiftBot's 3/4 head pose so eyes stay comfortably inside visor walls
      const maxLeft = 9.5 * scaleFactor;
      const maxRight = 7.2 * scaleFactor;
      const maxVert = 6.2 * scaleFactor;

      rawEyeX.set(nx < 0 ? nx * maxLeft : nx * maxRight);
      rawEyeY.set(ny * maxVert);
    };

    const onPointerMove = (e: PointerEvent) => {
      updateEyesFromPoint(e.clientX, e.clientY);
    };
    const onMouseMove = (e: MouseEvent) => {
      updateEyesFromPoint(e.clientX, e.clientY);
    };
    const onLeave = () => {
      rawEyeX.set(0);
      rawEyeY.set(0);
    };

    window.addEventListener("pointermove", onPointerMove, { passive: true });
    window.addEventListener("mousemove", onMouseMove, { passive: true });
    document.addEventListener("mouseleave", onLeave);
    window.addEventListener("blur", onLeave);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("mousemove", onMouseMove);
      document.removeEventListener("mouseleave", onLeave);
      window.removeEventListener("blur", onLeave);
    };
  }, [rawEyeX, rawEyeY, scaleFactor]);

  // Organic periodic natural eye blinking (only eyes blink; body stays serene)
  useEffect(() => {
    let blinkTimeout: number | null = null;
    let openTimeout: number | null = null;
    let cancelled = false;

    const scheduleBlink = () => {
      const delay = 2800 + Math.round(Math.random() * 2600);
      blinkTimeout = window.setTimeout(() => {
        if (cancelled) return;
        setIsBlinking(true);
        openTimeout = window.setTimeout(() => {
          if (cancelled) return;
          setIsBlinking(false);
          scheduleBlink();
        }, 135);
      }, delay);
    };

    scheduleBlink();
    return () => {
      cancelled = true;
      if (blinkTimeout !== null) window.clearTimeout(blinkTimeout);
      if (openTimeout !== null) window.clearTimeout(openTimeout);
    };
  }, []);

  // Real-time frame scrubbing as the user drags the Liquid Glass slider!
  useEffect(() => {
    const unsub = dragProgress.on("change", (v) => {
      if (isOn) {
        if (v < -0.58) setDragFrame("sad");
        else if (v < -0.16) setDragFrame("wake");
        else setDragFrame(null);
      } else if (isDegraded) {
        if (v > 0.35) setDragFrame("crouch");
        else if (v < -0.25) setDragFrame("sad");
        else setDragFrame(null);
      } else {
        if (v > 0.45) setDragFrame("crouch");
        else if (v > 0.08) setDragFrame("wake");
        else setDragFrame(null);
      }
    });
    return unsub;
  }, [dragProgress, isOn, isDegraded]);

  // Play full 5-stage choreographed launch (`crouch → leap → happy`) or landing (`wake → sad`) on master transition!
  const playLaunchSequence = () => {
    clearTimers();
    setSeqFrame("crouch");
    setSeqMotion("launch");
    timersRef.current.push(
      window.setTimeout(() => setSeqFrame("leap"), 95),
      window.setTimeout(() => setSeqFrame("happy"), 390),
      window.setTimeout(() => {
        setSeqFrame(null);
        setSeqMotion("none");
      }, 760)
    );
  };

  const playLandingSequence = () => {
    clearTimers();
    setSeqFrame("wake");
    setSeqMotion("land");
    timersRef.current.push(
      window.setTimeout(() => setSeqFrame("sad"), 210),
      window.setTimeout(() => {
        setSeqFrame(null);
        setSeqMotion("none");
      }, 540)
    );
  };

  useEffect(() => {
    const prev = prevMasterRef.current;
    prevMasterRef.current = master;
    setDragFrame(null);

    if (master === "ON" && prev !== "ON") {
      playLaunchSequence();
    } else if (
      master === "OFF" &&
      (prev === "ON" ||
        prev === "DEGRADED" ||
        prev === "BLOCKED_UAC" ||
        prev === "OVERRIDDEN")
    ) {
      playLandingSequence();
    }
    return () => {};
  }, [master]);

  useEffect(() => {
    if (celebrationKey > 0 && isOn) {
      playLaunchSequence();
    }
  }, [celebrationKey, isOn]);

  useEffect(() => () => clearTimers(), []);

  // Interactive click-to-play reaction: joyful mini-leap when ON, curious wake peek when OFF!
  const handlePet = () => {
    if (isStarting) return;
    if (isOn) {
      playLaunchSequence();
    } else {
      clearTimers();
      setSeqFrame("wake");
      setSeqMotion("peek");
      timersRef.current.push(
        window.setTimeout(() => setSeqFrame("crouch"), 220),
        window.setTimeout(() => setSeqFrame("wake"), 440),
        window.setTimeout(() => {
          setSeqFrame(null);
          setSeqMotion("none");
        }, 680)
      );
    }
  };

  const isEnergetic = activeFrame === "leap" || activeFrame === "happy";
  const isCharging = activeFrame === "crouch";

  return (
    <div
      ref={rootRef}
      data-testid="shiftbot-root"
      onClick={handlePet}
      title="Nhấn vào ShiftBot nhé!"
      style={{
        width: size,
        height: size,
      }}
      className="relative z-20 flex cursor-pointer items-center justify-center select-none"
    >
      {/* Steady Body Wrapper: reacts ONLY to slider drag & click tap — ZERO cursor wobble! */}
      <motion.div
        data-testid="shiftbot-body"
        style={{
          y: dragLiftY,
          scaleX: dragScaleX,
          scaleY: dragScaleY,
        }}
        whileTap={{ scale: 0.96 }}
        className="relative h-full w-full will-change-transform"
      >
        {/* Choreographed Jump / Land / Peek Physics Arc */}
        <motion.div
          animate={
            seqMotion === "launch"
              ? {
                  y: [10, -24, 2, -6, 0],
                  scaleX: [1.06, 0.95, 1.04, 0.99, 1],
                  scaleY: [0.93, 1.06, 0.96, 1.01, 1],
                  rotate: [0, -2.5, 1, 0, 0],
                }
              : seqMotion === "land"
                ? {
                    y: [-10, 5, 0],
                    scaleX: [0.98, 1.05, 1],
                    scaleY: [1.02, 0.94, 1],
                  }
                : seqMotion === "peek"
                  ? {
                      y: [0, -10, 2, 0],
                      scaleX: [1, 0.97, 1.03, 1],
                      scaleY: [1, 1.04, 0.97, 1],
                    }
                  : { y: 0, scaleX: 1, scaleY: 1, rotate: 0 }
          }
          transition={{
            duration: seqMotion === "launch" ? 0.72 : seqMotion === "land" ? 0.48 : 0.62,
            ease: [0.22, 1, 0.36, 1],
          }}
          className="relative h-full w-full"
        >
          {/* Calm Living Idle Float / Breath (pure smooth vertical bob, zero awkward side-to-side sway) */}
          <motion.div
            animate={
              isEnergetic
                ? { y: [0, -8, 0] }
                : isCharging
                  ? { y: [1.5, -3.5, 1.5] }
                  : activeFrame === "wake"
                    ? { y: [0, -2.5, 0] }
                    : { y: [0, 2.5, 0] }
            }
            transition={{
              duration: isCharging ? 0.8 : isEnergetic ? 2.4 : activeFrame === "wake" ? 3.0 : 4.2,
              repeat: Infinity,
              ease: "easeInOut",
            }}
            className="relative h-full w-full"
          >
            {/* Preloaded 5-Frame Studio 3D Pixar Stack: Clean Ceramic Body + Live Cursor-Tracking Eyes */}
            {FRAME_LIST.map((f) => {
              const isCurrent = activeFrame === f.key;
              return (
                <motion.div
                  key={f.key}
                  initial={false}
                  animate={{
                    opacity: isCurrent ? 1 : 0,
                    scale: isCurrent ? 1 : 0.985,
                  }}
                  transition={{
                    opacity: { duration: seqMotion !== "none" ? 0.12 : 0.16, ease: "easeOut" },
                    scale: { duration: 0.16, ease: "easeOut" },
                  }}
                  className="pointer-events-none absolute inset-0 h-full w-full will-change-[opacity,transform]"
                >
                  {/* Layer 1: Authentic 3D Pixar Ceramic Body & Glossy Obsidian Visor (stationary) */}
                  <img
                    src={f.baseSrc}
                    alt={f.alt}
                    draggable={false}
                    className="pointer-events-none absolute inset-0 h-full w-full object-contain drop-shadow-[0_14px_26px_rgba(23,21,18,0.16)] dark:drop-shadow-[0_16px_30px_rgba(0,0,0,0.58)]"
                  />

                  {/* Layer 2: Obsidian Visor Glass Clip Boundary */}
                  <div
                    style={{ clipPath: f.visorClip }}
                    className="pointer-events-none absolute inset-0 h-full w-full"
                  >
                    {/* Live Cursor-Tracking Translation (ONLY eyes move!) */}
                    <motion.div
                      data-testid={isCurrent ? "shiftbot-eyes-active" : undefined}
                      style={{
                        x: eyeX,
                        y: eyeY,
                      }}
                      className="pointer-events-none absolute inset-0 h-full w-full will-change-transform"
                    >
                      {/* Natural Periodic Blink anchored right at this frame's exact eye midpoint */}
                      <motion.img
                        src={f.eyesSrc}
                        alt=""
                        aria-hidden="true"
                        draggable={false}
                        animate={{ scaleY: isBlinking ? 0.08 : 1 }}
                        transition={{ duration: 0.085, ease: "easeInOut" }}
                        style={{ transformOrigin: f.eyeOrigin }}
                        className="pointer-events-none absolute inset-0 h-full w-full object-contain"
                      />
                    </motion.div>
                  </div>
                </motion.div>
              );
            })}
          </motion.div>
        </motion.div>
      </motion.div>
    </div>
  );
}
