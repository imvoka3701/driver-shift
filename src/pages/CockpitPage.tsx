import {
  Archive,
  ArrowRightLeft,
  CopyCheck,
  Gamepad2,
  Images,
  Radar,
  ScanSearch,
  Sparkles,
} from "lucide-react";
import { cn } from "../lib/format";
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
  const setSubTab = useAppStore((s) => s.setCockpitSubTab);
  const draftCount = useAppStore((s) => s.draftQueue.length);
  const dedupCount = useAppStore((s) => s.dedupReport?.groups.length ?? 0);
  const photoGroups = useAppStore((s) => s.photoReport?.groups.length ?? 0);
  const gamesCount = useAppStore((s) => s.gameReport?.games.length ?? 0);
  const leftoverCount = useAppStore(
    (s) => s.leftoverReport?.candidates.length ?? 0
  );
  const xrayHidden = useAppStore(
    (s) =>
      (s.xrayReport?.hiddenFileCount ?? 0) + (s.xrayReport?.adsStreamCount ?? 0)
  );
  const lang = useLanguage();
  const isEn = lang === "en";

  const tabs: {
    id: CockpitSubTab;
    label: string;
    icon: typeof ArrowRightLeft;
    badge?: number;
  }[] = [
    {
      id: "manual",
      label: isEn ? "Drag & Drop Queue" : "Di chuyển thủ công",
      icon: ArrowRightLeft,
      badge: draftCount,
    },
    {
      id: "presets",
      label: isEn ? "Smart Presets" : "Gợi ý hệ sinh thái",
      icon: Sparkles,
    },
    {
      id: "games",
      label: isEn ? "Game Relocator" : "Chuyển Game",
      icon: Gamepad2,
      badge: gamesCount > 0 ? gamesCount : undefined,
    },
    {
      id: "xray",
      label: isEn ? "File X-Ray & Hidden" : "X-Ray Tệp & File Ẩn",
      icon: ScanSearch,
      badge: xrayHidden > 0 ? xrayHidden : undefined,
    },
    {
      id: "photos",
      label: isEn ? "Similar Photos" : "Lọc Ảnh Trùng",
      icon: Images,
      badge: photoGroups > 0 ? photoGroups : undefined,
    },
    {
      id: "optimize",
      label: isEn ? "Leftovers & LZX" : "Tàn dư & Nén LZX",
      icon: Archive,
      badge: leftoverCount > 0 ? leftoverCount : undefined,
    },
    {
      id: "scanner",
      label: isEn ? "Treemap, Growth & Cache" : "Quét ổ, Biến động & Cache",
      icon: Radar,
    },
    {
      id: "dedup",
      label: isEn ? "BLAKE3 Duplicates" : "Tệp trùng BLAKE3",
      icon: CopyCheck,
      badge: dedupCount,
    },
  ];

  return (
    <div className="space-y-5">
      {/* Crisp Segmented Workbench Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex flex-wrap items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] p-1">
          {tabs.map((tab) => {
            const Icon = tab.icon;
            const active = subTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setSubTab(tab.id)}
                className={cn(
                  "inline-flex items-center gap-2 rounded-md px-3 py-1.5 text-[12.5px] font-semibold transition",
                  active
                    ? "bg-[var(--accent)] text-white"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                )}
              >
                <Icon className="h-3.5 w-3.5" />
                <span>{tab.label}</span>
                {typeof tab.badge === "number" && tab.badge > 0 && (
                  <span
                    className={cn(
                      "rounded px-1.5 py-0.5 font-mono text-[10px] font-bold tabular-nums",
                      active
                        ? "bg-black/20 text-white"
                        : "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                    )}
                  >
                    {tab.badge}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </div>

      {subTab === "manual" && <MovePage isDragOver={isDragOver} />}
      {subTab === "presets" && <PresetsPage />}
      {subTab === "games" && <GameRelocatorPage />}
      {subTab === "xray" && <XrayPage />}
      {subTab === "photos" && <PhotoDedupPage />}
      {subTab === "optimize" && <OptimizePage />}
      {subTab === "scanner" && <ScannerPage />}
      {subTab === "dedup" && <DedupPage />}
    </div>
  );
}
