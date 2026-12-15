import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  ArrowRight,
  Ban,
  CheckCircle2,
  File as FileIcon,
  Folder,
  FolderCog,
  Link2,
  Loader2,
  Lock,
  Pencil,
  Trash2,
  X,
} from "lucide-react";
import {
  baseName,
  cn,
  extractDriveLetter,
  formatBytes,
  modeLabel,
  modeShortHint,
  parentPath,
} from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { DraftQueueItem, MoveMode } from "../types";

function ItemEmblem({ item }: { item: DraftQueueItem }) {
  if (!item.isDir) {
    return (
      <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300">
        <FileIcon className="h-4.5 w-4.5" />
      </div>
    );
  }
  if (item.mode === "KNOWN_FOLDER") {
    return (
      <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-indigo-500/12 text-indigo-600 dark:bg-indigo-400/15 dark:text-indigo-300">
        <FolderCog className="h-4.5 w-4.5" />
      </div>
    );
  }
  if (item.mode === "JUNCTION") {
    return (
      <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-blue-500/12 text-blue-600 dark:bg-blue-400/15 dark:text-blue-300">
        <Link2 className="h-4.5 w-4.5" />
      </div>
    );
  }
  return (
    <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300">
      <Folder className="h-4.5 w-4.5" />
    </div>
  );
}

export function QueueList() {
  const lang = useLanguage();
  const isEn = lang === "en";
  const drives = useAppStore((s) => s.drives);
  const draftQueue = useAppStore((s) => s.draftQueue);
  const removeDraftItem = useAppStore((s) => s.removeDraftItem);
  const clearDraftQueue = useAppStore((s) => s.clearDraftQueue);
  const updateDraftMode = useAppStore((s) => s.updateDraftMode);
  const updateDraftTarget = useAppStore((s) => s.updateDraftTarget);
  const acknowledgeDraftWarning = useAppStore((s) => s.acknowledgeDraftWarning);
  const openLockModal = useAppStore((s) => s.openLockModal);

  const runnableItems = draftQueue.filter((i) => i.safetyStatus !== "BLOCKED");
  const totalRunnableBytes = runnableItems.reduce(
    (acc, i) => acc + (i.sizeBytes ?? 0),
    0
  );

  const handleBrowseItemTarget = async (item: DraftQueueItem) => {
    const picked = await pickSingleFolder(
      isEn
        ? `Choose destination parent folder for ${baseName(item.sourcePath)}`
        : `Chọn thư mục cha đích cho ${baseName(item.sourcePath)}`
    );
    if (!picked) return;
    const sep = picked.endsWith("\\") ? "" : "\\";
    await updateDraftTarget(item.id, `${picked}${sep}${baseName(item.sourcePath)}`);
  };

  if (draftQueue.length === 0) {
    return null;
  }

  return (
    <section className="space-y-3">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <h3 className="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
            {isEn ? "Relocation Queue" : "Hàng đợi di chuyển"}
          </h3>
          <span className="rounded-full bg-slate-200/80 px-2.5 py-0.5 text-[11px] font-semibold tabular-nums text-slate-700 dark:bg-slate-800 dark:text-slate-300">
            {draftQueue.length} {isEn ? "items" : "mục"} • {formatBytes(totalRunnableBytes)}
          </span>
        </div>

        <button
          type="button"
          onClick={clearDraftQueue}
          className="inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-medium text-slate-500 hover:bg-rose-50 hover:text-rose-600 dark:text-slate-400 dark:hover:bg-rose-950/40 dark:hover:text-rose-400 transition"
        >
          <Trash2 className="h-3.5 w-3.5" />
          {isEn ? "Clear All" : "Xóa tất cả"}
        </button>
      </div>

      <div className="space-y-2.5">
        <AnimatePresence initial={false}>
          {draftQueue.map((item) => {
            const isBlocked = item.safetyStatus === "BLOCKED";
            const isWarning = item.safetyStatus === "WARNING";
            const hasLocks = item.lockingProcesses.length > 0;

            const selectableModes = (
              ["JUNCTION", "KNOWN_FOLDER", "STANDARD"] as MoveMode[]
            ).filter((m) => {
              if (m === "KNOWN_FOLDER") {
                return item.knownFolderGuid !== null || item.mode === "KNOWN_FOLDER";
              }
              if (m === "JUNCTION") return item.isDir;
              return true;
            });

            return (
              <motion.div
                key={item.id}
                layout
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.98 }}
                transition={{ duration: 0.18 }}
                className={cn(
                  "surface-card rounded-2xl p-4 transition-colors",
                  isBlocked
                    ? "!border-rose-300/90 !bg-rose-50/50 dark:!border-rose-800/70 dark:!bg-rose-950/20"
                    : isWarning
                      ? "!border-amber-300/90 dark:!border-amber-700/70"
                      : ""
                )}
              >
                <div className="flex items-start gap-3.5">
                  <ItemEmblem item={item} />

                  <div className="min-w-0 flex-1 space-y-2.5">
                    {/* Row 1: Title + Size + Status + Remove */}
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2 min-w-0">
                        <span className="truncate text-sm font-bold text-slate-900 dark:text-white">
                          {baseName(item.sourcePath)}
                        </span>
                        {item.sizeCalculating ? (
                          <span className="inline-flex items-center gap-1 rounded-full bg-slate-100 px-2.5 py-0.5 text-[11px] text-slate-500 dark:bg-slate-800 dark:text-slate-400">
                            <Loader2 className="h-3 w-3 animate-spin" />
                            {isEn ? "Calculating size..." : "Đang quét dung lượng..."}
                          </span>
                        ) : (
                          <span className="rounded-full bg-slate-100 px-2.5 py-0.5 text-[11px] font-semibold tabular-nums text-slate-700 dark:bg-slate-800 dark:text-slate-200">
                            {formatBytes(item.sizeBytes ?? 0)}
                            {item.fileCount !== null && item.isDir
                              ? ` • ${item.fileCount.toLocaleString()} ${isEn ? "files" : "tệp"}`
                              : ""}
                          </span>
                        )}
                      </div>

                      <div className="flex items-center gap-2">
                        {hasLocks ? (
                          <button
                            type="button"
                            onClick={() =>
                              openLockModal({
                                sourcePath: item.sourcePath,
                                jobId: null,
                                processes: item.lockingProcesses,
                              })
                            }
                            className="inline-flex items-center gap-1.5 rounded-full bg-amber-500/15 px-3 py-1 text-xs font-semibold text-amber-800 hover:bg-amber-500/25 dark:text-amber-300 transition"
                          >
                            <Lock className="h-3.5 w-3.5" />
                            {item.lockingProcesses[0].name}{" "}
                            {isEn ? "locking" : "đang khóa"}
                            {item.lockingProcesses.length > 1
                              ? ` (+${item.lockingProcesses.length - 1})`
                              : ""}
                          </button>
                        ) : isBlocked ? (
                          <span className="inline-flex items-center gap-1 rounded-full bg-rose-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-rose-700 dark:text-rose-300">
                            <Ban className="h-3 w-3" />
                            {isEn ? "Safety Blocked" : "Đã chặn bảo vệ"}
                          </span>
                        ) : !isWarning ? (
                          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/12 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-400">
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            {isEn ? "Ready" : "Sẵn sàng"}
                          </span>
                        ) : null}

                        <button
                          type="button"
                          onClick={() => removeDraftItem(item.id)}
                          className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200 transition"
                          title={isEn ? "Remove from queue" : "Gỡ khỏi hàng đợi"}
                        >
                          <X className="h-4 w-4" />
                        </button>
                      </div>
                    </div>

                    {/* Row 2: Visual Path Route + Quick Multi-Drive Target Switcher */}
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-slate-50/90 px-3 py-2 text-xs dark:bg-slate-900/60">
                      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
                        <span
                          className="truncate max-w-[44%] font-mono text-[11px] text-slate-600 dark:text-slate-300"
                          title={item.sourcePath}
                        >
                          {parentPath(item.sourcePath)}\
                          <strong className="text-slate-900 dark:text-white">
                            {baseName(item.sourcePath)}
                          </strong>
                        </span>
                        <ArrowRight className="h-3.5 w-3.5 shrink-0 text-blue-500" />
                        <button
                          type="button"
                          onClick={() => void handleBrowseItemTarget(item)}
                          className="group/dst inline-flex min-w-0 max-w-[48%] items-center gap-1.5 rounded-md px-1.5 py-0.5 font-mono text-[11px] font-medium text-blue-700 hover:bg-blue-500/10 dark:text-blue-300 transition"
                          title={
                            isEn
                              ? "Click to customize target path for this item"
                              : "Bấm để đổi đường dẫn đích riêng cho mục này"
                          }
                        >
                          <span className="truncate">{item.targetPath}</span>
                          <Pencil className="h-3 w-3 shrink-0 opacity-45 group-hover/dst:opacity-100" />
                        </button>
                      </div>

                      {drives.length >= 3 && (
                        <div className="flex shrink-0 items-center gap-1">
                          {drives
                            .filter(
                              (d) =>
                                d.letter !== extractDriveLetter(item.sourcePath)
                            )
                            .map((d) => {
                              const activeDrive =
                                extractDriveLetter(item.targetPath) === d.letter;
                              return (
                                <button
                                  key={d.letter}
                                  type="button"
                                  onClick={() =>
                                    void updateDraftTarget(
                                      item.id,
                                      `${d.letter}:\\DriveShift_Vault\\${baseName(item.sourcePath)}`
                                    )
                                  }
                                  className={cn(
                                    "rounded-md px-2 py-0.5 text-[10px] font-bold transition",
                                    activeDrive
                                      ? "bg-blue-600 text-white"
                                      : "bg-slate-200/80 text-slate-600 hover:bg-slate-300 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-slate-700"
                                  )}
                                  title={
                                    isEn
                                      ? `Target drive ${d.letter}: (${formatBytes(d.freeBytes)} free)`
                                      : `Đặt đích nhanh sang ổ ${d.letter}: (${formatBytes(d.freeBytes)} trống)`
                                  }
                                >
                                  {d.letter}:
                                </button>
                              );
                            })}
                        </div>
                      )}
                    </div>

                    {/* Row 3: Visual Segmented Mode Selector + Localized Hint */}
                    {!isBlocked && (
                      <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
                        <div className="inline-flex items-center gap-1 rounded-xl bg-slate-100/90 p-1 dark:bg-slate-900/80">
                          {selectableModes.map((m) => {
                            const active = item.mode === m;
                            return (
                              <button
                                key={m}
                                type="button"
                                onClick={() => void updateDraftMode(item.id, m)}
                                className={cn(
                                  "rounded-lg px-2.5 py-1 text-[11px] font-semibold transition",
                                  active
                                    ? "bg-white text-blue-700 shadow-xs dark:bg-[#1e2636] dark:text-blue-300"
                                    : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200"
                                )}
                              >
                                {modeLabel(m, lang)}
                              </button>
                            );
                          })}
                        </div>
                        <p className="text-[11px] text-slate-500 dark:text-slate-400">
                          {modeShortHint(item.mode, lang)}
                        </p>
                      </div>
                    )}

                    {/* Row 4: Safety issues / acknowledgements */}
                    {item.issues.length > 0 && (
                      <div className="space-y-1.5 pt-1">
                        {item.issues.map((issue, idx) => (
                          <div
                            key={`${issue.code}-${idx}`}
                            className={cn(
                              "flex items-start gap-2 rounded-xl px-3 py-2 text-xs",
                              issue.severity === "BLOCKED"
                                ? "bg-rose-500/10 text-rose-700 dark:text-rose-300"
                                : "bg-amber-500/10 text-amber-800 dark:text-amber-300"
                            )}
                          >
                            {issue.severity === "BLOCKED" ? (
                              <Ban className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                            ) : (
                              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                            )}
                            <div className="space-y-0.5">
                              <p className="font-semibold">{issue.message}</p>
                              {issue.suggestion && (
                                <p className="text-[11px] opacity-85">
                                  {issue.suggestion}
                                </p>
                              )}
                            </div>
                          </div>
                        ))}

                        {isWarning && !isBlocked && !item.warningAcknowledged && (
                          <label className="inline-flex cursor-pointer items-center gap-2 rounded-lg bg-amber-500/10 px-3 py-1.5 text-xs font-semibold text-amber-900 dark:text-amber-200">
                            <input
                              type="checkbox"
                              checked={item.warningAcknowledged}
                              onChange={() => acknowledgeDraftWarning(item.id)}
                              className="h-3.5 w-3.5 rounded accent-amber-600"
                            />
                            {isEn
                              ? "I understand this warning and still want to relocate this item"
                              : "Tôi đã hiểu cảnh báo và xác nhận vẫn di chuyển mục này"}
                          </label>
                        )}
                      </div>
                    )}
                  </div>
                </div>
              </motion.div>
            );
          })}
        </AnimatePresence>
      </div>
    </section>
  );
}
