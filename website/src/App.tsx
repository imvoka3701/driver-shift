import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { ArrowDownToLine, ArrowUpRight } from "lucide-react";
import { ArchitectureSection } from "./components/ArchitectureSection";
import { AudienceSection } from "./components/AudienceSection";
import { DownloadCenter } from "./components/DownloadCenter";
import { FaqSection } from "./components/FaqSection";
import { FeaturesGrid } from "./components/FeaturesGrid";
import { HeroShowcase } from "./components/HeroShowcase";
import { Navbar } from "./components/Navbar";
import { ScrollProgressBar, ScrollReveal } from "./components/ScrollReveal";
import { V2CapabilitiesSection } from "./components/V2CapabilitiesSection";
import { RELEASE_INFO } from "./data/release";

export default function App() {
  const [dark, setDark] = useState<boolean>(true);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
  }, [dark]);

  const primaryArtifact = RELEASE_INFO.artifacts[0];
  const highlights = [
    { value: primaryArtifact.sizeLabel, label: "Thuần Rust, cài trong 5 giây" },
    { value: "51 bài test", label: "Kiểm định Zero-Data-Loss & mất điện" },
    { value: "Không cần Admin", label: "Kéo-thả & chuột phải Explorer" },
    { value: "100% Offline", label: "Song ngữ Việt/Anh, không quảng cáo" },
  ];

  return (
    <div className="min-h-screen flex flex-col">
      <ScrollProgressBar />
      <Navbar dark={dark} onToggleTheme={() => setDark((d) => !d)} />

      <main className="relative z-0 flex-1">
        {/* Hero Section */}
        <section className="hero-atmosphere relative overflow-hidden pt-10 pb-20 sm:pt-14 sm:pb-24">
          <div
            aria-hidden="true"
            className="bg-arch-grid pointer-events-none absolute inset-0"
          />

          <div className="relative mx-auto max-w-6xl px-6 space-y-12">
            <motion.div
              initial={{ opacity: 0, y: 18 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.52, ease: [0.22, 1, 0.36, 1] }}
              className="mx-auto max-w-5xl text-center space-y-5"
            >
              {/* Liquid Glass Release Pill — single crisp line on mobile & desktop */}
              <a
                href="#v2-suite"
                className="liquid-glass group inline-flex items-center gap-2 whitespace-nowrap rounded-full px-3.5 sm:px-4 py-1.5 text-[11.5px] sm:text-[12px] font-medium text-zinc-700 hover:-translate-y-0.5 dark:text-zinc-200"
              >
                <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.9)]" />
                <span className="sm:hidden">DriveShift v{RELEASE_INFO.version}</span>
                <span className="hidden sm:inline">
                  DriveShift v{RELEASE_INFO.version} cho Windows 10 &amp; 11
                </span>
                <span className="font-mono text-zinc-400 dark:text-zinc-500">•</span>
                <span className="font-mono text-zinc-500 dark:text-zinc-300">
                  {primaryArtifact.sizeLabel}
                </span>
                <ArrowUpRight className="h-3.5 w-3.5 shrink-0 text-zinc-400 transition-transform duration-200 group-hover:translate-x-0.5 group-hover:-translate-y-0.5" />
              </a>

              <h1 className="text-[clamp(2rem,3.9vw,3.35rem)] font-extrabold tracking-[-0.036em] leading-[1.1] text-zinc-950 dark:text-white">
                Ổ C: đầy đỏ?
                <br />
                <span className="text-zinc-400 dark:text-zinc-500">
                  Giải phóng chục GB trong 1 chạm.
                </span>
              </h1>

              <p className="mx-auto max-w-2xl text-[16px] sm:text-[18px] leading-[1.6] text-zinc-600 dark:text-zinc-400">
                Chuyển game, model AI, phần mềm nặng, lọc tệp trùng BLAKE3 và dọn bộ đệm an toàn — mọi thứ vẫn chạy bình thường, không cài lại, không mất dữ liệu.
              </p>

              <div className="flex flex-wrap items-center justify-center gap-3 pt-1">
                <a
                  href={primaryArtifact.downloadUrl}
                  download={primaryArtifact.filename}
                  className="liquid-sheen group inline-flex h-12 items-center gap-2.5 rounded-xl bg-zinc-950 px-6 text-[14.5px] font-semibold text-white shadow-lg shadow-zinc-950/15 transition duration-200 hover:-translate-y-0.5 hover:bg-zinc-800 active:scale-[0.985] dark:bg-white dark:text-zinc-950 dark:shadow-white/5 dark:hover:bg-zinc-100"
                >
                  <ArrowDownToLine className="h-4 w-4 transition-transform duration-200 group-hover:translate-y-0.5" />
                  <span>Tải miễn phí cho Windows</span>
                  <span className="font-mono text-[12px] opacity-60">
                    {primaryArtifact.sizeLabel}
                  </span>
                </a>

                <a
                  href="#download"
                  className="liquid-glass inline-flex h-12 items-center gap-2 rounded-xl px-5 text-[14px] font-medium text-zinc-800 hover:-translate-y-0.5 dark:text-zinc-100"
                >
                  <span>Bản Portable &amp; SHA-256</span>
                </a>
              </div>
            </motion.div>

            {/* Studio Marketing Hero Showcase with Parallax & Liquid Glass HUD */}
            <motion.div
              initial={{ opacity: 0, y: 26, scale: 0.985 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              transition={{ duration: 0.65, delay: 0.1, ease: [0.22, 1, 0.36, 1] }}
            >
              <HeroShowcase />
            </motion.div>
          </div>
        </section>

        {/* Clean 4-Highlight Value Strip */}
        <section className="border-y border-zinc-900/[0.07] bg-white/60 dark:border-white/[0.07] dark:bg-[#07090d]">
          <div className="mx-auto grid max-w-6xl grid-cols-2 divide-y divide-zinc-900/[0.07] sm:grid-cols-4 sm:divide-x sm:divide-y-0 dark:divide-white/[0.07]">
            {highlights.map((m, idx) => (
              <ScrollReveal
                key={m.label}
                delay={idx * 0.06}
                y={14}
                className="px-6 py-7 text-center sm:text-left transition duration-200 hover:bg-zinc-900/[0.02] dark:hover:bg-white/[0.02]"
              >
                <div className="text-xl sm:text-2xl font-bold tracking-[-0.03em] text-zinc-950 dark:text-white tabular-nums">
                  {m.value}
                </div>
                <div className="mt-1 text-[13px] text-zinc-500 dark:text-zinc-400">
                  {m.label}
                </div>
              </ScrollReveal>
            ))}
          </div>
        </section>

        <AudienceSection />
        <FeaturesGrid />
        <V2CapabilitiesSection />
        <ArchitectureSection />
        <DownloadCenter />
        <FaqSection />

        {/* Clean Closing CTA */}
        <section className="border-t border-zinc-900/[0.07] py-24 dark:border-white/[0.07]">
          <ScrollReveal className="mx-auto max-w-3xl px-6 text-center space-y-6">
            <h2 className="text-3xl font-bold tracking-[-0.035em] text-zinc-950 sm:text-5xl dark:text-white">
              Trả lại không gian thoáng cho ổ C: ngay hôm nay.
            </h2>
            <p className="text-[15.5px] text-zinc-600 dark:text-zinc-400">
              Miễn phí trọn đời, cài trong vài giây và luôn có thể hoàn tác về ổ gốc chỉ bằng 1 chạm.
            </p>
            <div className="flex flex-wrap items-center justify-center gap-3 pt-2">
              <a
                href={primaryArtifact.downloadUrl}
                download={primaryArtifact.filename}
                className="liquid-sheen group inline-flex h-12 items-center gap-2.5 rounded-xl bg-zinc-950 px-6 text-[14.5px] font-semibold text-white transition duration-200 hover:-translate-y-0.5 hover:bg-zinc-800 dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-100"
              >
                <ArrowDownToLine className="h-4 w-4 transition-transform duration-200 group-hover:translate-y-0.5" />
                <span>Tải DriveShift v{RELEASE_INFO.version}</span>
              </a>
              <a
                href={RELEASE_INFO.githubRepoUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="liquid-glass inline-flex h-12 items-center rounded-xl px-5 text-[14px] font-medium text-zinc-700 hover:-translate-y-0.5 hover:text-zinc-950 dark:text-zinc-200 dark:hover:text-white"
              >
                Xem mã nguồn trên GitHub
              </a>
            </div>
          </ScrollReveal>
        </section>
      </main>

      {/* Minimal Footer */}
      <footer className="border-t border-zinc-900/[0.07] py-10 dark:border-white/[0.07]">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-6 text-[13px] text-zinc-500">
          <div className="flex items-center gap-2.5">
            <span className="font-semibold text-zinc-900 dark:text-zinc-200">DriveShift</span>
            <span className="font-mono text-[11.5px]">v{RELEASE_INFO.version}</span>
            <span>·</span>
            <span>Windows 10 &amp; 11 · Giấy phép MIT</span>
          </div>
          <div className="flex flex-wrap items-center gap-5 sm:gap-6">
            <a href="#audience" className="transition hover:text-zinc-950 dark:hover:text-white">
              Dành cho ai
            </a>
            <a href="#v2-suite" className="transition hover:text-zinc-950 dark:hover:text-white">
              Mới ở v2.0
            </a>
            <a href="#download" className="transition hover:text-zinc-950 dark:hover:text-white">
              Tải về &amp; SHA-256
            </a>
            <a
              href={`${RELEASE_INFO.githubRepoUrl}/releases`}
              target="_blank"
              rel="noopener noreferrer"
              className="transition hover:text-zinc-950 dark:hover:text-white"
            >
              Releases
            </a>
            <a
              href={RELEASE_INFO.githubRepoUrl}
              target="_blank"
              rel="noopener noreferrer"
              className="transition hover:text-zinc-950 dark:hover:text-white"
            >
              GitHub
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
