import type { ReactNode } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import {
  Activity,
  Archive,
  Bot,
  ChevronRight,
  CopyCheck,
  EyeOff,
  FolderInput,
  Gamepad2,
  Globe,
  HardDrive,
  Images,
  Lock,
  LockOpen,
  Package,
  Power,
  Radar,
  ScanSearch,
  ShieldCheck,
  Sparkles,
  Wrench,
  Zap,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import { SectionErrorBoundary } from "../components/SectionErrorBoundary";
import { IosBackHeader, IosGlassIcon } from "../components/ios/IosPrimitives";
import { cn } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { SPRING_FLUID } from "../lib/motionPresets";
import { useAntiAdsStore } from "../stores/useAntiAdsStore";
import { useAppStore } from "../stores/useAppStore";
import type { CockpitSubTab } from "../types";
import { AiCleanerPage } from "./AiCleanerPage";
import { BoostPage } from "./BoostPage";
import { BrowserCleanerPage } from "./BrowserCleanerPage";
import { DedupPage } from "./DedupPage";
import { GameNetBoostPage } from "./GameNetBoostPage";
import { GameRelocatorPage } from "./GameRelocatorPage";
import { MovePage } from "./MovePage";
import { NetworkHealthPage } from "./NetworkHealthPage";
import { OptimizePage } from "./OptimizePage";
import { PhotoDedupPage } from "./PhotoDedupPage";
import { PresetsPage } from "./PresetsPage";
import { PrivacyShieldPage } from "./PrivacyShieldPage";
import { SafeVaultPage } from "./SafeVaultPage";
import { ScannerPage } from "./ScannerPage";
import { SpaceDiagnosisPage } from "./SpaceDiagnosisPage";
import { StartupPage } from "./StartupPage";
import { SystemRepairPage } from "./SystemRepairPage";
import { UninstallerPage } from "./UninstallerPage";
import { UnlockerPage } from "./UnlockerPage";
import { XrayPage } from "./XrayPage";

interface ToolTile {
  id: CockpitSubTab;
  icon: ReactNode;
  active?: boolean;
  title: string;
  subtitle: string;
  badge?: string;
}

function ToolGridGroup({
  title,
  items,
  onSelect,
}: {
  title: string;
  items: ToolTile[];
  onSelect: (id: CockpitSubTab) => void;
}) {
  return (
    <section className="space-y-3">
      <div className="flex items-center gap-2 px-0.5">
        <span
          aria-hidden
          className="h-[14px] w-[3px] shrink-0 rounded-full bg-[var(--accent)]"
        />
        <h3 className="font-display text-[15px] font-semibold leading-snug tracking-[-0.01em] text-[var(--text-primary)]">
          {title}
        </h3>
        <span className="inline-flex h-[20px] min-w-[22px] items-center justify-center rounded-full bg-[var(--fill-tertiary)] px-1.5 text-[11.5px] font-semibold leading-none text-[var(--text-secondary)] tabular-nums">
          {items.length}
        </span>
      </div>
      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
        {items.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => onSelect(item.id)}
            className="surface-card group flex w-full items-center gap-3.5 rounded-[12px] p-3.5 text-left transition-all duration-150 hover:-translate-y-[1px] hover:bg-[var(--bg-elevated)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/45 active:scale-[0.99]"
          >
            <IosGlassIcon active={item.active}>{item.icon}</IosGlassIcon>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                  {item.title}
                </span>
                {item.badge && (
                  <span
                    className={cn(
                      "shrink-0 font-mono text-[11.5px] font-semibold tabular-nums",
                      item.active
                        ? "text-[var(--accent)]"
                        : "text-[var(--text-secondary)]"
                    )}
                  >
                    ● {item.badge}
                  </span>
                )}
              </div>
              <p className="mt-0.5 line-clamp-1 text-[12.5px] text-[var(--text-secondary)]">
                {item.subtitle}
              </p>
            </div>
            <ChevronRight className="h-4 w-4 shrink-0 text-[var(--text-muted)] opacity-65 transition-transform duration-150 group-hover:translate-x-0.5 group-hover:text-[var(--accent)] group-hover:opacity-100" />
          </button>
        ))}
      </div>
    </section>
  );
}

export function CockpitPage({ isDragOver }: { isDragOver: boolean }) {
  const subTab = useAppStore((s) => s.cockpitSubTab);
  const toolsMenuOpen = useAppStore((s) => s.toolsMenuOpen);
  const setSubTab = useAppStore((s) => s.setCockpitSubTab);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const setToolsMenuOpen = useAppStore((s) => s.setToolsMenuOpen);
  const antiadsStatus = useAntiAdsStore((s) => s.status);
  const draftCount = useAppStore((s) => s.draftQueue.length);
  const gamesCount = useAppStore((s) => s.gameReport?.games.length ?? 0);
  const photoGroups = useAppStore((s) => s.photoReport?.groups.length ?? 0);
  const leftoverCount = useAppStore(
    (s) => s.leftoverReport?.candidates.length ?? 0
  );
  const startupEnabledCount = useAppStore(
    (s) => s.startupInventory?.enabledCount ?? 0
  );
  const lowSpaceCount = useAppStore(
    (s) => s.spaceDiagnosis?.lowSpaceDrives.length ?? 0
  );
  const activeBoost = useAppStore((s) => s.activeBoostSession);
  const vaultProtectedCount = useAppStore(
    (s) =>
      (s.safeVaultStatus?.lockedCount ?? 0) +
      (s.safeVaultStatus?.encryptedCount ?? 0)
  );
  const lang = useLanguage();
  const isEn = lang === "en";
  const reducedMotion = useReducedMotion();

  const openTool = (id: CockpitSubTab) => {
    if (id === "antiads") {
      setActiveTab("antiads");
      return;
    }
    setSubTab(id);
  };

  const groups: { title: string; items: ToolTile[] }[] = [
    {
      title: isEn ? "Optimize & Speed Up" : "Tối ưu & Tăng tốc",
      items: [
        {
          id: "net_boost",
          icon: <Zap className="h-4 w-4" />,
          active: true,
          title: isEn
            ? "Game Net-Boost & Ping X-Ray"
            : "Ổn định Ping Game & X-Quang Mạng",
          subtitle: isEn
            ? "Valorant, LoL & CS2 live RTT/Jitter, Wi-Fi Anti-Spike & DSCP 46"
            : "Đo Ping/Jitter Valorant, LoL, CS2 · Wi-Fi Anti-Spike & DSCP 46",
          badge: "v4.3",
        },
        {
          id: "games",
          icon: <Gamepad2 className="h-4 w-4" />,
          title: isEn ? "Move Games Safely" : "Chuyển Game sang ổ khác",
          subtitle: isEn
            ? "Riot, Steam, Epic & HoYoverse — Anti-Cheat safe"
            : "Riot, Steam, Epic & HoYoverse — giữ nguyên Vanguard",
          badge: gamesCount > 0 ? `${gamesCount}` : undefined,
        },
        {
          id: "boost",
          icon: <Zap className="h-4 w-4" />,
          active: Boolean(activeBoost),
          title: isEn ? "Focus & Game Boost" : "Tập trung & Chơi Game",
          subtitle: isEn
            ? "Win 11 EcoQoS throttling & auto shutdown timer"
            : "Hạ tải app nền EcoQoS không đóng mất việc & hẹn giờ tắt",
          badge: activeBoost ? (isEn ? "ON" : "Đang bật") : undefined,
        },
        {
          id: "startup",
          icon: <Power className="h-4 w-4" />,
          title: isEn ? "Windows Startup" : "Khởi động Windows",
          subtitle: isEn
            ? "Toggle startup apps via StartupApproved with undo"
            : "Bật/tắt app khởi động chuẩn Task Manager, hoàn tác 1 chạm",
          badge:
            startupEnabledCount > 0 ? `${startupEnabledCount}` : undefined,
        },
        {
          id: "optimize",
          icon: <Archive className="h-4 w-4" />,
          title: isEn
            ? "Compress & App Leftovers"
            : "Nén tại chỗ & Dọn tàn dư",
          subtitle: isEn
            ? "NTFS WOF compression on C: and orphan app cleanup"
            : "Nén thư mục nặng không đổi đường dẫn & dọn rác app đã gỡ",
          badge: leftoverCount > 0 ? `${leftoverCount}` : undefined,
        },
      ],
    },
    {
      title: isEn ? "Cleanup & Browsers" : "Dọn dẹp & Trình duyệt",
      items: [
        {
          id: "ai_cleaner",
          icon: <Bot className="h-4 w-4" />,
          active: true,
          title: isEn
            ? "AI Vibe-Coding & Project Cleaner"
            : "Dọn Rác AI Coding & Dự án Code",
          subtitle: isEn
            ? "Antigravity, Cursor, Claude, Playwright & builds with Red-Block Guard"
            : "Antigravity, Cursor, Claude, Playwright & target/node_modules (khóa cứng .env)",
          badge: "v4.2",
        },
        {
          id: "space_diagnosis",
          icon: <HardDrive className="h-4 w-4" />,
          active: lowSpaceCount > 0,
          title: isEn
            ? "Multi-Drive, Dev Cache & Bin"
            : "Chẩn đoán ổ, Rác Dev & Thùng rác",
          subtitle: isEn
            ? "Find why C:/D: is full, purge target/node_modules"
            : "Tìm nguyên nhân đầy ổ, dọn target/node_modules & Thùng rác",
          badge: lowSpaceCount > 0 ? `${lowSpaceCount}` : undefined,
        },
        {
          id: "browsers",
          icon: <Globe className="h-4 w-4" />,
          title: isEn ? "Browser & SQLite Cleaner" : "Dọn Trình duyệt & SQLite",
          subtitle: isEn
            ? "Vivaldi, Chrome, Edge, Firefox cache & VACUUM"
            : "Dọn cache & tối ưu SQLite Vivaldi/Chrome/Edge/Firefox",
        },
        {
          id: "photos",
          icon: <Images className="h-4 w-4" />,
          title: isEn ? "Similar & Blurry Photos" : "Lọc Ảnh trùng & Ảnh mờ",
          subtitle: isEn
            ? "Perceptual photo grouping — auto-keeps sharpest"
            : "Gom ảnh giống nhau & ảnh mờ — tự động giữ tấm nét nhất",
          badge: photoGroups > 0 ? `${photoGroups}` : undefined,
        },
        {
          id: "xray",
          icon: <ScanSearch className="h-4 w-4" />,
          title: isEn ? "Disk X-Ray & Hidden Files" : "Quét X-Ray & File ẩn",
          subtitle: isEn
            ? "Large videos, installers, hidden files & NTFS ADS"
            : "Phân loại tệp nặng, file ẩn (+H) và luồng ẩn NTFS ADS",
        },
        {
          id: "dedup",
          icon: <CopyCheck className="h-4 w-4" />,
          title: isEn ? "Exact Duplicate Files" : "Gộp tệp trùng giống hệt",
          subtitle: isEn
            ? "BLAKE3 deduplication via zero-risk NTFS hardlinks"
            : "Gộp tệp trùng 100% nội dung bằng NTFS Hardlink an toàn",
        },
      ],
    },
    {
      title: isEn ? "Unlock, Uninstall & Repair" : "Mở khóa, Gỡ App & Sửa lỗi",
      items: [
        {
          id: "unlocker",
          icon: <LockOpen className="h-4 w-4" />,
          title: isEn ? "File Unlocker" : "Mở khóa tệp đang bị giữ",
          subtitle: isEn
            ? "Inspect locking apps, restart Explorer or recycle"
            : "Tìm tiến trình khóa tệp không cho xóa, khởi động lại Explorer",
        },
        {
          id: "uninstaller",
          icon: <Package className="h-4 w-4" />,
          title: isEn
            ? "Clean Uninstaller & Updates"
            : "Gỡ sạch App & Cập nhật winget",
          subtitle: isEn
            ? "Uninstall with leftover preview, Install Monitor & winget"
            : "Gỡ app kèm quét tàn dư, giám sát cài đặt & cập nhật chính hãng",
        },
        {
          id: "system_repair",
          icon: <Wrench className="h-4 w-4" />,
          title: isEn
            ? "Context Menu & Safe Repair"
            : "Menu chuột phải & Sửa lỗi nhẹ",
          subtitle: isEn
            ? "LegacyDisable menus, broken shortcuts with .reg undo"
            : "Tắt menu chuột phải an toàn, sửa lối tắt hỏng có sao lưu .reg",
        },
      ],
    },
    {
      title: isEn ? "Security, Network & System" : "Bảo mật, Mạng & Hệ thống",
      items: [
        {
          id: "antiads",
          icon: <ShieldCheck className="h-4 w-4" />,
          active: antiadsStatus?.master === "ON",
          title: isEn ? "Anti-Ads 4-Layer Shield" : "Chặn quảng cáo 4 lớp",
          subtitle: isEn
            ? "Rust Core + Local DNS + MV3 Extension for Web & YouTube"
            : "Lõi Rust + DNS cục bộ + Extension MV3 chặn quảng cáo Web & YouTube",
          badge:
            antiadsStatus?.master === "ON"
              ? antiadsStatus.layer_c === "ON" && antiadsStatus.layer_d === "ON"
                ? isEn
                  ? "4 Layers"
                  : "4 lớp"
                : isEn
                  ? "A+B"
                  : "Lớp A+B"
              : antiadsStatus?.master === "DEGRADED" ||
                  antiadsStatus?.master === "BLOCKED_UAC" ||
                  antiadsStatus?.master === "OVERRIDDEN"
                ? isEn
                  ? "Degraded"
                  : "Giới hạn"
                : undefined,
        },
        {
          id: "privacy_shield",
          icon: <EyeOff className="h-4 w-4" />,
          title: isEn
            ? "Win 11 Privacy Shield & Debloater"
            : "Tắt QC Windows 11 & Gỡ App Rác",
          subtitle: isEn
            ? "Disable Start/Bing ads & curated bloatware with .reg undo"
            : "Tắt quảng cáo Start Menu, Bing Search & gỡ app thừa (có hoàn tác .reg)",
          badge: isEn ? "New" : "Mới",
        },
        {
          id: "safe_vault",
          icon: <Lock className="h-4 w-4" />,
          active: vaultProtectedCount > 0,
          title: isEn ? "Safe Vault & Folder Lock" : "Két bảo vệ & Mã hóa dữ liệu",
          subtitle: isEn
            ? "NTFS DACL Quick Lock & ChaCha20-Poly1305 Vault"
            : "Khóa nhanh thư mục NTFS & mã hóa ChaCha20-Poly1305",
          badge: vaultProtectedCount > 0 ? `${vaultProtectedCount}` : undefined,
        },
        {
          id: "network_health",
          icon: <Activity className="h-4 w-4" />,
          title: isEn
            ? "DNS Guard, Monitor & Shredder"
            : "Mạng DNS, Hệ thống & Hủy tệp",
          subtitle: isEn
            ? "Live DoH latency, 0% idle monitor, TRIM SSD & shredder"
            : "Đo độ trễ DNS/DoH, giám sát CPU/RAM, TRIM SSD & hủy tệp",
        },
      ],
    },
    {
      title: isEn ? "Relocate & Explore" : "Di chuyển & Khám phá",
      items: [
        {
          id: "presets",
          icon: <Sparkles className="h-4 w-4" />,
          title: isEn ? "Heavy App Presets" : "Gợi ý ứng dụng nặng",
          subtitle: isEn
            ? "One-tap shift for AI models, CapCut, Zalo, Android SDK"
            : "Chuyển nhanh mô hình AI, CapCut, Zalo, Android SDK & Downloads",
        },
        {
          id: "manual",
          icon: <FolderInput className="h-4 w-4" />,
          active: draftCount > 0,
          title: isEn ? "Move Custom Folders" : "Di chuyển thư mục tùy chọn",
          subtitle: isEn
            ? "Drag & drop any folder with BLAKE3 verification"
            : "Kéo thả thư mục bất kỳ chuyển sang ổ khác, kiểm định BLAKE3",
          badge: draftCount > 0 ? `${draftCount}` : undefined,
        },
        {
          id: "scanner",
          icon: <Radar className="h-4 w-4" />,
          title: isEn ? "Drive Map & Safe Cache" : "Bản đồ ổ đĩa & Bộ đệm",
          subtitle: isEn
            ? "Treemap visualizer, growth timeline & safe caches"
            : "Bản đồ dung lượng trực quan, lịch sử tăng dung lượng & cache",
        },
      ],
    },
  ];

  return (
    <AnimatePresence mode="wait" initial={false}>
      {toolsMenuOpen ? (
        <motion.div
          key="tools-master"
          initial={reducedMotion ? false : { opacity: 0, x: -16 }}
          animate={{ opacity: 1, x: 0 }}
          exit={reducedMotion ? undefined : { opacity: 0, x: -12 }}
          transition={reducedMotion ? { duration: 0 } : SPRING_FLUID}
          className="space-y-6"
        >
          <PageMascotHero
            variant="welcome"
            eyebrow={
              isEn
                ? "ShiftBot Toolkit · 20 Offline Rust Utilities"
                : "Bộ công cụ ShiftBot · 20 tiện ích thuần Rust"
            }
            title={isEn ? "DriveShift Toolkit" : "Trung tâm Công cụ"}
            subtitle={
              isEn
                ? "Pick any tool below — every operation runs 100% offline in Rust under standard user permissions with safe undo."
                : "Chọn công cụ bạn cần — mọi tác vụ chạy 100% ngoại tuyến bằng lõi Rust, không cần quyền Admin và luôn ưu tiên an toàn dữ liệu."
            }
          />

          {groups.map((g) => (
            <ToolGridGroup
              key={g.title}
              title={g.title}
              items={g.items}
              onSelect={openTool}
            />
          ))}
        </motion.div>
      ) : (
        <motion.div
          key={`tool-detail-${subTab}`}
          initial={reducedMotion ? false : { opacity: 0, x: 24 }}
          animate={{ opacity: 1, x: 0 }}
          exit={reducedMotion ? undefined : { opacity: 0, x: 18 }}
          transition={reducedMotion ? { duration: 0 } : SPRING_FLUID}
          className="space-y-5"
        >
          <IosBackHeader
            backLabel={isEn ? "Tools" : "Công cụ"}
            onBack={() => setToolsMenuOpen(true)}
          />

          <SectionErrorBoundary
            sectionName={subTab}
            onBack={() => setToolsMenuOpen(true)}
          >
            {subTab === "boost" && <BoostPage />}
            {subTab === "system_repair" && <SystemRepairPage />}
            {subTab === "uninstaller" && <UninstallerPage />}
            {subTab === "safe_vault" && <SafeVaultPage />}
            {subTab === "privacy_shield" && <PrivacyShieldPage />}
            {subTab === "network_health" && <NetworkHealthPage />}
            {subTab === "space_diagnosis" && <SpaceDiagnosisPage />}
            {subTab === "ai_cleaner" && <AiCleanerPage />}
            {subTab === "net_boost" && <GameNetBoostPage />}
            {subTab === "browsers" && <BrowserCleanerPage />}
            {subTab === "startup" && <StartupPage />}
            {subTab === "unlocker" && <UnlockerPage />}
            {subTab === "games" && <GameRelocatorPage />}
            {subTab === "photos" && <PhotoDedupPage />}
            {subTab === "optimize" && <OptimizePage />}
            {subTab === "xray" && <XrayPage />}
            {subTab === "presets" && <PresetsPage />}
            {subTab === "manual" && <MovePage isDragOver={isDragOver} />}
            {subTab === "scanner" && <ScannerPage />}
            {subTab === "dedup" && <DedupPage />}
          </SectionErrorBoundary>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
