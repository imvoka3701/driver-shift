import {
  FolderOpen,
  Link2,
  Play,
  RotateCcw,
  ShieldCheck,
  ShieldHalf,
} from "lucide-react";
import { DriveOverviewBar } from "../components/DriveOverviewBar";
import { DropZone } from "../components/DropZone";
import { QueueList } from "../components/QueueList";
import { formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";

interface MovePageProps {
  isDragOver: boolean;
}

export function MovePage({ isDragOver }: MovePageProps) {
  const isEn = useLanguage() === "en";
  const targetRoot = useAppStore((s) => s.targetRoot);
  const setTargetRoot = useAppStore((s) => s.setTargetRoot);
  const verifyLevel = useAppStore((s) => s.verifyLevel);
  const setVerifyLevel = useAppStore((s) => s.setVerifyLevel);
  const keepSafetyBackup = useAppStore((s) => s.keepSafetyBackup);
  const setKeepSafetyBackup = useAppStore((s) => s.setKeepSafetyBackup);
  const draftQueue = useAppStore((s) => s.draftQueue);
  const isQueueRunning = useAppStore((s) => s.isQueueRunning);
  const addDroppedPaths = useAppStore((s) => s.addDroppedPaths);
  const startTransferQueue = useAppStore((s) => s.startTransferQueue);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);

  const runnableItems = draftQueue.filter((i) => i.safetyStatus !== "BLOCKED");
  const totalBytes = runnableItems.reduce((s, i) => s + (i.sizeBytes ?? 0), 0);
  const hasItems = draftQueue.length > 0;

  const handleBrowseTarget = async () => {
    const picked = await pickSingleFolder(
      isEn
        ? "Select default destination Vault folder"
        : "Chọn thư mục đích mặc định (Vault)"
    );
    if (picked) setTargetRoot(picked);
  };

  return (
    <div className="space-y-6">
      {/* Page Title & Destination Vault Selector */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h2 className="text-xl font-bold tracking-tight text-slate-900 dark:text-white">
            {isEn
              ? "Relocate & Free Up Drive Space"
              : "Di chuyển & Giải phóng ổ đĩa"}
          </h2>
          <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
            {isEn
              ? "Drag & drop apps, code projects, or data folders to move them onto another drive without breaking shortcuts or settings."
              : "Kéo-thả ứng dụng, dự án code hoặc thư mục dữ liệu để chuyển sang ổ phụ mà không ảnh hưởng hoạt động."}
          </p>
        </div>

        {/* Inline Target Root Pill */}
        <div className="surface-card flex items-center gap-2 rounded-xl px-3 py-1.5">
          <span className="text-[11px] font-semibold text-slate-500 dark:text-slate-400">
            {isEn ? "Vault Target:" : "Kho đích:"}
          </span>
          <input
            type="text"
            value={targetRoot}
            onChange={(e) => setTargetRoot(e.target.value)}
            className="w-48 sm:w-56 bg-transparent font-mono text-xs font-medium text-slate-800 focus:outline-none dark:text-slate-100"
            placeholder="D:\DriveShift_Vault"
          />
          <button
            type="button"
            onClick={() => void handleBrowseTarget()}
            className="inline-flex items-center gap-1 rounded-lg bg-slate-100 px-2.5 py-1 text-[11px] font-semibold text-slate-700 hover:bg-slate-200 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700 transition"
          >
            <FolderOpen className="h-3.5 w-3.5 text-blue-600 dark:text-blue-400" />
            {isEn ? "Change" : "Đổi"}
          </button>
        </div>
      </div>

      {/* Drives Overview */}
      <DriveOverviewBar />

      {/* Native Drag & Drop Hero / Compact Strip */}
      <DropZone
        isDragOver={isDragOver}
        compact={hasItems}
        onPathsSelected={(paths) => void addDroppedPaths(paths)}
        onOpenScanner={() => {
          setActiveTab("cockpit");
          setCockpitSubTab("scanner");
        }}
      />

      {/* Compact Engineering Trust Strip (no rainbow pastel cards) */}
      {!hasItems && (
        <div className="surface-card grid grid-cols-1 divide-y divide-[var(--border-subtle)] rounded-xl md:grid-cols-3 md:divide-x md:divide-y-0">
          <div className="p-4 space-y-1">
            <div className="flex items-center gap-2 text-[12px] font-bold text-[var(--text-primary)]">
              <ShieldCheck className="h-3.5 w-3.5 text-[var(--ok)]" />
              <span>
                {isEn
                  ? "BLAKE3 Disk Re-Read Verify"
                  : "Xác minh BLAKE3 hai chiều từ đĩa"}
              </span>
            </div>
            <p className="text-[11.5px] leading-relaxed text-[var(--text-secondary)]">
              {isEn
                ? "Originals are untouched until every destination byte is re-read from disk and verified 100%."
                : "Bản gốc tuyệt đối không bị xóa cho tới khi từng byte trên ổ đích khớp 100%."}
            </p>
          </div>

          <div className="p-4 space-y-1">
            <div className="flex items-center gap-2 text-[12px] font-bold text-[var(--text-primary)]">
              <Link2 className="h-3.5 w-3.5 text-[var(--accent)]" />
              <span>
                {isEn
                  ? "Transparent NTFS Junctions"
                  : "Liên kết ảo NTFS trong suốt"}
              </span>
            </div>
            <p className="text-[11.5px] leading-relaxed text-[var(--text-secondary)]">
              {isEn
                ? "Steam, Adobe, CapCut, and Gradle keep using their original C: path while data lives on D:."
                : "Zalo, CapCut, Gradle vẫn dùng đúng đường dẫn C: cũ trong khi dữ liệu nằm ở ổ D:."}
            </p>
          </div>

          <div className="p-4 space-y-1">
            <div className="flex items-center gap-2 text-[12px] font-bold text-[var(--text-primary)]">
              <RotateCcw className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
              <span>
                {isEn
                  ? "1-Click Undo & Power-Loss WAL"
                  : "Hoàn tác 1 chạm & Phục hồi WAL"}
              </span>
            </div>
            <p className="text-[11.5px] leading-relaxed text-[var(--text-secondary)]">
              {isEn
                ? "SQLite WAL (FULL) recovers cleanly after power loss and restores any app back to C: anytime."
                : "SQLite WAL (FULL) tự phục hồi khi mất điện và hoàn tác nguyên vẹn về ổ cũ bất cứ lúc nào."}
            </p>
          </div>
        </div>
      )}

      {/* Draft Queue Cards */}
      <QueueList />

      {/* Execution Action Bar */}
      {hasItems && (
        <div className="surface-card sticky bottom-0 z-20 flex flex-wrap items-center justify-between gap-4 rounded-2xl px-5 py-3.5 backdrop-blur-md">
          <div className="flex flex-wrap items-center gap-5">
            <label className="inline-flex cursor-pointer items-center gap-2 text-xs font-semibold text-slate-700 dark:text-slate-200">
              <input
                type="checkbox"
                checked={verifyLevel === "BLAKE3"}
                onChange={(e) =>
                  setVerifyLevel(e.target.checked ? "BLAKE3" : "FAST")
                }
                className="h-4 w-4 rounded accent-blue-600"
              />
              <ShieldCheck className="h-4 w-4 text-emerald-600 dark:text-emerald-400" />
              <span>
                {isEn ? "BLAKE3 Integrity Verify" : "Xác minh toàn vẹn BLAKE3"}
              </span>
            </label>

            <label
              className="inline-flex cursor-pointer items-center gap-2 text-xs font-semibold text-slate-700 dark:text-slate-200"
              title={
                isEn
                  ? "Keep a temporary ._driveshift_bak source backup until you test the app and purge it from Link Vault."
                  : "Giữ lại bản gốc tạm ._driveshift_bak để bạn mở kiểm tra app trước khi bấm Dọn giải phóng dung lượng."
              }
            >
              <input
                type="checkbox"
                checked={keepSafetyBackup}
                onChange={(e) => setKeepSafetyBackup(e.target.checked)}
                className="h-4 w-4 rounded accent-amber-600"
              />
              <ShieldHalf className="h-4 w-4 text-amber-600 dark:text-amber-400" />
              <span>
                {isEn ? "Keep 24h Safety Backup" : "Giữ bản dự phòng 24h"}
              </span>
            </label>
          </div>

          <button
            type="button"
            disabled={runnableItems.length === 0 || isQueueRunning}
            onClick={() => void startTransferQueue()}
            className="btn-vermilion inline-flex items-center gap-2.5 rounded-lg px-5 py-2.5 text-[12.5px]"
          >
            <Play className="h-4 w-4 fill-current" />
            <span>{isEn ? "Start Relocation" : "Bắt đầu di chuyển"}</span>
            {runnableItems.length > 0 && (
              <span className="rounded-lg bg-white/20 px-2 py-0.5 text-[11px] tabular-nums">
                {runnableItems.length} • {formatBytes(totalBytes)}
              </span>
            )}
          </button>
        </div>
      )}
    </div>
  );
}
