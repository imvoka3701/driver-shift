import { ArrowRight, RotateCcw, ShieldCheck } from "lucide-react";

export function HeroShowcase() {
  return (
    <div className="relative mx-auto max-w-5xl">
      {/* Subtle studio ambient aura */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute -inset-x-8 -top-6 h-48 rounded-full bg-blue-500/15 blur-3xl dark:bg-blue-500/20"
      />

      <div className="app-stage-shell relative overflow-hidden rounded-3xl">
        <div className="specular-edge h-px w-full" />

        {/* Flagship 3D Studio Marketing Key Visual */}
        <div className="relative aspect-[16/9] w-full overflow-hidden bg-[#050608]">
          <img
            src="./marketing/hero-drives.jpg"
            alt="DriveShift giải phóng dung lượng từ ổ C: sang ổ D: và E: mượt mà không mất dữ liệu"
            className="h-full w-full object-cover object-center"
          />

          {/* Subtle bottom vignette so minimal glass badges stay ultra-readable */}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#050608]/90 via-transparent to-[#050608]/35"
          />

          {/* Top-left crisp before/after indicator */}
          <div className="absolute left-4 top-4 sm:left-6 sm:top-6 inline-flex items-center gap-2.5 rounded-full border border-white/12 bg-black/55 px-3.5 py-1.5 backdrop-blur-md">
            <span className="h-2 w-2 rounded-full bg-amber-400" />
            <span className="font-mono text-[11.5px] font-medium text-zinc-300">
              Ổ C: 92%
            </span>
            <ArrowRight className="h-3 w-3 text-zinc-500" />
            <span className="h-2 w-2 rounded-full bg-emerald-400" />
            <span className="font-mono text-[11.5px] font-semibold text-emerald-300">
              38% (+68 GB trống)
            </span>
          </div>

          {/* Bottom floating marketing caption bar */}
          <div className="absolute inset-x-4 bottom-4 sm:inset-x-6 sm:bottom-6 flex flex-wrap items-center justify-between gap-3">
            <div className="inline-flex items-center gap-2 rounded-xl border border-white/10 bg-black/55 px-3.5 py-2 backdrop-blur-md">
              <span className="font-mono text-[11px] font-semibold text-blue-300">
                C: → D:, E:
              </span>
              <span className="text-[12px] text-zinc-200">
                Game, ứng dụng &amp; tài liệu vẫn mở bình thường
              </span>
            </div>

            <div className="hidden sm:inline-flex items-center gap-4 rounded-xl border border-white/10 bg-black/55 px-3.5 py-2 text-[12px] text-zinc-200 backdrop-blur-md">
              <span className="inline-flex items-center gap-1.5">
                <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" />
                Đối chiếu 100% từng byte
              </span>
              <span className="text-white/15">|</span>
              <span className="inline-flex items-center gap-1.5">
                <RotateCcw className="h-3.5 w-3.5 text-blue-400" />
                Hoàn tác 1 chạm
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
