import { useMemo, useState } from "react";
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
  Loader2,
  Plus,
  Search,
  SlidersHorizontal,
  StopCircle,
  TrendingDown,
  TrendingUp,
} from "lucide-react";
import { DriveOverviewBar } from "../components/DriveOverviewBar";
import { categoryLabel, cn, formatBytes, modeLabel } from "../lib/format";
import { useT } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { DriveInfo, ScanCategory, ScannedCandidate } from "../types";

const CATEGORIES: { key: "ALL" | ScanCategory; label: string }[] = [
  { key: "ALL", label: "Tất cả" },
  { key: "PERSONAL_KNOWN_FOLDER", label: "Cá nhân & Tải về" },
  { key: "SAFE_APP_DATA", label: "Dữ liệu App" },
  { key: "DEV_PROJECT_OR_TOOL", label: "Dự án Code & Dev" },
  { key: "LARGE_STANDALONE_FILE", label: "Tệp lớn" },
];

function DraggableCandidateRow({
  item,
  maxBytes,
  checked,
  onToggle,
  onAddSingle,
}: {
  item: ScannedCandidate;
  maxBytes: number;
  checked: boolean;
  onToggle: () => void;
  onAddSingle: () => void;
}) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: `scan-row-${item.path}`,
    data: { candidate: item },
  });

  const barPct = maxBytes > 0 ? Math.max(3, Math.round((item.sizeBytes / maxBytes) * 100)) : 0;

  return (
    <div
      ref={setNodeRef}
      className={cn(
        "surface-card group relative overflow-hidden rounded-xl px-3.5 py-3 transition-all",
        isDragging
          ? "opacity-40 ring-1 ring-blue-500/40"
          : "hover:border-slate-300 dark:hover:border-slate-600"
      )}
    >
      {/* Subtle proportional size bar background (WizTree / CleanMyMac visual cue) */}
      <div
        className="pointer-events-none absolute inset-y-0 left-0 bg-gradient-to-r from-blue-500/[0.065] via-cyan-500/[0.04] to-transparent dark:from-blue-400/[0.09] dark:via-cyan-400/[0.04]"
        style={{ width: `${barPct}%` }}
      />

      <div className="relative flex items-center gap-3">
        <button
          type="button"
          {...listeners}
          {...attributes}
          className="cursor-grab touch-none rounded-lg p-1 text-slate-400 hover:bg-slate-200/60 hover:text-slate-700 active:cursor-grabbing dark:hover:bg-slate-800 dark:hover:text-slate-200"
          title="Kéo thả mục này trực tiếp vào thẻ Ổ đĩa Đích phía trên"
        >
          <GripVertical className="h-4 w-4" />
        </button>

        <input
          type="checkbox"
          checked={checked}
          onChange={onToggle}
          className="h-4 w-4 rounded accent-blue-600"
        />

        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-slate-100/90 text-slate-600 dark:bg-slate-800/90 dark:text-slate-300">
          {item.isDir ? (
            <Folder className="h-4 w-4 text-blue-600 dark:text-blue-400" />
          ) : (
            <FileIcon className="h-4 w-4" />
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="truncate text-sm font-semibold text-slate-900 dark:text-white">
              {item.name}
            </span>
            <span className="rounded-md bg-slate-100/90 px-2 py-0.5 text-[10px] font-semibold text-slate-600 dark:bg-slate-800 dark:text-slate-300">
              {categoryLabel(item.category)}
            </span>
            <span className="rounded-md bg-blue-500/10 px-2 py-0.5 text-[10px] font-semibold text-blue-700 dark:bg-blue-400/15 dark:text-blue-300">
              {modeLabel(item.recommendedMode)}
            </span>
          </div>
          <p className="mt-0.5 truncate font-mono text-[11px] text-slate-400">
            {item.path}
          </p>
        </div>

        <div className="shrink-0 text-right tabular-nums">
          <p className="text-sm font-bold text-slate-900 dark:text-white">
            {formatBytes(item.sizeBytes)}
          </p>
          <p className="text-[10px] text-slate-400">
            {item.fileCount.toLocaleString()} tệp
          </p>
        </div>

        <button
          type="button"
          onClick={onAddSingle}
          className="inline-flex shrink-0 items-center gap-1 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 hover:border-blue-400 hover:bg-blue-50 hover:text-blue-700 dark:border-slate-700 dark:bg-slate-800/90 dark:text-slate-200 dark:hover:border-blue-500 dark:hover:bg-blue-950/50 dark:hover:text-blue-300 transition"
        >
          <Plus className="h-3.5 w-3.5" />
          Thêm
        </button>
      </div>
    </div>
  );
}

export function ScannerPage() {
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
  const pushToast = useAppStore((s) => s.pushToast);
  const growthReport = useAppStore((s) => s.growthReport);
  const growthCapturing = useAppStore((s) => s.growthCapturing);
  const captureGrowthSnapshot = useAppStore((s) => s.captureGrowthSnapshot);
  const tGrowth = useT().growth;

  const [customRoot, setCustomRoot] = useState(
    scanRoot || bootstrap?.userProfilePath || "C:\\Users"
  );
  const [minMb, setMinMb] = useState(scanMinSizeMb);
  const [activeCategory, setActiveCategory] = useState<"ALL" | ScanCategory>("ALL");
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [draggingItem, setDraggingItem] = useState<ScannedCandidate | null>(null);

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
      `Đã đưa "${dragData.candidate.name}" vào hàng đợi chuyển sang ổ ${overData.drive.letter}:`
    );
  };

  const handleBrowseRoot = async () => {
    const picked = await pickSingleFolder("Chọn thư mục hoặc ổ đĩa cần quét");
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
    setActiveTab("move");
  };

  const presets = [
    {
      label: "Hồ sơ cá nhân",
      hint: "Dự án, .android, .gradle, venv...",
      path: bootstrap?.userProfilePath,
    },
    {
      label: "Ứng dụng đã cài",
      hint: "AppData\\Local\\Programs",
      path: bootstrap?.localAppDataPath
        ? `${bootstrap.localAppDataPath}\\Programs`
        : undefined,
    },
    {
      label: "AppData\\Local",
      hint: "Cache game, trình duyệt, IDE",
      path: bootstrap?.localAppDataPath,
    },
    {
      label: "AppData\\Roaming",
      hint: "Dữ liệu ứng dụng người dùng",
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
        <div>
          <h2 className="text-xl font-bold tracking-tight text-slate-900 dark:text-white">
            Quét thông minh ổ đĩa
          </h2>
          <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
            Quét tốc độ cao bằng Win32 native, tự bỏ qua vùng cấm hệ thống & liên kết sẵn có để tránh đếm trùng.
          </p>
        </div>

        {/* Drive Growth Timeline ("Why did C: fill up?") */}
        <section className="surface-card rounded-2xl p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="flex items-center gap-2 text-xs font-bold text-slate-900 dark:text-white">
                <TrendingUp className="h-4 w-4 text-blue-500" />
                {tGrowth.title}
              </h3>
              <p className="text-[11px] text-slate-500 dark:text-slate-400">
                {tGrowth.subtitle}
              </p>
            </div>
            <button
              type="button"
              disabled={growthCapturing}
              onClick={() => void captureGrowthSnapshot(customRoot, Math.max(10, minMb))}
              className="inline-flex items-center gap-1.5 rounded-xl border border-blue-500/35 bg-blue-500/10 px-3 py-1.5 text-xs font-bold text-blue-700 hover:bg-blue-500/15 dark:text-blue-300 disabled:opacity-50 transition"
            >
              {growthCapturing ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Camera className="h-3.5 w-3.5" />
              )}
              {growthCapturing ? tGrowth.capturing : tGrowth.captureBtn}
            </button>
          </div>

          {!growthReport || growthReport.snapshotCount === 0 ? (
            <p className="text-[11px] text-slate-400">{tGrowth.noSnapshots}</p>
          ) : growthReport.snapshotCount < 2 ? (
            <p className="text-[11px] text-emerald-600 dark:text-emerald-400">
              {tGrowth.needTwo}
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              <div className="rounded-xl bg-rose-500/[0.06] p-3 space-y-1.5">
                <p className="flex items-center gap-1.5 text-[11px] font-bold text-rose-700 dark:text-rose-300">
                  <TrendingUp className="h-3.5 w-3.5" />
                  {tGrowth.growers} ({growthReport.topGrowers.length})
                </p>
                {growthReport.topGrowers.slice(0, 4).map((g) => (
                  <div
                    key={g.folderPath}
                    className="flex items-center justify-between gap-2 text-[11px]"
                  >
                    <span className="truncate font-medium text-slate-700 dark:text-slate-200">
                      {g.name}
                      {g.isNew && (
                        <span className="ml-1.5 rounded bg-rose-500/20 px-1 py-0.2 text-[9px] font-bold text-rose-700 dark:text-rose-300">
                          {tGrowth.newBadge}
                        </span>
                      )}
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        setActiveTab("move");
                        void addDroppedPaths([g.folderPath]);
                      }}
                      className="shrink-0 font-mono font-bold text-rose-600 hover:underline dark:text-rose-400"
                    >
                      +{formatBytes(g.deltaBytes)}
                    </button>
                  </div>
                ))}
              </div>

              <div className="rounded-xl bg-emerald-500/[0.06] p-3 space-y-1.5">
                <p className="flex items-center gap-1.5 text-[11px] font-bold text-emerald-700 dark:text-emerald-300">
                  <TrendingDown className="h-3.5 w-3.5" />
                  {tGrowth.shrinkers} ({growthReport.topShrinkers.length})
                </p>
                {growthReport.topShrinkers.slice(0, 4).map((s) => (
                  <div
                    key={s.folderPath}
                    className="flex items-center justify-between gap-2 text-[11px]"
                  >
                    <span className="truncate font-medium text-slate-700 dark:text-slate-200">
                      {s.name}
                    </span>
                    <span className="shrink-0 font-mono font-bold text-emerald-600 dark:text-emerald-400">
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
                      ? "!border-blue-500/70 ring-1 ring-blue-500/20"
                      : "hover:border-slate-300 dark:hover:border-slate-600"
                  )}
                >
                  <span className="text-xs font-bold text-slate-900 dark:text-white">
                    {p.label}
                  </span>
                  <span className="truncate w-full text-[11px] text-slate-500 dark:text-slate-400">
                    {p.hint}
                  </span>
                </button>
              );
            })}
          </div>

          {drives.length >= 2 && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[11px] font-semibold text-slate-500 dark:text-slate-400">
                Quét gốc ổ đĩa:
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
                    "rounded-lg border px-2.5 py-1 text-[11px] font-semibold transition",
                    customRoot.toLowerCase() === d.rootPath.toLowerCase()
                      ? "border-blue-500 bg-blue-500/10 text-blue-700 dark:text-blue-300"
                      : "border-slate-200 bg-white text-slate-600 hover:border-slate-300 dark:border-slate-700 dark:bg-[#131823] dark:text-slate-300"
                  )}
                >
                  Ổ {d.letter}: {d.label ? `(${d.label})` : ""}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Custom Path + Threshold Bar */}
        <div className="surface-card flex flex-wrap items-center gap-2.5 rounded-2xl p-3">
          <div className="flex min-w-60 flex-1 items-center gap-2 rounded-xl bg-slate-50 px-3 py-2 dark:bg-slate-900/70">
            <FolderSearch className="h-4 w-4 shrink-0 text-slate-400" />
            <input
              type="text"
              value={customRoot}
              onChange={(e) => setCustomRoot(e.target.value)}
              className="w-full bg-transparent font-mono text-xs text-slate-800 focus:outline-none dark:text-slate-200"
            />
          </div>

          <button
            type="button"
            disabled={isScanning}
            onClick={() => void handleBrowseRoot()}
            className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 transition"
          >
            Chọn thư mục...
          </button>

          <div className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 dark:border-slate-700 dark:bg-slate-900/70">
            <SlidersHorizontal className="h-3.5 w-3.5 text-slate-400" />
            <select
              value={minMb}
              onChange={(e) => setMinMb(Number(e.target.value))}
              className="bg-transparent text-xs font-semibold text-slate-700 focus:outline-none dark:text-slate-200"
            >
              <option value={50}>Từ 50 MB</option>
              <option value={200}>Từ 200 MB</option>
              <option value={500}>Từ 500 MB</option>
              <option value={1024}>Từ 1 GB</option>
            </select>
          </div>

          {isScanning ? (
            <button
              type="button"
              onClick={() => void cancelActiveScan()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-rose-600 px-4 py-2 text-xs font-semibold text-white hover:bg-rose-700"
            >
              <StopCircle className="h-4 w-4" />
              Dừng quét
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void startScan(customRoot, minMb)}
              className="inline-flex items-center gap-1.5 rounded-xl bg-blue-600 px-4 py-2 text-xs font-semibold text-white shadow-sm shadow-blue-600/25 hover:bg-blue-700"
            >
              <Search className="h-4 w-4" />
              Quét ngay
            </button>
          )}
        </div>

        {/* Category Filter Tabs + Search + Bulk CTA */}
        {scanResults.length > 0 && (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-1 rounded-xl bg-slate-200/70 p-1 dark:bg-slate-900/80">
              {CATEGORIES.map((c) => {
                const count =
                  c.key === "ALL"
                    ? scanResults.length
                    : scanResults.filter((r) => r.category === c.key).length;
                if (c.key !== "ALL" && count === 0) return null;
                return (
                  <button
                    key={c.key}
                    type="button"
                    onClick={() => setActiveCategory(c.key)}
                    className={cn(
                      "rounded-lg px-2.5 py-1 text-xs font-semibold transition",
                      activeCategory === c.key
                        ? "bg-white text-blue-700 shadow-xs dark:bg-[#1e2636] dark:text-blue-300"
                        : "text-slate-600 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-200"
                    )}
                  >
                    {c.label}{" "}
                    <span className="ml-0.5 opacity-60 tabular-nums">{count}</span>
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-2">
              <div className="flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-2.5 py-1.5 dark:border-slate-700 dark:bg-[#131823]">
                <Search className="h-3.5 w-3.5 text-slate-400" />
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="Lọc theo tên..."
                  className="w-36 bg-transparent text-xs text-slate-800 focus:outline-none dark:text-slate-200"
                />
              </div>

              {selected.size > 0 && (
                <button
                  type="button"
                  onClick={() => void handleQueueSelected()}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-3.5 py-1.5 text-xs font-semibold text-white shadow-sm hover:bg-emerald-700"
                >
                  <span>
                    Chuyển {selected.size} mục ({formatBytes(selectedBytes)}) →{" "}
                    {targetRoot.slice(0, 2)}
                  </span>
                  <ArrowRight className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>
        )}

        {/* Results List */}
        {isScanning ? (
          <div className="surface-card flex flex-col items-center justify-center gap-3 rounded-2xl py-16">
            <Loader2 className="h-7 w-7 animate-spin text-blue-600 dark:text-blue-400" />
            <p className="text-sm font-semibold text-slate-800 dark:text-slate-100">
              Đang quét song song bằng Win32 FindFirstFileExW...
            </p>
            <p className="font-mono text-xs text-slate-400">{customRoot}</p>
          </div>
        ) : filtered.length === 0 ? (
          <div className="surface-card rounded-2xl px-6 py-14 text-center space-y-1.5">
            <p className="text-sm font-semibold text-slate-700 dark:text-slate-200">
              Chưa có mục nào hiển thị
            </p>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Chọn một thẻ <strong>Quét nhanh</strong> phía trên hoặc bấm <strong>Quét ngay</strong> để khám phá dung lượng chiếm dụng.
            </p>
          </div>
        ) : (
          <div className="space-y-2">
            <div className="flex items-center justify-between px-1 text-[11px] font-medium text-slate-500 dark:text-slate-400 tabular-nums">
              <span>
                Hiển thị {filtered.length} mục lớn • Tổng {formatBytes(totalFoundBytes)}
              </span>
              <span>Mẹo: Kéo biểu tượng ⋮⋮ thả thẳng lên thẻ ổ D: phía trên</span>
            </div>
            {filtered.map((item) => (
              <DraggableCandidateRow
                key={item.path}
                item={item}
                maxBytes={maxBytes}
                checked={selected.has(item.path)}
                onToggle={() => {
                  const next = new Set(selected);
                  if (next.has(item.path)) next.delete(item.path);
                  else next.add(item.path);
                  setSelected(next);
                }}
                onAddSingle={() => {
                  void addDroppedPaths([item.path]).then(() => {
                    pushToast("success", `Đã thêm "${item.name}" vào hàng đợi.`);
                  });
                }}
              />
            ))}
          </div>
        )}
      </div>

      {/* Crisp Floating Ghost Pill while dragging via PointerSensor */}
      <DragOverlay dropAnimation={null}>
        {draggingItem ? (
          <div className="inline-flex items-center gap-2.5 rounded-xl border border-blue-500 bg-white/95 px-3.5 py-2 shadow-2xl shadow-blue-600/20 backdrop-blur-md dark:bg-[#131823]/95">
            <Folder className="h-4 w-4 text-blue-600 dark:text-blue-400" />
            <span className="text-xs font-bold text-slate-900 dark:text-white">
              {draggingItem.name}
            </span>
            <span className="rounded-md bg-blue-500/12 px-2 py-0.5 text-[11px] font-semibold tabular-nums text-blue-700 dark:text-blue-300">
              {formatBytes(draggingItem.sizeBytes)}
            </span>
          </div>
        ) : null}
      </DragOverlay>
    </DndContext>
  );
}
