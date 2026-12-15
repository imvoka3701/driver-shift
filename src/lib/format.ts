import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";
import type { JobStatus, Language, MoveMode, ScanCategory } from "../types";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const idx = Math.min(
    Math.floor(Math.log(bytes) / Math.log(1024)),
    units.length - 1
  );
  const val = bytes / 1024 ** idx;
  return `${val >= 100 || idx === 0 ? val.toFixed(0) : val.toFixed(1)} ${units[idx]}`;
}

export function formatSpeed(bytesPerSec: number): string {
  if (!Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return "0 MB/s";
  const mb = bytesPerSec / (1024 * 1024);
  if (mb >= 1000) return `${(mb / 1024).toFixed(2)} GB/s`;
  return `${mb >= 10 ? mb.toFixed(1) : mb.toFixed(2)} MB/s`;
}

export function formatEta(seconds: number | null, lang: Language = "vi"): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) return "—";
  const s = Math.ceil(seconds);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  if (m < 60) return lang === "en" ? `${m}m ${rem}s` : `${m}p ${rem}s`;
  const h = Math.floor(m / 60);
  return lang === "en" ? `${h}h ${m % 60}m` : `${h}g ${m % 60}p`;
}

export function formatDateTimeVi(iso: string, lang: Language = "vi"): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(lang === "en" ? "en-US" : "vi-VN", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function extractDriveLetter(path: string): string | null {
  const m = path.match(/^([A-Za-z]):\\/);
  return m ? m[1].toUpperCase() : null;
}

export function baseName(path: string): string {
  const cleaned = path.replace(/[\\/]+$/, "");
  const parts = cleaned.split(/[\\/]/);
  return parts[parts.length - 1] || cleaned;
}

export function parentPath(path: string): string {
  const cleaned = path.replace(/[\\/]+$/, "");
  const idx = Math.max(cleaned.lastIndexOf("\\"), cleaned.lastIndexOf("/"));
  return idx > 0 ? cleaned.slice(0, idx) : cleaned;
}

export function modeLabel(mode: MoveMode, lang: Language = "vi"): string {
  if (lang === "en") {
    switch (mode) {
      case "JUNCTION":
        return "Smart Junction";
      case "KNOWN_FOLDER":
        return "Known Folder";
      case "STANDARD":
        return "Standard Move";
    }
  }
  switch (mode) {
    case "JUNCTION":
      return "Liên kết thông minh";
    case "KNOWN_FOLDER":
      return "Thư mục Hệ thống";
    case "STANDARD":
      return "Di chuyển thường";
  }
}

export function modeShortHint(mode: MoveMode, lang: Language = "vi"): string {
  if (lang === "en") {
    switch (mode) {
      case "JUNCTION":
        return "Keeps the original C: path via NTFS Junction — apps run seamlessly as if never moved.";
      case "KNOWN_FOLDER":
        return "Updates Windows Known Folder API natively — Quick Access points straight to the new drive.";
      case "STANDARD":
        return "Copies, verifies every byte from disk, then cleans the source — ideal for media & standalone files.";
    }
  }
  switch (mode) {
    case "JUNCTION":
      return "Giữ nguyên đường dẫn cũ trên C: bằng NTFS Junction — ứng dụng chạy như chưa từng di chuyển.";
    case "KNOWN_FOLDER":
      return "Cập nhật chính thức qua Windows Known Folder API — Quick Access tự chuyển sang ổ mới.";
    case "STANDARD":
      return "Sao chép, xác minh toàn vẹn từ đĩa đích rồi dọn bản gốc — phù hợp tệp media & tài liệu độc lập.";
  }
}

export function modeTooltip(mode: MoveMode, lang: Language = "vi"): string {
  return modeShortHint(mode, lang);
}

export function categoryLabel(cat: ScanCategory, lang: Language = "vi"): string {
  if (lang === "en") {
    switch (cat) {
      case "PERSONAL_KNOWN_FOLDER":
        return "Personal & Downloads";
      case "SAFE_APP_DATA":
        return "App Data";
      case "DEV_PROJECT_OR_TOOL":
        return "Code & Dev";
      case "LARGE_STANDALONE_FILE":
        return "Large File";
      case "OTHER_FOLDER":
        return "Other Folder";
    }
  }
  switch (cat) {
    case "PERSONAL_KNOWN_FOLDER":
      return "Cá nhân & Tải về";
    case "SAFE_APP_DATA":
      return "Dữ liệu Ứng dụng";
    case "DEV_PROJECT_OR_TOOL":
      return "Dự án Code & Dev";
    case "LARGE_STANDALONE_FILE":
      return "Tệp lớn độc lập";
    case "OTHER_FOLDER":
      return "Thư mục khác";
  }
}

export function jobStatusLabel(status: JobStatus, lang: Language = "vi"): string {
  if (lang === "en") {
    switch (status) {
      case "QUEUED":
        return "Queued";
      case "PREFLIGHT":
        return "Safety Preflight";
      case "BLOCKED":
        return "Blocked";
      case "COPYING":
        return "Copying";
      case "PAUSED":
        return "Paused";
      case "VERIFYING":
        return "Verifying BLAKE3";
      case "SWAPPING":
        return "Swapping Link";
      case "ROLLING_BACK":
        return "Rolling Back";
      case "REVERTED":
        return "Reverted";
      case "CLEANING":
        return "Cleaning Temp";
      case "SAFETY_HOLD":
        return "24h Safety Hold";
      case "COMPLETED":
        return "Completed";
      case "FAILED_COPY":
        return "Copy Failed";
      case "FAILED_VERIFY":
        return "Verify Mismatch";
      case "CANCELLED":
        return "Safely Cancelled";
    }
  }
  switch (status) {
    case "QUEUED":
      return "Đang chờ";
    case "PREFLIGHT":
      return "Kiểm tra an toàn";
    case "BLOCKED":
      return "Đang bị chặn";
    case "COPYING":
      return "Đang sao chép";
    case "PAUSED":
      return "Tạm dừng";
    case "VERIFYING":
      return "Đang xác minh BLAKE3";
    case "SWAPPING":
      return "Hoán đổi liên kết";
    case "ROLLING_BACK":
      return "Đang hoàn tác";
    case "REVERTED":
      return "Đã hoàn tác về gốc";
    case "CLEANING":
      return "Đang dọn bản tạm";
    case "SAFETY_HOLD":
      return "Giữ dự phòng 24h";
    case "COMPLETED":
      return "Hoàn tất";
    case "FAILED_COPY":
      return "Lỗi sao chép";
    case "FAILED_VERIFY":
      return "Lệch kiểm định";
    case "CANCELLED":
      return "Đã hủy an toàn";
  }
}
