import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { ArrowDownToLine, Play } from "lucide-react";
import { BrandMark } from "./components/BrandMark";
import { DownloadCenter } from "./components/DownloadCenter";
import { FaqSection } from "./components/FaqSection";
import { HeroVisualStage } from "./components/HeroVisualStage";
import { Navbar, type SiteLang } from "./components/Navbar";
import { ScrollProgressBar, ScrollReveal } from "./components/ScrollReveal";
import { StoryShowcase } from "./components/StoryShowcase";
import { VideoShowcase } from "./components/VideoShowcase";
import { RELEASE_INFO } from "./data/release";

export default function App() {
  // Default to Warm Editorial Alabaster light mode so the lively 3D studio illustrations shine seamlessly; Dark mode toggle stays 1 click away!
  const [dark, setDark] = useState<boolean>(false);
  const [lang, setLang] = useState<SiteLang>("vi");
  const isEn = lang === "en";

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
  }, [dark]);

  useEffect(() => {
    document.documentElement.lang = lang;
    document.title =
      lang === "en"
        ? `DriveShift v${RELEASE_INFO.version} — Pure-Rust Storage Autopilot for Windows 10/11`
        : `DriveShift v${RELEASE_INFO.version} — Pure-Rust Storage Autopilot cho Windows 10/11`;
  }, [lang]);

  const primaryArtifact = RELEASE_INFO.artifacts[0];
  const highlights = [
    {
      value: "< 0.5s",
      label: isEn
        ? "Offline Rust Goal Solver (0 tokens)"
        : "Lập kế hoạch bằng Rust (0 token AI)",
    },
    {
      value: isEn ? "69 Tests" : "69 bài test",
      label: isEn
        ? "Power-loss WAL & BLAKE3 verified"
        : "Kiểm định chống mất điện & BLAKE3",
    },
    {
      value: isEn ? "Zero Admin" : "Không cần Admin",
      label: isEn
        ? "Runs safely asInvoker + Tray Guardian"
        : "Chạy quyền User + Tray Guardian 24/7",
    },
    {
      value: "GUI + CLI",
      label: isEn
        ? "100% Pure Rust · Free forever"
        : "Thuần Rust 100% · Miễn phí trọn đời",
    },
  ];

  return (
    <div className="min-h-screen flex flex-col">
      <ScrollProgressBar />
      <Navbar
        dark={dark}
        lang={lang}
        onToggleTheme={() => setDark((d) => !d)}
        onToggleLang={() => setLang((l) => (l === "vi" ? "en" : "vi"))}
      />

      <main className="relative z-0 flex-1">
        {/* Hero Section — Pure Borderless Editorial Typography + Lively 3D Studio Visual */}
        <section className="pt-8 pb-16 sm:pt-12 sm:pb-24">
          <div className="mx-auto max-w-6xl px-6 space-y-12">
            <motion.div
              initial={{ opacity: 0, y: 14 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.45, ease: [0.22, 1, 0.36, 1] }}
              className="mx-auto max-w-5xl text-center space-y-5"
            >
              <a
                href="#video-tour"
                className="inline-flex items-center gap-2 rounded-full bg-[var(--surface-1)] px-4 py-1.5 text-[12.5px] font-semibold text-[var(--fg-muted)] hover:bg-[var(--surface-3)] hover:text-[var(--fg)] transition"
              >
                <span className="h-2 w-2 shrink-0 rounded-full bg-[var(--ok)]" />
                <span>
                  DriveShift v{RELEASE_INFO.version} ·{" "}
                  {isEn
                    ? "100% Offline Pure-Rust Autopilot"
                    : "Thuần Rust 100% Offline · 0 Token AI"}
                </span>
              </a>

              <h1 className="text-[clamp(2rem,4vw,3.35rem)] font-extrabold tracking-[-0.036em] leading-[1.1] text-[var(--fg)]">
                {isEn ? (
                  <>
                    C: drive stuffed full?
                    <br />
                    <span className="text-[var(--accent)]">
                      Slide it to D: in one joyful click.
                    </span>
                  </>
                ) : (
                  <>
                    Ổ C: chật cứng báo đỏ?
                    <br />
                    <span className="text-[var(--accent)]">
                      Trượt nhẹ sang ổ D: trong 1 chạm.
                    </span>
                  </>
                )}
              </h1>

              <p className="mx-auto max-w-2xl text-[16px] sm:text-[18px] leading-[1.65] text-[var(--fg-muted)]">
                {isEn
                  ? "Move heavy Steam games, AI models, CapCut, and dev caches off C: with zero reinstalls, zero data loss, and blazing Rust speed — faster and safer than any cloud AI agent."
                  : "Chuyển game nặng, mô hình AI, Adobe, CapCut và bộ nhớ đệm sang ổ khác mà không cần cài lại. Lõi Rust thuần nhanh hơn và an toàn hơn hẳn AI Agent, hoàn tác 1 chạm bất kỳ lúc nào."}
              </p>

              <div className="flex flex-wrap items-center justify-center gap-3.5 pt-1">
                <a
                  href={primaryArtifact.downloadUrl}
                  download={primaryArtifact.filename}
                  className="btn-vermilion inline-flex h-12 items-center gap-2.5 rounded-full px-7 text-[15px]"
                >
                  <ArrowDownToLine className="h-4.5 w-4.5" />
                  <span>
                    {isEn
                      ? `Download v${RELEASE_INFO.version} Free`
                      : `Tải miễn phí v${RELEASE_INFO.version}`}
                  </span>
                  <span className="font-mono text-[12px] opacity-85">
                    {primaryArtifact.sizeLabel}
                  </span>
                </a>

                <a
                  href="#video-tour"
                  className="btn-tonal inline-flex h-12 items-center gap-2.5 rounded-full px-6 text-[14.5px]"
                >
                  <Play className="h-4 w-4 text-[var(--accent)] fill-current" />
                  <span>
                    {isEn ? "Watch Demo Video" : "Xem video lồng tiếng Việt"}
                  </span>
                </a>
              </div>
            </motion.div>

            {/* Playful, Lively Editorial 3D Hero Advertising Visual */}
            <motion.div
              initial={{ opacity: 0, y: 18 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.55, delay: 0.08, ease: [0.22, 1, 0.36, 1] }}
            >
              <HeroVisualStage lang={lang} />
            </motion.div>

            {/* Airy Borderless 4-Metric Ribbon — zero divider lines */}
            <div className="mx-auto grid max-w-5xl grid-cols-2 gap-6 pt-4 sm:grid-cols-4">
              {highlights.map((m, idx) => (
                <ScrollReveal
                  key={m.value}
                  delay={idx * 0.05}
                  y={10}
                  className="text-center sm:text-left"
                >
                  <div className="text-[24px] sm:text-[28px] font-extrabold tracking-[-0.03em] text-[var(--fg)] tabular-nums">
                    {m.value}
                  </div>
                  <div className="mt-1 text-[13.5px] leading-snug text-[var(--fg-muted)]">
                    {m.label}
                  </div>
                </ScrollReveal>
              ))}
            </div>
          </div>
        </section>

        {/* Real 1080p Vietnamese-Voiced Product Tutorial Video */}
        <VideoShowcase lang={lang} />

        {/* 4 Joyful Illustrated Editorial Product Stories + Borderless AI Agent Showdown */}
        <StoryShowcase lang={lang} />

        {/* Borderless Tonal Download Center */}
        <DownloadCenter lang={lang} />

        {/* Borderless FAQ */}
        <FaqSection lang={lang} />

        {/* Closing Airy Editorial CTA */}
        <section className="py-20 sm:py-28">
          <ScrollReveal className="mx-auto max-w-3xl px-6 text-center space-y-6">
            <h2 className="text-[clamp(1.85rem,3.6vw,3rem)] font-extrabold tracking-[-0.035em] leading-[1.12] text-[var(--fg)]">
              {isEn
                ? "Give your C: drive room to breathe today."
                : "Cho ổ C: của bạn thở nhẹ nhàng ngay hôm nay."}
            </h2>
            <p className="text-[16px] text-[var(--fg-muted)]">
              {isEn
                ? "100% Pure Rust, zero tokens, open-source MIT, and 1-click reversible anytime."
                : "100% thuần Rust, 0 token, mã nguồn mở MIT và luôn hoàn tác về ổ gốc chỉ bằng 1 chạm."}
            </p>
            <div className="flex flex-wrap items-center justify-center gap-3.5 pt-2">
              <a
                href={primaryArtifact.downloadUrl}
                download={primaryArtifact.filename}
                className="btn-vermilion inline-flex h-12 items-center gap-2.5 rounded-full px-7 text-[15px]"
              >
                <ArrowDownToLine className="h-4.5 w-4.5" />
                <span>
                  {isEn
                    ? `Download DriveShift v${RELEASE_INFO.version}`
                    : `Tải DriveShift v${RELEASE_INFO.version}`}
                </span>
              </a>
              <a
                href={RELEASE_INFO.githubRepoUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="btn-tonal inline-flex h-12 items-center rounded-full px-6 text-[14.5px]"
              >
                {isEn ? "View Source on GitHub" : "Xem mã nguồn trên GitHub"}
              </a>
            </div>
          </ScrollReveal>
        </section>
      </main>

      {/* Clean Borderless Tonal Footer */}
      <footer className="tonal-recessed py-10">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-6 text-[13.5px] text-[var(--fg-muted)]">
          <div className="flex items-center gap-2.5">
            <BrandMark size={24} />
            <span className="font-extrabold text-[var(--fg)]">DriveShift</span>
            <span className="font-mono text-[12px]">v{RELEASE_INFO.version}</span>
            <span>·</span>
            <span>Windows 10 &amp; 11 · MIT</span>
          </div>
          <div className="flex flex-wrap items-center gap-6">
            <a href="#video-tour" className="transition hover:text-[var(--fg)]">
              {isEn ? "Demo Video" : "Video hướng dẫn"}
            </a>
            <a href="#stories" className="transition hover:text-[var(--fg)]">
              {isEn ? "Highlights" : "Điểm nổi bật"}
            </a>
            <a href="#download" className="transition hover:text-[var(--fg)]">
              {isEn ? "Download & CLI" : "Tải về & CLI"}
            </a>
            <a
              href={`${RELEASE_INFO.githubRepoUrl}/releases`}
              target="_blank"
              rel="noopener noreferrer"
              className="transition hover:text-[var(--fg)]"
            >
              Releases
            </a>
            <a
              href={RELEASE_INFO.githubRepoUrl}
              target="_blank"
              rel="noopener noreferrer"
              className="transition hover:text-[var(--fg)]"
            >
              GitHub
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
