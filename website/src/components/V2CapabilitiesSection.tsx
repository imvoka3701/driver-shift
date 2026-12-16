import {
  CopyCheck,
  FolderSync,
  LayoutGrid,
  MousePointerClick,
  Sparkles,
  Trash2,
} from "lucide-react";
import { ScrollReveal, handleSpotlightMove } from "./ScrollReveal";

const V2_CAPABILITIES = [
  {
    icon: Sparkles,
    accent: "text-blue-500 dark:text-sky-400",
    chipBg: "bg-blue-500/10 text-blue-700 dark:bg-sky-400/12 dark:text-sky-300",
    metric: "8 hệ sinh thái • 1 chạm",
    title: "Gợi ý ứng dụng thông minh",
    desc: "Tự nhận diện game Steam/Epic/Riot, model AI (Ollama, HuggingFace, LM Studio), WSL2/Docker, sao lưu iPhone và Android SDK mà không cần tự lục AppData.",
  },
  {
    icon: LayoutGrid,
    accent: "text-indigo-500 dark:text-indigo-400",
    chipBg: "bg-indigo-500/10 text-indigo-700 dark:bg-indigo-400/12 dark:text-indigo-300",
    metric: "Treemap + Growth Timeline",
    title: "Storage Cockpit trực quan",
    desc: "Hiển thị bản đồ khối Squarified Treemap siêu nhanh và chụp mốc SQLite để biết chính xác tuần qua thư mục nào vừa làm đầy ổ C:.",
  },
  {
    icon: CopyCheck,
    accent: "text-emerald-500 dark:text-emerald-400",
    chipBg: "bg-emerald-500/10 text-emerald-700 dark:bg-emerald-400/12 dark:text-emerald-300",
    metric: "2.24 GB/s • NTFS Hardlink",
    title: "Lọc tệp trùng lặp BLAKE3",
    desc: "Quét trùng 3 tầng chính xác 100%, hỗ trợ gộp NTFS Hardlink đưa dung lượng về 1 bản duy nhất trong khi mọi đường dẫn cũ vẫn mở bình thường.",
  },
  {
    icon: FolderSync,
    accent: "text-cyan-600 dark:text-cyan-400",
    chipBg: "bg-cyan-500/10 text-cyan-700 dark:bg-cyan-400/12 dark:text-cyan-300",
    metric: "2 giây nối lại Vault",
    title: "Cứu hộ cài lại Windows",
    desc: "Tự duy trì tệp .driveshift-vault.json trong kho đích. Cài mới Windows xong chỉ cần chọn lại ổ Vault để gắn lại toàn bộ liên kết — không bao giờ ghi đè.",
  },
  {
    icon: Trash2,
    accent: "text-amber-600 dark:text-amber-400",
    chipBg: "bg-amber-500/10 text-amber-700 dark:bg-amber-400/12 dark:text-amber-300",
    metric: "Thùng rác • 0 đụng Junction",
    title: "Dọn bộ đệm tái tạo an toàn",
    desc: "Dọn Temp cũ hơn 24 giờ, CrashDumps, DirectX/NVIDIA/AMD Shader Cache và cache tải gói qua Thùng rác Windows, chặn tuyệt đối đi xuyên Junction.",
  },
  {
    icon: MousePointerClick,
    accent: "text-violet-600 dark:text-violet-400",
    chipBg: "bg-violet-500/10 text-violet-700 dark:bg-violet-400/12 dark:text-violet-300",
    metric: "Single-Instance • VI / EN",
    title: "Chuột phải Explorer & Song ngữ",
    desc: "Chuột phải mọi thư mục chọn \"Di chuyển với DriveShift\" đẩy thẳng vào cửa sổ đang mở qua Named Pipe (quyền User thường), hỗ trợ chuyển nóng Việt / Anh.",
  },
];

export function V2CapabilitiesSection() {
  return (
    <section
      id="v2-suite"
      className="scroll-mt-24 mx-auto max-w-6xl px-6 py-24 sm:py-32 space-y-12"
    >
      <ScrollReveal className="mx-auto max-w-2xl text-center space-y-3">
        <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
          Mới trên DriveShift v2.0
        </p>
        <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-5xl dark:text-white">
          Trọn bộ quản trị ổ đĩa, vẫn siêu gọn &amp; 100% Offline.
        </h2>
        <p className="text-[15.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
          Không chỉ di chuyển thư mục — v2.0 kết hợp tự nhận diện ứng dụng nặng, bản đồ dung lượng, gộp tệp trùng Hardlink và bộ cứu hộ cài lại Windows.
        </p>
      </ScrollReveal>

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {V2_CAPABILITIES.map((cap, idx) => {
          const Icon = cap.icon;
          return (
            <ScrollReveal key={cap.title} delay={idx * 0.05} className="flex min-w-0">
              <div
                onMouseMove={handleSpotlightMove}
                className="bento-card bento-spotlight bento-lift flex w-full flex-col justify-between gap-5 rounded-2xl p-6"
              >
                <div className="space-y-4">
                  <div className="flex items-center justify-between gap-2">
                    <div className="liquid-glass flex h-10 w-10 shrink-0 items-center justify-center rounded-xl">
                      <Icon className={`h-4.5 w-4.5 ${cap.accent}`} />
                    </div>
                    <span
                      className={`inline-flex items-center rounded-full px-2.5 py-1 font-mono text-[10.5px] font-semibold whitespace-nowrap ${cap.chipBg}`}
                    >
                      {cap.metric}
                    </span>
                  </div>

                  <div className="space-y-2">
                    <h3 className="text-[16px] font-bold tracking-[-0.015em] text-zinc-950 dark:text-white">
                      {cap.title}
                    </h3>
                    <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                      {cap.desc}
                    </p>
                  </div>
                </div>
              </div>
            </ScrollReveal>
          );
        })}
      </div>
    </section>
  );
}
