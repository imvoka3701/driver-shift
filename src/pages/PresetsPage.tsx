import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Code2,
  Cpu,
  ExternalLink,
  Film,
  FolderOpen,
  Gamepad2,
  Loader2,
  MessageSquare,
  Plus,
  RefreshCw,
  Server,
  Smartphone,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import { cn, formatBytes, modeLabel } from "../lib/format";
import {
  presetCategoryLabel,
  presetSafetyLabel,
  useLanguage,
  useT,
} from "../lib/i18n";
import { api } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { DetectedPreset, PresetCategory } from "../types";

const ALL_CATEGORIES: ("ALL" | PresetCategory)[] = [
  "ALL",
  "AI_MODELS",
  "GAMES",
  "WSL_DOCKER",
  "MOBILE_BACKUP",
  "CREATIVE",
  "DEVELOPER",
  "MESSAGING",
  "KNOWN_FOLDER",
];

function CategoryIcon({ category }: { category: PresetCategory }) {
  const cls = "h-4 w-4 text-[var(--text-secondary)]";
  switch (category) {
    case "AI_MODELS":
      return <Cpu className={cls} />;
    case "GAMES":
      return <Gamepad2 className={cls} />;
    case "WSL_DOCKER":
      return <Server className={cls} />;
    case "MOBILE_BACKUP":
      return <Smartphone className={cls} />;
    case "CREATIVE":
      return <Film className={cls} />;
    case "DEVELOPER":
      return <Code2 className={cls} />;
    case "MESSAGING":
      return <MessageSquare className={cls} />;
    case "KNOWN_FOLDER":
      return <FolderOpen className={cls} />;
  }
}

export function PresetsPage() {
  const lang = useLanguage();
  const t = useT().presets;

  const presets = useAppStore((s) => s.presets);
  const presetsLoading = useAppStore((s) => s.presetsLoading);
  const presetsLoadedOnce = useAppStore((s) => s.presetsLoadedOnce);
  const loadPresets = useAppStore((s) => s.loadPresets);
  const addDroppedPaths = useAppStore((s) => s.addDroppedPaths);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);
  const presetCategoryFilter = useAppStore((s) => s.presetCategoryFilter);
  const setPresetCategoryFilter = useAppStore((s) => s.setPresetCategoryFilter);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const drives = useAppStore((s) => s.drives);

  const category = presetCategoryFilter;
  const setCategory = setPresetCategoryFilter;
  const [minSizeMb, setMinSizeMb] = useState<number>(20);
  const [onlySystemDrive, setOnlySystemDrive] = useState<boolean>(true);

  const systemDriveLetter = useMemo(() => {
    const sys = drives.find((d) => d.isSystemDrive);
    return sys ? `${sys.letter.toUpperCase()}:` : "C:";
  }, [drives]);

  const targetDriveLetter = useMemo(() => {
    const ch = targetRoot.trim().charAt(0);
    return ch ? `${ch.toUpperCase()}:` : "D:";
  }, [targetRoot]);

  useEffect(() => {
    if (!presetsLoadedOnce && !presetsLoading) {
      void loadPresets(minSizeMb);
    }
  }, [presetsLoadedOnce, presetsLoading, loadPresets, minSizeMb]);

  const driveScoped = useMemo(() => {
    if (!onlySystemDrive) return presets;
    return presets.filter(
      (p) => p.driveLetter.toUpperCase() === systemDriveLetter
    );
  }, [presets, onlySystemDrive, systemDriveLetter]);

  const filtered = useMemo(() => {
    if (category === "ALL") return driveScoped;
    return driveScoped.filter((p) => p.category === category);
  }, [driveScoped, category]);

  const isOnTargetDrive = (p: DetectedPreset) =>
    !p.alreadyRelocated &&
    p.driveLetter.toUpperCase() === targetDriveLetter;

  const actionable = useMemo(
    () =>
      driveScoped.filter(
        (p) =>
          !p.alreadyRelocated &&
          p.driveLetter.toUpperCase() !== targetDriveLetter
      ),
    [driveScoped, targetDriveLetter]
  );
  const recommendedActionable = useMemo(
    () => actionable.filter((p) => p.safety === "RECOMMENDED"),
    [actionable]
  );
  const totalReclaimable = useMemo(
    () => actionable.reduce((sum, p) => sum + p.sizeBytes, 0),
    [actionable]
  );
  const alreadyRelocatedCount = useMemo(
    () => driveScoped.filter((p) => p.alreadyRelocated).length,
    [driveScoped]
  );

  const handleQueueSingle = async (item: DetectedPreset) => {
    setActiveTab("cockpit");
    setCockpitSubTab("manual");
    await addDroppedPaths([item.path]);
  };

  const handleQueueRecommended = async () => {
    if (recommendedActionable.length === 0) return;
    setActiveTab("cockpit");
    setCockpitSubTab("manual");
    await addDroppedPaths(recommendedActionable.map((p) => p.path));
  };

  return (
    <div className="space-y-6">
      <PageMascotHero
        variant="mover"
        state={presetsLoading ? "scanning" : "idle"}
        eyebrow={
          lang === "en"
            ? `${formatBytes(totalReclaimable)} Reclaimable · ${actionable.length} Apps · ${alreadyRelocatedCount} Protected`
            : `Có thể giải phóng ${formatBytes(totalReclaimable)} · ${actionable.length} mục · ${alreadyRelocatedCount} đã chuyển`
        }
        title={t.title}
        subtitle={t.subtitle}
        actions={
          <>
            {recommendedActionable.length > 0 && (
              <button
                type="button"
                onClick={() => void handleQueueRecommended()}
                className="btn-ios-primary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
              >
                <Plus className="h-3.5 w-3.5" />
                <span>
                  {t.addRecommended} ({recommendedActionable.length})
                </span>
              </button>
            )}
            <button
              type="button"
              disabled={presetsLoading}
              onClick={() => void loadPresets(minSizeMb)}
              className="btn-ios-secondary inline-flex items-center gap-1.5 px-3.5 py-2 text-[13px]"
            >
              <RefreshCw className={cn("h-3.5 w-3.5", presetsLoading && "animate-spin")} />
              <span>{presetsLoading ? t.scanning : t.rescan}</span>
            </button>
          </>
        }
        bottomBar={
          <div className="flex flex-wrap items-center justify-between gap-2.5">
            <div className="inline-flex items-center rounded-xl bg-[var(--fill-tertiary)] p-0.5 text-[11.5px] font-semibold">
              <button
                type="button"
                onClick={() => setOnlySystemDrive(true)}
                className={cn(
                  "rounded-lg px-3 py-1.5 transition",
                  onlySystemDrive
                    ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {lang === "en"
                  ? `System Drive (${systemDriveLetter})`
                  : `Chỉ ổ hệ thống (${systemDriveLetter})`}
              </button>
              <button
                type="button"
                onClick={() => setOnlySystemDrive(false)}
                className={cn(
                  "rounded-lg px-3 py-1.5 transition",
                  !onlySystemDrive
                    ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {lang === "en"
                  ? `All Drives (${presets.length})`
                  : `Tất cả ổ (${presets.length})`}
              </button>
            </div>

            <select
              value={minSizeMb}
              onChange={(e) => {
                const v = Number(e.target.value);
                setMinSizeMb(v);
                void loadPresets(v);
              }}
              className="rounded-xl bg-[var(--fill-tertiary)] px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] focus:outline-none"
            >
              <option value={1}>{t.minSize}: 1 MB</option>
              <option value={20}>{t.minSize}: 20 MB</option>
              <option value={100}>{t.minSize}: 100 MB</option>
              <option value={500}>{t.minSize}: 500 MB</option>
            </select>
          </div>
        }
      />

      {/* Category Filter Chips */}
      <div className="flex flex-wrap items-center gap-1.5">
        {ALL_CATEGORIES.map((cat) => {
          const count =
            cat === "ALL"
              ? driveScoped.length
              : driveScoped.filter((p) => p.category === cat).length;
          if (cat !== "ALL" && count === 0) return null;
          const active = category === cat;
          return (
            <button
              key={cat}
              type="button"
              onClick={() => setCategory(cat)}
              className={cn(
                "inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold transition",
                active
                  ? "bg-[var(--accent)] text-white shadow-xs"
                  : "surface-card text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              )}
            >
              <span>
                {cat === "ALL"
                  ? lang === "en"
                    ? "All"
                    : "Tất cả"
                  : presetCategoryLabel(cat, lang)}
              </span>
              <span
                className={cn(
                  "text-[10.5px] tabular-nums",
                  active ? "text-white/85" : "text-[var(--text-muted)]"
                )}
              >
                {count}
              </span>
            </button>
          );
        })}
      </div>

      {/* Loading / Empty / List */}
      {presetsLoading ? (
        <div className="surface-card flex flex-col items-center justify-center rounded-2xl py-16 text-center space-y-3">
          <Loader2 className="h-7 w-7 animate-spin text-[var(--accent)]" />
          <p className="text-xs font-semibold text-[var(--text-secondary)]">
            {t.scanning}
          </p>
        </div>
      ) : filtered.length === 0 ? (
        <MascotEmptyState
          variant="mover"
          title={t.emptyTitle}
          description={t.emptyHint}
          action={
            <button
              type="button"
              onClick={() => void loadPresets(1)}
              className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              <span>{lang === "en" ? "Scan from 1 MB" : "Quét từ 1 MB"}</span>
            </button>
          }
        />
      ) : (
        <div className="grid grid-cols-1 gap-3">
          {filtered.map((item) => {
            const desc = lang === "en" ? item.descriptionEn : item.descriptionVi;
            const adv = lang === "en" ? item.advisoryEn : item.advisoryVi;
            return (
              <div
                key={item.id}
                className={cn(
                  "surface-card rounded-2xl p-4 transition",
                  item.alreadyRelocated && "opacity-75"
                )}
              >
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex min-w-0 flex-1 items-start gap-3">
                    <div className="mt-1 shrink-0 text-[var(--text-secondary)]">
                      <CategoryIcon category={item.category} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                        <h3 className="text-[14px] font-semibold text-[var(--text-primary)]">
                          {item.name}
                        </h3>
                        <span
                          className={cn(
                            "text-[11px] font-semibold",
                            item.safety === "RECOMMENDED" && "text-[var(--ok)]",
                            item.safety === "SAFE" && "text-[var(--accent)]",
                            item.safety === "CAUTION" && "text-[var(--warn)]"
                          )}
                        >
                          ● {presetSafetyLabel(item.safety, lang)}
                        </span>
                      </div>
                      <p className="mt-0.5 text-[11.5px] text-[var(--text-muted)]">
                        {presetCategoryLabel(item.category, lang)} ·{" "}
                        {modeLabel(item.recommendedMode, lang)}
                      </p>
                      <p className="mt-1 text-[12.5px] text-[var(--text-secondary)]">
                        {desc}
                      </p>
                      <p className="mt-1 truncate font-mono text-[11px] text-[var(--text-muted)]">
                        {item.path}
                      </p>
                      {item.alreadyRelocated && item.junctionTarget && (
                        <p className="mt-0.5 truncate font-mono text-[11px] text-[var(--ok)]">
                          → {item.junctionTarget}
                        </p>
                      )}
                      {adv && !item.alreadyRelocated && !isOnTargetDrive(item) && (
                        <p className="mt-1.5 inline-flex items-center gap-1.5 rounded-lg bg-[var(--warn-soft)] px-2.5 py-1 text-[11px] font-medium text-[var(--warn)]">
                          <AlertTriangle className="h-3 w-3 shrink-0" />
                          <span>{adv}</span>
                        </p>
                      )}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-2.5">
                    <div className="text-right tabular-nums">
                      {item.alreadyRelocated ? (
                        <div className="flex flex-col items-end gap-0.5">
                          <span className="inline-flex items-center gap-1 text-[11.5px] font-semibold text-[var(--ok)]">
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            {t.relocated}
                          </span>
                          {item.sizeBytes > 0 && (
                            <span className="text-[10.5px] text-[var(--text-muted)]">
                              {formatBytes(item.sizeBytes)}
                            </span>
                          )}
                        </div>
                      ) : (
                        <>
                          <p className="text-[14px] font-bold text-[var(--text-primary)]">
                            {formatBytes(item.sizeBytes)}
                          </p>
                          <p className="text-[10.5px] text-[var(--text-muted)]">
                            {item.fileCount.toLocaleString()} {lang === "en" ? "files" : "tệp"} ·{" "}
                            {item.driveLetter}
                          </p>
                        </>
                      )}
                    </div>

                    <button
                      type="button"
                      onClick={() => void api.openPathInExplorer(item.path)}
                      className="btn-ios-secondary p-2 text-[var(--text-secondary)]"
                      title={lang === "en" ? "Open in Explorer" : "Mở trong Explorer"}
                    >
                      <ExternalLink className="h-3.5 w-3.5" />
                    </button>

                    {!item.alreadyRelocated && isOnTargetDrive(item) && (
                      <span className="text-[11.5px] font-medium text-[var(--text-muted)] px-2">
                        {lang === "en"
                          ? `On ${item.driveLetter}`
                          : `Đang ở ${item.driveLetter}`}
                      </span>
                    )}

                    {!item.alreadyRelocated && !isOnTargetDrive(item) && (
                      <button
                        type="button"
                        onClick={() => void handleQueueSingle(item)}
                        className="btn-ios-primary inline-flex items-center gap-1.5 px-3.5 py-2 text-[12px]"
                      >
                        <Plus className="h-3.5 w-3.5" />
                        <span>{t.addToQueue}</span>
                      </button>
                    )}
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
