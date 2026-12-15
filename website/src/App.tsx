import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { ArrowDownToLine, ArrowUpRight } from "lucide-react";
import { ArchitectureSection } from "./components/ArchitectureSection";
import { DownloadCenter } from "./components/DownloadCenter";
import { FaqSection } from "./components/FaqSection";
import { FeaturesGrid } from "./components/FeaturesGrid";
import { HeroSimulator } from "./components/HeroSimulator";
import { Navbar } from "./components/Navbar";
import { RELEASE_INFO } from "./data/release";

const PROOF_METRICS = [
  { value: "4.90 MB", label: "Bộ cài thuần Rust" },
  { value: "2.24 GB/s", label: "Xác minh đĩa BLAKE3" },
  { value: "1.73s", label: "Quét 200.000+ tệp" },
  { value: "31 / 31", label: "Bài test crash & đối kháng" },
  { value: "0 UAC", label: "Chạy quyền User thường" },
];

export default function App() {
  // Signature Obsidian Dark default for modern native software aesthetic
  const [dark, setDark] = useState<boolean>(true);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
  }, [dark]);

  const primaryArtifact = RELEASE_INFO.artifacts[0];

  return (
    <div className="min-h-screen flex flex-col">
      <Navbar dark={dark} onToggleTheme={() => setDark((d) => !d)} />

      <main className="flex-1">
        {/* Hero Section */}
        <section className="hero-atmosphere relative overflow-hidden pt-12 pb-20 sm:pt-16 sm:pb-24">
          {/* Architectural fading hairline grid */}
          <div
            aria-hidden="true"
            className="bg-arch-grid pointer-events-none absolute inset-0"
          />

          <div className="relative mx-auto max-w-6xl px-6 space-y-11">
            <motion.div
              initial={{ opacity: 0, y: 16 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.48, ease: [0.16, 1, 0.3, 1] }}
              className="mx-auto max-w-4xl text-center space-y-5"
            >
              {/* Subtle Release Pill */}
              <a
                href="#download"
                className="inline-flex items-center gap-2 rounded-full border border-zinc-900/10 bg-white/80 px-3.5 py-1.5 text-[12px] font-medium text-zinc-700 backdrop-blur-md transition hover:border-zinc-900/20 dark:border-white/10 dark:bg-white/[0.04] dark:text-zinc-300 dark:hover:border-white/20"
              >
                <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
                <span>DriveShift v{RELEASE_INFO.version} cho Windows 10 &amp; 11</span>
                <span className="font-mono text-zinc-400 dark:text-zinc-500">•</span>
                <span className="font-mono text-zinc-500 dark:text-zinc-400">
                  {primaryArtifact.sizeLabel}
                </span>
                <ArrowUpRight className="h-3.5 w-3.5 text-zinc-400" />
              </a>

              {/* High-impact Editorial Display Headline */}
              <h1 className="text-[clamp(2.15rem,4.4vw,3.65rem)] font-extrabold tracking-[-0.038em] leading-[1.1] text-zinc-950 dark:text-white">
                Giải phóng ổ C: trong vài giây.
                <br />
                <span className="text-zinc-400 dark:text-zinc-500">
                  An toàn đến từng byte cuối cùng.
                </span>
              </h1>

              {/* Concise High-Clarity Lead */}
              <p className="mx-auto max-w-2xl text-[16px] sm:text-[18px] leading-[1.6] text-zinc-600 dark:text-zinc-400">
                Di chuyển ứng dụng, dự án lập trình và thư mục nặng sang ổ D:, E: bằng{" "}
                <strong className="font-semibold text-zinc-900 dark:text-zinc-100">
                  NTFS Junction
                </strong>
                . Xác minh đọc đĩa thật bằng{" "}
                <strong className="font-semibold text-zinc-900 dark:text-zinc-100">
                  BLAKE3
                </strong>
                , phục hồi tức thì khi mất điện — viết bằng Rust thuần, không cần quyền Admin.
              </p>

              {/* High-Contrast Monochrome CTA Pair */}
              <div className="flex flex-wrap items-center justify-center gap-3 pt-1">
                <a
                  href={primaryArtifact.downloadUrl}
                  download={primaryArtifact.filename}
                  className="inline-flex h-12 items-center gap-2.5 rounded-xl bg-zinc-950 px-6 text-[14.5px] font-semibold text-white shadow-lg shadow-zinc-950/15 transition hover:bg-zinc-800 active:scale-[0.99] dark:bg-white dark:text-zinc-950 dark:shadow-white/5 dark:hover:bg-zinc-200"
                >
                  <ArrowDownToLine className="h-4 w-4" />
                  <span>Tải xuống cho Windows</span>
                  <span className="font-mono text-[12px] opacity-60">
                    {primaryArtifact.sizeLabel}
                  </span>
                </a>

                <a
                  href="#download"
                  className="inline-flex h-12 items-center gap-2 rounded-xl border border-zinc-900/12 bg-white/75 px-5 text-[14px] font-medium text-zinc-800 backdrop-blur-sm transition hover:border-zinc-900/25 hover:bg-white dark:border-white/12 dark:bg-white/[0.03] dark:text-zinc-200 dark:hover:border-white/25 dark:hover:bg-white/[0.06]"
                >
                  <span>Bản Portable &amp; SHA-256</span>
                </a>
              </div>

              <p className="font-mono text-[11.5px] text-zinc-500 dark:text-zinc-500">
                Windows 10 (1809+) &amp; 11 x64 &nbsp;·&nbsp; Miễn phí (MIT) &nbsp;·&nbsp; 100% Offline, không Telemetry
              </p>
            </motion.div>

            {/* Flagship Interactive Windows 11 App Stage */}
            <motion.div
              initial={{ opacity: 0, y: 24 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.55, delay: 0.1, ease: [0.16, 1, 0.3, 1] }}
            >
              <HeroSimulator />
            </motion.div>
          </div>
        </section>

        {/* Architectural Proof Bar (Hairline Divided, Zero Icon Clutter) */}
        <section className="border-y border-zinc-900/[0.07] bg-white/60 dark:border-white/[0.07] dark:bg-[#07090d]">
          <div className="mx-auto grid max-w-6xl grid-cols-2 divide-y divide-zinc-900/[0.07] sm:grid-cols-5 sm:divide-x sm:divide-y-0 dark:divide-white/[0.07]">
            {PROOF_METRICS.map((m) => (
              <div key={m.label} className="px-6 py-7 text-center sm:text-left">
                <div className="font-mono text-2xl font-bold tracking-[-0.03em] text-zinc-950 dark:text-white tabular-nums">
                  {m.value}
                </div>
                <div className="mt-1 text-[12.5px] text-zinc-500 dark:text-zinc-400">
                  {m.label}
                </div>
              </div>
            ))}
          </div>
        </section>

        <FeaturesGrid />
        <ArchitectureSection />
        <DownloadCenter />
        <FaqSection />

        {/* Closing Editorial CTA */}
        <section className="border-t border-zinc-900/[0.07] py-24 dark:border-white/[0.07]">
          <div className="mx-auto max-w-3xl px-6 text-center space-y-6">
            <h2 className="text-3xl font-bold tracking-[-0.035em] text-zinc-950 sm:text-5xl dark:text-white">
              Ổ C: nhẹ trở lại chỉ trong 60 giây.
            </h2>
            <p className="text-[15.5px] text-zinc-600 dark:text-zinc-400">
              Tải bản cài đặt 4.90 MB hoặc bản Portable chạy ngay — giữ nguyên mọi dữ liệu và hoàn tác về ổ gốc bất cứ lúc nào.
            </p>
            <div className="flex flex-wrap items-center justify-center gap-3 pt-2">
              <a
                href={primaryArtifact.downloadUrl}
                download={primaryArtifact.filename}
                className="inline-flex h-12 items-center gap-2.5 rounded-xl bg-zinc-950 px-6 text-[14.5px] font-semibold text-white transition hover:bg-zinc-800 dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-200"
              >
                <ArrowDownToLine className="h-4 w-4" />
                <span>Tải DriveShift v{RELEASE_INFO.version}</span>
              </a>
              <a
                href="#architecture"
                className="inline-flex h-12 items-center rounded-xl border border-zinc-900/12 px-5 text-[14px] font-medium text-zinc-700 transition hover:border-zinc-900/25 hover:text-zinc-950 dark:border-white/12 dark:text-zinc-300 dark:hover:border-white/25 dark:hover:text-white"
              >
                Đọc cơ chế an toàn
              </a>
            </div>
          </div>
        </section>
      </main>

      {/* Ultra-Clean Minimal Footer */}
      <footer className="border-t border-zinc-900/[0.07] py-10 dark:border-white/[0.07]">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-6 text-[13px] text-zinc-500">
          <div className="flex items-center gap-2.5">
            <span className="font-semibold text-zinc-900 dark:text-zinc-200">DriveShift</span>
            <span className="font-mono text-[11.5px]">v{RELEASE_INFO.version}</span>
            <span>·</span>
            <span>Rust + Tauri v2 · Giấy phép MIT</span>
          </div>
          <div className="flex items-center gap-6">
            <a href="#bento" className="transition hover:text-zinc-950 dark:hover:text-white">
              Tính năng
            </a>
            <a href="#architecture" className="transition hover:text-zinc-950 dark:hover:text-white">
              Zero-Data-Loss
            </a>
            <a href="#download" className="transition hover:text-zinc-950 dark:hover:text-white">
              Tải về &amp; SHA-256
            </a>
            <a href="#faq" className="transition hover:text-zinc-950 dark:hover:text-white">
              Hỏi đáp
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
