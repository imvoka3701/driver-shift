import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { ArrowLeftRight, CheckCircle2, RotateCcw, ShieldCheck, Zap } from "lucide-react";
import { ScrollReveal, handleSpotlightMove } from "./ScrollReveal";

export function FeaturesGrid() {
  const [powerSimulated, setPowerSimulated] = useState(false);

  return (
    <section
      id="features"
      className="scroll-mt-24 border-y border-zinc-900/[0.07] bg-zinc-100/50 py-24 sm:py-32 dark:border-white/[0.07] dark:bg-[#080a0f]"
    >
      <div className="mx-auto max-w-6xl px-6 space-y-24">
        {/* Spotlight 1: Visual Left + Clean Copy Right */}
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <ScrollReveal className="lg:col-span-7">
            <div
              onMouseMove={handleSpotlightMove}
              className="bento-card bento-spotlight bento-lift group overflow-hidden rounded-3xl"
            >
              <div className="aspect-[16/10] w-full overflow-hidden bg-[#090b11]">
                <img
                  src="./marketing/feature-junction.jpg"
                  alt="Liên kết ảo trong suốt giữa ổ C: và ổ D:"
                  className="h-full w-full object-cover object-center transition duration-700 ease-out group-hover:scale-[1.04]"
                />
              </div>
            </div>
          </ScrollReveal>

          <ScrollReveal delay={0.1} className="space-y-5 lg:col-span-5">
            <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
              Liên kết trong suốt
            </p>
            <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-4xl dark:text-white">
              Dữ liệu sang ổ mới. Phần mềm vẫn mở như cũ.
            </h2>
            <p className="text-[15.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              DriveShift đặt liên kết ảo nguyên bản của Windows ngay tại vị trí cũ. Game, ứng dụng và mọi shortcut tiếp tục chạy bình thường mà không cần cài lại.
            </p>

            {/* Liquid Glass Universal Path Pill */}
            <div className="liquid-glass inline-flex flex-wrap items-center gap-2 rounded-2xl px-4 py-2.5 font-mono text-[12px]">
              <span className="text-zinc-500 dark:text-zinc-400">C:\Games</span>
              <ArrowLeftRight className="h-3.5 w-3.5 text-blue-500 dark:text-sky-400" />
              <span className="font-semibold text-zinc-950 dark:text-white">
                D:\DriveShift_Vault\Games
              </span>
            </div>

            <div className="flex flex-wrap items-center gap-x-5 gap-y-2 pt-1 text-[13px] text-zinc-600 dark:text-zinc-400">
              <span className="inline-flex items-center gap-1.5">
                <CheckCircle2 className="h-4 w-4 text-emerald-500" />
                Hỗ trợ máy 2, 3, 4+ ổ &amp; ổ rời USB
              </span>
              <span className="inline-flex items-center gap-1.5">
                <RotateCcw className="h-4 w-4 text-blue-500" />
                Hoàn tác về ổ cũ chỉ 1 chạm
              </span>
            </div>
          </ScrollReveal>
        </div>

        {/* Spotlight 2: Clean Copy Left + Visual Right */}
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <ScrollReveal delay={0.08} className="order-2 space-y-5 lg:order-1 lg:col-span-5">
            <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-emerald-600 dark:text-emerald-400">
              Bảo vệ tuyệt đối
            </p>
            <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-4xl dark:text-white">
              Mất điện giữa chừng? Bản gốc vẫn nguyên vẹn 100%.
            </h2>
            <p className="text-[15.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              Bản gốc trên ổ C: chỉ được giải phóng sau khi bản sao trên ổ đích đã được đọc lại và xác nhận khớp từng byte. Nếu máy sập nguồn giữa chừng, chỉ cần mở lại để chạy tiếp.
            </p>

            {/* Liquid Glass 1-button micro proof (stable reserved slot prevents vertical layout shift) */}
            <div className="pt-1 space-y-2.5">
              <button
                type="button"
                aria-pressed={powerSimulated}
                onClick={() => setPowerSimulated((v) => !v)}
                className={`inline-flex cursor-pointer items-center gap-2 rounded-2xl px-4 py-2.5 text-[13px] font-semibold transition duration-200 hover:-translate-y-0.5 ${
                  powerSimulated
                    ? "border border-emerald-500/40 bg-emerald-500/12 text-emerald-700 shadow-[0_0_24px_-8px_rgba(16,185,129,0.5)] dark:text-emerald-300"
                    : "liquid-glass text-zinc-800 dark:text-zinc-100"
                }`}
              >
                {powerSimulated ? (
                  <>
                    <ShieldCheck className="h-4 w-4 shrink-0 text-emerald-500" />
                    <span>0 byte bị mất — sẵn sàng tiếp tục</span>
                  </>
                ) : (
                  <>
                    <Zap className="h-4 w-4 shrink-0 text-amber-500" />
                    <span>Xem điều gì xảy ra nếu mất điện</span>
                  </>
                )}
              </button>

              <div className="min-h-[76px]">
                <AnimatePresence initial={false} mode="wait">
                  {powerSimulated ? (
                    <motion.p
                      key="sim-active"
                      initial={{ opacity: 0, y: -3 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0, y: -3 }}
                      transition={{ duration: 0.2 }}
                      className="text-[12.5px] leading-relaxed text-zinc-600 dark:text-zinc-300"
                    >
                      Nhật ký SQLite WAL lưu trực tiếp trên đĩa giúp DriveShift tự phát hiện tiến trình dở dang khi mở lại — cho bạn chọn{" "}
                      <strong className="text-zinc-900 dark:text-white">Tiếp tục</strong> hoặc{" "}
                      <strong className="text-zinc-900 dark:text-white">Hủy sạch về ổ gốc</strong>.
                    </motion.p>
                  ) : (
                    <motion.p
                      key="sim-idle"
                      initial={{ opacity: 0 }}
                      animate={{ opacity: 1 }}
                      exit={{ opacity: 0 }}
                      transition={{ duration: 0.15 }}
                      className="text-[12.5px] leading-relaxed text-zinc-400 dark:text-zinc-500"
                    >
                      Bấm thử để xem cơ chế phục hồi giao dịch khi mất nguồn đột ngột.
                    </motion.p>
                  )}
                </AnimatePresence>
              </div>
            </div>
          </ScrollReveal>

          <ScrollReveal className="order-1 lg:order-2 lg:col-span-7">
            <div
              onMouseMove={handleSpotlightMove}
              className="bento-card bento-spotlight bento-lift group overflow-hidden rounded-3xl"
            >
              <div className="aspect-[16/10] w-full overflow-hidden bg-[#090b11]">
                <img
                  src="./marketing/feature-vault.jpg"
                  alt="Lá chắn bảo vệ và đối chiếu từng byte trước khi giải phóng ổ C:"
                  className="h-full w-full object-cover object-center transition duration-700 ease-out group-hover:scale-[1.04]"
                />
              </div>
            </div>
          </ScrollReveal>
        </div>
      </div>
    </section>
  );
}
