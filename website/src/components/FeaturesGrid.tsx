import { useState } from "react";
import { ArrowLeftRight, CheckCircle2, RotateCcw, ShieldCheck, Zap } from "lucide-react";

export function FeaturesGrid() {
  const [powerSimulated, setPowerSimulated] = useState(false);

  return (
    <section
      id="features"
      className="border-y border-zinc-900/[0.07] bg-zinc-100/50 py-24 sm:py-32 dark:border-white/[0.07] dark:bg-[#080a0f]"
    >
      <div className="mx-auto max-w-6xl px-6 space-y-24">
        {/* Spotlight 1: Visual Left + Clean Copy Right */}
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <div className="lg:col-span-7">
            <div className="bento-card overflow-hidden rounded-3xl">
              <div className="aspect-[16/10] w-full overflow-hidden bg-[#090b11]">
                <img
                  src="./marketing/feature-junction.jpg"
                  alt="Liên kết ảo trong suốt giữa ổ C: và ổ D:"
                  className="h-full w-full object-cover object-center transition duration-500 hover:scale-[1.02]"
                />
              </div>
            </div>
          </div>

          <div className="space-y-5 lg:col-span-5">
            <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
              Liên kết trong suốt
            </p>
            <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-4xl dark:text-white">
              Dữ liệu sang ổ mới. Phần mềm vẫn mở như cũ.
            </h2>
            <p className="text-[15.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              DriveShift đặt liên kết ảo nguyên bản của Windows ngay tại vị trí cũ. Game, ứng dụng và mọi shortcut tiếp tục chạy bình thường mà không cần cài lại.
            </p>

            {/* Universal Visual Path Pill */}
            <div className="inline-flex flex-wrap items-center gap-2 rounded-xl border border-zinc-900/[0.08] bg-white px-3.5 py-2.5 font-mono text-[12px] dark:border-white/[0.08] dark:bg-white/[0.03]">
              <span className="text-zinc-500 dark:text-zinc-400">C:\Games</span>
              <ArrowLeftRight className="h-3.5 w-3.5 text-blue-500" />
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
          </div>
        </div>

        {/* Spotlight 2: Clean Copy Left + Visual Right */}
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <div className="order-2 space-y-5 lg:order-1 lg:col-span-5">
            <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-emerald-600 dark:text-emerald-400">
              Bảo vệ tuyệt đối
            </p>
            <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-4xl dark:text-white">
              Mất điện giữa chừng? Bản gốc vẫn nguyên vẹn 100%.
            </h2>
            <p className="text-[15.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              Bản gốc trên ổ C: chỉ được giải phóng sau khi bản sao trên ổ đích đã được đọc lại và xác nhận khớp từng byte. Nếu máy sập nguồn giữa chừng, chỉ cần mở lại để chạy tiếp.
            </p>

            {/* Clean 1-button micro proof (zero clutter) */}
            <div className="pt-1 space-y-3">
              <button
                type="button"
                onClick={() => setPowerSimulated((v) => !v)}
                className={`inline-flex items-center gap-2 rounded-xl border px-4 py-2.5 text-[13px] font-semibold transition ${
                  powerSimulated
                    ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                    : "border-zinc-900/12 bg-white text-zinc-800 hover:border-zinc-900/25 dark:border-white/12 dark:bg-white/[0.04] dark:text-zinc-200 dark:hover:border-white/25"
                }`}
              >
                {powerSimulated ? (
                  <>
                    <ShieldCheck className="h-4 w-4 text-emerald-500" />
                    <span>0 byte bị mất — sẵn sàng tiếp tục từ điểm dừng</span>
                  </>
                ) : (
                  <>
                    <Zap className="h-4 w-4 text-amber-500" />
                    <span>Xem điều gì xảy ra nếu mất điện giữa chừng</span>
                  </>
                )}
              </button>

              {powerSimulated && (
                <p className="text-[12.5px] leading-relaxed text-zinc-500 dark:text-zinc-400">
                  Nhật ký giao dịch lưu trực tiếp trên ổ cứng giúp DriveShift tự nhận diện tiến trình dở dang ngay khi mở lại — cho bạn chọn <strong className="text-zinc-800 dark:text-zinc-200">Tiếp tục</strong> hoặc <strong className="text-zinc-800 dark:text-zinc-200">Hủy sạch về ổ gốc</strong>.
                </p>
              )}
            </div>
          </div>

          <div className="order-1 lg:order-2 lg:col-span-7">
            <div className="bento-card overflow-hidden rounded-3xl">
              <div className="aspect-[16/10] w-full overflow-hidden bg-[#090b11]">
                <img
                  src="./marketing/feature-vault.jpg"
                  alt="Lá chắn bảo vệ và đối chiếu từng byte trước khi giải phóng ổ C:"
                  className="h-full w-full object-cover object-center transition duration-500 hover:scale-[1.02]"
                />
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
