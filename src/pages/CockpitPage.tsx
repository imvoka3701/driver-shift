import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import {
  Archive,
  CopyCheck,
  FolderInput,
  Gamepad2,
  Globe,
  HardDrive,
  Images,
  LockOpen,
  Package,
  Power,
  Radar,
  ScanSearch,
  Sparkles,
  Wrench,
  Zap,
} from "lucide-react";
import { SectionErrorBoundary } from "../components/SectionErrorBoundary";
import {
  IosBackHeader,
  IosGlassIcon,
  IosListRow,
  IosSection,
} from "../components/ios/IosPrimitives";
import { useLanguage } from "../lib/i18n";
import { SPRING_FLUID } from "../lib/motionPresets";
import { useAppStore } from "../stores/useAppStore";
import type { CockpitSubTab } from "../types";
import { BoostPage } from "./BoostPage";
import { BrowserCleanerPage } from "./BrowserCleanerPage";
import { DedupPage } from "./DedupPage";
import { GameRelocatorPage } from "./GameRelocatorPage";
import { MovePage } from "./MovePage";
import { OptimizePage } from "./OptimizePage";
import { PhotoDedupPage } from "./PhotoDedupPage";
import { PresetsPage } from "./PresetsPage";
import { ScannerPage } from "./ScannerPage";
import { SpaceDiagnosisPage } from "./SpaceDiagnosisPage";
import { StartupPage } from "./StartupPage";
import { SystemRepairPage } from "./SystemRepairPage";
import { UninstallerPage } from "./UninstallerPage";
import { UnlockerPage } from "./UnlockerPage";
import { XrayPage } from "./XrayPage";

export function CockpitPage({ isDragOver }: { isDragOver: boolean }) {
  const subTab = useAppStore((s) => s.cockpitSubTab);
  const toolsMenuOpen = useAppStore((s) => s.toolsMenuOpen);
  const setSubTab = useAppStore((s) => s.setCockpitSubTab);
  const setToolsMenuOpen = useAppStore((s) => s.setToolsMenuOpen);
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
  const lang = useLanguage();
  const isEn = lang === "en";
  const reducedMotion = useReducedMotion();

  const openTool = (id: CockpitSubTab) => {
    setSubTab(id);
  };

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
          <div>
            <h1 className="text-[28px] font-bold tracking-tight text-[var(--text-primary)]">
              {isEn ? "Tools" : "Công cụ"}
            </h1>
            <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
              {isEn
                ? "Pick a task — every operation runs 100% offline in Rust and can be undone safely."
                : "Chọn việc bạn cần làm — mọi công cụ chạy 100% ngoại tuyến bằng lõi Rust và an toàn."}
            </p>
          </div>

          {/* Group 1: Optimize & Speed Up */}
          <IosSection title={isEn ? "Optimize & Speed Up" : "Tối ưu & Tăng tốc"}>
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Gamepad2 className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={isEn ? "Move Games Safely" : "Chuyển Game sang ổ khác"}
              subtitle={
                isEn
                  ? "Riot (VALORANT, LoL), Steam, Epic & HoYoverse with Anti-Cheat protection"
                  : "Riot (VALORANT, Liên Minh), Steam, Epic & HoYoverse — an toàn Anti-Cheat"
              }
              value={gamesCount > 0 ? `${gamesCount}` : undefined}
              chevron
              onClick={() => openTool("games")}
            />
            <IosListRow
              icon={
                <IosGlassIcon active={Boolean(activeBoost)}>
                  <Zap className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "Focus & Game Boost + Auto Shutdown"
                  : "Chế độ Tập trung & Chơi Game (Boost + Hẹn giờ)"
              }
              subtitle={
                isEn
                  ? "Windows 11 EcoQoS background throttling, crash-safe restore & sleep/shutdown timer"
                  : "Tối ưu EcoQoS không đóng mất app đang mở, tự khôi phục & hẹn giờ tắt/ngủ máy"
              }
              value={activeBoost ? (isEn ? "ON" : "Đang bật") : undefined}
              chevron
              onClick={() => openTool("boost")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Power className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "Windows Startup Manager"
                  : "Quản lý Khởi động Windows"
              }
              subtitle={
                isEn
                  ? "Disable slow startup apps cleanly via Windows StartupApproved with 1-click undo"
                  : "Bật/tắt ứng dụng mở cùng Windows chuẩn Task Manager — hoàn tác 1 chạm"
              }
              value={
                startupEnabledCount > 0 ? `${startupEnabledCount}` : undefined
              }
              chevron
              onClick={() => openTool("startup")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Archive className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "In-Place Compression & App Leftovers"
                  : "Nén gọn tại chỗ & Dọn tàn dư"
              }
              subtitle={
                isEn
                  ? "Shrink heavy folders directly on C: and clean uninstalled app leftovers"
                  : "Nén thư mục nặng ngay trên ổ C: và dọn rác app đã gỡ vào Thùng rác"
              }
              value={leftoverCount > 0 ? `${leftoverCount}` : undefined}
              chevron
              onClick={() => openTool("optimize")}
            />
          </IosSection>

          {/* Group 2: Cleanup & Browsers */}
          <IosSection
            title={isEn ? "Cleanup & Browsers" : "Dọn dẹp & Trình duyệt"}
          >
            <IosListRow
              icon={
                <IosGlassIcon active={lowSpaceCount > 0}>
                  <HardDrive className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "Multi-Drive Diagnosis, Dev Cache & Recycle Bin"
                  : "Chẩn đoán đa ổ, Rác biên dịch & Thùng rác"
              }
              subtitle={
                isEn
                  ? "See why C:/D: is full, fast-purge target\\debug & node_modules, empty Recycle Bin"
                  : "Tìm nguyên nhân đầy ổ C:/D:, dọn siêu tốc target\\debug, node_modules & Thùng rác"
              }
              value={lowSpaceCount > 0 ? `${lowSpaceCount} !` : undefined}
              chevron
              onClick={() => openTool("space_diagnosis")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Globe className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "Browser Cleaner & SQLite Speedup"
                  : "Dọn Trình duyệt & Tối ưu SQLite"
              }
              subtitle={
                isEn
                  ? "Vivaldi, Chrome, Edge, Brave, Firefox cache, VACUUM & extension security audit"
                  : "Dọn cache & tối ưu SQLite Vivaldi/Chrome/Edge/Firefox, kiểm tra tiện ích mở rộng"
              }
              chevron
              onClick={() => openTool("browsers")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Images className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={isEn ? "Similar & Blurry Photos" : "Lọc Ảnh trùng & Ảnh mờ"}
              subtitle={
                isEn
                  ? "Group near-duplicate photos, screenshots & blurry shots; auto-keeps the best"
                  : "Gom ảnh giống nhau, ảnh mờ & chụp màn hình — tự giữ tấm nét nhất"
              }
              value={photoGroups > 0 ? `${photoGroups}` : undefined}
              chevron
              onClick={() => openTool("photos")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <ScanSearch className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn ? "Large Files & Hidden Items" : "Tìm tệp nặng & File ẩn"
              }
              subtitle={
                isEn
                  ? "Inspect videos, installers, hidden files & hidden NTFS data streams"
                  : "Phân loại video, bộ cài, thư mục trống, file ẩn & luồng dữ liệu ẩn"
              }
              chevron
              onClick={() => openTool("xray")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <CopyCheck className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={isEn ? "Exact Duplicate Files" : "Gộp tệp trùng giống hệt"}
              subtitle={
                isEn
                  ? "Merge identical copies on the same NTFS drive without breaking paths"
                  : "Gộp các tệp trùng 100% nội dung mà vẫn giữ nguyên đường dẫn"
              }
              chevron
              onClick={() => openTool("dedup")}
            />
          </IosSection>

          {/* Group 3: Unlock & Repair */}
          <IosSection title={isEn ? "Unlock & System Repair" : "Mở khóa & Sửa lỗi nhẹ"}>
            <IosListRow
              icon={
                <IosGlassIcon>
                  <LockOpen className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "File Unlocker (Locked Files & Folders)"
                  : "Mở khóa tệp đang bị chiếm giữ"
              }
              subtitle={
                isEn
                  ? "Inspect locking processes, safely restart File Explorer, recycle or rename"
                  : "Tìm app giữ tệp không cho xóa/đổi tên, khởi động lại Explorer an toàn"
              }
              chevron
              onClick={() => openTool("unlocker")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Package className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "Clean App Uninstaller, Monitor & Updates"
                  : "Gỡ sạch App, Cài đặt giám sát & Cập nhật winget"
              }
              subtitle={
                isEn
                  ? "Uninstall Classic/Store apps with leftover preview, Install Monitor & winget updates"
                  : "Gỡ ứng dụng kèm dọn tàn dư vào Thùng rác, giám sát cài đặt & cập nhật chính hãng"
              }
              chevron
              onClick={() => openTool("uninstaller")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Wrench className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn
                  ? "Context Menu, Safe Repair & Win Tweaks"
                  : "Menu chuột phải, Sửa lỗi nhẹ & Tùy chỉnh Win"
              }
              subtitle={
                isEn
                  ? "Toggle Explorer context menus via LegacyDisable, fix broken shortcuts with .reg undo"
                  : "Bật/tắt menu chuột phải không xóa khóa gốc, sửa lối tắt hỏng có sao lưu .reg"
              }
              chevron
              onClick={() => openTool("system_repair")}
            />
          </IosSection>

          {/* Group 4: Relocate & Explore */}
          <IosSection title={isEn ? "Relocate & Explore" : "Di chuyển & Khám phá"}>
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Sparkles className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={isEn ? "Heavy App Presets" : "Gợi ý ứng dụng nặng"}
              subtitle={
                isEn
                  ? "One-tap relocation for AI models, CapCut, Zalo, Android SDK & Downloads"
                  : "Chuyển nhanh mô hình AI, CapCut, Zalo, Android SDK & thư mục Downloads"
              }
              chevron
              onClick={() => openTool("presets")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <FolderInput className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={isEn ? "Move Custom Folders" : "Di chuyển thư mục tùy chọn"}
              subtitle={
                isEn
                  ? "Drag & drop any folder to move it cleanly to another drive"
                  : "Kéo thả thư mục bất kỳ để chuyển an toàn sang ổ đĩa khác"
              }
              value={draftCount > 0 ? `${draftCount}` : undefined}
              chevron
              onClick={() => openTool("manual")}
            />
            <IosListRow
              icon={
                <IosGlassIcon>
                  <Radar className="h-4 w-4" />
                </IosGlassIcon>
              }
              title={
                isEn ? "Drive Map, Growth & Safe Cache" : "Bản đồ ổ đĩa & Bộ đệm"
              }
              subtitle={
                isEn
                  ? "See what grew recently and clean temporary GPU/browser caches"
                  : "Xem thư mục vừa phình to và dọn bộ đệm tạm an toàn"
              }
              chevron
              onClick={() => openTool("scanner")}
            />
          </IosSection>
        </motion.div>
      ) : (
        /* Push Detail View with Directional iOS Slide + Isolated SectionErrorBoundary */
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
            {subTab === "space_diagnosis" && <SpaceDiagnosisPage />}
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
