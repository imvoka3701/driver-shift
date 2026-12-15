import { useState, type MouseEvent } from "react";
import {
  AlertTriangle,
  ArrowLeftRight,
  Check,
  HardDrive,
  Link2,
  RotateCcw,
  ShieldCheck,
} from "lucide-react";

function handleSpotlight(e: MouseEvent<HTMLDivElement>) {
  const rect = e.currentTarget.getBoundingClientRect();
  e.currentTarget.style.setProperty("--mx", `${e.clientX - rect.left}px`);
  e.currentTarget.style.setProperty("--my", `${e.clientY - rect.top}px`);
}

const SCAN_BARS = [
  { name: "AppData\\Local\\CapCut", size: "1.47 GB", pct: 42, tone: "bg-blue-500" },
  { name: "Users\\...\\.gradle", size: "3.01 GB", pct: 78, tone: "bg-sky-400" },
  { name: "Programs\\Zalo", size: "1.80 GB", pct: 52, tone: "bg-indigo-400" },
  { name: "GitHubDesktop", size: "1.13 GB", pct: 33, tone: "bg-zinc-400 dark:bg-zinc-500" },
];

const REAL_PROOF = [
  { app: "Zalo Desktop", size: "1.80 GB", detail: "Mở & đồng bộ tin nhắn bình thường" },
  { app: "CapCut", size: "1.47 GB", detail: "36,279 tệp • bảo toàn 8 tệp sparse" },
  { app: ".gradle Cache", size: "3.01 GB", detail: "53,181 tệp • biên dịch không lỗi" },
  { app: "GitHub Desktop", size: "1.13 GB", detail: "Di chuyển & hoàn tác 1 chạm về C:" },
];

export function FeaturesGrid() {
  const [corrupted, setCorrupted] = useState(false);

  return (
    <section id="bento" className="mx-auto max-w-6xl px-6 py-24 sm:py-32 space-y-14">
      {/* Left-aligned Editorial Section Header */}
      <div className="max-w-2xl space-y-4">
        <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
          Kỹ thuật hệ thống
        </p>
        <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-5xl dark:text-white">
          Không phải công cụ copy thông thường.{" "}
          <span className="text-zinc-400 dark:text-zinc-500">
            Mà là lớp bảo vệ cấp hệ thống tệp.
          </span>
        </h2>
      </div>

      {/* Asymmetric 12-col Bento Grid */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Tile 1 (7 cols): NTFS Junction Transparent Blueprint */}
        <div
          onMouseMove={handleSpotlight}
          className="bento-card bento-spotlight flex flex-col justify-between overflow-hidden rounded-2xl p-6 sm:p-8 lg:col-span-7 space-y-8"
        >
          <div className="space-y-2.5 max-w-lg">
            <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
              <Link2 className="h-3.5 w-3.5 text-blue-500" />
              <span>NTFS Directory Junction &amp; Known Folder API</span>
            </div>
            <h3 className="text-xl font-bold tracking-[-0.02em] text-zinc-950 dark:text-white">
              Chuyển sang ổ D: nhưng phần mềm vẫn tưởng đang nằm trên C:
            </h3>
            <p className="text-[14px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              DriveShift đặt liên kết ảo nguyên bản của NTFS ngay tại vị trí cũ. Không sửa Registry bừa bãi, không bắt cài đặt lại ứng dụng, và tự chuyển sang{" "}
              <code className="rounded bg-zinc-900/5 px-1.5 py-0.5 text-[12.5px] text-zinc-800 dark:bg-white/[0.07] dark:text-zinc-200">
                SHSetKnownFolderPath
              </code>{" "}
              cho Downloads, Documents, Videos.
            </p>
          </div>

          {/* Visual Blueprint Diagram */}
          <div className="rounded-xl border border-zinc-900/[0.08] bg-zinc-50 p-4 dark:border-white/[0.07] dark:bg-[#080a0f]">
            <div className="grid grid-cols-1 items-center gap-3 sm:grid-cols-[1fr_auto_1fr]">
              <div className="rounded-lg border border-zinc-900/[0.08] bg-white p-3.5 dark:border-white/[0.08] dark:bg-white/[0.03]">
                <div className="flex items-center justify-between">
                  <span className="font-mono text-[10.5px] font-semibold text-amber-600 dark:text-amber-400">
                    Ổ C: • JUNCTION POINTER
                  </span>
                  <span className="font-mono text-[10px] text-zinc-400">0 KB thật</span>
                </div>
                <div className="mt-1.5 truncate font-mono text-[12px] font-medium text-zinc-900 dark:text-zinc-100">
                  C:\Users\...\Local\CapCut
                </div>
              </div>

              <div className="flex items-center justify-center">
                <div className="flex h-8 w-8 items-center justify-center rounded-full border border-blue-500/30 bg-blue-500/10 text-blue-600 dark:text-blue-400">
                  <ArrowLeftRight className="h-3.5 w-3.5" />
                </div>
              </div>

              <div className="rounded-lg border border-emerald-500/30 bg-emerald-500/[0.05] p-3.5">
                <div className="flex items-center justify-between">
                  <span className="font-mono text-[10.5px] font-semibold text-emerald-600 dark:text-emerald-400">
                    Ổ D: • DỮ LIỆU THẬT
                  </span>
                  <span className="font-mono text-[10px] text-emerald-600 dark:text-emerald-400">
                    1.47 GB
                  </span>
                </div>
                <div className="mt-1.5 truncate font-mono text-[12px] font-medium text-zinc-900 dark:text-zinc-100">
                  D:\DriveShift_Vault\CapCut
                </div>
              </div>
            </div>

            <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-zinc-900/[0.06] pt-3 font-mono text-[11px] text-zinc-500 dark:border-white/[0.06] dark:text-zinc-400">
              <span>Đọc / ghi trong suốt ở tầng kernel NTFS</span>
              <span className="text-emerald-600 dark:text-emerald-400">
                Hoàn tác 1 chạm về C: bất kỳ lúc nào
              </span>
            </div>
          </div>
        </div>

        {/* Tile 2 (5 cols): Interactive BLAKE3 Bit-Flip Guard */}
        <div
          onMouseMove={handleSpotlight}
          className="bento-card bento-spotlight flex flex-col justify-between overflow-hidden rounded-2xl p-6 sm:p-8 lg:col-span-5 space-y-6"
        >
          <div className="space-y-2.5">
            <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
              <ShieldCheck className="h-3.5 w-3.5 text-emerald-500" />
              <span>True Disk Re-Read • BLAKE3</span>
            </div>
            <h3 className="text-xl font-bold tracking-[-0.02em] text-zinc-950 dark:text-white">
              Lệch dù chỉ 1 byte → Dừng ngay lập tức
            </h3>
            <p className="text-[14px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              Không tin bộ đệm RAM. DriveShift đọc lại toàn bộ tệp trực tiếp từ đĩa đích và đối chiếu mã băm BLAKE3 tốc độ 2.24 GB/s.
            </p>
          </div>

          {/* Interactive Bit-Flip Micro-Widget */}
          <div className="rounded-xl border border-zinc-900/[0.08] bg-zinc-50 p-3.5 font-mono text-[11.5px] dark:border-white/[0.07] dark:bg-[#080a0f] space-y-2.5">
            <div className="flex items-center justify-between text-[10.5px] text-zinc-500">
              <span>BLAKE3 VERIFY STREAM</span>
              <button
                type="button"
                onClick={() => setCorrupted((c) => !c)}
                className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[10.5px] font-semibold transition ${
                  corrupted
                    ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                    : "bg-rose-500/12 text-rose-600 hover:bg-rose-500/20 dark:text-rose-400"
                }`}
              >
                {corrupted ? (
                  <>
                    <RotateCcw className="h-3 w-3" /> Khôi phục sạch
                  </>
                ) : (
                  <>
                    <AlertTriangle className="h-3 w-3" /> Thử hỏng 1 byte
                  </>
                )}
              </button>
            </div>

            <div className="space-y-1.5">
              <div className="flex items-center justify-between rounded-md bg-white px-2.5 py-1.5 dark:bg-white/[0.03]">
                <span className="text-zinc-500">src: chunk_048.bin</span>
                <span className="text-zinc-900 dark:text-zinc-200">f18c63...77d0</span>
              </div>
              <div
                className={`flex items-center justify-between rounded-md px-2.5 py-1.5 transition ${
                  corrupted
                    ? "border border-rose-500/40 bg-rose-500/10 text-rose-600 dark:text-rose-300"
                    : "bg-white text-emerald-600 dark:bg-white/[0.03] dark:text-emerald-400"
                }`}
              >
                <span>dst: chunk_048.bin</span>
                <span>
                  {corrupted ? (
                    <>
                      f18c63...77d<strong className="underline">1</strong> ✕
                    </>
                  ) : (
                    <>f18c63...77d0 ✓</>
                  )}
                </span>
              </div>
            </div>

            <div
              className={`rounded-md px-2.5 py-2 text-[11px] font-medium transition ${
                corrupted
                  ? "bg-rose-500/12 text-rose-700 dark:text-rose-300"
                  : "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
              }`}
            >
              {corrupted
                ? "MISMATCH: Đã hủy giao dịch — giữ nguyên 100% dữ liệu gốc trên C:."
                : "MATCH 100%: Đủ điều kiện tạo NTFS Junction an toàn."}
            </div>
          </div>
        </div>

        {/* Tile 3 (4 cols): User-level asInvoker */}
        <div
          onMouseMove={handleSpotlight}
          className="bento-card bento-spotlight flex flex-col justify-between rounded-2xl p-6 lg:col-span-4 space-y-5"
        >
          <div className="space-y-2">
            <span className="font-mono text-[11px] uppercase tracking-wider text-zinc-500">
              Quyền User • Không UAC
            </span>
            <h3 className="text-lg font-bold tracking-[-0.02em] text-zinc-950 dark:text-white">
              Kéo-thả mượt từ Explorer
            </h3>
            <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              Chạy mức <code className="font-mono text-[12px]">asInvoker</code> nên không bị cơ chế UIPI của Windows chặn kéo-thả như các tool đòi quyền Admin.
            </p>
          </div>

          <div className="space-y-2 font-mono text-[11px]">
            <div className="flex items-center justify-between rounded-lg border border-zinc-900/[0.07] bg-zinc-50 px-3 py-2 text-zinc-400 line-through dark:border-white/[0.06] dark:bg-white/[0.02]">
              <span>App chạy Admin (UAC)</span>
              <span>UIPI chặn kéo-thả</span>
            </div>
            <div className="flex items-center justify-between rounded-lg border border-emerald-500/30 bg-emerald-500/[0.07] px-3 py-2 text-emerald-700 dark:text-emerald-300">
              <span className="font-semibold">DriveShift (asInvoker)</span>
              <span className="inline-flex items-center gap-1 font-semibold">
                <Check className="h-3 w-3 stroke-[2.5]" /> Kéo-thả tức thì
              </span>
            </div>
          </div>
        </div>

        {/* Tile 4 (4 cols): Multi-drive & USB Relink */}
        <div
          onMouseMove={handleSpotlight}
          className="bento-card bento-spotlight flex flex-col justify-between rounded-2xl p-6 lg:col-span-4 space-y-5"
        >
          <div className="space-y-2">
            <span className="font-mono text-[11px] uppercase tracking-wider text-zinc-500">
              Đa ổ đĩa &amp; Ổ rời
            </span>
            <h3 className="text-lg font-bold tracking-[-0.02em] text-zinc-950 dark:text-white">
              Tự thích nghi máy 2, 3, 4+ ổ
            </h3>
            <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              Tự chọn ổ NTFS trống nhiều nhất, chỉnh luồng riêng cho SSD/HDD và hỗ trợ Relink 1 chạm nếu ổ rời đổi ký tự.
            </p>
          </div>

          <div className="grid grid-cols-3 gap-2 font-mono text-[11px]">
            {[
              { drv: "C:", kind: "NVMe", note: "Nguồn" },
              { drv: "D:", kind: "NVMe", note: "Đích #1" },
              { drv: "E:", kind: "HDD", note: "Lưu trữ" },
            ].map((item) => (
              <div
                key={item.drv}
                className="rounded-lg border border-zinc-900/[0.08] bg-zinc-50 p-2.5 text-center dark:border-white/[0.07] dark:bg-white/[0.025]"
              >
                <div className="flex items-center justify-center gap-1 font-bold text-zinc-900 dark:text-white">
                  <HardDrive className="h-3 w-3 text-blue-500" />
                  <span>{item.drv}</span>
                </div>
                <div className="mt-0.5 text-[10px] text-zinc-500">{item.kind}</div>
                <div className="mt-1 text-[10px] font-medium text-blue-600 dark:text-blue-400">
                  {item.note}
                </div>
              </div>
            ))}
          </div>
        </div>

        {/* Tile 5 (4 cols): Win32 Native Scanner */}
        <div
          onMouseMove={handleSpotlight}
          className="bento-card bento-spotlight flex flex-col justify-between rounded-2xl p-6 lg:col-span-4 space-y-5"
        >
          <div className="space-y-2">
            <span className="font-mono text-[11px] uppercase tracking-wider text-zinc-500">
              Win32 FindFirstFileExW
            </span>
            <h3 className="text-lg font-bold tracking-[-0.02em] text-zinc-950 dark:text-white">
              Quét 200.000+ tệp trong 1.73s
            </h3>
            <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              Tự bỏ qua vùng cấm hệ thống, OneDrive Files On-Demand và các Junction sẵn có để không bao giờ đếm trùng.
            </p>
          </div>

          <div className="space-y-2">
            {SCAN_BARS.map((bar) => (
              <div key={bar.name} className="space-y-1">
                <div className="flex items-center justify-between font-mono text-[10.5px]">
                  <span className="truncate text-zinc-700 dark:text-zinc-300">{bar.name}</span>
                  <span className="shrink-0 text-zinc-500 tabular-nums">{bar.size}</span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-zinc-900/[0.07] dark:bg-white/[0.07]">
                  <div className={`h-full rounded-full ${bar.tone}`} style={{ width: `${bar.pct}%` }} />
                </div>
              </div>
            ))}
          </div>
        </div>

        {/* Row 3 (Full 12 cols): Real Verified Apps Ledger */}
        <div className="bento-card rounded-2xl p-6 sm:p-7 lg:col-span-12">
          <div className="flex flex-wrap items-baseline justify-between gap-2 pb-5 border-b border-zinc-900/[0.07] dark:border-white/[0.07]">
            <div>
              <h3 className="text-[15px] font-bold text-zinc-950 dark:text-white">
                Đã kiểm thử thực chiến trên máy Windows 11 thật
              </h3>
              <p className="mt-0.5 text-[13px] text-zinc-500 dark:text-zinc-400">
                Tổng +6.28 GB giải phóng khỏi ổ C:, mở lại toàn bộ ứng dụng và xác nhận 0 lỗi crash trên Windows Event Viewer.
              </p>
            </div>
            <span className="font-mono text-[11.5px] font-semibold text-emerald-600 dark:text-emerald-400">
              0 EVENT ID 1000 / 1001 CRASH
            </span>
          </div>

          <div className="mt-5 grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
            {REAL_PROOF.map((p) => (
              <div key={p.app} className="space-y-1">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-[14px] font-semibold text-zinc-950 dark:text-zinc-100">
                    {p.app}
                  </span>
                  <span className="font-mono text-[12px] font-semibold text-blue-600 dark:text-blue-400 tabular-nums">
                    {p.size}
                  </span>
                </div>
                <p className="text-[12.5px] text-zinc-500 dark:text-zinc-400">
                  {p.detail}
                </p>
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
