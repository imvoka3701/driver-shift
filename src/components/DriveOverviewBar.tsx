import { useDroppable } from "@dnd-kit/core";
import { Check, HardDrive, RefreshCw, Usb } from "lucide-react";
import { cn, extractDriveLetter, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";
import type { DriveInfo, Language } from "../types";

interface DriveCardProps {
  drive: DriveInfo;
  freedBytes: number;
  addedBytes: number;
  keepSafetyBackup: boolean;
  isSelectedTarget: boolean;
  lang: Language;
  onSelectTarget: (drive: DriveInfo) => void;
  droppableEnabled?: boolean;
}

function DriveCard({
  drive,
  freedBytes,
  addedBytes,
  keepSafetyBackup,
  isSelectedTarget,
  lang,
  onSelectTarget,
  droppableEnabled,
}: DriveCardProps) {
  const isEn = lang === "en";
  const { isOver, setNodeRef } = useDroppable({
    id: `drive-drop-${drive.letter}`,
    data: { drive },
    disabled: !droppableEnabled,
  });

  const usedBytes = Math.max(0, drive.totalBytes - drive.freeBytes);
  const total = Math.max(1, drive.totalBytes);
  const usedPctNum = Math.round((usedBytes / total) * 100);

  const immediateFreed = keepSafetyBackup ? 0 : Math.min(freedBytes, usedBytes);
  const deferredFreed = keepSafetyBackup ? Math.min(freedBytes, usedBytes) : 0;

  const baseUsedPct = ((usedBytes - immediateFreed - deferredFreed) / total) * 100;
  const freedPct = (immediateFreed / total) * 100;
  const deferredPct = (deferredFreed / total) * 100;
  const addedPct = Math.min(
    (addedBytes / total) * 100,
    Math.max(0, 100 - (usedBytes / total) * 100)
  );

  const projectedFree = drive.freeBytes + immediateFreed - addedBytes;
  const isOverflow = projectedFree < 512 * 1024 * 1024 && addedBytes > 0;

  const kindBadge =
    drive.driveKind === "SSD"
      ? "NVMe / SSD"
      : drive.driveKind === "HDD"
        ? "HDD"
        : drive.driveKind === "REMOVABLE"
          ? "USB"
          : drive.driveKind === "NETWORK"
            ? isEn
              ? "Network"
              : "Mạng"
            : isEn
              ? "Drive"
              : "Ổ đĩa";

  return (
    <button
      ref={setNodeRef}
      type="button"
      onClick={() => onSelectTarget(drive)}
      className={cn(
        "surface-card group relative flex flex-col gap-3 rounded-2xl p-4 text-left transition-all duration-200",
        "hover:-translate-y-0.5 hover:border-slate-300/90 dark:hover:border-slate-600/80",
        isOver
          ? "!border-blue-500 ring-2 ring-blue-500/35 scale-[1.015] bg-blue-50/70 dark:bg-blue-950/35"
          : isSelectedTarget
            ? "!border-blue-500/75 ring-1 ring-blue-500/25"
            : ""
      )}
    >
      {/* Top header */}
      <div className="flex items-start justify-between gap-2.5">
        <div className="flex items-center gap-3 min-w-0">
          <div
            className={cn(
              "relative flex h-10 w-10 shrink-0 items-center justify-center rounded-xl font-bold text-sm transition-colors",
              drive.isSystemDrive
                ? "bg-indigo-500/12 text-indigo-600 dark:bg-indigo-400/15 dark:text-indigo-300"
                : isSelectedTarget
                  ? "bg-blue-600 text-white shadow-sm shadow-blue-600/30"
                  : "bg-slate-100 text-slate-700 dark:bg-slate-800 dark:text-slate-200"
            )}
          >
            {drive.driveKind === "REMOVABLE" ? (
              <Usb className="h-4.5 w-4.5" />
            ) : (
              <span className="tracking-tight">{drive.letter}:</span>
            )}
            {isSelectedTarget && (
              <span className="absolute -right-1 -top-1 flex h-4 w-4 items-center justify-center rounded-full bg-emerald-500 text-white ring-2 ring-white dark:ring-[#131823]">
                <Check className="h-2.5 w-2.5 stroke-[3]" />
              </span>
            )}
          </div>

          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <span className="truncate text-sm font-semibold text-slate-900 dark:text-white">
                {drive.label ||
                  (drive.isSystemDrive
                    ? isEn
                      ? "System Drive"
                      : "Ổ Hệ thống"
                    : isEn
                      ? "Data Drive"
                      : "Ổ Dữ liệu")}
              </span>
              {isSelectedTarget && (
                <span className="shrink-0 rounded-full bg-blue-500/12 px-2 py-0.5 text-[10px] font-semibold text-blue-700 dark:bg-blue-400/15 dark:text-blue-300">
                  {isEn ? "Target" : "Ổ đích"}
                </span>
              )}
            </div>
            <div className="mt-0.5 flex items-center gap-1.5 text-[11px] text-slate-500 dark:text-slate-400">
              <span className="inline-flex items-center gap-1">
                <HardDrive className="h-3 w-3 opacity-70" />
                {kindBadge}
              </span>
              <span className="opacity-40">•</span>
              <span className="font-medium">{drive.fileSystem}</span>
              {!drive.supportsJunction && (
                <span className="text-amber-600 dark:text-amber-400">• Standard</span>
              )}
            </div>
          </div>
        </div>

        <div className="shrink-0 text-right tabular-nums">
          <p className="text-xs font-semibold text-slate-700 dark:text-slate-200">
            {usedPctNum}%
          </p>
          <p className="text-[10px] text-slate-400">{formatBytes(drive.totalBytes)}</p>
        </div>
      </div>

      {/* Multi-segment animated capacity bar */}
      <div className="h-2 w-full overflow-hidden rounded-full bg-slate-200/85 dark:bg-slate-800/90 flex gap-[1px]">
        <div
          className={cn(
            "h-full rounded-l-full transition-all duration-500 ease-out",
            usedPctNum >= 88
              ? "bg-amber-500"
              : "bg-slate-600 dark:bg-slate-400"
          )}
          style={{ width: `${Math.max(0, Math.min(100, baseUsedPct))}%` }}
        />
        {freedPct > 0 && (
          <div
            className="h-full bg-emerald-500 transition-all duration-500 ease-out"
            style={{ width: `${freedPct}%` }}
            title={`${isEn ? "Will free" : "Sẽ giải phóng"}: ${formatBytes(immediateFreed)}`}
          />
        )}
        {deferredPct > 0 && (
          <div
            className="h-full bg-amber-400 transition-all duration-500 ease-out"
            style={{ width: `${deferredPct}%` }}
            title={`${isEn ? "Frees after purging 24h backup" : "Giải phóng sau khi dọn bản dự phòng 24h"}: ${formatBytes(deferredFreed)}`}
          />
        )}
        {addedPct > 0 && (
          <div
            className={cn(
              "h-full transition-all duration-500 ease-out",
              isOverflow ? "bg-rose-500" : "bg-blue-500"
            )}
            style={{ width: `${addedPct}%` }}
            title={`${isEn ? "Will add" : "Sẽ tăng thêm"}: ${formatBytes(addedBytes)}`}
          />
        )}
      </div>

      {/* Bottom Before -> After readout */}
      <div className="flex items-center justify-between gap-2 text-xs tabular-nums">
        <div className="flex items-center gap-1.5 text-slate-500 dark:text-slate-400">
          <span>{isEn ? "Free" : "Trống"}</span>
          <strong className="font-semibold text-slate-900 dark:text-slate-100">
            {formatBytes(drive.freeBytes)}
          </strong>
          {(immediateFreed > 0 || addedBytes > 0) && (
            <>
              <span className="text-slate-400">→</span>
              <strong
                className={cn(
                  "font-bold",
                  isOverflow
                    ? "text-rose-600 dark:text-rose-400"
                    : immediateFreed > addedBytes
                      ? "text-emerald-600 dark:text-emerald-400"
                      : "text-blue-600 dark:text-blue-400"
                )}
              >
                {formatBytes(Math.max(0, projectedFree))}
              </strong>
            </>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          {immediateFreed > 0 && (
            <span className="rounded-md bg-emerald-500/12 px-1.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-400">
              +{formatBytes(immediateFreed)}
            </span>
          )}
          {deferredFreed > 0 && (
            <span
              className="rounded-md bg-amber-500/12 px-1.5 py-0.5 text-[11px] font-semibold text-amber-700 dark:text-amber-300"
              title={
                isEn
                  ? "Frees after purging 24h backup in Link Vault"
                  : "Giải phóng sau khi bấm Dọn dự phòng 24h trong Vault"
              }
            >
              ⏳ +{formatBytes(deferredFreed)}
            </span>
          )}
          {addedBytes > 0 && (
            <span
              className={cn(
                "rounded-md px-1.5 py-0.5 text-[11px] font-semibold",
                isOverflow
                  ? "bg-rose-500/15 text-rose-700 dark:text-rose-300"
                  : "bg-blue-500/12 text-blue-700 dark:text-blue-300"
              )}
            >
              -{formatBytes(addedBytes)}
            </span>
          )}
        </div>
      </div>

      {isOver && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center rounded-2xl bg-blue-600/12 backdrop-blur-[1px]">
          <span className="rounded-full bg-blue-600 px-3.5 py-1.5 text-xs font-semibold text-white shadow-lg shadow-blue-600/30">
            {isEn
              ? `Drop here to move to ${drive.letter}:`
              : `Thả vào đây để chuyển sang ổ ${drive.letter}:`}
          </span>
        </div>
      )}
    </button>
  );
}

export function DriveOverviewBar({ droppableEnabled = false }: { droppableEnabled?: boolean }) {
  const lang = useLanguage();
  const isEn = lang === "en";
  const drives = useAppStore((s) => s.drives);
  const draftQueue = useAppStore((s) => s.draftQueue);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const keepSafetyBackup = useAppStore((s) => s.keepSafetyBackup);
  const retargetAllDraftItems = useAppStore((s) => s.retargetAllDraftItems);
  const refreshDrives = useAppStore((s) => s.refreshDrives);

  const selectedTargetLetter = extractDriveLetter(targetRoot);

  const freedByDrive: Record<string, number> = {};
  const addedByDrive: Record<string, number> = {};

  for (const item of draftQueue) {
    if (item.safetyStatus === "BLOCKED" || !item.sizeBytes) continue;
    const srcL = extractDriveLetter(item.sourcePath);
    const dstL = extractDriveLetter(item.targetPath);
    if (srcL && dstL && srcL !== dstL) {
      freedByDrive[srcL] = (freedByDrive[srcL] || 0) + item.sizeBytes;
      addedByDrive[dstL] = (addedByDrive[dstL] || 0) + item.sizeBytes;
    }
  }

  const hasPreview = Object.keys(freedByDrive).length > 0 || Object.keys(addedByDrive).length > 0;

  return (
    <section className="space-y-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-3">
          <h2 className="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
            {droppableEnabled
              ? isEn
                ? "Target Drive Cards (Drop scanned items here)"
                : "Thẻ Ổ đĩa Đích (Kéo mục quét thả vào đây)"
              : isEn
                ? "Drive Status"
                : "Trạng thái Ổ đĩa"}
          </h2>
          {hasPreview && (
            <div className="hidden sm:flex items-center gap-3 text-[11px] text-slate-500 dark:text-slate-400">
              <span className="inline-flex items-center gap-1.5">
                <span className="h-2 w-2 rounded-full bg-emerald-500" />
                {isEn ? "Will free" : "Sẽ giải phóng"}
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="h-2 w-2 rounded-full bg-blue-500" />
                {isEn ? "Incoming" : "Sẽ nhận thêm"}
              </span>
            </div>
          )}
        </div>

        <button
          type="button"
          onClick={() => void refreshDrives()}
          className="inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-medium text-slate-500 hover:bg-slate-200/70 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100 transition"
          title={isEn ? "Refresh real free space" : "Cập nhật dung lượng trống thực tế"}
        >
          <RefreshCw className="h-3.5 w-3.5" />
          {isEn ? "Refresh" : "Làm mới"}
        </button>
      </div>

      <div
        className={cn(
          "grid grid-cols-1 gap-3 sm:grid-cols-2",
          drives.length >= 4
            ? "lg:grid-cols-3 xl:grid-cols-4"
            : drives.length === 3
              ? "lg:grid-cols-3"
              : "lg:grid-cols-2"
        )}
      >
        {drives.map((drive) => (
          <DriveCard
            key={drive.letter}
            drive={drive}
            freedBytes={freedByDrive[drive.letter] || 0}
            addedBytes={addedByDrive[drive.letter] || 0}
            keepSafetyBackup={keepSafetyBackup}
            isSelectedTarget={selectedTargetLetter === drive.letter}
            lang={lang}
            droppableEnabled={droppableEnabled}
            onSelectTarget={(d) =>
              void retargetAllDraftItems(`${d.letter}:\\DriveShift_Vault`)
            }
          />
        ))}
      </div>
    </section>
  );
}
