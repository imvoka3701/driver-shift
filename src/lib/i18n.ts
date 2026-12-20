import { useAppStore } from "../stores/useAppStore";
import type { Language, PresetCategory, PresetSafety } from "../types";

export const TRANSLATIONS = {
  vi: {
    nav: {
      move: "Di chuyển",
      presets: "Gợi ý ứng dụng",
      scanner: "Quét thông minh",
      dedup: "Tệp trùng lặp",
      vault: "Kho liên kết",
      history: "Lịch sử",
      settings: "Cài đặt",
      antiads: "Chặn QC",
    },
    sidebar: {
      reclaimed: "Đã giải phóng",
      protectedLinks: "liên kết đang bảo vệ • BLAKE3",
      interruptedJobs: "tác vụ dở dang",
      light: "Sáng",
      dark: "Tối",
    },
    presets: {
      title: "Gợi ý ứng dụng thông minh",
      subtitle:
        "Tự động phát hiện các hệ sinh thái chiếm nhiều ổ C: (AI Models, Steam/Epic, WSL2/Docker, iPhone Backup, Creative & Dev) — chuyển sang ổ khác chỉ 1 chạm.",
      rescan: "Quét lại máy này",
      scanning: "Đang quét hệ sinh thái...",
      addRecommended: "Thêm mục khuyên chuyển",
      addToQueue: "Thêm vào hàng đợi",
      relocated: "Đã chuyển ổ",
      emptyTitle: "Không tìm thấy mục nào vượt ngưỡng dung lượng",
      emptyHint: "Thử giảm bộ lọc kích thước tối thiểu xuống 10 MB hoặc quét lại.",
      totalFound: "Tổng có thể giải phóng",
      detectedApps: "Ứng dụng & bộ đệm phát hiện",
      alreadyProtected: "Đã bảo vệ trong Vault",
      minSize: "Tối thiểu",
    },
    dedup: {
      title: "Tìm tệp trùng lặp (BLAKE3)",
      subtitle:
        "Quét 3 bước bằng BLAKE3 SIMD (2.24 GB/s) — nhận diện sẵn các NTFS Hardlink để không bao giờ xóa nhầm, hỗ trợ gộp Hardlink giữ nguyên mọi đường dẫn hoặc đưa bản thừa vào Thùng rác.",
      pickFolder: "Chọn thư mục quét...",
      scanBtn: "Quét tệp trùng",
      scanning: "Đang quét BLAKE3...",
      scannedFiles: "Tệp đã kiểm tra",
      dupGroups: "Nhóm trùng lặp",
      reclaimable: "Có thể thu hồi",
      keepRadio: "Giữ làm bản gốc",
      hardlinkBtn: "Gộp bằng NTFS Hardlink",
      recycleBtn: "Chuyển bản thừa vào Thùng rác",
      crossDriveHint: "Khác ổ đĩa — dùng Thùng rác",
      emptyTitle: "Chưa phát hiện tệp trùng lặp nào",
      emptyHint:
        "Chọn ổ đĩa hoặc thư mục (Downloads, Videos, Projects...) rồi bấm Quét tệp trùng.",
    },
    vaultPortable: {
      exportBtn: "Xuất Manifest (.json)",
      importBtn: "Khôi phục sau cài lại Win",
      panelTitle: "Reinstall Windows Survival Kit (Portable Vault)",
      panelDesc:
        "Sau khi cài lại Windows trên ổ C:, chọn thư mục Vault cũ (ví dụ D:\\DriveShift_Vault) để tự động gắn lại toàn bộ NTFS Junction trong 2 giây mà không bao giờ ghi đè dữ liệu đang có.",
      pickVault: "Chọn thư mục Vault cũ...",
      reattachAll: "Gắn lại tất cả mục sẵn sàng",
      noManifest: "Không tìm thấy tệp .driveshift-vault.json trong thư mục này.",
    },
    growth: {
      title: "Biến động dung lượng (Growth Timeline)",
      subtitle: "Chụp mốc dung lượng vào SQLite để biết chính xác thư mục nào vừa làm đầy ổ C:.",
      captureBtn: "Chụp mốc hiện tại",
      capturing: "Đang chụp mốc...",
      needTwo: "Đã có 1 mốc dữ liệu — bấm Chụp mốc lần nữa sau vài giờ/ngày để xem thư mục nào phình to nhất.",
      noSnapshots: "Chưa có mốc nào cho đường dẫn này. Bấm Chụp mốc hiện tại để bắt đầu theo dõi.",
      growers: "Phình to nhiều nhất",
      shrinkers: "Giảm dung lượng",
      newBadge: "Mới",
    },
    settings: {
      explorerTitle: "Menu chuột phải Windows Explorer (asInvoker)",
      explorerDesc:
        "Thêm mục \"Di chuyển với DriveShift\" khi bấm chuột phải vào bất kỳ thư mục nào trong File Explorer — đăng ký ở HKCU, không cần quyền Admin.",
      languageTitle: "Ngôn ngữ hiển thị (Language)",
      languageDesc: "Chuyển đổi tức thì giữa Tiếng Việt và English cho toàn bộ ứng dụng.",
    },
    antiads: {
      title: "Anti-Ads — Chặn quảng cáo 4 lớp",
      dnsOwnedBannerTitle: "DNS đang do Anti-Ads quản",
      dnsOwnedBannerDesc:
        "Tạm khóa đổi DNS Preset để tránh xung đột. Tắt Anti-Ads nếu bạn muốn dùng Cloudflare / Google / Quad9 DNS thủ công.",
      openAntiAds: "Mở Anti-Ads",
      disclaimerSabr: "Không phủ quảng cáo chèn phía server (SABR).",
      disclaimerEcommerce:
        "Quảng cáo trên các sàn thương mại điện tử (Shopee, Lazada, Tiki, Sendo...) được whitelist theo thiết kế.",
      disclaimerWarp: "Lớp B không lọc DNS khi WARP đang bật.",
      disclaimerReload:
        "Các tab trình duyệt đã mở trước đó cần tải lại (F5) để áp dụng hoàn toàn thay đổi script.",
    },
  },
  en: {
    nav: {
      move: "Move",
      presets: "Smart Presets",
      scanner: "Smart Scanner",
      dedup: "Duplicates",
      vault: "Link Vault",
      history: "History",
      settings: "Settings",
      antiads: "Anti-Ads",
    },
    sidebar: {
      reclaimed: "Space Reclaimed",
      protectedLinks: "protected links • BLAKE3",
      interruptedJobs: "interrupted job(s)",
      light: "Light",
      dark: "Dark",
    },
    presets: {
      title: "Smart App & Ecosystem Presets",
      subtitle:
        "Automatically detects heavy C: drive consumers (Local AI Models, Steam/Epic, WSL2/Docker, iPhone Backups, Creative & Dev caches) for 1-click relocation.",
      rescan: "Rescan PC",
      scanning: "Scanning ecosystems...",
      addRecommended: "Queue Recommended",
      addToQueue: "Add to Queue",
      relocated: "Relocated",
      emptyTitle: "No presets above the minimum size threshold",
      emptyHint: "Try lowering the minimum threshold to 10 MB and rescanning.",
      totalFound: "Total Reclaimable",
      detectedApps: "Detected Ecosystems",
      alreadyProtected: "Already in Vault",
      minSize: "Min size",
    },
    dedup: {
      title: "BLAKE3 Duplicate Finder",
      subtitle:
        "3-stage BLAKE3 SIMD scan (2.24 GB/s) with NTFS FileIndex awareness — never double-counts hardlinks. Merge via atomic NTFS Hardlinks (preserving all paths) or send extras to Recycle Bin.",
      pickFolder: "Choose folder...",
      scanBtn: "Scan Duplicates",
      scanning: "Scanning with BLAKE3...",
      scannedFiles: "Files Scanned",
      dupGroups: "Duplicate Groups",
      reclaimable: "Reclaimable Space",
      keepRadio: "Keep as original",
      hardlinkBtn: "Merge via NTFS Hardlink",
      recycleBtn: "Move Extras to Recycle Bin",
      crossDriveHint: "Cross-volume — use Recycle Bin",
      emptyTitle: "No duplicate files found",
      emptyHint:
        "Pick a folder (Downloads, Videos, Projects...) and click Scan Duplicates.",
    },
    vaultPortable: {
      exportBtn: "Sync Manifest (.json)",
      importBtn: "Re-Attach After Reinstall",
      panelTitle: "Reinstall Windows Survival Kit (Portable Vault)",
      panelDesc:
        "After reinstalling Windows on C:, point to your existing Vault folder (e.g. D:\\DriveShift_Vault) to re-wire all NTFS Junctions in 2 seconds without ever overwriting existing folders.",
      pickVault: "Select Vault folder...",
      reattachAll: "Re-Attach All Ready Entries",
      noManifest: "No .driveshift-vault.json manifest found in this folder.",
    },
    growth: {
      title: "Drive Growth Timeline",
      subtitle: "Capture lightweight SQLite snapshots to see exactly which folders filled up your drive.",
      captureBtn: "Capture Snapshot",
      capturing: "Capturing...",
      needTwo: "1 snapshot recorded — capture another snapshot later to compare what grew or shrank.",
      noSnapshots: "No snapshots yet for this path. Click Capture Snapshot to set your baseline.",
      growers: "Top Growers",
      shrinkers: "Shrunk / Freed",
      newBadge: "New",
    },
    settings: {
      explorerTitle: "Windows Explorer Context Menu (asInvoker)",
      explorerDesc:
        "Adds \"Move with DriveShift\" to the folder right-click menu in File Explorer via per-user HKCU registry (no Admin UAC required).",
      languageTitle: "Display Language",
      languageDesc: "Instantly switch between Vietnamese and English across the entire app.",
    },
    antiads: {
      title: "Anti-Ads — 4-Layer Ad Blocker",
      dnsOwnedBannerTitle: "DNS is managed by Anti-Ads",
      dnsOwnedBannerDesc:
        "DNS preset switching is temporarily locked to prevent conflicts. Turn off Anti-Ads to apply Cloudflare / Google / Quad9 manually.",
      openAntiAds: "Open Anti-Ads",
      disclaimerSabr: "Does not cover server-side inserted ads (SABR).",
      disclaimerEcommerce:
        "Ads on e-commerce marketplaces (Shopee, Lazada, Tiki, Sendo...) are whitelisted by design.",
      disclaimerWarp: "Layer B does not filter DNS while Cloudflare WARP is active.",
      disclaimerReload:
        "Previously opened browser tabs need a reload (F5) to fully apply script changes.",
    },
  },
} as const;

export function useLanguage(): Language {
  const lang = useAppStore((s) => s.bootstrap?.settings.language);
  return lang === "en" ? "en" : "vi";
}

export function useT() {
  const lang = useLanguage();
  return TRANSLATIONS[lang];
}

export function presetCategoryLabel(cat: PresetCategory, lang: Language): string {
  const map: Record<PresetCategory, [string, string]> = {
    AI_MODELS: ["AI Models", "AI Models"],
    GAMES: ["Game Launchers", "Games"],
    WSL_DOCKER: ["WSL2 & Docker", "WSL2 & Docker"],
    MOBILE_BACKUP: ["iPhone Backup", "iPhone Backup"],
    CREATIVE: ["Dựng phim & 3D", "Creative & 3D"],
    DEVELOPER: ["Lập trình & SDK", "Developer & SDK"],
    MESSAGING: ["Nhắn tin", "Messaging"],
    KNOWN_FOLDER: ["Thư mục Windows", "Known Folders"],
  };
  return lang === "en" ? map[cat][1] : map[cat][0];
}

export function presetSafetyLabel(s: PresetSafety, lang: Language): string {
  if (s === "RECOMMENDED") return lang === "en" ? "Recommended" : "Khuyên chuyển";
  if (s === "SAFE") return lang === "en" ? "Safe" : "An toàn";
  return lang === "en" ? "Close App First" : "Cần đóng app";
}
