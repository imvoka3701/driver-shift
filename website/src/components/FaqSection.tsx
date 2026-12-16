import { useState } from "react";
import { ChevronDown } from "lucide-react";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

interface FaqItem {
  qVi: string;
  qEn: string;
  aVi: string;
  aEn: string;
}

const FAQS: FaqItem[] = [
  {
    qVi: "DriveShift v3.0 khác gì so với việc nhờ AI Agent tự viết lệnh dọn ổ?",
    qEn: "How is DriveShift v3.0 better than asking an AI Agent to clean my drive?",
    aVi: "AI Agent tốn token, chờ hàng chục giây chạy PowerShell và có rủi ro ảo giác xóa nhầm đường dẫn quan trọng. DriveShift v3.0 chạy lõi Rust thuần offline dưới 0.5 giây: lập kế hoạch Dry-Run xác định 100%, xác minh từng byte bằng BLAKE3, lưu vết SQLite WAL chống mất điện và có sẵn Tray Guardian chạy ngầm 24/7.",
    aEn: "AI agents burn tokens, take 30–90 seconds running shell commands, and can hallucinate destructive paths. DriveShift v3.0 runs 100% offline in pure Rust under 0.5s: deterministic Dry-Run plans, BLAKE3 verification, SQLite WAL crash recovery, and a 24/7 Tray Guardian.",
  },
  {
    qVi: "Chuyển game Steam, Ollama AI hay CapCut sang ổ D: có cần cài lại không?",
    qEn: "Do I need to reinstall Steam games, Ollama models, or CapCut after moving?",
    aVi: "Không. DriveShift đặt liên kết NTFS Junction (hoặc Known Folder API cho Downloads/Videos) ngay vị trí cũ trên ổ C:. Windows và ứng dụng đọc ghi bình thường như chưa hề thay đổi, kèm tính năng chạy thử Watchdog 15 giây ngay trong ứng dụng.",
    aEn: "No. DriveShift places a transparent NTFS Junction (or Windows Known Folder redirect) at the original C: location. Windows and apps behave identically, and you can test-launch moved apps with the built-in 15s Crash Watchdog.",
  },
  {
    qVi: "Đang di chuyển mà mất điện đột ngột thì dữ liệu có bị hỏng không?",
    qEn: "What happens if my PC loses power mid-transfer?",
    aVi: "Không bao giờ. Bản gốc trên ổ C: nguyên vẹn 100% trong suốt quá trình copy và xác minh BLAKE3. Ngay cả lúc hoán đổi liên kết, bản gốc được đổi tên tạm trước rồi mới tạo Junction. Bật máy lại, SQLite WAL tự phát hiện để tiếp tục hoặc hoàn tác sạch sẽ.",
    aEn: "Never. Your C: original remains untouched throughout copy and BLAKE3 verification. Even during the final swap, the source is safely renamed first. On reboot, SQLite WAL detects the interrupted task for clean resume or rollback.",
  },
  {
    qVi: "Cài lại Windows trên ổ C: hoặc ổ SSD rời đổi từ E: sang F: thì sao?",
    qEn: "What if I reinstall Windows on C: or my USB drive shifts from E: to F:?",
    aVi: "DriveShift tự đồng bộ bản đồ .driveshift-vault.json trong thư mục Vault và lưu mã phần cứng Volume Serial Win32. Cài xong Windows chỉ cần chọn thư mục Vault cũ để gắn lại toàn bộ ứng dụng trong 2 giây; đổi chữ ổ rời cũng tự phát hiện và nối lại 1 chạm.",
    aEn: "DriveShift maintains .driveshift-vault.json inside your Vault root and tracks hardware Win32 Volume Serials. After reinstalling Windows, point to your Vault to re-attach all junctions in 2 seconds; USB letter shifts auto-relink in 1 click.",
  },
  {
    qVi: "Vì sao DriveShift không bao giờ đòi quyền Administrator (UAC)?",
    qEn: "Why does DriveShift never request Administrator (UAC) elevation?",
    aVi: "Mọi API Windows mà DriveShift sử dụng (NTFS Junction, NTFS Hardlink, Known Folder API, menu chuột phải HKCU) đều chạy chuẩn ở quyền người dùng (asInvoker). Nhờ vậy ứng dụng tuyệt đối không thể vô tình phá hỏng các thư mục lõi của Windows.",
    aEn: "NTFS Junctions, Hardlinks, Known Folder API, and per-user HKCU Explorer menus all run natively asInvoker — ensuring DriveShift can never damage protected Windows OS directories.",
  },
];

export function FaqSection({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  return (
    <section id="faq" className="py-20 sm:py-28">
      <div className="mx-auto max-w-4xl px-6 space-y-10">
        <ScrollReveal className="space-y-3 text-center">
          <p className="text-[12.5px] font-bold uppercase tracking-[0.12em] text-[var(--accent)]">
            {isEn ? "Frequently Asked Questions" : "Hỏi đáp nhanh"}
          </p>
          <h2 className="text-[clamp(1.75rem,3vw,2.55rem)] font-extrabold tracking-[-0.03em] text-[var(--fg)]">
            {isEn
              ? "Straight answers before you download."
              : "Câu trả lời thẳng thắn trước khi bạn tải về."}
          </h2>
        </ScrollReveal>

        {/* Open Borderless Glass Rows — ZERO borders, ZERO hard box strokes */}
        <div className="space-y-2.5">
          {FAQS.map((item, idx) => {
            const open = openIdx === idx;
            return (
              <div
                key={item.qEn}
                className={`rounded-2xl transition-colors duration-200 ${
                  open
                    ? "glass-soft"
                    : "hover:bg-[var(--surface-tint)]"
                }`}
              >
                <button
                  type="button"
                  onClick={() => setOpenIdx(open ? null : idx)}
                  aria-expanded={open}
                  className="flex w-full cursor-pointer items-center justify-between gap-4 px-6 py-4.5 text-left"
                >
                  <span className="text-[15.5px] font-bold text-[var(--fg)]">
                    {isEn ? item.qEn : item.qVi}
                  </span>
                  <ChevronDown
                    className={`h-4.5 w-4.5 shrink-0 text-[var(--fg-muted)] transition-transform duration-200 ${
                      open ? "rotate-180 text-[var(--accent)]" : ""
                    }`}
                  />
                </button>
                {open && (
                  <div className="px-6 pb-5 text-[14px] leading-relaxed text-[var(--fg-muted)]">
                    {isEn ? item.aEn : item.aVi}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
