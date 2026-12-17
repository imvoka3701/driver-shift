import {
  Archive,
  CopyCheck,
  FolderInput,
  Gamepad2,
  Images,
  Radar,
  ScanSearch,
  Sparkles,
} from "lucide-react";
import {
  IosAppIcon,
  IosBackHeader,
  IosListRow,
  IosSection,
} from "../components/ios/IosPrimitives";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";
import type { CockpitSubTab } from "../types";
import { DedupPage } from "./DedupPage";
import { GameRelocatorPage } from "./GameRelocatorPage";
import { MovePage } from "./MovePage";
import { OptimizePage } from "./OptimizePage";
import { PhotoDedupPage } from "./PhotoDedupPage";
import { PresetsPage } from "./PresetsPage";
import { ScannerPage } from "./ScannerPage";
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
  const lang = useLanguage();
  const isEn = lang === "en";

  const openTool = (id: CockpitSubTab) => {
    setSubTab(id);
  };

  // Master Menu View (Apple iOS Settings-style Grouped List — ZERO cluttered 8-tab bar!)
  if (toolsMenuOpen) {
    return (
      <div className="space-y-6">
        <div>
          <h1 className="text-[28px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn ? "Tools" : "Công cụ"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Pick a task — every operation runs offline and can be undone safely."
              : "Chọn việc bạn cần làm — mọi thao tác đều ngoại tuyến và an toàn."}
          </p>
        </div>

        <IosSection title={isEn ? "Smart Optimizers" : "Tối ưu chuyên sâu"}>
          <IosListRow
            icon={
              <IosAppIcon color="indigo">
                <Gamepad2 className="h-4 w-4" />
              </IosAppIcon>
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
              <IosAppIcon color="pink">
                <Images className="h-4 w-4" />
              </IosAppIcon>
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
              <IosAppIcon color="teal">
                <Archive className="h-4 w-4" />
              </IosAppIcon>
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

        <IosSection title={isEn ? "Explore & Relocate" : "Khám phá & Di chuyển"}>
          <IosListRow
            icon={
              <IosAppIcon color="orange">
                <ScanSearch className="h-4 w-4" />
              </IosAppIcon>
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
              <IosAppIcon color="blue">
                <Sparkles className="h-4 w-4" />
              </IosAppIcon>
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
              <IosAppIcon color="green">
                <FolderInput className="h-4 w-4" />
              </IosAppIcon>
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
              <IosAppIcon color="gray">
                <Radar className="h-4 w-4" />
              </IosAppIcon>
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
          <IosListRow
            icon={
              <IosAppIcon color="gray">
                <CopyCheck className="h-4 w-4" />
              </IosAppIcon>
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
      </div>
    );
  }

  // Push Detail View with clean iOS Back Navigation Header
  return (
    <div className="space-y-5">
      <IosBackHeader
        backLabel={isEn ? "Tools" : "Công cụ"}
        onBack={() => setToolsMenuOpen(true)}
      />

      {subTab === "games" && <GameRelocatorPage />}
      {subTab === "photos" && <PhotoDedupPage />}
      {subTab === "optimize" && <OptimizePage />}
      {subTab === "xray" && <XrayPage />}
      {subTab === "presets" && <PresetsPage />}
      {subTab === "manual" && <MovePage isDragOver={isDragOver} />}
      {subTab === "scanner" && <ScannerPage />}
      {subTab === "dedup" && <DedupPage />}
    </div>
  );
}
