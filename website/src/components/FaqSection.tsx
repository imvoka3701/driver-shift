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
    aVi: "AI Agent phải tốn token, chờ hàng chục giây chạy PowerShell và có rủi ro ảo giác xóa nhầm đường dẫn quan trọng. DriveShift v3.0 dùng lõi Rust thuần chạy offline trong <500 ms: tính toán Dry-Run xác định 100%, kiểm định từng byte bằng BLAKE3, lưu vết SQLite WAL chống mất điện và có sẵn Tray Guardian chạy ngầm 24/7.",
    aEn: "AI agents burn tokens, take 30–90 seconds running shell commands, and can hallucinate destructive paths. DriveShift v3.0 runs 100% offline in pure Rust under 500 ms: deterministic Dry-Run plans, BLAKE3 byte verification, power-loss SQLite WAL, and a 24/7 System Tray Guardian.",
  },
  {
    qVi: "Chuyển game Steam, Ollama AI hay CapCut sang ổ D: có cần cài đặt lại không?",
    qEn: "Do I need to reinstall Steam games, Ollama models, or CapCut after moving?",
    aVi: "Không. DriveShift tạo liên kết NTFS Junction (hoặc Known Folder API với Downloads/Videos) ngay tại vị trí cũ trên ổ C:. Windows và ứng dụng vẫn đọc ghi đúng đường dẫn cũ như chưa từng thay đổi, đồng thời bạn có thể chạy thử ngay bằng Post-Move Watchdog 15 giây trong Vault.",
    aEn: "No. DriveShift places a transparent NTFS Junction (or Windows Known Folder API redirect) at the original C: location. Windows and apps operate identically, and you can immediately test-launch moved apps with the 15s Crash Watchdog.",
  },
  {
    qVi: "Nếu đang di chuyển giữa chừng mà bị mất điện đột ngột thì sao?",
    qEn: "What happens if my PC loses power in the middle of a transfer?",
    aVi: "Bản gốc trên ổ C: hoàn toàn không bị đụng tới trong suốt quá trình copy và kiểm định BLAKE3. Ngay cả ở bước hoán đổi Junction, bản gốc được đổi tên tạm ._driveshift_bak trước khi gắn liên kết. Khi bật lại máy, SQLite WAL (synchronous=FULL) tự phát hiện tác vụ dở dang để tiếp tục hoặc hoàn tác nguyên vẹn.",
    aEn: "Your original folder on C: is never deleted during copy or BLAKE3 verification. Even during the final swap, the original is renamed to ._driveshift_bak first. On reboot, SQLite WAL (synchronous=FULL) detects the interrupted job for clean resume or rollback.",
  },
  {
    qVi: "Cài lại Windows trên ổ C: hoặc ổ cứng rời đổi từ E: sang F: có bị mất liên kết không?",
    qEn: "What if I reinstall Windows on C: or my external SSD changes from E: to F:?",
    aVi: "DriveShift tự đồng bộ tệp .driveshift-vault.json trong thư mục Vault (Reinstall Survival Kit) và ghi nhớ mã phần cứng Win32 Volume Serial. Sau khi cài lại Win, chọn thư mục Vault cũ để gắn lại toàn bộ NTFS Junction trong 2 giây; nếu ổ rời đổi ký tự, Vault tự phát hiện và nối lại 1 chạm.",
    aEn: "DriveShift maintains .driveshift-vault.json inside your Vault root (Reinstall Survival Kit) and tracks Win32 Volume Serials. After reinstalling Windows, point to your Vault to re-attach all junctions in 2 seconds; if a USB drive letter changes, Auto-Relink fixes it in 1 click.",
  },
  {
    qVi: "Tại sao DriveShift không yêu cầu quyền Administrator (UAC)?",
    qEn: "Why does DriveShift never ask for Administrator (UAC) elevation?",
    aVi: "NTFS Junction (FSCTL_SET_REPARSE_POINT), NTFS Hardlink, Windows Known Folder API và menu chuột phải HKCU đều hoạt động chuẩn ở quyền người dùng (asInvoker). Không chạy quyền Admin giúp ứng dụng tự động có lớp hàng rào bảo vệ hệ điều hành, không bao giờ phá nhầm thư mục lõi Windows.",
    aEn: "NTFS Junctions, NTFS Hardlinks, Windows Known Folder API, and per-user HKCU Explorer menus all work natively asInvoker. Running least-privilege guarantees DriveShift can never corrupt protected OS internals.",
  },
];

export function FaqSection({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  return (
    <section id="faq" className="border-t border-[var(--line)] py-20 sm:py-24">
      <div className="mx-auto max-w-4xl px-6 space-y-10">
        <ScrollReveal className="space-y-3">
          <p className="font-mono text-[11px] font-bold uppercase tracking-[0.14em] text-[var(--accent)]">
            {isEn ? "TECHNICAL FAQ" : "HỎI ĐÁP KỸ THUẬT"}
          </p>
          <h2 className="text-[clamp(1.75rem,3vw,2.5rem)] font-bold tracking-[-0.03em] text-[var(--fg)]">
            {isEn
              ? "Straight answers for skeptical engineers."
              : "Câu trả lời thẳng thắn cho người dùng kỹ tính."}
          </h2>
        </ScrollReveal>

        <div className="divide-y divide-[var(--line)] rounded-2xl border border-[var(--line)] bg-[var(--bg-elevated)]">
          {FAQS.map((item, idx) => {
            const open = openIdx === idx;
            return (
              <div key={item.qEn}>
                <button
                  type="button"
                  onClick={() => setOpenIdx(open ? null : idx)}
                  aria-expanded={open}
                  className="flex w-full cursor-pointer items-center justify-between gap-4 px-5 py-4.5 text-left transition hover:bg-[var(--bg-muted)]/60"
                >
                  <span className="text-[14.5px] font-semibold text-[var(--fg)]">
                    {isEn ? item.qEn : item.qVi}
                  </span>
                  <ChevronDown
                    className={`h-4 w-4 shrink-0 text-[var(--fg-muted)] transition-transform duration-200 ${
                      open ? "rotate-180 text-[var(--accent)]" : ""
                    }`}
                  />
                </button>
                {open && (
                  <div className="px-5 pb-5 text-[13.5px] leading-relaxed text-[var(--fg-muted)]">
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
