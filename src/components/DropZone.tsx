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
        "surface-card relative overflow-hidden rounded-2xl border-2 border-dashed text-center transition-colors duration-200",
        compact ? "px-5 py-5" : "px-6 py-9",
        isDragOver
          ? "!border-blue-500 bg-blue-50/75 dark:bg-blue-950/35 shadow-xl shadow-blue-500/10"
          : "border-slate-300/85 hover:border-blue-400/75 dark:border-slate-700/80 dark:hover:border-blue-500/60"
      )}
    >
      {/* Subtle decorative glow */}
      <div
        className={cn(
          "pointer-events-none absolute inset-x-0 -top-24 mx-auto h-48 w-96 rounded-full blur-3xl transition-opacity duration-300",
          isDragOver
            ? "bg-blue-500/25 opacity-100"
            : "bg-sky-500/10 opacity-70 dark:bg-blue-500/12"
        )}
      />

      <div className="relative flex flex-col items-center justify-center gap-3.5">
        <div
          className={cn(
            "flex items-center justify-center rounded-2xl transition-all duration-200",
            compact ? "h-11 w-11" : "h-14 w-14",
            isDragOver
              ? "bg-blue-600 text-white shadow-lg shadow-blue-600/35"
              : "bg-gradient-to-br from-blue-500/14 to-cyan-500/14 text-blue-600 ring-1 ring-blue-500/20 dark:from-blue-400/15 dark:to-cyan-400/15 dark:text-blue-400"
          )}
        >
          <FolderInput className={compact ? "h-5 w-5" : "h-6.5 w-6.5"} />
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
            className="inline-flex items-center gap-1.5 rounded-xl bg-slate-900 px-4 py-2 text-xs font-semibold text-white shadow-xs hover:bg-slate-800 active:scale-[0.99] dark:bg-white dark:text-slate-900 dark:hover:bg-slate-100 transition"
          >
            <FolderPlus className="h-3.5 w-3.5" />
            {isEn ? "Add Folders" : "Chọn Thư mục"}
          </button>
          <button
            type="button"
            onClick={() => void handlePickFiles()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200/90 bg-white px-4 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 active:scale-[0.99] dark:border-slate-700 dark:bg-slate-800/80 dark:text-slate-200 dark:hover:bg-slate-800 transition"
          >
            <FilePlus2 className="h-3.5 w-3.5 text-indigo-500" />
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
