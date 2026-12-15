import { useMemo, useState } from "react";
import { Plus } from "lucide-react";
import { categoryLabel, cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import type { ScanCategory, ScannedCandidate } from "../types";

interface TreemapTile {
  item: ScannedCandidate;
  x: number;
  y: number;
  w: number;
  h: number;
  pct: number;
}

function worstAspectRatio(row: number[], shortSide: number): number {
  if (row.length === 0 || shortSide <= 0) return Infinity;
  const sum = row.reduce((a, b) => a + b, 0);
  if (sum <= 0) return Infinity;
  const maxVal = Math.max(...row);
  const minVal = Math.min(...row);
  const s2 = shortSide * shortSide;
  return Math.max((s2 * maxVal) / (sum * sum), (sum * sum) / (s2 * minVal));
}

/**
 * Pure squarified treemap layout operating in normalized [0..100] percentage space.
 * Produces low-aspect-ratio rectangles ideal for responsive CSS absolute positioning.
 */
function layoutSquarified(
  items: ScannedCandidate[],
  totalBytes: number
): TreemapTile[] {
  if (items.length === 0 || totalBytes <= 0) return [];

  const sorted = [...items]
    .filter((i) => i.sizeBytes > 0)
    .sort((a, b) => b.sizeBytes - a.sizeBytes)
    .slice(0, 28);

  const visibleSum = sorted.reduce((s, i) => s + i.sizeBytes, 0);
  if (visibleSum <= 0) return [];

  const totalArea = 100 * 100;
  const remaining = sorted.map((item) => ({
    item,
    area: (item.sizeBytes / visibleSum) * totalArea,
    pct: (item.sizeBytes / totalBytes) * 100,
  }));

  const out: TreemapTile[] = [];
  let x = 0;
  let y = 0;
  let w = 100;
  let h = 100;

  let idx = 0;
  while (idx < remaining.length && w > 0.01 && h > 0.01) {
    const horizontal = w >= h;
    const shortSide = horizontal ? h : w;

    const row: typeof remaining = [remaining[idx]];
    const rowAreas: number[] = [remaining[idx].area];
    idx += 1;

    while (idx < remaining.length) {
      const candidateArea = remaining[idx].area;
      const curWorst = worstAspectRatio(rowAreas, shortSide);
      const nextWorst = worstAspectRatio([...rowAreas, candidateArea], shortSide);
      if (nextWorst <= curWorst) {
        row.push(remaining[idx]);
        rowAreas.push(candidateArea);
        idx += 1;
      } else {
        break;
      }
    }

    const rowSum = rowAreas.reduce((a, b) => a + b, 0);
    const thickness = shortSide > 0 ? rowSum / shortSide : 0;

    let offset = 0;
    for (const entry of row) {
      const length = thickness > 0 ? entry.area / thickness : 0;
      if (horizontal) {
        out.push({
          item: entry.item,
          x,
          y: y + offset,
          w: thickness,
          h: length,
          pct: entry.pct,
        });
      } else {
        out.push({
          item: entry.item,
          x: x + offset,
          y,
          w: length,
          h: thickness,
          pct: entry.pct,
        });
      }
      offset += length;
    }

    if (horizontal) {
      x += thickness;
      w = Math.max(0, w - thickness);
    } else {
      y += thickness;
      h = Math.max(0, h - thickness);
    }
  }

  return out;
}

function tilePalette(cat: ScanCategory, selected: boolean): string {
  const ring = selected
    ? "ring-2 ring-white dark:ring-white shadow-lg z-10 brightness-110"
    : "hover:brightness-110";
  switch (cat) {
    case "PERSONAL_KNOWN_FOLDER":
      return cn(
        "bg-gradient-to-br from-indigo-600/90 to-violet-700/90 border-indigo-400/35",
        ring
      );
    case "SAFE_APP_DATA":
      return cn(
        "bg-gradient-to-br from-blue-600/90 to-sky-700/90 border-sky-400/35",
        ring
      );
    case "DEV_PROJECT_OR_TOOL":
      return cn(
        "bg-gradient-to-br from-emerald-600/90 to-teal-700/90 border-emerald-400/35",
        ring
      );
    case "LARGE_STANDALONE_FILE":
      return cn(
        "bg-gradient-to-br from-amber-600/90 to-orange-700/90 border-amber-400/35",
        ring
      );
    case "OTHER_FOLDER":
      return cn(
        "bg-gradient-to-br from-slate-600/90 to-slate-700/90 border-slate-400/30",
        ring
      );
  }
}

interface StorageTreemapProps {
  items: ScannedCandidate[];
  selectedPaths: Set<string>;
  onToggleSelect: (path: string) => void;
  onAddSingle: (item: ScannedCandidate) => void;
}

export function StorageTreemap({
  items,
  selectedPaths,
  onToggleSelect,
  onAddSingle,
}: StorageTreemapProps) {
  const lang = useLanguage();
  const [hovered, setHovered] = useState<TreemapTile | null>(null);

  const totalBytes = useMemo(
    () => items.reduce((s, i) => s + i.sizeBytes, 0),
    [items]
  );

  const tiles = useMemo(
    () => layoutSquarified(items, totalBytes),
    [items, totalBytes]
  );

  if (tiles.length === 0) return null;

  return (
    <div className="surface-card rounded-2xl p-3.5 space-y-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
        <div className="flex flex-wrap items-center gap-3 text-slate-500 dark:text-slate-400">
          <span className="font-bold text-slate-800 dark:text-slate-100">
            {lang === "en" ? "Visual Storage Treemap" : "Bản đồ khối dung lượng (Treemap)"}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-xs bg-blue-500" />
            {lang === "en" ? "Apps" : "Ứng dụng"}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-xs bg-emerald-500" />
            {lang === "en" ? "Dev / Code" : "Code & Dev"}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-xs bg-indigo-500" />
            {lang === "en" ? "Personal" : "Cá nhân"}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-xs bg-amber-500" />
            {lang === "en" ? "Large Files" : "Tệp lớn"}
          </span>
        </div>
        <span className="text-[10.5px] text-slate-400">
          {lang === "en"
            ? "Click a block to select • Double-click to queue for Move"
            : "Bấm khối để chọn • Bấm đúp để đưa vào Hàng đợi"}
        </span>
      </div>

      {/* Squarified proportional map */}
      <div className="relative h-64 sm:h-72 w-full overflow-hidden rounded-xl bg-slate-900/15 dark:bg-black/35">
        {tiles.map((tile) => {
          const isSelected = selectedPaths.has(tile.item.path);
          const showTitle = tile.w >= 11 && tile.h >= 13;
          const showSize = tile.w >= 12 && tile.h >= 21;
          return (
            <button
              key={tile.item.path}
              type="button"
              onMouseEnter={() => setHovered(tile)}
              onMouseLeave={() => setHovered((h) => (h?.item.path === tile.item.path ? null : h))}
              onClick={() => onToggleSelect(tile.item.path)}
              onDoubleClick={() => onAddSingle(tile.item)}
              style={{
                left: `${tile.x}%`,
                top: `${tile.y}%`,
                width: `${tile.w}%`,
                height: `${tile.h}%`,
              }}
              className={cn(
                "absolute box-border flex flex-col justify-between overflow-hidden rounded-[6px] border p-2 text-left text-white transition-all duration-150 cursor-pointer",
                tilePalette(tile.item.category, isSelected)
              )}
              title={`${tile.item.name} — ${formatBytes(tile.item.sizeBytes)} (${tile.pct.toFixed(1)}%)\n${tile.item.path}`}
            >
              {showTitle && (
                <span className="truncate text-[11px] font-bold leading-tight drop-shadow-xs">
                  {tile.item.name}
                </span>
              )}
              {showSize && (
                <span className="truncate text-[10px] font-semibold tabular-nums text-white/85">
                  {formatBytes(tile.item.sizeBytes)} • {tile.pct.toFixed(0)}%
                </span>
              )}
            </button>
          );
        })}
      </div>

      {/* Live Hover Inspection Strip */}
      <div className="flex min-h-[28px] flex-wrap items-center justify-between gap-2 rounded-xl bg-slate-50/90 px-3 py-1.5 text-[11px] dark:bg-slate-900/70">
        {hovered ? (
          <>
            <div className="flex min-w-0 flex-1 items-center gap-2">
              <span className="font-bold text-slate-900 dark:text-white truncate">
                {hovered.item.name}
              </span>
              <span className="rounded bg-slate-200/80 px-1.5 py-0.5 text-[10px] font-semibold text-slate-700 dark:bg-slate-800 dark:text-slate-300">
                {categoryLabel(hovered.item.category, lang)}
              </span>
              <span className="truncate font-mono text-[10.5px] text-slate-400">
                {hovered.item.path}
              </span>
            </div>
            <div className="flex shrink-0 items-center gap-2.5 tabular-nums">
              <span className="font-bold text-blue-600 dark:text-blue-400">
                {formatBytes(hovered.item.sizeBytes)} ({hovered.pct.toFixed(1)}%)
              </span>
              <button
                type="button"
                onClick={() => onAddSingle(hovered.item)}
                className="inline-flex items-center gap-1 rounded-lg bg-blue-600 px-2 py-0.5 text-[10.5px] font-semibold text-white hover:bg-blue-700"
              >
                <Plus className="h-3 w-3" />
                {lang === "en" ? "Queue" : "Thêm"}
              </button>
            </div>
          </>
        ) : (
          <span className="text-slate-400">
            {lang === "en"
              ? `Showing top ${tiles.length} largest items (${formatBytes(totalBytes)} total). Hover any block to inspect.`
              : `Hiển thị ${tiles.length} khối dung lượng lớn nhất (tổng ${formatBytes(totalBytes)}). Di chuột vào từng ô để xem chi tiết.`}
          </span>
        )}
      </div>
    </div>
  );
}
