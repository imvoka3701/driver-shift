import { motion } from "motion/react";
import { Play, RotateCcw, ShieldCheck, Zap } from "lucide-react";
import type { SiteLang } from "./Navbar";

export function HeroVisualStage({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";

  return (
    <div className="relative mx-auto max-w-5xl">
      {/* Lively Editorial 3D Hero Illustration — zero borders, warm studio framing */}
      <div className="tonal-stage group relative overflow-hidden rounded-[28px] sm:rounded-[34px]">
        <img
          src="./illustrations/hero-fun.jpg"
          alt={
            isEn
              ? "Playful 3D illustration of a relieved C: SSD sliding games, AI models, video tools, and folders smoothly across a vermilion bridge into a roomy emerald D: vault"
              : "Minh họa 3D sống động: ổ C: nhẹ nhõm trượt game, model AI, ứng dụng dựng phim và thư mục qua cầu nối sang ổ D: rộng rãi dưới khiên bảo vệ"
          }
          className="block aspect-[16/9] w-full object-cover transition-transform duration-700 ease-out group-hover:scale-[1.02]"
        />

        {/* Subtle bottom watch-video floating CTA pill */}
        <a
          href="#video-tour"
          className="floating-chip absolute bottom-4 right-4 sm:bottom-6 sm:right-6 inline-flex items-center gap-2.5 rounded-full px-4 py-2.5 text-[13px] font-bold text-[var(--fg)] transition hover:scale-[1.03]"
        >
          <span className="flex h-7 w-7 items-center justify-center rounded-full bg-[var(--accent)] text-white">
            <Play className="h-3.5 w-3.5 translate-x-[1px] fill-current" />
          </span>
          <span>
            {isEn ? "Watch 60s Vietnamese Demo" : "Xem video hướng dẫn 60s"}
          </span>
        </a>

        {/* Top-left floating relief badge */}
        <motion.div
          initial={{ opacity: 0, y: 8 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ delay: 0.25, duration: 0.45 }}
          className="floating-chip hidden sm:inline-flex absolute top-5 left-5 items-center gap-2.5 rounded-full px-4 py-2 text-[12.5px] font-semibold text-[var(--fg)]"
        >
          <span className="flex h-6 w-6 items-center justify-center rounded-full bg-[var(--ok-soft)] text-[var(--ok)]">
            <ShieldCheck className="h-3.5 w-3.5" />
          </span>
          <span>
            {isEn
              ? "C: Drive Lightened +48 GB · Apps run unchanged"
              : "Ổ C: nhẹ tênh +48 GB · App chạy mượt như cũ"}
          </span>
        </motion.div>

        {/* Bottom-left quick micro-badges */}
        <motion.div
          initial={{ opacity: 0, y: 8 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ delay: 0.35, duration: 0.45 }}
          className="hidden md:flex absolute bottom-6 left-6 items-center gap-2"
        >
          <span className="floating-chip inline-flex items-center gap-1.5 rounded-full px-3.5 py-1.5 text-[12px] font-semibold text-[var(--fg)]">
            <Zap className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>{isEn ? "0.42s Offline Rust" : "0.42s Rust thuần"}</span>
          </span>
          <span className="floating-chip inline-flex items-center gap-1.5 rounded-full px-3.5 py-1.5 text-[12px] font-semibold text-[var(--fg)]">
            <RotateCcw className="h-3.5 w-3.5 text-[var(--ok)]" />
            <span>{isEn ? "1-Click Undo" : "Hoàn tác 1 chạm"}</span>
          </span>
        </motion.div>
      </div>
    </div>
  );
}
