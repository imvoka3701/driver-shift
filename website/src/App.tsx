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
      value: isEn ? "Anti-Ads 1-Click" : "Chặn QC 1 chạm",
      label: isEn
        ? "YouTube, Spotify Web & SoundCloud + Watchdog"
        : "YouTube, Spotify Web & SoundCloud + Watchdog",
    },
    {
      value: isEn ? "18 Rust Tools" : "18 công cụ Rust",
      label: isEn
        ? "Disk Shift, RAM Pill, Win11 Privacy & WHQL Drivers"
        : "Chuyển ổ, Dọn RAM, Privacy Win11 & Driver WHQL",
    },
    {
      value: isEn ? "Zero Admin" : "Không cần Admin",
      label: isEn
        ? "Runs safely asInvoker + 100% BLAKE3 verified"
        : "Chạy quyền User + xác minh BLAKE3 & hoàn tác .reg",
    },
    {
      value: "100% Rust",
      label: isEn
        ? "Zero telemetry · Open source · Free forever"
        : "Không quảng cáo · Mã nguồn mở · Miễn phí trọn đời",
    },
  ];

  return (
    <div className="page-atmosphere min-h-screen flex flex-col">
      <ScrollProgressBar />
      <Navbar
        dark={dark}
        lang={lang}
        onToggleTheme={() => setDark((d) => !d)}
        onToggleLang={() => setLang((l) => (l === "vi" ? "en" : "vi"))}
      />

      <main className="relative z-0 flex-1">
        {/* Hero Section — Rich Atmospheric Canvas + Seamless Floating 3D Illustration */}
        <section className="pt-8 pb-16 sm:pt-12 sm:pb-24">
          <div className="mx-auto max-w-6xl px-6 space-y-10">
            <motion.div
              initial={{ opacity: 0, y: 14 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.45, ease: [0.22, 1, 0.36, 1] }}
              className="mx-auto max-w-5xl text-center space-y-5"
            >
              <a
                href="#video-tour"
                className="inline-flex items-center gap-2 text-[12.5px] font-semibold text-[var(--fg-muted)] hover:text-[var(--accent)] transition"
              >
                <span className="h-2 w-2 shrink-0 rounded-full bg-[var(--ok)]" />
                <span>
                  DriveShift v{RELEASE_INFO.version} ·{" "}
                  {isEn
                    ? "Pure-Rust PC Optimizer & 1-Click Anti-Ads"
                    : "Tối ưu Windows & Chặn quảng cáo thuần Rust"}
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
                  ? "Move heavy Steam/Riot games & AI models off C:, block YouTube/Spotify Web/SoundCloud ads in 1 click without Developer Mode, trim idle RAM from a Floating Pill, and harden Windows 11 privacy — 100% Pure Rust."
                  : "Chuyển game nặng & mô hình AI sang ổ D:, chặn quảng cáo YouTube/Spotify Web/SoundCloud 1 chạm không cần Developer Mode, giải phóng RAM tức thì, tắt quảng cáo Windows 11 & quét Driver WHQL chính hãng — thuần Rust 100%."}
              </p>

              <div className="flex flex-wrap items-center justify-center gap-5 pt-2">
                <a
                  href={primaryArtifact.downloadUrl}
                  download={primaryArtifact.filename}
                  className="btn-vermilion inline-flex h-12 items-center gap-2.5 px-7 text-[15px]"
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
                  className="btn-ghost inline-flex h-12 items-center gap-2.5 px-2 text-[15px]"
                >
                  <Play className="h-4 w-4 text-[var(--accent)] fill-current" />
                  <span>
                    {isEn ? "Watch Live App Video" : "Xem video thực tế"}
                  </span>
                </a>
              </div>
            </motion.div>

            {/* Seamless Floating 3D Hero Illustration */}
            <motion.div
              initial={{ opacity: 0, y: 18 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.55, delay: 0.08, ease: [0.22, 1, 0.36, 1] }}
            >
              <HeroVisualStage lang={lang} />
            </motion.div>

            {/* Pure Open Typographic Highlights — ZERO card boxes, ZERO rounded corners */}
            <div className="mx-auto grid max-w-5xl grid-cols-2 gap-8 pt-6 sm:grid-cols-4">
              {highlights.map((m, idx) => (
                <ScrollReveal
                  key={m.value}
                  delay={idx * 0.05}
                  y={10}
                  className="text-center sm:text-left"
                >
                  <div className="text-[21px] sm:text-[23px] lg:text-[25px] font-extrabold tracking-[-0.03em] text-[var(--fg)] tabular-nums whitespace-nowrap">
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

        {/* Single Centered Real-App Execution Video — ONLY the video! */}
        <VideoShowcase lang={lang} />

        {/* 4 Seamless Illustrated Stories + Borderless AI Agent Comparison */}
        <StoryShowcase lang={lang} />

        {/* Borderless Glass Download Center */}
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
            <div className="flex flex-wrap items-center justify-center gap-5 pt-2">
              <a
                href={primaryArtifact.downloadUrl}
                download={primaryArtifact.filename}
                className="btn-vermilion inline-flex h-12 items-center gap-2.5 px-7 text-[15px]"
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
                className="btn-ghost inline-flex h-12 items-center px-2 text-[15px]"
              >
                {isEn ? "View Source on GitHub →" : "Xem mã nguồn trên GitHub →"}
              </a>
            </div>
          </ScrollReveal>
        </section>
      </main>

      {/* Borderless Subtle Glass Footer */}
      <footer className="py-10">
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
              {isEn ? "Live Video" : "Video thực tế"}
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
