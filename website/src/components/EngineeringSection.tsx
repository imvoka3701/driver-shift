import { useState } from "react";
import {
  Activity,
  Database,
  HardDrive,
  Link2,
  ShieldCheck,
  Terminal,
  Usb,
  Zap,
} from "lucide-react";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

const POWER_STAGES = [
  {
    id: "copy",
    labelVi: "1. Đang Copy (42%)",
    labelEn: "1. Mid-Copy (42%)",
    sourceVi: "Ổ C: nguyên vẹn 100% — chưa đụng bản gốc",
    sourceEn: "Drive C: 100% untouched — source intact",
    actionVi: "Mở lại DriveShift → tự đọc SQLite WAL, tiếp tục copy 58% còn lại hoặc dọn bản nháp trên D:.",
    actionEn: "Reopen DriveShift → reads SQLite WAL, resumes remaining 58% or cleans partial draft on D:.",
  },
  {
    id: "verify",
    labelVi: "2. Xác minh BLAKE3",
    labelEn: "2. BLAKE3 Verify",
    sourceVi: "Đọc lại từng byte từ đĩa đích & đối chiếu hash 2 chiều",
    sourceEn: "Re-reads destination bytes from disk & verifies 100% hash",
    actionVi: "Nếu sai lệch dù chỉ 1 bit → hủy ngay tại chỗ, giữ nguyên toàn bộ bản gốc trên ổ C:.",
    actionEn: "Single-bit mismatch halts immediately and leaves your C: original completely untouched.",
  },
  {
    id: "swap",
    labelVi: "3. Hoán đổi NTFS Junction",
    labelEn: "3. Atomic Junction Swap",
    sourceVi: "Đổi tên gốc sang ._driveshift_bak trước rồi mới gắn Junction",
    sourceEn: "Renames source to ._driveshift_bak first, then creates Junction",
    actionVi: "Mất điện đúng mili-giây hoán đổi? Khởi động lại app tự phát hiện bản ._driveshift_bak và phục hồi tức thì.",
    actionEn: "Power cut on exact swap millisecond? Reopen detects ._driveshift_bak and recovers atomically.",
  },
];

export function EngineeringSection({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const [stageIdx, setStageIdx] = useState(0);
  const stage = POWER_STAGES[stageIdx];

  const pillars = [
    {
      icon: Zap,
      titleVi: "BLAKE3 SIMD 2.24 GB/s",
      titleEn: "BLAKE3 SIMD 2.24 GB/s",
      descVi:
        "Kiểm định toàn vẹn từ đĩa thật sau khi ghi và quét trùng lặp 3 bước (Size → 64KB Head/Tail → Full Hash) siêu tốc.",
      descEn:
        "Disk re-read integrity verification plus 3-stage duplicate detection (Size → 64KB Head/Tail → Full Hash) at hardware speed.",
    },
    {
      icon: Link2,
      titleVi: "NTFS Junction & Known Folder",
      titleEn: "NTFS Junction & Known Folder",
      descVi:
        "Không cần quyền Admin (asInvoker). Phần mềm như Steam, Ollama, Android SDK, CapCut, Zalo vẫn đọc đúng đường dẫn C: cũ.",
      descEn:
        "Zero Admin UAC (asInvoker). Steam, Ollama, Android SDK, CapCut, and Zalo keep using their original C: paths transparently.",
    },
    {
      icon: Usb,
      titleVi: "USB Volume Serial Auto-Relink",
      titleEn: "USB Volume Serial Auto-Relink",
      descVi:
        "Lưu mã định danh phần cứng Volume Serial Win32. Ổ ngoài đổi từ E: sang F: → tự tìm đúng Vault và nối lại 1 chạm.",
      descEn:
        "Tracks Win32 hardware Volume Serials. External SSD reassigned E: → F:? Auto-locates your Vault and relinks in 1 click.",
    },
    {
      icon: Activity,
      titleVi: "Post-Move 15s Crash Watchdog",
      titleEn: "Post-Move 15s Crash Watchdog",
      descVi:
        "Bấm chạy thử ngay trong Vault: theo dõi mã thoát tiến trình và Windows Event Log 1000/1001, tự đề xuất hoàn tác nếu lỗi.",
      descEn:
        "Test-launch relocated apps from Vault: monitors process exit code & Windows Event 1000/1001 with instant 1-click rollback.",
    },
    {
      icon: ShieldCheck,
      titleVi: "System Tray Guardian 24/7",
      titleEn: "24/7 System Tray Guardian",
      descVi:
        "4 luật giám sát SQLite cục bộ (ổ C: thấp, Cache Dev/AI phình to, Downloads cũ, dự phòng 24h) chạy ngầm nhẹ nhàng.",
      descEn:
        "4 local SQLite rules (low C: space, Dev/AI cache spikes, cold Downloads, 24h backups) running silently in Windows Tray.",
    },
    {
      icon: Terminal,
      titleVi: "Headless driveshift-cli.exe",
      titleEn: "Headless driveshift-cli.exe",
      descVi:
        "Tệp CLI thuần Rust xuất --json cho lập trình viên, CI/CD và script tự động hóa — không phụ thuộc DLL ngoài.",
      descEn:
        "Standalone Pure-Rust CLI with --json output for developers and local automation scripts — zero external DLL dependencies.",
    },
  ];

  return (
    <section
      id="architecture"
      className="border-t border-[var(--line)] py-20 sm:py-24"
    >
      <div className="mx-auto max-w-6xl px-6 space-y-12">
        <ScrollReveal className="max-w-3xl space-y-3">
          <div className="inline-flex items-center gap-2 font-mono text-[11px] font-bold uppercase tracking-[0.14em] text-[var(--accent)]">
            <Database className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? "69 ADVERSARIAL RUST TESTS · ZERO DATA LOSS"
                : "69 BÀI TEST ĐỐI KHÁNG · BẢO TOÀN DỮ LIỆU TUYỆT ĐỐI"}
            </span>
          </div>
          <h2 className="text-[clamp(1.75rem,3.1vw,2.65rem)] font-bold tracking-[-0.03em] leading-[1.15] text-[var(--fg)]">
            {isEn
              ? "Engineered for power cuts, locked files, and OS reinstalls."
              : "Thiết kế để sống sót qua mất điện, tệp bị khóa và cài lại Win."}
          </h2>
        </ScrollReveal>

        {/* Interactive Power-Loss WAL Proof Box */}
        <ScrollReveal delay={0.05}>
          <div className="panel rounded-2xl p-5 sm:p-6 space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-[15.5px] font-bold text-[var(--fg)]">
                  {isEn
                    ? "Interactive Power-Loss Simulator (SQLite WAL synchronous=FULL)"
                    : "Mô phỏng sự cố mất điện giữa chừng (SQLite WAL synchronous=FULL)"}
                </h3>
                <p className="mt-0.5 text-[13px] text-[var(--fg-muted)]">
                  {isEn
                    ? "Click any phase below to see why DriveShift never loses a single file even if your PC loses power mid-move."
                    : "Bấm vào từng giai đoạn bên dưới để xem vì sao DriveShift không bao giờ làm mất dữ liệu kể cả khi rút dây nguồn."}
                </p>
              </div>
              <span className="rounded border border-[var(--ok)]/35 bg-[var(--ok-soft)] px-2.5 py-1 font-mono text-[11px] font-bold text-[var(--ok)]">
                0 CORRUPTION TOLERANCE
              </span>
            </div>

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              {POWER_STAGES.map((st, idx) => {
                const active = idx === stageIdx;
                return (
                  <button
                    key={st.id}
                    type="button"
                    onClick={() => setStageIdx(idx)}
                    className={`cursor-pointer rounded-xl border px-4 py-3 text-left font-mono text-[12px] font-semibold transition ${
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
                        : "border-[var(--line)] bg-[var(--bg-muted)] text-[var(--fg-muted)] hover:border-[var(--line-strong)] hover:text-[var(--fg)]"
                    }`}
                  >
                    {isEn ? st.labelEn : st.labelVi}
                  </button>
                );
              })}
            </div>

            <div className="grid grid-cols-1 gap-3 rounded-xl border border-[var(--line)] bg-[var(--bg-muted)] p-4 sm:grid-cols-2 text-[13px]">
              <div className="space-y-1">
                <span className="inline-flex items-center gap-1.5 font-mono text-[10.5px] font-bold uppercase tracking-wider text-[var(--fg-subtle)]">
                  <HardDrive className="h-3.5 w-3.5 text-[var(--accent)]" />
                  {isEn ? "Disk State At Power Cut" : "Trạng thái đĩa khi mất điện"}
                </span>
                <p className="font-semibold text-[var(--fg)]">
                  {isEn ? stage.sourceEn : stage.sourceVi}
                </p>
              </div>
              <div className="space-y-1">
                <span className="inline-flex items-center gap-1.5 font-mono text-[10.5px] font-bold uppercase tracking-wider text-[var(--fg-subtle)]">
                  <ShieldCheck className="h-3.5 w-3.5 text-[var(--ok)]" />
                  {isEn ? "Automatic Crash Recovery" : "Cơ chế tự phục hồi khi mở máy"}
                </span>
                <p className="text-[var(--fg-muted)]">
                  {isEn ? stage.actionEn : stage.actionVi}
                </p>
              </div>
            </div>
          </div>
        </ScrollReveal>

        {/* 6 Engineering Pillars Grid */}
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
          {pillars.map((item, idx) => {
            const Icon = item.icon;
            return (
              <ScrollReveal key={item.titleEn} delay={idx * 0.04}>
                <div className="panel panel-lift flex h-full flex-col gap-3 rounded-2xl p-5">
                  <div className="flex h-9 w-9 items-center justify-center rounded-lg border border-[var(--line-strong)] bg-[var(--bg-muted)] text-[var(--accent)]">
                    <Icon className="h-4 w-4" />
                  </div>
                  <h3 className="text-[15px] font-bold tracking-[-0.015em] text-[var(--fg)]">
                    {isEn ? item.titleEn : item.titleVi}
                  </h3>
                  <p className="text-[13.5px] leading-relaxed text-[var(--fg-muted)]">
                    {isEn ? item.descEn : item.descVi}
                  </p>
                </div>
              </ScrollReveal>
            );
          })}
        </div>
      </div>
    </section>
  );
}
