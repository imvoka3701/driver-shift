import { useRef } from "react";
import { motion, useScroll, useTransform } from "motion/react";
import { ArrowRight, RotateCcw, ShieldCheck } from "lucide-react";

export function HeroShowcase() {
  const stageRef = useRef<HTMLDivElement>(null);
  const { scrollYProgress } = useScroll({
    target: stageRef,
    offset: ["start end", "end start"],
  });

  // Gentle Apple-like scroll depth parallax on the 3D render
  const imgY = useTransform(scrollYProgress, [0, 1], ["-3%", "4%"]);
  const imgScale = useTransform(scrollYProgress, [0, 0.5, 1], [1.05, 1.0, 1.04]);

  return (
    <div ref={stageRef} className="relative mx-auto max-w-5xl">
      {/* Subtle studio ambient aura */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute -inset-x-8 -top-6 h-48 rounded-full bg-blue-500/15 blur-3xl dark:bg-blue-500/20"
      />

      <div className="app-stage-shell group relative overflow-hidden rounded-2xl sm:rounded-3xl">
        <div className="specular-edge h-px w-full" />

        {/* Flagship 3D Studio Marketing Key Visual with subtle scroll parallax */}
        <div className="relative aspect-[16/10] sm:aspect-[16/9] w-full overflow-hidden bg-[#050608]">
          <motion.img
            style={{ y: imgY, scale: imgScale }}
            src="./marketing/hero-drives.jpg"
            alt="DriveShift giải phóng dung lượng từ ổ C: sang ổ D: và E: mượt mà không mất dữ liệu"
            className="h-full w-full object-cover object-center will-change-transform"
          />

          {/* Subtle vignette for crystal legibility */}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#050608]/85 via-transparent to-[#050608]/28"
          />

          {/* iOS 27 Liquid Glass floating before/after pill (compact on mobile so 3D drives stay completely unobstructed) */}
          <div className="liquid-glass-dark absolute left-3 top-3 sm:left-6 sm:top-6 inline-flex items-center gap-1.5 sm:gap-2.5 rounded-full px-3 py-1 sm:px-4 sm:py-1.5 whitespace-nowrap">
            <span className="h-2 w-2 shrink-0 rounded-full bg-amber-400 shadow-[0_0_8px_rgba(251,191,36,0.8)]" />
            <span className="font-mono text-[10.5px] sm:text-[11.5px] font-medium text-zinc-200">
              C: 92%
            </span>
            <ArrowRight className="h-3 w-3 shrink-0 text-zinc-400" />
            <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.9)]" />
            <span className="font-mono text-[10.5px] sm:text-[11.5px] font-semibold text-emerald-300">
              38% (+68 GB)
            </span>
          </div>

          {/* Desktop bottom Liquid Glass floating bars (hidden on mobile to avoid covering 3D drives) */}
          <div className="hidden sm:flex absolute inset-x-6 bottom-6 flex-wrap items-center justify-between gap-3">
            <div className="liquid-glass-dark inline-flex items-center gap-2.5 rounded-2xl px-4 py-2">
              <span className="font-mono text-[11px] font-semibold text-sky-300">
                C: → D:, E:
              </span>
              <span className="text-[12px] text-zinc-100">
                Game, ứng dụng &amp; tài liệu vẫn mở bình thường
              </span>
            </div>

            <div className="liquid-glass-dark inline-flex items-center gap-4 rounded-2xl px-4 py-2 text-[12px] text-zinc-100">
              <span className="inline-flex items-center gap-1.5">
                <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" />
                Đối chiếu 100% từng byte
              </span>
              <span className="text-white/20">|</span>
              <span className="inline-flex items-center gap-1.5">
                <RotateCcw className="h-3.5 w-3.5 text-sky-400" />
                Hoàn tác 1 chạm
              </span>
            </div>
          </div>
        </div>

        {/* Mobile-only clean footer strip below image (keeps 100% of 3D drives unobstructed) */}
        <div className="flex sm:hidden flex-wrap items-center justify-between gap-2 border-t border-white/10 bg-[#090c14] px-3.5 py-2.5 text-[11px] text-zinc-200">
          <span className="font-mono font-semibold text-sky-300">C: → D:, E:</span>
          <span className="inline-flex items-center gap-1 text-emerald-300">
            <ShieldCheck className="h-3.5 w-3.5" />
            Khớp 100% • Hoàn tác 1 chạm
          </span>
        </div>
      </div>
    </div>
  );
}
