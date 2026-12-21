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
    qVi: "Tính năng Chặn quảng cáo YouTube, Spotify Web & SoundCloud có cần bật Developer Mode không?",
    qEn: "Does YouTube, Spotify Web & SoundCloud ad-blocking require Chrome Developer Mode?",
    aVi: "Không! DriveShift v4.1.0 chạy lõi Rust Local Proxy + bộ lọc 142,000+ quy tắc ngay trên máy bạn. Chỉ cần trượt thanh bật khiên 1 lần là chặn trực tiếp trên Chrome, Edge, Brave, Cốc Cốc mà không cần cài extension thủ công. Mọi trang ngân hàng, đăng nhập, game và sàn TMĐT đi thẳng 100% không qua lọc.",
    aEn: "No! DriveShift v4.1.0 runs a pure-Rust Local Proxy with 142,000+ filter rules right on your PC. Slide the shield once to block ads across Chrome, Edge, Brave, and Coc Coc without manual unpacked extensions. Banking, login, gaming, and e-commerce sites bypass 100% untouched.",
  },
  {
    qVi: "Nếu ứng dụng bị tắt đột ngột hoặc máy mất điện lúc đang bật Khiên thì có bị mất mạng không?",
    qEn: "Will I lose internet if the app crashes or my PC loses power while the Shield is ON?",
    aVi: "Không bao giờ. DriveShift v4.1.0 đi kèm tiến trình Net-Safety Watchdog chạy độc lập hoàn toàn ngoài cây tiến trình của app. Nếu app bị tắt cưỡng bức (taskkill /F) hoặc treo, Watchdog tự khôi phục cấu hình mạng gốc trong ≤ 10 giây; bộ gỡ cài đặt MSI cũng tự khôi phục mạng sạch sẽ.",
    aEn: "Never. DriveShift v4.1.0 ships an independent Net-Safety Watchdog outside the main app's process tree. If the app crashes or is force-killed, the Watchdog restores your exact original proxy settings within ≤ 10 seconds, and the MSI uninstaller restores it automatically too.",
  },
  {
    qVi: "Tắt quảng cáo Windows 11 (Privacy Shield) và Quét Driver WHQL có an toàn không?",
    qEn: "Are Windows 11 Privacy Shield and WHQL Driver Center safe?",
    aVi: "An toàn tuyệt đối. Privacy Shield chỉ tinh chỉnh các khóa cấp người dùng (HKEY_CURRENT_USER, không cần Admin) và luôn tự động xuất file .reg sao lưu để hoàn tác 1 chạm; danh sách gỡ app thừa khóa cứng bảo vệ Microsoft Store, Xbox, Ảnh và Windows Security. Trung tâm Driver chỉ tra cứu trực tiếp Microsoft Windows Update Agent (100% WHQL chính hãng), tuyệt đối không tải gói driver lậu gây màn hình xanh.",
    aEn: "Completely safe. Privacy Shield operates strictly under HKEY_CURRENT_USER (zero Admin) with an automatic UTF-16LE .reg Undo backup, while hard-protecting Microsoft Store, Xbox, Photos, and Windows Security. The Driver Center queries Microsoft's official Windows Update Agent for WHQL-signed drivers only — zero third-party packs or BSOD risk.",
  },
  {
    qVi: "Chuyển game Steam, Riot, Ollama AI hay CapCut sang ổ D: có cần cài lại không?",
    qEn: "Do I need to reinstall Steam/Riot games, Ollama models, or CapCut after moving?",
    aVi: "Không. DriveShift đặt liên kết NTFS Junction (hoặc Known Folder API cho Downloads/Videos) ngay vị trí cũ trên ổ C:, giữ nguyên Riot Vanguard trên C:. Windows và ứng dụng đọc ghi bình thường như chưa hề thay đổi, kèm xác minh từng byte bằng BLAKE3 và hoàn tác 1 chạm.",
    aEn: "No. DriveShift places a transparent NTFS Junction (or Known Folder redirect) at the original C: path while keeping Riot Vanguard locked safely on C:. Every byte is verified via BLAKE3 with 1-click undo.",
  },
  {
    qVi: "Vì sao DriveShift v4.1.0 vẫn chạy quyền User (asInvoker) và không thu thập dữ liệu?",
    qEn: "Why does DriveShift v4.1.0 stay asInvoker with zero cloud telemetry?",
    aVi: "Mọi tính năng lõi (NTFS Junction, Hardlink, Smart RAM Trim, Privacy Shield, Local Proxy) đều chạy chuẩn quyền người dùng (asInvoker) hoàn toàn trên máy bạn. Không có tài khoản, không gửi dữ liệu người dùng ra ngoài, không quảng cáo upsell.",
    aEn: "All core features (NTFS Junctions, Hardlinks, Smart RAM Trim, Privacy Shield, Local Proxy) run natively asInvoker locally on your PC — no account, no cloud telemetry, no upsell nags.",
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
                className={`transition-colors duration-200 ${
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
