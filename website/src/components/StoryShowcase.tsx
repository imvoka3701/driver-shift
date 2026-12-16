import { useMemo, useState } from "react";
import {
  Check,
  CheckCircle2,
  Cpu,
  Minus,
  Search,
  ShieldCheck,
  Sparkles,
  Usb,
  X,
} from "lucide-react";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

function parseQuickCommand(query: string, isEn: boolean) {
  const norm = query
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/đ/g, "d")
    .trim();

  if (!norm) return null;
  if (norm.includes("cai lai") || norm.includes("reinstall") || norm.includes("vault")) {
    return isEn
      ? "Reinstall Survival Kit → Ready to re-attach all NTFS Junctions in 2 seconds."
      : "Bộ cứu hộ cài lại Win → Tự gắn lại toàn bộ NTFS Junction chỉ trong 2 giây.";
  }
  if (norm.includes("trung") || norm.includes("dedup") || norm.includes("hardlink")) {
    return isEn
      ? "BLAKE3 Duplicate Finder → Merge identical copies via NTFS Hardlink without breaking paths."
      : "Quét trùng BLAKE3 → Gộp bản sao bằng NTFS Hardlink, giữ nguyên 100% đường dẫn cũ.";
  }
  if (norm.includes("cache") || norm.includes("rac") || norm.includes("shader")) {
    return isEn
      ? "Safe Cache Cleaner → Sends GPU shaders & old temp files safely to Recycle Bin."
      : "Dọn bộ đệm an toàn → Chuyển shader GPU & rác tạm vào Thùng rác (khôi phục được).";
  }
  const m = norm.match(/(\d+(?:[.,]\d+)?)\s*(gb|g|tb)/);
  if (m) {
    const num = m[1];
    const unit = m[2].toUpperCase() === "G" ? "GB" : m[2].toUpperCase();
    return isEn
      ? `Goal Solver → Computed safest +${num} ${unit} Dry-Run plan in 0.42s (0 AI tokens).`
      : `Autopilot Goal Solver → Dựng xong kế hoạch trống +${num} ${unit} trong 0.42s (0 token AI).`;
  }
  return isEn
    ? "Smart Presets → Found heavy Games, AI Models & Creative caches ready for 1-click shift."
    : "Gợi ý thông minh → Tìm thấy Game, AI Model & bộ đệm nặng sẵn sàng chuyển 1 chạm.";
}

const COMPARE_ROWS = [
  {
    metricVi: "Tốc độ lập kế hoạch",
    metricEn: "Planning speed",
    dsVi: "< 0.5 giây (Rust nội bộ)",
    dsEn: "< 0.5s (Native Rust)",
    aiVi: "30 – 90 giây chạy shell",
    aiEn: "30 – 90s shell loops",
    manualVi: "15 – 45 phút tự dò",
    manualEn: "15 – 45 min manually",
  },
  {
    metricVi: "Chi phí & Riêng tư",
    metricEn: "Cost & Privacy",
    dsVi: "0đ · 0 token · 100% offline",
    dsEn: "$0 · 0 tokens · 100% offline",
    aiVi: "Tốn API token + gửi file lên cloud",
    aiEn: "Burns API quota + cloud uploads",
    manualVi: "Miễn phí nhưng tốn công",
    manualEn: "Free, tedious work",
  },
  {
    metricVi: "An toàn dữ liệu",
    metricEn: "Data-loss safety",
    dsVi: "Dry-Run + BLAKE3 + SQLite WAL",
    dsEn: "Dry-Run + BLAKE3 + SQLite WAL",
    aiVi: "Dễ ảo giác, chạy nhầm lệnh xóa",
    aiEn: "Hallucination & rm risks",
    manualVi: "Gãy shortcut, phải cài lại app",
    manualEn: "Broken shortcuts & reinstalls",
  },
  {
    metricVi: "Chạy ngầm 24/7 & USB Relink",
    metricEn: "24/7 Guardian & USB Relink",
    dsVi: "Có sẵn Tray Guardian & Volume Serial",
    dsEn: "Built-in Tray & Volume Serial",
    aiVi: "Không canh ổ đĩa tự động",
    aiEn: "No background OS guardian",
    manualVi: "Chỉ biết khi ổ đã đầy đỏ",
    manualEn: "Only noticed when full",
  },
];

export function StoryShowcase({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const [cmd, setCmd] = useState(
    isEn ? "free 30gb on C:" : "trống 30gb ổ C"
  );
  const reply = useMemo(() => parseQuickCommand(cmd, isEn), [cmd, isEn]);

  return (
    <div id="stories" className="space-y-24 sm:space-y-32 py-20 sm:py-28">
      {/* STORY 1: Power-Loss Rescue & Zero-Data-Loss (Replaces old nested-border Power-Loss box!) */}
      <section className="mx-auto max-w-6xl px-6">
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <ScrollReveal className="lg:col-span-6">
            <div className="tonal-stage overflow-hidden rounded-[28px]">
              <img
                src="./illustrations/rescue-fun.jpg"
                alt={
                  isEn
                    ? "Playful 3D illustration of a smiling quilted vermilion and emerald shield cushion catching floating game discs, photos, and folders mid-air during a power outage"
                    : "Minh họa 3D vui nhộn: chiếc khiên đệm mềm DriveShift đỡ trọn đĩa game, ảnh, cuộn phim và thư mục đang bay khi phích cắm bị rút đột ngột"
                }
                className="block aspect-[16/9] w-full object-cover transition-transform duration-700 hover:scale-[1.03]"
              />
            </div>
          </ScrollReveal>

          <ScrollReveal delay={0.08} className="lg:col-span-6 space-y-6">
            <span className="inline-flex items-center gap-2 rounded-full bg-[var(--ok-soft)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ok)]">
              <ShieldCheck className="h-3.5 w-3.5" />
              <span>
                {isEn
                  ? "69 Adversarial Zero-Data-Loss Tests"
                  : "69 bài test chống mất dữ liệu"}
              </span>
            </span>

            <h2 className="text-[clamp(1.75rem,3.1vw,2.6rem)] font-extrabold tracking-[-0.03em] leading-[1.14] text-[var(--fg)]">
              {isEn
                ? "Power cut mid-move? Your files stay smiling."
                : "Rút dây nguồn giữa chừng? Tệp gốc vẫn cười tươi."}
            </h2>

            <p className="text-[15.5px] leading-[1.68] text-[var(--fg-muted)]">
              {isEn
                ? "DriveShift never touches your original files on C: until every single byte on the destination drive is re-read from disk and verified 100% with BLAKE3. Even if power drops at the exact swap millisecond, SQLite WAL automatically resumes or rolls back cleanly."
                : "DriveShift tuyệt đối không xóa bản gốc trên ổ C: cho tới khi từng byte trên ổ đích được đọc lại và đối chiếu BLAKE3 khớp 100%. Kể cả mất điện đúng tích tắc hoán đổi, nhật ký SQLite WAL tự động phục hồi nguyên vẹn khi mở lại máy."}
            </p>

            {/* Borderless tonal highlights — zero nested boxes */}
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3 pt-1">
              {[
                {
                  title: "BLAKE3 2.24 GB/s",
                  sub: isEn ? "True disk re-read verify" : "Xác minh đọc lại từ đĩa",
                },
                {
                  title: "SQLite WAL Full",
                  sub: isEn ? "Instant power-loss resume" : "Tự phục hồi khi mất điện",
                },
                {
                  title: isEn ? "15s Watchdog" : "Watchdog 15 giây",
                  sub: isEn ? "Test app & 1-click undo" : "Chạy thử & hoàn tác ngay",
                },
              ].map((pill) => (
                <div
                  key={pill.title}
                  className="tonal-recessed rounded-2xl px-4 py-3.5"
                >
                  <p className="text-[13.5px] font-bold text-[var(--fg)]">
                    {pill.title}
                  </p>
                  <p className="mt-0.5 text-[12px] text-[var(--fg-muted)]">
                    {pill.sub}
                  </p>
                </div>
              ))}
            </div>
          </ScrollReveal>
        </div>
      </section>

      {/* STORY 2: Pure-Rust Speed vs Slow Cloud AI Agents (with speed-fun.jpg + borderless tonal comparison) */}
      <section id="vs-agents" className="mx-auto max-w-6xl px-6 space-y-12">
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <ScrollReveal className="order-2 lg:order-1 lg:col-span-6 space-y-6">
            <span className="inline-flex items-center gap-2 rounded-full bg-[var(--accent-soft)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--accent)]">
              <Sparkles className="h-3.5 w-3.5" />
              <span>
                {isEn
                  ? "Pure-Rust Autopilot vs Cloud AI Agents"
                  : "Lõi Rust thuần đấu trực diện AI Agent"}
              </span>
            </span>

            <h2 className="text-[clamp(1.75rem,3.1vw,2.6rem)] font-extrabold tracking-[-0.03em] leading-[1.14] text-[var(--fg)]">
              {isEn
                ? "Zoom past waiting spinners and burned API tokens."
                : "Bỏ xa AI Agent về tốc độ — 0 token, 0 ảo giác."}
            </h2>

            <p className="text-[15.5px] leading-[1.68] text-[var(--fg-muted)]">
              {isEn
                ? "Why pay cloud tokens and wait a full minute for an AI agent to guess PowerShell commands when a native Pure-Rust engine solves your exact GB goal offline in 420 milliseconds — with zero risk of hallucinating a destructive command?"
                : "Tại sao phải đốt token và chờ AI Agent loay hoay viết lệnh PowerShell cả phút khi động cơ Rust thuần tính ra kế hoạch giải phóng đúng số GB bạn cần trong 0.42 giây, chạy 100% trên máy và không bao giờ ảo giác xóa nhầm?"}
            </p>
          </ScrollReveal>

          <ScrollReveal delay={0.08} className="order-1 lg:order-2 lg:col-span-6">
            <div className="tonal-stage overflow-hidden rounded-[28px]">
              <img
                src="./illustrations/speed-fun.jpg"
                alt={
                  isEn
                    ? "Humorous 3D illustration of a joyful vermilion Rust rocket zooming ahead past a sleepy pastel cloud robot tangled in loading spinners and coin tokens"
                    : "Minh họa 3D vui nhộn: tên lửa Rust màu cam rực lao vút qua chú robot đám mây buồn ngủ đang rối bời với vòng xoay loading và đồng xu token"
                }
                className="block aspect-[16/9] w-full object-cover transition-transform duration-700 hover:scale-[1.03]"
              />
            </div>
          </ScrollReveal>
        </div>

        {/* Borderless Tonal Comparison Table (zero grid borders, pure alternating tonal rows!) */}
        <ScrollReveal delay={0.1}>
          <div className="tonal-card overflow-hidden rounded-[26px]">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[660px] border-collapse text-left text-[13.5px]">
                <thead>
                  <tr className="bg-[var(--surface-1)] text-[12px] font-bold uppercase tracking-wider text-[var(--fg-muted)]">
                    <th className="px-6 py-4">{isEn ? "Metric" : "Tiêu chí"}</th>
                    <th className="bg-[var(--accent-soft)] px-6 py-4 text-[var(--accent)]">
                      DriveShift v3.0 (Rust)
                    </th>
                    <th className="px-6 py-4">
                      {isEn ? "Cloud AI Agents" : "AI Agents (LLM)"}
                    </th>
                    <th className="px-6 py-4">
                      {isEn ? "Manual / WizTree" : "Làm thủ công"}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {COMPARE_ROWS.map((row, idx) => (
                    <tr
                      key={row.metricEn}
                      className={
                        idx % 2 === 1 ? "bg-[var(--surface-1)]/60" : ""
                      }
                    >
                      <td className="px-6 py-4 font-semibold text-[var(--fg)]">
                        {isEn ? row.metricEn : row.metricVi}
                      </td>
                      <td className="bg-[var(--accent-soft)]/55 px-6 py-4 font-semibold text-[var(--fg)]">
                        <span className="inline-flex items-center gap-2">
                          <Check className="h-4 w-4 shrink-0 text-[var(--ok)]" />
                          <span>{isEn ? row.dsEn : row.dsVi}</span>
                        </span>
                      </td>
                      <td className="px-6 py-4 text-[var(--fg-muted)]">
                        <span className="inline-flex items-center gap-2">
                          <X className="h-4 w-4 shrink-0 text-[#ef4444]" />
                          <span>{isEn ? row.aiEn : row.aiVi}</span>
                        </span>
                      </td>
                      <td className="px-6 py-4 text-[var(--fg-subtle)]">
                        <span className="inline-flex items-center gap-2">
                          <Minus className="h-4 w-4 shrink-0" />
                          <span>{isEn ? row.manualEn : row.manualVi}</span>
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </ScrollReveal>
      </section>

      {/* STORY 3: Ctrl+K Instant Vietnamese/English Command Palette (with omnibar-fun.jpg) */}
      <section className="mx-auto max-w-6xl px-6">
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <ScrollReveal className="lg:col-span-6">
            <div className="tonal-stage overflow-hidden rounded-[28px]">
              <img
                src="./illustrations/omnibar-fun.jpg"
                alt={
                  isEn
                    ? "Playful 3D tactile Ctrl and K mechanical keycaps launching a glowing emerald magnifying glass and tidy folders"
                    : "Minh họa 3D hai phím bấm Ctrl và K bật ra kính lúp xanh lục bảo cùng các thư mục gọn gàng"
                }
                className="block aspect-[16/9] w-full object-cover transition-transform duration-700 hover:scale-[1.03]"
              />
            </div>
          </ScrollReveal>

          <ScrollReveal delay={0.08} className="lg:col-span-6 space-y-5">
            <span className="inline-flex items-center gap-2 rounded-full bg-[var(--accent-soft)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--accent)]">
              <Cpu className="h-3.5 w-3.5" />
              <span>
                {isEn
                  ? "Zero-LLM Ctrl+K Command Bar"
                  : "Thanh lệnh Ctrl+K không cần AI"}
              </span>
            </span>

            <h2 className="text-[clamp(1.75rem,3vw,2.5rem)] font-extrabold tracking-[-0.03em] leading-[1.15] text-[var(--fg)]">
              {isEn
                ? "Type what you want. Rust answers in under 1 millisecond."
                : "Gõ tiếng Việt tự nhiên. Rust hiểu ngay dưới 1 mili-giây."}
            </h2>

            {/* Clean borderless mini-tester right inside the story */}
            <div className="tonal-card rounded-[22px] p-4 space-y-3">
              <div className="flex items-center gap-2.5 rounded-xl bg-[var(--surface-1)] px-3.5 py-2.5">
                <Search className="h-4 w-4 shrink-0 text-[var(--accent)]" />
                <input
                  value={cmd}
                  onChange={(e) => setCmd(e.target.value)}
                  aria-label={isEn ? "Try typing a command" : "Thử nhập lệnh nhanh"}
                  placeholder={
                    isEn ? 'Try "free 30gb on C:"' : 'Thử gõ "trống 30gb ổ C"'
                  }
                  className="w-full bg-transparent text-[14px] font-medium text-[var(--fg)] placeholder:text-[var(--fg-subtle)] focus:outline-none"
                />
                <span className="shrink-0 rounded-full bg-[var(--ok-soft)] px-2.5 py-0.5 font-mono text-[10.5px] font-bold text-[var(--ok)]">
                  &lt; 1 ms
                </span>
              </div>

              <div className="flex flex-wrap gap-1.5">
                {(isEn
                  ? ["free 30gb on C:", "clean gpu cache", "find duplicates", "reinstall win"]
                  : ["trống 30gb ổ C", "dọn cache gpu", "tìm file trùng", "cài lại win"]
                ).map((chip) => (
                  <button
                    key={chip}
                    type="button"
                    onClick={() => setCmd(chip)}
                    className={`cursor-pointer rounded-full px-3 py-1 text-[12px] font-medium transition ${
                      cmd === chip
                        ? "bg-[var(--accent)] text-white"
                        : "bg-[var(--surface-1)] text-[var(--fg-muted)] hover:bg-[var(--surface-3)] hover:text-[var(--fg)]"
                    }`}
                  >
                    {chip}
                  </button>
                ))}
              </div>

              {reply && (
                <div className="flex items-start gap-2 rounded-xl bg-[var(--ok-soft)] px-3.5 py-2.5 text-[13px] font-medium text-[var(--fg)]">
                  <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--ok)]" />
                  <span>{reply}</span>
                </div>
              )}
            </div>
          </ScrollReveal>
        </div>
      </section>

      {/* STORY 4: Reinstall Windows Survival Kit & USB Auto-Relink (with survival-fun.jpg) */}
      <section className="mx-auto max-w-6xl px-6">
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-12 lg:gap-14">
          <ScrollReveal className="order-2 lg:order-1 lg:col-span-6 space-y-6">
            <span className="inline-flex items-center gap-2 rounded-full bg-[var(--ok-soft)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ok)]">
              <Usb className="h-3.5 w-3.5" />
              <span>
                {isEn
                  ? "Reinstall Survival Kit & USB Serial Relink"
                  : "Cứu hộ cài lại Windows & Tự nối ổ rời"}
              </span>
            </span>

            <h2 className="text-[clamp(1.75rem,3.1vw,2.6rem)] font-extrabold tracking-[-0.03em] leading-[1.14] text-[var(--fg)]">
              {isEn
                ? "Fresh Windows install? Snap every app back in 2 seconds."
                : "Cài mới Windows hay đổi chữ ổ rời? Gắn lại gọn trong 2 giây."}
            </h2>

            <p className="text-[15.5px] leading-[1.68] text-[var(--fg-muted)]">
              {isEn
                ? "Every Vault automatically maintains a portable .driveshift-vault.json map plus hardware Win32 Volume Serials. Reinstall Windows or plug your external SSD into a new port (E: → F:) — DriveShift snaps all NTFS Junctions back into place without overwriting a single file."
                : "Mỗi thư mục Vault đều tự lưu bản đồ .driveshift-vault.json kèm mã phần cứng Volume Serial Win32. Sau khi cài mới Windows hoặc cắm ổ SSD rời bị đổi từ E: sang F:, DriveShift tự gắn lại toàn bộ ứng dụng như chưa từng chia xa — và luôn chạy ở quyền người dùng không cần Admin."}
            </p>
          </ScrollReveal>

          <ScrollReveal delay={0.08} className="order-1 lg:order-2 lg:col-span-6">
            <div className="tonal-stage overflow-hidden rounded-[28px]">
              <img
                src="./illustrations/survival-fun.jpg"
                alt={
                  isEn
                    ? "Joyful 3D illustration of a portable emerald SSD plugged into a fresh laptop snapping miniature game, AI, camera, and folder bricks back into place"
                    : "Minh họa 3D vui tươi: ổ SSD xanh lục bảo cắm vào chiếc laptop mới cài Windows bằng dây cam uốn lượn, tự gắn lại các khối ứng dụng ngay lập tức"
                }
                className="block aspect-[16/9] w-full object-cover transition-transform duration-700 hover:scale-[1.03]"
              />
            </div>
          </ScrollReveal>
        </div>
      </section>
    </div>
  );
}
