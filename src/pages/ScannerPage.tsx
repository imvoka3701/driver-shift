import { useEffect, useMemo, useState } from "react";
import {
  DndContext,
  DragOverlay,
  PointerSensor,
  useDraggable,
  useSensor,
  useSensors,
  type DragEndEvent,
  type DragStartEvent,
} from "@dnd-kit/core";
import {
  ArrowRight,
  Camera,
  File as FileIcon,
  Folder,
  FolderSearch,
  GripVertical,
  LayoutGrid,
  List,
  Loader2,
  Plus,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  StopCircle,
  Trash2,
  TrendingDown,
  TrendingUp,
} from "lucide-react";
import { DriveOverviewBar } from "../components/DriveOverviewBar";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import { StorageTreemap } from "../components/StorageTreemap";
import { categoryLabel, cn, formatBytes, modeLabel } from "../lib/format";
import { useLanguage, useT } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type {
  DriveInfo,
  Language,
  ScanCategory,
  ScannedCandidate,
} from "../types";

const CATEGORY_KEYS: ("ALL" | ScanCategory)[] = [
  "ALL",
  "PERSONAL_KNOWN_FOLDER",
  "SAFE_APP_DATA",
  "DEV_PROJECT_OR_TOOL",
  "LARGE_STANDALONE_FILE",
];

function DraggableCandidateRow({
  item,
  maxBytes,
  checked,
  lang,
  onToggle,
  onAddSingle,
}: {
  item: ScannedCandidate;
  maxBytes: number;
  checked: boolean;
  lang: Language;
  onToggle: () => void;
  onAddSingle: () => void;
}) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: `scan-row-${item.path}`,
    data: { candidate: item },
  });

  const barPct =
    maxBytes > 0 ? Math.max(3, Math.round((item.sizeBytes / maxBytes) * 100)) : 0;

  return (
    <div
      ref={setNodeRef}
      className={cn(
        "surface-card group relative overflow-hidden rounded-xl px-3.5 py-3 transition-all",
        isDragging
          ? "opacity-40 ring-1 ring-[var(--accent)]/40"
          : "hover:bg-[var(--bg-elevated)]"
      )}
    >
      {/* Subtle proportional size bar background */}
      <div
        className="pointer-events-none absolute inset-y-0 left-0 bg-gradient-to-r from-[var(--accent)]/[0.08] via-[var(--accent)]/[0.03] to-transparent"
        style={{ width: `${barPct}%` }}
      />

      <div className="relative flex items-center gap-3">
        <button
          type="button"
          {...listeners}
          {...attributes}
          className="cursor-grab touch-none rounded-lg p-1 text-[var(--text-muted)] hover:bg-[var(--fill-tertiary)] hover:text-[var(--text-primary)] active:cursor-grabbing"
          title={
            lang === "en"
              ? "Drag directly onto a target drive card above"
              : "Kéo thả mục này trực tiếp vào thẻ Ổ đĩa Đích phía trên"
          }
        >
          <GripVertical className="h-4 w-4" />
        </button>

        <input
          type="checkbox"
          checked={checked}
          onChange={onToggle}
          className="h-4 w-4 rounded accent-[var(--accent)]"
        />

        <div className="shrink-0 text-[var(--text-secondary)]">
          {item.isDir ? (
            <Folder className="h-[18px] w-[18px] text-[var(--accent)]" />
          ) : (
            <FileIcon className="h-[18px] w-[18px]" />
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
            <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
              {item.name}
            </span>
            <span className="text-[11px] font-medium text-[var(--text-muted)]">
              · {categoryLabel(item.category, lang)} ·{" "}
              <span className="text-[var(--accent)]">
                {modeLabel(item.recommendedMode, lang)}
              </span>
            </span>
          </div>
          <p className="mt-0.5 truncate font-mono text-[11px] text-[var(--text-muted)]">
            {item.path}
          </p>
        </div>

        <div className="shrink-0 text-right tabular-nums">
          <p className="text-sm font-bold text-[var(--text-primary)]">
            {formatBytes(item.sizeBytes)}
          </p>
          <p className="text-[10px] text-[var(--text-muted)]">
            {item.fileCount.toLocaleString()} {lang === "en" ? "files" : "tệp"}
          </p>
        </div>

        <button
          type="button"
          onClick={onAddSingle}
          className="btn-ios-secondary inline-flex shrink-0 items-center gap-1 px-3 py-1.5 text-xs"
        >
          <Plus className="h-3.5 w-3.5 text-[var(--accent)]" />
          <span>{lang === "en" ? "Queue" : "Thêm"}</span>
        </button>
      </div>
    </div>
  );
}

export function ScannerPage() {
  const lang = useLanguage();
  const isEn = lang === "en";
  const bootstrap = useAppStore((s) => s.bootstrap);
  const drives = useAppStore((s) => s.drives);
  const scanRoot = useAppStore((s) => s.scanRoot);
  const scanMinSizeMb = useAppStore((s) => s.scanMinSizeMb);
  const isScanning = useAppStore((s) => s.isScanning);
  const scanResults = useAppStore((s) => s.scanResults);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const startScan = useAppStore((s) => s.startScan);
  const cancelActiveScan = useAppStore((s) => s.cancelActiveScan);
  const addDroppedPaths = useAppStore((s) => s.addDroppedPaths);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);
  const pushToast = useAppStore((s) => s.pushToast);
  const growthReport = useAppStore((s) => s.growthReport);
  const growthCapturing = useAppStore((s) => s.growthCapturing);
  const captureGrowthSnapshot = useAppStore((s) => s.captureGrowthSnapshot);
  const safeCaches = useAppStore((s) => s.safeCaches);
  const safeCachesLoading = useAppStore((s) => s.safeCachesLoading);
  const safeCachesCleaning = useAppStore((s) => s.safeCachesCleaning);
  const loadSafeCaches = useAppStore((s) => s.loadSafeCaches);
  const runCleanSafeCaches = useAppStore((s) => s.runCleanSafeCaches);
  const tGrowth = useT().growth;

  const [customRoot, setCustomRoot] = useState(
    scanRoot || bootstrap?.userProfilePath || "C:\\Users"
  );
  const [minMb, setMinMb] = useState(scanMinSizeMb);
  const [activeCategory, setActiveCategory] = useState<"ALL" | ScanCategory>("ALL");
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [draggingItem, setDraggingItem] = useState<ScannedCandidate | null>(null);
  const [showTreemap, setShowTreemap] = useState(true);

  // Safe Cache Cleaner UI state
  const [showCleaner, setShowCleaner] = useState(false);
  const [selectedCacheIds, setSelectedCacheIds] = useState<Set<string>>(new Set());
  const [cacheUseRecycleBin, setCacheUseRecycleBin] = useState(true);

  useEffect(() => {
    if (customRoot === "C:\\Users" && bootstrap?.userProfilePath) {
      setCustomRoot(bootstrap.userProfilePath);
    }
  }, [bootstrap?.userProfilePath, customRoot]);

  // Prune stale selected cache IDs whenever safeCaches refreshes after cleanup
  useEffect(() => {
    const valid = new Set(safeCaches.map((c) => c.id));
    setSelectedCacheIds((prev) => {
      const filteredSet = new Set(Array.from(prev).filter((id) => valid.has(id)));
      return filteredSet.size === prev.size ? prev : filteredSet;
    });
  }, [safeCaches]);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } })
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return scanResults.filter((c) => {
      if (activeCategory !== "ALL" && c.category !== activeCategory) return false;
      if (q && !c.name.toLowerCase().includes(q) && !c.path.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [scanResults, activeCategory, query]);

  const maxBytes = filtered.reduce((m, c) => Math.max(m, c.sizeBytes), 0);
  const totalFoundBytes = filtered.reduce((s, c) => s + c.sizeBytes, 0);
  const selectedBytes = scanResults
    .filter((c) => selected.has(c.path))
    .reduce((s, c) => s + c.sizeBytes, 0);

  const selectedCacheBytes = safeCaches
    .filter((c) => selectedCacheIds.has(c.id))
    .reduce((s, c) => s + c.sizeBytes, 0);

  const handleOpenAndScanCleaner = async () => {
    const nextOpen = !showCleaner;
    setShowCleaner(nextOpen);
    if (nextOpen && safeCaches.length === 0 && !safeCachesLoading) {
      await loadSafeCaches();
      const latest = useAppStore.getState().safeCaches;
      setSelectedCacheIds(
        new Set(latest.filter((c) => c.recommendedDefault).map((c) => c.id))
      );
    }
  };

  const handleRescanCaches = async () => {
    await loadSafeCaches();
    const latest = useAppStore.getState().safeCaches;
    setSelectedCacheIds(
      new Set(latest.filter((c) => c.recommendedDefault).map((c) => c.id))
    );
  };

  const handleDragStart = (event: DragStartEvent) => {
    const data = event.active.data.current as { candidate?: ScannedCandidate } | undefined;
    setDraggingItem(data?.candidate ?? null);
  };

  const handleDragEnd = async (event: DragEndEvent) => {
    setDraggingItem(null);
    const overData = event.over?.data.current as { drive?: DriveInfo } | undefined;
    const dragData = event.active.data.current as
      | { candidate?: ScannedCandidate }
      | undefined;
    if (!overData?.drive || !dragData?.candidate) return;

    const targetDriveRoot = `${overData.drive.letter}:\\DriveShift_Vault`;
    await addDroppedPaths([dragData.candidate.path], targetDriveRoot);
    pushToast(
      "success",
      isEn
        ? `Queued "${dragData.candidate.name}" for move to drive ${overData.drive.letter}:`
        : `Đã đưa "${dragData.candidate.name}" vào hàng đợi chuyển sang ổ ${overData.drive.letter}:`
    );
  };

  const handleBrowseRoot = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select folder or drive to scan" : "Chọn thư mục hoặc ổ đĩa cần quét"
    );
    if (picked) {
      setCustomRoot(picked);
      await startScan(picked, minMb);
    }
  };

  const handleQueueSelected = async () => {
    const paths = Array.from(selected);
    if (paths.length === 0) return;
    await addDroppedPaths(paths);
    setSelected(new Set());
    setActiveTab("cockpit");
    setCockpitSubTab("manual");
  };

  const togglePathSelected = (path: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const queueSingleItem = (item: ScannedCandidate) => {
    void addDroppedPaths([item.path]).then(() => {
      pushToast(
        "success",
        isEn
          ? `Added "${item.name}" to Move Queue.`
          : `Đã thêm "${item.name}" vào hàng đợi.`
      );
    });
  };

  const presets = [
    {
      label: isEn ? "User Profile" : "Hồ sơ cá nhân",
      hint: isEn ? "Projects, .android, .gradle, venv..." : "Dự án, .android, .gradle, venv...",
      path: bootstrap?.userProfilePath,
    },
    {
      label: isEn ? "Installed Apps" : "Ứng dụng đã cài",
      hint: "AppData\\Local\\Programs",
      path: bootstrap?.localAppDataPath
        ? `${bootstrap.localAppDataPath}\\Programs`
        : undefined,
    },
    {
      label: "AppData\\Local",
      hint: isEn ? "Game caches, browsers, IDEs" : "Cache game, trình duyệt, IDE",
      path: bootstrap?.localAppDataPath,
    },
    {
      label: "AppData\\Roaming",
      hint: isEn ? "User app configs & data" : "Dữ liệu ứng dụng người dùng",
      path: bootstrap?.roamingAppDataPath,
    },
  ].filter(
    (p): p is { label: string; hint: string; path: string } => Boolean(p.path)
  );

  return (
    <DndContext
      sensors={sensors}
      onDragStart={handleDragStart}
      onDragEnd={(e) => void handleDragEnd(e)}
    >
      <div className="space-y-6">
        <PageMascotHero
          variant="xray"
          state={
            isScanning || safeCachesLoading || safeCachesCleaning || growthCapturing
              ? "scanning"
              : "idle"
          }
          eyebrow={
            isEn
              ? "Win32 Parallel Scanner · Treemap & Growth Timeline"
              : "Quét Win32 song song · Bản đồ khối Treemap & Biến động dung lượng"
          }
          title={
            isEn
              ? "Storage Cockpit & Smart Scanner"
              : "Quét phân tích & Bản đồ khối Treemap"
          }
          subtitle={
            isEn
              ? "Visualize the largest folders, track what filled drive C:, drag items straight onto target drives, or clean safe caches."
              : "Trực quan hóa thư mục nặng nhất, theo dõi nguyên nhân đầy ổ C:, kéo thả thẳng sang ổ đích hoặc dọn bộ đệm an toàn."
          }
          actions={
            <>
              {isScanning ? (
                <button
                  type="button"
                  onClick={() => void cancelActiveScan()}
                  className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger)] px-4 py-2 text-[13px] font-semibold text-white hover:opacity-90 transition"
                >
                  <StopCircle className="h-4 w-4" />
                  <span>{isEn ? "Stop Scan" : "Dừng quét"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void startScan(customRoot, minMb)}
                  className="btn-ios-primary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
                >
                  <Search className="h-4 w-4" />
                  <span>{isEn ? "Scan Now" : "Quét ngay"}</span>
                </button>
              )}
              <button
                type="button"
                onClick={() => void handleOpenAndScanCleaner()}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-full px-4 py-2 text-[13px] font-semibold transition",
                  showCleaner
                    ? "bg-[var(--ok)] text-white"
                    : "btn-ios-secondary text-[var(--ok)]"
                )}
              >
                <Sparkles className="h-3.5 w-3.5" />
                <span>{isEn ? "Safe Cache Cleaner" : "Dọn Cache an toàn"}</span>
              </button>
            </>
          }
          bottomBar={
            <div className="flex flex-wrap items-center gap-2">
              <div className="flex min-w-[200px] flex-1 items-center gap-2 rounded-xl bg-[var(--fill-tertiary)] px-3 py-1.5">
                <FolderSearch className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                <input
                  type="text"
                  value={customRoot}
                  onChange={(e) => setCustomRoot(e.target.value)}
                  className="w-full bg-transparent font-mono text-xs text-[var(--text-primary)] focus:outline-none"
                />
              </div>
              <button
                type="button"
                disabled={isScanning}
                onClick={() => void handleBrowseRoot()}
                className="btn-ios-secondary px-3 py-1.5 text-xs"
              >
                {isEn ? "Browse..." : "Chọn thư mục..."}
              </button>
              <div className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--fill-tertiary)] px-2.5 py-1.5">
                <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                <select
                  value={minMb}
                  onChange={(e) => setMinMb(Number(e.target.value))}
                  className="bg-transparent text-xs font-semibold text-[var(--text-primary)] focus:outline-none"
                >
                  <option value={50}>{isEn ? "Min 50 MB" : "Từ 50 MB"}</option>
                  <option value={200}>{isEn ? "Min 200 MB" : "Từ 200 MB"}</option>
                  <option value={500}>{isEn ? "Min 500 MB" : "Từ 500 MB"}</option>
                  <option value={1024}>{isEn ? "Min 1 GB" : "Từ 1 GB"}</option>
                </select>
              </div>
            </div>
          }
        />

        {/* Safe Reconstructible Cache Cleaner Panel (Dual-Action: Relocate vs Safe Clean) */}
        {showCleaner && (
          <section className="surface-card rounded-2xl !border-emerald-500/45 p-4 space-y-3.5">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="space-y-0.5">
                <h3 className="flex items-center gap-2 text-sm font-bold text-[var(--text-primary)]">
                  <ShieldCheck className="h-4 w-4 text-emerald-500" />
                  {isEn
                    ? "Safe Reconstructible Cache Cleaner (Zero-Data-Loss)"
                    : "Dọn bộ đệm tái tạo an toàn (Zero-Data-Loss)"}
                </h3>
                <p className="text-[11px] text-[var(--text-muted)]">
                  {isEn
                    ? "Strictly targets reconstructible Windows Temp (>24h), CrashDumps, GPU Shaders & package caches. Never traverses NTFS Junctions or user files."
                    : "Chỉ quét bộ đệm tái tạo được (Temp > 24h, CrashDumps, Shader GPU, cache gói). Chặn tuyệt đối đi xuyên Junction hay đụng dữ liệu cá nhân."}
                </p>
              </div>
              <button
                type="button"
                disabled={safeCachesLoading || safeCachesCleaning}
                onClick={() => void handleRescanCaches()}
                className="rounded-xl bg-[var(--bg-card)] px-3 py-1.5 text-xs font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]    disabled:opacity-50"
              >
                {safeCachesLoading
                  ? isEn
                    ? "Scanning..."
                    : "Đang quét..."
                  : isEn
                    ? "Rescan Caches"
                    : "Quét lại Cache"}
              </button>
            </div>

            {safeCachesLoading ? (
              <div className="flex items-center justify-center gap-2 py-6 text-xs text-[var(--text-muted)]">
                <Loader2 className="h-4 w-4 animate-spin text-emerald-500" />
                <span>
                  {isEn
                    ? "Inspecting safe Windows & toolchain caches..."
                    : "Đang kiểm tra các bộ đệm tạm an toàn trên máy..."}
                </span>
              </div>
            ) : safeCaches.length === 0 ? (
              <p className="rounded-xl bg-emerald-500/8 px-3.5 py-3 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                {isEn
                  ? "Your system caches are already clean — no reclaimable cache entries found."
                  : "Các bộ đệm hệ thống hiện đã sạch sẽ — không có mục rác tạm nào đáng kể."}
              </p>
            ) : (
              <>
                <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                  {safeCaches.map((cache) => {
                    const checked = selectedCacheIds.has(cache.id);
                    return (
                      <label
                        key={cache.id}
                        className={cn(
                          "flex cursor-pointer items-start gap-2.5 rounded-xl border p-3 transition",
                          checked
                            ? "border-emerald-500/60 bg-emerald-500/[0.06]"
                            : "border-transparent bg-[var(--bg-elevated)] hover:bg-[var(--fill-tertiary)]  "
                        )}
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => {
                            setSelectedCacheIds((prev) => {
                              const next = new Set(prev);
                              if (next.has(cache.id)) next.delete(cache.id);
                              else next.add(cache.id);
                              return next;
                            });
                          }}
                          className="mt-0.5 h-4 w-4 rounded accent-emerald-600"
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center justify-between gap-2">
                            <span className="truncate text-xs font-bold text-[var(--text-primary)]">
                              {isEn ? cache.nameEn : cache.nameVi}
                            </span>
                            <span className="shrink-0 font-mono text-xs font-bold text-emerald-600 dark:text-emerald-400">
                              {formatBytes(cache.sizeBytes)}
                            </span>
                          </div>
                          <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                            {isEn ? cache.descriptionEn : cache.descriptionVi}
                          </p>
                          <p className="mt-0.5 truncate font-mono text-[10px] text-[var(--text-muted)]">
                            {cache.path} ({cache.entryCount.toLocaleString()}{" "}
                            {isEn ? "items" : "mục"})
                          </p>
                        </div>
                      </label>
                    );
                  })}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] pt-3 ">
                  <label className="inline-flex cursor-pointer items-center gap-2 text-xs font-semibold text-[var(--text-primary)]">
                    <input
                      type="checkbox"
                      checked={cacheUseRecycleBin}
                      onChange={(e) => setCacheUseRecycleBin(e.target.checked)}
                      className="h-4 w-4 rounded accent-emerald-600"
                    />
                    <span>
                      {isEn
                        ? "Send to Windows Recycle Bin (Recommended — reversible)"
                        : "Đưa vào Thùng rác Windows (Khuyên dùng — có thể khôi phục)"}
                    </span>
                  </label>

                  <button
                    type="button"
                    disabled={selectedCacheIds.size === 0 || safeCachesCleaning}
                    onClick={() =>
                      void runCleanSafeCaches(
                        Array.from(selectedCacheIds),
                        cacheUseRecycleBin
                      )
                    }
                    className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-4 py-2 text-xs font-bold text-white shadow-sm hover:bg-emerald-700 disabled:opacity-45 transition"
                  >
                    {safeCachesCleaning ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Trash2 className="h-3.5 w-3.5" />
                    )}
                    {isEn
                      ? `Clean ${selectedCacheIds.size} Selected (${formatBytes(selectedCacheBytes)})`
                      : `Dọn ${selectedCacheIds.size} mục (${formatBytes(selectedCacheBytes)})`}
                  </button>
                </div>
              </>
            )}
          </section>
        )}

        {/* Drive Growth Timeline ("Why did C: fill up?") */}
        <section className="surface-card rounded-2xl p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="flex items-center gap-2 text-xs font-bold text-[var(--text-primary)]">
                <TrendingUp className="h-4 w-4 text-[var(--accent)]" />
                {tGrowth.title}
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                {tGrowth.subtitle}
              </p>
            </div>
            <button
              type="button"
              disabled={growthCapturing}
              onClick={() => void captureGrowthSnapshot(customRoot, Math.max(10, minMb))}
              className="btn-ios-secondary inline-flex items-center gap-1.5 px-3 py-1.5 text-xs text-[var(--accent)]"
            >
              {growthCapturing ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Camera className="h-3.5 w-3.5" />
              )}
              {growthCapturing ? tGrowth.capturing : tGrowth.captureBtn}
            </button>
          </div>

          {!growthReport || (growthReport.snapshotCount ?? 0) === 0 ? (
            <p className="text-[11px] text-[var(--text-muted)]">{tGrowth.noSnapshots}</p>
          ) : (growthReport.snapshotCount ?? 0) < 2 ? (
            <p className="text-[11px] text-[var(--ok)]">
              {tGrowth.needTwo}
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              <div className="rounded-xl bg-[var(--danger-soft)] p-3 space-y-1.5">
                <p className="flex items-center gap-1.5 text-[11px] font-bold text-[var(--danger)]">
                  <TrendingUp className="h-3.5 w-3.5" />
                  {tGrowth.growers} ({(growthReport.topGrowers ?? []).length})
                </p>
                {(growthReport.topGrowers ?? []).slice(0, 4).map((g) => (
                  <div
                    key={g.folderPath}
                    className="flex items-center justify-between gap-2 text-[11px]"
                  >
                    <span className="truncate font-medium text-[var(--text-primary)]">
                      {g.name}
                      {g.isNew && (
                        <span className="ml-1.5 font-semibold text-[var(--danger)]">
                          ● {tGrowth.newBadge}
                        </span>
                      )}
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        setActiveTab("cockpit");
                        setCockpitSubTab("manual");
                        void addDroppedPaths([g.folderPath]);
                      }}
                      className="shrink-0 font-mono font-bold text-[var(--danger)] hover:underline"
                    >
                      +{formatBytes(g.deltaBytes)}
                    </button>
                  </div>
                ))}
              </div>

              <div className="rounded-xl bg-[var(--ok-soft)] p-3 space-y-1.5">
                <p className="flex items-center gap-1.5 text-[11px] font-bold text-[var(--ok)]">
                  <TrendingDown className="h-3.5 w-3.5" />
                  {tGrowth.shrinkers} ({(growthReport.topShrinkers ?? []).length})
                </p>
                {(growthReport.topShrinkers ?? []).slice(0, 4).map((s) => (
                  <div
                    key={s.folderPath}
                    className="flex items-center justify-between gap-2 text-[11px]"
                  >
                    <span className="truncate font-medium text-[var(--text-primary)]">
                      {s.name}
                    </span>
                    <span className="shrink-0 font-mono font-bold text-[var(--ok)]">
                      -{formatBytes(Math.abs(s.deltaBytes))}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </section>

        <DriveOverviewBar droppableEnabled />

        {/* Quick Scan Preset Grid + Per-Drive Quick Scan Pills */}
        <div className="space-y-2.5">
          <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
            {presets.map((p) => {
              const active = customRoot.toLowerCase() === p.path.toLowerCase();
              return (
                <button
                  key={p.path}
                  type="button"
                  disabled={isScanning}
                  onClick={() => {
                    setCustomRoot(p.path);
                    void startScan(p.path, minMb);
                  }}
                  className={cn(
                    "surface-card flex flex-col items-start gap-1 rounded-xl p-3 text-left transition-all hover:-translate-y-0.5",
                    active
                      ? "!border-[var(--accent)] ring-1 ring-[var(--accent)]/25"
                      : "hover:bg-[var(--bg-elevated)]"
                  )}
                >
                  <span className="text-xs font-bold text-[var(--text-primary)]">
                    {p.label}
                  </span>
                  <span className="truncate w-full text-[11px] text-[var(--text-muted)]">
                    {p.hint}
                  </span>
                </button>
              );
            })}
          </div>

          {drives.length >= 2 && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[11px] font-semibold text-[var(--text-muted)]">
                {isEn ? "Scan drive root:" : "Quét gốc ổ đĩa:"}
              </span>
              {drives.map((d) => (
                <button
                  key={d.letter}
                  type="button"
                  disabled={isScanning}
                  onClick={() => {
                    setCustomRoot(d.rootPath);
                    void startScan(d.rootPath, minMb);
                  }}
                  className={cn(
                    "rounded-full px-3 py-1 text-[11.5px] font-semibold transition",
                    customRoot.toLowerCase() === d.rootPath.toLowerCase()
                      ? "bg-[var(--accent)] text-white shadow-xs"
                      : "surface-card text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {isEn ? `Drive ${d.letter}:` : `Ổ ${d.letter}:`}{" "}
                  {d.label ? `(${d.label})` : ""}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Category Filter Tabs + View Switch + Search + Bulk CTA */}
        {scanResults.length > 0 && (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-1 rounded-xl bg-[var(--fill-tertiary)] p-1 ">
              {CATEGORY_KEYS.map((key) => {
                const count =
                  key === "ALL"
                    ? scanResults.length
                    : scanResults.filter((r) => r.category === key).length;
                if (key !== "ALL" && count === 0) return null;
                const label =
                  key === "ALL"
                    ? isEn
                      ? "All"
                      : "Tất cả"
                    : categoryLabel(key, lang);
                return (
                  <button
                    key={key}
                    type="button"
                    onClick={() => setActiveCategory(key)}
                    className={cn(
                      "rounded-lg px-2.5 py-1 text-xs font-semibold transition",
                      activeCategory === key
                        ? "bg-[var(--seg-active)] text-[var(--accent)] shadow-xs"
                        : "text-[var(--text-secondary)] hover:text-[var(--text-primary)] dark:text-[var(--text-muted)] "
                    )}
                  >
                    {label}{" "}
                    <span className="ml-0.5 opacity-60 tabular-nums">{count}</span>
                  </button>
                );
              })}
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <div className="inline-flex items-center rounded-xl bg-[var(--fill-tertiary)] p-0.5">
                <button
                  type="button"
                  onClick={() => setShowTreemap(true)}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold transition",
                    showTreemap
                      ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-xs"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                  title="Treemap + List"
                >
                  <LayoutGrid className="h-3.5 w-3.5" />
                  Treemap
                </button>
                <button
                  type="button"
                  onClick={() => setShowTreemap(false)}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold transition",
                    !showTreemap
                      ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-xs"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                  title="List Only"
                >
                  <List className="h-3.5 w-3.5" />
                  {isEn ? "List" : "Danh sách"}
                </button>
              </div>

              <div className="flex items-center gap-1.5 rounded-xl bg-[var(--fill-tertiary)] px-2.5 py-1.5">
                <Search className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={isEn ? "Filter by name..." : "Lọc theo tên..."}
                  className="w-32 bg-transparent text-xs text-[var(--text-primary)] focus:outline-none"
                />
              </div>

              {selected.size > 0 && (
                <button
                  type="button"
                  onClick={() => void handleQueueSelected()}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-3.5 py-1.5 text-xs font-semibold text-white shadow-sm hover:bg-emerald-700"
                >
                  <span>
                    {isEn
                      ? `Move ${selected.size} (${formatBytes(selectedBytes)}) → ${targetRoot.slice(0, 2)}`
                      : `Chuyển ${selected.size} mục (${formatBytes(selectedBytes)}) → ${targetRoot.slice(0, 2)}`}
                  </span>
                  <ArrowRight className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>
        )}

        {/* Interactive Squarified Treemap */}
        {!isScanning && showTreemap && filtered.length > 0 && (
          <StorageTreemap
            items={filtered}
            selectedPaths={selected}
            onToggleSelect={togglePathSelected}
            onAddSingle={queueSingleItem}
          />
        )}

        {/* Results List */}
        {isScanning ? (
          <div className="surface-card flex flex-col items-center justify-center gap-3 rounded-2xl py-16">
            <Loader2 className="h-7 w-7 animate-spin text-[var(--accent)]" />
            <p className="text-sm font-semibold text-[var(--text-primary)]">
              {isEn
                ? "Parallel scanning with Win32 FindFirstFileExW..."
                : "Đang quét song song bằng Win32 FindFirstFileExW..."}
            </p>
            <p className="font-mono text-xs text-[var(--text-muted)]">{customRoot}</p>
          </div>
        ) : filtered.length === 0 ? (
          <MascotEmptyState
            variant="xray"
            title={
              isEn
                ? "Ready to map your drive's heaviest folders"
                : "Sẵn sàng vẽ bản đồ thư mục nặng nhất trên ổ"
            }
            description={
              isEn
                ? "Pick a Quick Scan preset above or click Scan Now to build an interactive squarified Treemap."
                : "Chọn một nhóm Quét nhanh phía trên hoặc bấm Quét ngay để hiển thị bản đồ khối Treemap trực quan."
            }
            highlights={
              isEn
                ? [
                    "Parallel Win32 native folder scanner",
                    "Drag any heavy item directly onto drive D:",
                    "Tracks folder growth snapshots over time",
                  ]
                : [
                    "Động cơ Win32 song song siêu tốc",
                    "Kéo thả mục nặng trực tiếp sang thẻ ổ đĩa đích",
                    "Theo dõi lịch sử tăng dung lượng từng thư mục",
                  ]
            }
            action={
              <button
                type="button"
                onClick={() => void startScan(customRoot, minMb)}
                className="btn-ios-primary inline-flex items-center gap-2 px-5 py-2.5 text-[13.5px]"
              >
                <Search className="h-4 w-4" />
                <span>{isEn ? "Scan Now" : "Bắt đầu quét ngay"}</span>
              </button>
            }
          />
        ) : (
          <div className="space-y-2">
            <div className="flex items-center justify-between px-1 text-[11px] font-medium text-[var(--text-muted)] tabular-nums">
              <span>
                {isEn
                  ? `Showing ${filtered.length} large items • Total ${formatBytes(totalFoundBytes)}`
                  : `Hiển thị ${filtered.length} mục lớn • Tổng ${formatBytes(totalFoundBytes)}`}
              </span>
              <span>
                {isEn
                  ? "Tip: Drag the ⋮⋮ handle straight onto a drive card above"
                  : "Mẹo: Kéo biểu tượng ⋮⋮ thả thẳng lên thẻ ổ đích phía trên"}
              </span>
            </div>
            {filtered.map((item) => (
              <DraggableCandidateRow
                key={item.path}
                item={item}
                maxBytes={maxBytes}
                checked={selected.has(item.path)}
                lang={lang}
                onToggle={() => togglePathSelected(item.path)}
                onAddSingle={() => queueSingleItem(item)}
              />
            ))}
          </div>
        )}
      </div>

      {/* Crisp Floating Ghost Pill while dragging via PointerSensor */}
      <DragOverlay dropAnimation={null}>
        {draggingItem ? (
          <div className="surface-card inline-flex items-center gap-2.5 rounded-xl !border-[var(--accent)] px-3.5 py-2 shadow-2xl backdrop-blur-md">
            <Folder className="h-4 w-4 text-[var(--accent)]" />
            <span className="text-xs font-bold text-[var(--text-primary)]">
              {draggingItem.name}
            </span>
            <span className="font-mono text-[11px] font-semibold tabular-nums text-[var(--accent)]">
              {formatBytes(draggingItem.sizeBytes)}
            </span>
          </div>
        ) : null}
      </DragOverlay>
    </DndContext>
  );
}
