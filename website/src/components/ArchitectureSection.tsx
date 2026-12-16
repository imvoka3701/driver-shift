import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { ChevronDown, Terminal } from "lucide-react";
import { ScrollReveal, handleSpotlightMove } from "./ScrollReveal";

const STEPS = [
  {
    num: "01",
    title: "Chuột phải, kéo-thả hoặc chọn Gợi ý",
    desc: "Bấm chuột phải vào thư mục trên Explorer, kéo-thả vào ứng dụng hoặc chọn ngay trong tab Gợi ý ứng dụng & Storage Treemap.",
  },
  {
    num: "02",
    title: "Sao chép & kiểm chứng BLAKE3 từ đĩa",
    desc: "DriveShift chuyển dữ liệu sang ổ đích (D:, E:) và đọc lại toàn bộ tệp để xác nhận khớp 100% trước khi chạm vào bản gốc.",
  },
  {
    num: "03",
    title: "Dùng tiếp & bảo vệ dài hạn",
    desc: "Ổ C: trống thêm hàng chục GB ngay lập tức. Mọi ứng dụng chạy như cũ, có tệp cứu hộ cài lại Windows và hoàn tác 1 chạm.",
  },
];

const TECH_SPECS = [
  { label: "Lõi hệ thống", value: "Rust Native x64 • 0 DLL ngoài • Không Electron" },
  { label: "Kiểm định toàn vẹn", value: "BLAKE3 SIMD (2.24 GB/s) đọc lại từ đĩa đích" },
  { label: "Phục hồi sau mất điện", value: "SQLite WAL (PRAGMA synchronous = FULL)" },
  { label: "Liên kết & Chống trùng", value: "NTFS Junction, Known Folder & NTFS Hardlink" },
  { label: "Cứu hộ cài lại Win", value: "Portable Vault (.driveshift-vault.json) nối lại 2s" },
  { label: "Tích hợp & Kiểm thử", value: "Single-Instance Named Pipe • 51 bài test tự động" },
];

export function ArchitectureSection() {
  const [showSpecs, setShowSpecs] = useState(false);

  return (
    <section
      id="how-it-works"
      className="scroll-mt-24 mx-auto max-w-6xl px-6 py-24 sm:py-32 space-y-14"
    >
      <ScrollReveal className="mx-auto max-w-2xl text-center space-y-3">
        <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
          Cách sử dụng
        </p>
        <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-5xl dark:text-white">
          Đơn giản chỉ với 3 bước.
        </h2>
      </ScrollReveal>

      {/* Staggered 3-Step Horizontal Strip with Cursor Spotlight & Lift */}
      <div className="grid grid-cols-1 gap-5 md:grid-cols-3">
        {STEPS.map((step, idx) => (
          <ScrollReveal key={step.num} delay={idx * 0.09}>
            <div
              onMouseMove={handleSpotlightMove}
              className="bento-card bento-spotlight bento-lift h-full rounded-2xl p-7 space-y-4"
            >
              <div className="font-mono text-2xl font-bold tracking-tight text-blue-600 dark:text-blue-400">
                {step.num}
              </div>
              <h3 className="text-lg font-bold tracking-[-0.02em] text-zinc-950 dark:text-white">
                {step.title}
              </h3>
              <p className="text-[14.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                {step.desc}
              </p>
            </div>
          </ScrollReveal>
        ))}
      </div>

      {/* Liquid Glass Optional Technical Specs Drawer */}
      <ScrollReveal delay={0.1} className="mx-auto max-w-3xl">
        <button
          type="button"
          aria-expanded={showSpecs}
          aria-controls="tech-specs-panel"
          onClick={() => setShowSpecs((s) => !s)}
          className="liquid-glass flex w-full cursor-pointer items-center justify-between gap-4 rounded-2xl px-5 py-3.5 text-left hover:-translate-y-0.5"
        >
          <span className="inline-flex items-center gap-2.5 text-[13.5px] font-medium text-zinc-700 dark:text-zinc-200">
            <Terminal className="h-4 w-4 shrink-0 text-blue-500 dark:text-sky-400" />
            <span>Dành cho người dùng kỹ thuật: Xem kiến trúc lõi Rust &amp; cơ chế bảo vệ</span>
          </span>
          <ChevronDown
            className={`h-4 w-4 shrink-0 text-zinc-400 transition-transform duration-300 ${
              showSpecs ? "rotate-180 text-blue-500 dark:text-sky-400" : ""
            }`}
          />
        </button>

        <AnimatePresence initial={false}>
          {showSpecs && (
            <motion.div
              id="tech-specs-panel"
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: "auto", opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              transition={{ duration: 0.26, ease: [0.22, 1, 0.36, 1] }}
              className="overflow-hidden"
            >
              <div className="mt-2.5 overflow-hidden rounded-2xl border border-zinc-900/[0.08] bg-white divide-y divide-zinc-900/[0.06] dark:border-white/[0.08] dark:bg-[#0b0d12] dark:divide-white/[0.06]">
                {TECH_SPECS.map((spec) => (
                  <div
                    key={spec.label}
                    className="flex flex-wrap items-center justify-between gap-2 px-5 py-3 text-[13px]"
                  >
                    <span className="text-zinc-500 dark:text-zinc-400">{spec.label}</span>
                    <span className="font-mono font-medium text-zinc-900 dark:text-zinc-100">
                      {spec.value}
                    </span>
                  </div>
                ))}
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </ScrollReveal>
    </section>
  );
}
