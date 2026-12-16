import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { ArrowDownToLine, ArrowUpRight, Terminal } from "lucide-react";
import { BrandMark } from "./components/BrandMark";
import { DownloadCenter } from "./components/DownloadCenter";
import { EngineeringSection } from "./components/EngineeringSection";
import { FaqSection } from "./components/FaqSection";
import { InteractiveGoalStage } from "./components/InteractiveGoalStage";
import { Navbar, type SiteLang } from "./components/Navbar";
import { ScrollProgressBar, ScrollReveal } from "./components/ScrollReveal";
import { VideoShowcase } from "./components/VideoShowcase";
import { VsAgentsSection } from "./components/VsAgentsSection";
import { RELEASE_INFO } from "./data/release";

export default function App() {
  const [dark, setDark] = useState<boolean>(true);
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
      value: "< 500 ms",
      label: isEn
        ? "Goal Solver Dry-Run (0 LLM tokens)"
        : "Tính kế hoạch Dry-Run (0 token AI)",
    },
    {
      value: isEn ? "69 Tests" : "69 bài test",
      label: isEn
        ? "Zero-Data-Loss, WAL & Watchdog verified"
        : "Kiểm định mất điện, BLAKE3 & Watchdog",
    },
    {
      value: "asInvoker",
      label: isEn
        ? "Zero Admin UAC · Tray Guardian 24/7"
        : "Không cần Admin · Tray Guardian 24/7",
    },
    {
      value: "GUI + CLI",
      label: isEn
        ? "100% Pure Rust offline · VI & EN"
        : "Thuần Rust offline · Song ngữ Việt/Anh",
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
        {/* Hero Section — Industrial Precision + Interactive Goal Solver Stage */}
        <section className="hero-atmosphere relative overflow-hidden pt-8 pb-20 sm:pt-12 sm:pb-24">
          <div
            aria-hidden="true"
            className="bg-arch-grid pointer-events-none absolute inset-0"
          />

          <div className="relative mx-auto max-w-6xl px-6 space-y-11">
            <motion.div
              initial={{ opacity: 0, y: 14 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.45, ease: [0.22, 1, 0.36, 1] }}
              className="mx-auto max-w-4xl text-center space-y-5"
            >
              {/* Release Pill */}
              <a
                href="#vs-agents"
                className="group inline-flex items-center gap-2 whitespace-nowrap rounded-full border border-[var(--line-strong)] bg-[var(--bg-elevated)] px-3.5 py-1.5 font-mono text-[11.5px] font-semibold text-[var(--fg-muted)] hover:border-[var(--accent)] transition"
              >
                <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--ok)]" />
                <span>
                  DriveShift v{RELEASE_INFO.version} ·{" "}
                  {isEn ? "Pure-Rust Autopilot" : "Rust Autopilot"}
                </span>
                <span className="hidden text-[var(--fg-subtle)] sm:inline">•</span>
                <span className="hidden text-[var(--accent)] sm:inline">
                  {isEn ? "0 Tokens · 100% Offline" : "0 Token · 100% Offline"}
                </span>
                <ArrowUpRight className="h-3.5 w-3.5 shrink-0 text-[var(--fg-subtle)] group-hover:text-[var(--accent)] transition" />
              </a>

              <h1 className="text-[clamp(2rem,4.2vw,3.55rem)] font-extrabold tracking-[-0.036em] leading-[1.08] text-[var(--fg)]">
                {isEn ? (
                  <>
                    C: drive full?
                    <br />
                    <span className="text-[var(--fg-muted)]">
                      Solve it in milliseconds — no AI agent needed.
                    </span>
                  </>
                ) : (
                  <>
                    Ổ C: đầy đỏ?
                    <br />
                    <span className="text-[var(--fg-muted)]">
                      Lõi Rust giải phóng chục GB, nhanh &amp; an toàn hơn AI Agent.
                    </span>
                  </>
                )}
              </h1>

              <p className="mx-auto max-w-2xl text-[15.5px] sm:text-[17.5px] leading-[1.6] text-[var(--fg-muted)]">
                {isEn
                  ? "Pick how many GB you need back. DriveShift's offline Rust engine computes a zero-hallucination Dry-Run plan across safe caches, BLAKE3 hardlinks, and transparent NTFS Junctions — with 15s crash watchdog & 1-click undo."
                  : "Chọn số GB cần trống thêm. Lõi Rust thuần tự lập kế hoạch Dry-Run không ảo giác: dọn cache an toàn, gộp trùng BLAKE3 Hardlink và chuyển game, AI model, app nặng bằng NTFS Junction — hoàn tác 1 chạm."}
              </p>

              <div className="flex flex-wrap items-center justify-center gap-3 pt-1">
                <a
                  href={primaryArtifact.downloadUrl}
                  download={primaryArtifact.filename}
                  className="btn-vermilion inline-flex h-12 items-center gap-2.5 rounded-xl px-6 text-[14.5px]"
                >
                  <ArrowDownToLine className="h-4 w-4" />
                  <span>
                    {isEn
                      ? `Download v${RELEASE_INFO.version} for Windows`
                      : `Tải miễn phí v${RELEASE_INFO.version} (.msi)`}
                  </span>
                  <span className="font-mono text-[12px] opacity-80">
                    {primaryArtifact.sizeLabel}
                  </span>
                </a>

                <a
                  href="#download"
                  className="inline-flex h-12 items-center gap-2 rounded-xl border border-[var(--line-strong)] bg-[var(--bg-elevated)] px-5 text-[14px] font-semibold text-[var(--fg)] hover:border-[var(--accent)] transition"
                >
                  <Terminal className="h-4 w-4 text-[var(--accent)]" />
                  <span>
                    {isEn ? "Portable, CLI & SHA-256" : "Bản Portable, CLI & SHA-256"}
                  </span>
                </a>
              </div>
            </motion.div>

            {/* Interactive Playable Goal Solver + Ctrl+K + CLI Hero Stage */}
            <motion.div
              initial={{ opacity: 0, y: 20 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.55, delay: 0.08, ease: [0.22, 1, 0.36, 1] }}
            >
              <InteractiveGoalStage lang={lang} />
            </motion.div>
          </div>
        </section>

        {/* Precision 4-Metric Engineering Ribbon */}
        <section className="border-y border-[var(--line)] bg-[var(--bg-elevated)]">
          <div className="mx-auto grid max-w-6xl grid-cols-2 divide-y divide-[var(--line)] sm:grid-cols-4 sm:divide-x sm:divide-y-0">
            {highlights.map((m, idx) => (
              <ScrollReveal
                key={m.value}
                delay={idx * 0.05}
                y={10}
                className="px-6 py-6 text-center sm:text-left"
              >
                <div className="font-mono text-[20px] sm:text-[22px] font-bold tracking-[-0.03em] text-[var(--fg)] tabular-nums">
                  {m.value}
                </div>
                <div className="mt-1 text-[13px] text-[var(--fg-muted)]">
                  {m.label}
                </div>
              </ScrollReveal>
            ))}
          </div>
        </section>

        <VsAgentsSection lang={lang} />
        <VideoShowcase lang={lang} />
        <EngineeringSection lang={lang} />
        <DownloadCenter lang={lang} />
        <FaqSection lang={lang} />

        {/* Closing Industrial CTA */}
        <section className="border-t border-[var(--line)] py-20 sm:py-24">
          <ScrollReveal className="mx-auto max-w-3xl px-6 text-center space-y-5">
            <h2 className="text-[clamp(1.75rem,3.4vw,2.85rem)] font-bold tracking-[-0.035em] leading-[1.12] text-[var(--fg)]">
              {isEn
                ? "Take back your C: drive in 60 seconds."
                : "Trả lại không gian thoáng cho ổ C: trong 60 giây."}
            </h2>
            <p className="text-[15.5px] text-[var(--fg-muted)]">
              {isEn
                ? "100% Pure Rust, zero cloud tokens, open-source MIT, and reversible in 1 click anytime."
                : "100% thuần Rust, 0 token, mã nguồn mở MIT và hoàn tác nguyên vẹn chỉ bằng 1 chạm bất cứ lúc nào."}
            </p>
            <div className="flex flex-wrap items-center justify-center gap-3 pt-2">
              <a
                href={primaryArtifact.downloadUrl}
                download={primaryArtifact.filename}
                className="btn-vermilion inline-flex h-12 items-center gap-2.5 rounded-xl px-6 text-[14.5px]"
              >
                <ArrowDownToLine className="h-4 w-4" />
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
                className="inline-flex h-12 items-center rounded-xl border border-[var(--line-strong)] bg-[var(--bg-elevated)] px-5 text-[14px] font-semibold text-[var(--fg)] hover:border-[var(--accent)] transition"
              >
                {isEn ? "Inspect Source on GitHub" : "Xem mã nguồn trên GitHub"}
              </a>
            </div>
          </ScrollReveal>
        </section>
      </main>

      {/* Minimal Precision Footer */}
      <footer className="border-t border-[var(--line)] py-9">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-6 text-[13px] text-[var(--fg-muted)]">
          <div className="flex items-center gap-2.5">
            <BrandMark size={22} />
            <span className="font-bold tracking-[0.02em] uppercase text-[var(--fg)]">
              DriveShift
            </span>
            <span className="font-mono text-[11.5px]">v{RELEASE_INFO.version}</span>
            <span>·</span>
            <span>Windows 10 &amp; 11 · MIT</span>
          </div>
          <div className="flex flex-wrap items-center gap-5 sm:gap-6">
            <a href="#vs-agents" className="transition hover:text-[var(--fg)]">
              {isEn ? "vs AI Agents" : "So với AI Agent"}
            </a>
            <a href="#video-tour" className="transition hover:text-[var(--fg)]">
              {isEn ? "Walkthrough" : "Xem hoạt động"}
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
