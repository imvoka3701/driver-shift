export interface VideoChapter {
  id: "solver" | "omnibar" | "dedup-watchdog" | "survival";
  timestamp: string;
  seconds: number;
  titleVi: string;
  titleEn: string;
  captionVi: string;
  captionEn: string;
}

/**
 * Video-ready configuration for the Landing Page Demo Theater.
 *
 * When your screen-recorded product demo is ready:
 * 1. Save your 1080p MP4 to `website/public/media/driveshift-demo.mp4`
 * 2. Change `demoVideoUrl` below from `null` to `"./media/driveshift-demo.mp4"`
 * 3. Rebuild the website — the native HD Video Player + Chapter Seek bar activates automatically!
 */
export const MEDIA_CONFIG = {
  demoVideoUrl: null as string | null,
  chapters: [
    {
      id: "solver",
      timestamp: "0:00",
      seconds: 0,
      titleVi: "Goal Solver: Giải phóng 50 GB theo mục tiêu",
      titleEn: "Goal Solver: Reclaim 50 GB on demand",
      captionVi:
        "Kéo thanh mục tiêu GB → lõi Rust tính phương án Dry-Run trong 420 ms, ưu tiên Cache an toàn và Hardlink trước khi chạm tới ứng dụng.",
      captionEn:
        "Drag your target GB goal → Rust computes the safest Dry-Run plan in 420 ms, prioritizing safe caches and hardlinks before touching apps.",
    },
    {
      id: "omnibar",
      timestamp: "0:18",
      seconds: 18,
      titleVi: "Ctrl+K Omnibar: Lệnh tự nhiên 0 token",
      titleEn: "Ctrl+K Omnibar: Zero-LLM instant commands",
      captionVi:
        'Gõ tiếng Việt hoặc tiếng Anh ("trống 30gb ổ C", "chuyển model ai") — bộ phân tích nội bộ phản hồi dưới 1 ms, hoàn toàn offline.',
      captionEn:
        'Type natural Vietnamese or English ("free 30gb on C:", "move ai models") — deterministic local parser responds in <1 ms offline.',
    },
    {
      id: "dedup-watchdog",
      timestamp: "0:36",
      seconds: 36,
      titleVi: "BLAKE3 Hardlink & Watchdog 15 giây",
      titleEn: "BLAKE3 Hardlinks & 15s Crash Watchdog",
      captionVi:
        "Gộp bản sao giữ nguyên mọi đường dẫn, sau đó mở thử ứng dụng vừa chuyển qua Watchdog — phát hiện Event 1000/1001 là hoàn tác 1 chạm.",
      captionEn:
        "Merge duplicates while preserving every path, then test-launch moved apps with our 15s Crash Watchdog and 1-click atomic rollback.",
    },
    {
      id: "survival",
      timestamp: "0:52",
      seconds: 52,
      titleVi: "Cài lại Windows & USB Volume Serial Relink",
      titleEn: "Reinstall Survival Kit & USB Auto-Relink",
      captionVi:
        "Cài mới Windows xong hoặc cắm ổ rời đổi chữ E: → F:? Đọc .driveshift-vault.json và gắn lại toàn bộ NTFS Junction trong 2 giây.",
      captionEn:
        "Fresh Windows install or external SSD shifted E: → F:? Read .driveshift-vault.json and re-attach every NTFS Junction in 2 seconds.",
    },
  ] as VideoChapter[],
};
