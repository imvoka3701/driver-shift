import { motion } from "motion/react";
import { FilePlus2, FolderInput, FolderPlus, Radar } from "lucide-react";
import { cn } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { pickFiles, pickFolders } from "../lib/tauri";

interface DropZoneProps {
  isDragOver: boolean;
  compact?: boolean;
  onPathsSelected: (paths: string[]) => void;
  onOpenScanner: () => void;
}

export function DropZone({
  isDragOver,
  compact = false,
  onPathsSelected,
  onOpenScanner,
}: DropZoneProps) {
  const isEn = useLanguage() === "en";

  const handlePickFolders = async () => {
    const paths = await pickFolders(
      isEn ? "Select folders to relocate" : "Chọn thư mục cần di chuyển"
    );
    if (paths.length > 0) onPathsSelected(paths);
  };

  const handlePickFiles = async () => {
    const paths = await pickFiles(
      isEn ? "Select files to relocate" : "Chọn tệp cần di chuyển"
    );
    if (paths.length > 0) onPathsSelected(paths);
  };

  return (
    <motion.div
      animate={{ scale: isDragOver ? 1.008 : 1 }}
      transition={{ type: "spring", stiffness: 380, damping: 28 }}
      className={cn(
        "surface-card relative overflow-hidden rounded-xl border border-dashed text-center transition-colors duration-200",
        compact ? "px-5 py-4" : "px-6 py-8",
        isDragOver
          ? "!border-[var(--accent)] bg-[var(--accent-soft)]"
          : "border-[var(--border-strong)] hover:border-[var(--accent)]/60"
      )}
    >
      <div className="relative flex flex-col items-center justify-center gap-3">
        <div
          className={cn(
            "flex items-center justify-center rounded-lg border transition-all duration-200",
            compact ? "h-10 w-10" : "h-12 w-12",
            isDragOver
              ? "border-[var(--accent)] bg-[var(--accent)] text-white"
              : "border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--accent)]"
          )}
        >
          <FolderInput className={compact ? "h-5 w-5" : "h-6 w-6"} />
        </div>

        <div className="max-w-lg space-y-1">
          <p
            className={cn(
              "font-semibold tracking-tight text-slate-900 dark:text-white",
              compact ? "text-sm" : "text-base"
            )}
          >
            {isDragOver
              ? isEn
                ? "Release to add files or folders"
                : "Thả tệp hoặc thư mục ngay bây giờ"
              : isEn
                ? "Drag & Drop files or folders from Windows Explorer here"
                : "Kéo & Thả tệp hoặc thư mục từ Windows Explorer vào đây"}
          </p>
          <p className="text-xs leading-relaxed text-slate-500 dark:text-slate-400">
            {isEn ? (
              <>
                DriveShift auto-selects the safest mode (<strong>Smart Junction</strong> /{" "}
                <strong>Known Folder</strong>), blocks protected Windows &amp; OneDrive paths,
                and checks active file locks.
              </>
            ) : (
              <>
                DriveShift tự phân tích chế độ tối ưu (<strong>Liên kết thông minh</strong> /{" "}
                <strong>Thư mục Hệ thống</strong>), chặn vùng cấm Windows &amp; OneDrive và
                kiểm tra khóa tiến trình.
              </>
            )}
          </p>
        </div>

        <div className="flex flex-wrap items-center justify-center gap-2 pt-0.5">
          <button
            type="button"
            onClick={() => void handlePickFolders()}
            className="btn-vermilion inline-flex items-center gap-1.5 rounded-lg px-3.5 py-2 text-[12px]"
          >
            <FolderPlus className="h-3.5 w-3.5" />
            {isEn ? "Add Folders" : "Chọn Thư mục"}
          </button>
          <button
            type="button"
            onClick={() => void handlePickFiles()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3.5 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
          >
            <FilePlus2 className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
            {isEn ? "Add Files" : "Chọn Tệp"}
          </button>
          <button
            type="button"
            onClick={onOpenScanner}
            className="inline-flex items-center gap-1.5 rounded-xl border border-blue-200/80 bg-blue-50/70 px-3.5 py-2 text-xs font-semibold text-blue-700 hover:bg-blue-100/70 active:scale-[0.99] dark:border-blue-800/60 dark:bg-blue-950/40 dark:text-blue-300 dark:hover:bg-blue-950/70 transition"
          >
            <Radar className="h-3.5 w-3.5" />
            {isEn ? "Quick Storage Scan" : "Quét nhanh tìm mục nặng"}
          </button>
        </div>
      </div>
    </motion.div>
  );
}
