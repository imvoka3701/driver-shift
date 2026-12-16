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
  Sparkles,
} from "lucide-react";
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
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="max-w-2xl">
          <div className="flex items-center gap-2">
            <Sparkles className="h-4.5 w-4.5 text-[var(--accent)]" />
            <h2 className="text-[19px] font-bold tracking-tight text-[var(--text-primary)]">
              {t.title}
            </h2>
          </div>
          <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
            {t.subtitle}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <select
            value={minSizeMb}
            onChange={(e) => {
              const v = Number(e.target.value);
              setMinSizeMb(v);
              void loadPresets(v);
            }}
            className="surface-card rounded-xl px-3 py-2 text-xs font-semibold text-slate-700 dark:text-slate-200 focus:outline-none"
          >
            <option value={1}>{t.minSize}: 1 MB</option>
            <option value={20}>{t.minSize}: 20 MB</option>
            <option value={100}>{t.minSize}: 100 MB</option>
            <option value={500}>{t.minSize}: 500 MB</option>
          </select>

          <button
            type="button"
            disabled={presetsLoading}
            onClick={() => void loadPresets(minSizeMb)}
            className="surface-card inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-slate-800 disabled:opacity-50 transition"
          >
            <RefreshCw className={cn("h-3.5 w-3.5", presetsLoading && "animate-spin")} />
            {presetsLoading ? t.scanning : t.rescan}
          </button>

          {recommendedActionable.length > 0 && (
            <button
              type="button"
              onClick={() => void handleQueueRecommended()}
              className="btn-vermilion inline-flex items-center gap-1.5 rounded-lg px-3.5 py-2 text-[12px]"
            >
              <Plus className="h-3.5 w-3.5" />
              {t.addRecommended} ({recommendedActionable.length})
            </button>
          )}
        </div>
      </div>

      {/* Compact Telemetry Ribbon — ZERO AI-slop KPI card bloat */}
      <div className="surface-card flex flex-wrap items-center gap-6 rounded-xl px-4 py-3 font-mono tabular-nums">
        <div>
          <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
            {t.totalFound}
          </p>
          <p className="text-[18px] font-bold text-[var(--accent)]">
            {formatBytes(totalReclaimable)}
          </p>
        </div>
        <div className="h-7 w-px bg-[var(--border-subtle)]" />
        <div>
          <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
            {t.detectedApps}
          </p>
          <p className="text-[18px] font-bold text-[var(--text-primary)]">
            {actionable.length}
          </p>
        </div>
        <div className="h-7 w-px bg-[var(--border-subtle)]" />
        <div>
          <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
            {t.alreadyProtected}
          </p>
          <p className="text-[18px] font-bold text-[var(--ok)]">
            {alreadyRelocatedCount}
          </p>
        </div>
      </div>

      {/* Drive Scope & Category Filter Pills */}
      <div className="flex flex-wrap items-center justify-between gap-2">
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
                    ? "bg-blue-600 text-white shadow-xs"
                    : "surface-card text-slate-600 hover:text-slate-900 dark:text-slate-300 dark:hover:text-white"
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
                    "rounded-full px-1.5 py-0.2 text-[10px] tabular-nums",
                    active
                      ? "bg-white/20 text-white"
                      : "bg-slate-200/80 text-slate-600 dark:bg-slate-800 dark:text-slate-300"
                  )}
                >
                  {count}
                </span>
              </button>
            );
          })}
        </div>

        <div className="inline-flex items-center rounded-xl border border-slate-200/80 bg-white/70 p-0.5 text-[11px] font-semibold dark:border-slate-700/80 dark:bg-slate-900/60">
          <button
            type="button"
            onClick={() => setOnlySystemDrive(true)}
            className={cn(
              "rounded-lg px-2.5 py-1 transition",
              onlySystemDrive
                ? "bg-blue-600 text-white shadow-xs"
                : "text-slate-600 hover:text-slate-900 dark:text-slate-300 dark:hover:text-white"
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
              "rounded-lg px-2.5 py-1 transition",
              !onlySystemDrive
                ? "bg-blue-600 text-white shadow-xs"
                : "text-slate-600 hover:text-slate-900 dark:text-slate-300 dark:hover:text-white"
            )}
          >
            {lang === "en"
              ? `All Drives (${presets.length})`
              : `Tất cả ổ (${presets.length})`}
          </button>
        </div>
      </div>

      {/* Loading / Empty / List */}
      {presetsLoading ? (
        <div className="surface-card flex flex-col items-center justify-center rounded-2xl py-16 text-center space-y-3">
          <Loader2 className="h-7 w-7 animate-spin text-blue-500" />
          <p className="text-xs font-semibold text-slate-600 dark:text-slate-300">
            {t.scanning}
          </p>
        </div>
      ) : filtered.length === 0 ? (
        <div className="surface-card rounded-2xl p-10 text-center space-y-2">
          <p className="text-sm font-bold text-slate-800 dark:text-slate-100">
            {t.emptyTitle}
          </p>
          <p className="text-xs text-slate-500 dark:text-slate-400">{t.emptyHint}</p>
        </div>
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
                    <div className="mt-0.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-slate-100 dark:bg-slate-800/90">
                      <CategoryIcon category={item.category} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-sm font-bold text-slate-900 dark:text-white">
                          {item.name}
                        </h3>
                        <span className="rounded-md bg-slate-100 px-2 py-0.5 text-[10px] font-semibold text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                          {presetCategoryLabel(item.category, lang)}
                        </span>
                        <span className="rounded-md bg-blue-500/10 px-2 py-0.5 text-[10px] font-semibold text-blue-700 dark:text-blue-300">
                          {modeLabel(item.recommendedMode, lang)}
                        </span>
                        <span
                          className={cn(
                            "rounded-md px-2 py-0.5 text-[10px] font-semibold",
                            item.safety === "RECOMMENDED" &&
                              "bg-emerald-500/12 text-emerald-700 dark:text-emerald-300",
                            item.safety === "SAFE" &&
                              "bg-sky-500/12 text-sky-700 dark:text-sky-300",
                            item.safety === "CAUTION" &&
                              "bg-amber-500/15 text-amber-700 dark:text-amber-300"
                          )}
                        >
                          {presetSafetyLabel(item.safety, lang)}
                        </span>
                      </div>
                      <p className="mt-1 text-xs text-slate-600 dark:text-slate-300">
                        {desc}
                      </p>
                      <p className="mt-1 truncate font-mono text-[11px] text-slate-400">
                        {item.path}
                      </p>
                      {item.alreadyRelocated && item.junctionTarget && (
                        <p className="mt-0.5 truncate font-mono text-[11px] text-emerald-600 dark:text-emerald-400">
                          → {item.junctionTarget}
                        </p>
                      )}
                      {adv && !item.alreadyRelocated && !isOnTargetDrive(item) && (
                        <p className="mt-1.5 inline-flex items-center gap-1.5 rounded-lg bg-amber-500/10 px-2.5 py-1 text-[11px] font-medium text-amber-700 dark:text-amber-300">
                          <AlertTriangle className="h-3 w-3 shrink-0" />
                          <span>{adv}</span>
                        </p>
                      )}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-3">
                    <div className="text-right tabular-nums">
                      {item.alreadyRelocated ? (
                        <div className="flex flex-col items-end gap-0.5">
                          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/12 px-2.5 py-1 text-[11px] font-bold text-emerald-700 dark:text-emerald-300">
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            {t.relocated}
                          </span>
                          {item.sizeBytes > 0 && (
                            <span className="text-[10px] text-slate-400">
                              {formatBytes(item.sizeBytes)}
                            </span>
                          )}
                        </div>
                      ) : (
                        <>
                          <p className="text-sm font-bold text-slate-900 dark:text-white">
                            {formatBytes(item.sizeBytes)}
                          </p>
                          <p className="text-[10px] text-slate-400">
                            {item.fileCount.toLocaleString()} {lang === "en" ? "files" : "tệp"} •{" "}
                            {item.driveLetter}
                          </p>
                        </>
                      )}
                    </div>

                    <button
                      type="button"
                      onClick={() => void api.openPathInExplorer(item.path)}
                      className="rounded-xl border border-slate-200 p-2 text-slate-500 hover:bg-slate-100 hover:text-slate-800 dark:border-slate-700 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
                      title={lang === "en" ? "Open in Explorer" : "Mở trong Explorer"}
                    >
                      <ExternalLink className="h-3.5 w-3.5" />
                    </button>

                    {!item.alreadyRelocated && isOnTargetDrive(item) && (
                      <span className="rounded-xl border border-slate-200 bg-slate-100 px-3 py-2 text-[11px] font-semibold text-slate-500 dark:border-slate-700 dark:bg-slate-800/80 dark:text-slate-400">
                        {lang === "en"
                          ? `On target (${item.driveLetter})`
                          : `Đang ở ổ đích (${item.driveLetter})`}
                      </span>
                    )}

                    {!item.alreadyRelocated && !isOnTargetDrive(item) && (
                      <button
                        type="button"
                        onClick={() => void handleQueueSingle(item)}
                        className="inline-flex items-center gap-1.5 rounded-xl bg-blue-600 px-3.5 py-2 text-xs font-bold text-white shadow-xs hover:bg-blue-700 transition"
                      >
                        <Plus className="h-3.5 w-3.5" />
                        {t.addToQueue}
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
