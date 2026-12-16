export interface VideoChapter {
  id: "intro" | "solver" | "omnibar" | "rescue" | "survival";
  timestamp: string;
  seconds: number;
  titleVi: string;
  titleEn: string;
  captionVi: string;
  captionEn: string;
}

/**
 * Wired directly to the real 1080p Full-HD Vietnamese-voiced demo video
 * (`website/public/media/driveshift-demo.mp4`, 69.8s, vi-VN-HoaiMyNeural).
 */
export const MEDIA_CONFIG = {
  demoVideoUrl: "./media/driveshift-demo.mp4",
  demoPosterUrl: "./media/driveshift-poster.jpg",
  chapters: [
    {
      id: "intro",
      timestamp: "0:00",
      seconds: 0.0,
      titleVi: "Ổ C: đầy đỏ? Trượt sang ổ D: trong tích tắc",
      titleEn: "C: drive full? Slide apps to D: effortlessly",
      captionVi:
        "Giới thiệu tổng quan DriveShift v3.0 — chuyển game, AI model và app nặng mà không cần cài lại.",
      captionEn:
        "Overview of DriveShift v3.0 — relocate games, AI models & heavy apps with zero reinstalls.",
    },
    {
      id: "solver",
      timestamp: "0:15",
      seconds: 15.0,
      titleVi: "Autopilot Goal Solver: Chọn GB, Rust tính trong 0.42s",
      titleEn: "Autopilot Goal Solver: Solved in 0.42s offline",
      captionVi:
        "Tự ưu tiên bộ đệm an toàn và gộp tệp trùng BLAKE3 Hardlink — nhanh hơn AI Agent, 0 token.",
      captionEn:
        "Prioritizes safe caches & BLAKE3 hardlinks deterministically — faster than cloud AI agents, 0 tokens.",
    },
    {
      id: "omnibar",
      timestamp: "0:28",
      seconds: 28.9,
      titleVi: "Lệnh nhanh Ctrl + K bằng tiếng Việt tự nhiên",
      titleEn: "Zero-LLM Ctrl + K natural command bar",
      captionVi:
        'Gõ thẳng "trống 30gb ổ C" hay "dọn cache gpu" — hiểu ngay dưới 1 ms kèm xem trước Dry-Run.',
      captionEn:
        'Type "free 30gb on C:" or "clean gpu cache" — parsed locally under 1 ms with Dry-Run preview.',
    },
    {
      id: "rescue",
      timestamp: "0:41",
      seconds: 41.8,
      titleVi: "Chống mất điện đột ngột & Watchdog 15 giây",
      titleEn: "Power-loss WAL protection & 15s Watchdog",
      captionVi:
        "Bản gốc luôn an toàn tới khi BLAKE3 khớp 100%, tự phục hồi nếu rút dây nguồn và hoàn tác 1 chạm.",
      captionEn:
        "Source stays untouched until 100% BLAKE3 verified, auto-recovers after power cuts & 1-click undo.",
    },
    {
      id: "survival",
      timestamp: "0:55",
      seconds: 55.0,
      titleVi: "Cài lại Windows & Tự nối lại ổ SSD rời trong 2 giây",
      titleEn: "Reinstall Survival Kit & USB Auto-Relink in 2s",
      captionVi:
        "Đọc .driveshift-vault.json và mã Volume Serial Win32 để gắn lại toàn bộ NTFS Junction tức thì.",
      captionEn:
        "Reads .driveshift-vault.json & Win32 Volume Serials to snap every NTFS Junction right back.",
    },
  ] as VideoChapter[],
};
