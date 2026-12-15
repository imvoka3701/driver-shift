import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Database,
  FolderOpen,
  Globe,
  Monitor,
  Moon,
  MousePointerClick,
  Save,
  ShieldCheck,
  Sun,
} from "lucide-react";
import { cn } from "../lib/format";
import { useLanguage, useT } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { AppSettings, Language, VerifyLevel } from "../types";

export function SettingsPage() {
  const lang = useLanguage();
  const isEn = lang === "en";
  const bootstrap = useAppStore((s) => s.bootstrap);
  const saveSettings = useAppStore((s) => s.saveSettings);
  const contextMenuEnabled = useAppStore((s) => s.contextMenuEnabled);
  const contextMenuDetails = useAppStore((s) => s.contextMenuDetails);
  const toggleExplorerContextMenu = useAppStore((s) => s.toggleExplorerContextMenu);
  const tSettings = useT().settings;

  const initial: AppSettings = bootstrap?.settings ?? {
    defaultTargetRoot: "D:\\DriveShift_Vault",
    defaultVerifyLevel: "BLAKE3",
    defaultKeepSafetyBackup: false,
    theme: "system",
    language: "vi",
  };

  const [form, setForm] = useState<AppSettings>(initial);

  // Keep form synchronized when bootstrap finishes loading or sidebar quick toggles change theme/language
  useEffect(() => {
    if (bootstrap?.settings) {
      setForm(bootstrap.settings);
    }
  }, [bootstrap?.settings]);

  const handleBrowse = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Choose default Vault folder" : "Chọn thư mục Vault mặc định"
    );
    if (picked) setForm((f) => ({ ...f, defaultTargetRoot: picked }));
  };

  return (
    <div className="mx-auto max-w-2xl space-y-6">
      <div>
        <h2 className="text-xl font-bold tracking-tight text-slate-900 dark:text-white">
          {isEn ? "System Settings" : "Cài đặt hệ thống"}
        </h2>
        <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
          {isEn
            ? "Configure default Vault root, integrity verification, Explorer integration, language, and theme."
            : "Tùy chỉnh kho đích mặc định, chế độ xác minh dữ liệu, tích hợp Explorer và giao diện DriveShift."}
        </p>
      </div>

      <div className="surface-card rounded-2xl p-5 space-y-5">
        {/* Default Target Root */}
        <div className="space-y-1.5">
          <label className="text-xs font-bold text-slate-800 dark:text-slate-100">
            {isEn
              ? "Default Destination Folder (Vault Root)"
              : "Thư mục đích mặc định (Vault Root)"}
          </label>
          <div className="flex gap-2">
            <input
              type="text"
              value={form.defaultTargetRoot}
              onChange={(e) =>
                setForm((f) => ({ ...f, defaultTargetRoot: e.target.value }))
              }
              className="flex-1 rounded-xl border border-slate-200 bg-slate-50 px-3.5 py-2.5 font-mono text-xs text-slate-800 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-900/70 dark:text-slate-200"
            />
            <button
              type="button"
              onClick={() => void handleBrowse()}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
            >
              <FolderOpen className="h-3.5 w-3.5 text-blue-600 dark:text-blue-400" />
              {isEn ? "Browse..." : "Chọn..."}
            </button>
          </div>
        </div>

        {/* Verification mode */}
        <div className="space-y-2">
          <label className="text-xs font-bold text-slate-800 dark:text-slate-100">
            {isEn
              ? "Default Integrity Verification Level"
              : "Mức xác minh toàn vẹn mặc định"}
          </label>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {(
              [
                {
                  val: "BLAKE3" as VerifyLevel,
                  title: isEn
                    ? "BLAKE3 Disk Re-Read (Recommended)"
                    : "BLAKE3 từ đĩa (Khuyến nghị)",
                  desc: isEn
                    ? "Re-reads 100% of destination bytes from disk and checks exact cryptographic hashes."
                    : "Đọc lại 100% dữ liệu từ ổ đích & khớp mã băm từng byte.",
                },
                {
                  val: "FAST" as VerifyLevel,
                  title: isEn ? "Fast Metadata Check" : "Đối chiếu nhanh",
                  desc: isEn
                    ? "Verifies file presence and exact byte counts."
                    : "Kiểm tra sự tồn tại và trùng khớp kích thước tệp.",
                },
              ] as const
            ).map((opt) => (
              <button
                key={opt.val}
                type="button"
                onClick={() =>
                  setForm((f) => ({ ...f, defaultVerifyLevel: opt.val }))
                }
                className={cn(
                  "rounded-xl border p-3 text-left transition",
                  form.defaultVerifyLevel === opt.val
                    ? "border-blue-500 bg-blue-500/8 ring-1 ring-blue-500/25"
                    : "border-slate-200 bg-slate-50/60 hover:bg-slate-100/80 dark:border-slate-700/70 dark:bg-slate-900/50"
                )}
              >
                <p className="text-xs font-bold text-slate-900 dark:text-white">
                  {opt.title}
                </p>
                <p className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                  {opt.desc}
                </p>
              </button>
            ))}
          </div>
        </div>

        {/* 24h Safety Net Toggle */}
        <div className="flex items-center justify-between gap-4 rounded-xl border border-slate-200/80 bg-slate-50/70 p-3.5 dark:border-slate-700/60 dark:bg-slate-900/50">
          <div className="space-y-0.5">
            <p className="text-xs font-bold text-slate-800 dark:text-slate-100">
              {isEn
                ? "Enable 24h Safety Net Backup by default"
                : "Mặc định bật Dự phòng 24 giờ (Safety Net)"}
            </p>
            <p className="text-[11px] text-slate-500 dark:text-slate-400">
              {isEn ? (
                <>
                  Keeps the temporary source backup <code>._driveshift_bak</code> until
                  you test the app and purge it from Link Vault.
                </>
              ) : (
                <>
                  Giữ lại thư mục gốc tạm <code>._driveshift_bak</code> cho đến khi bạn mở
                  thử app và tự bấm Dọn trong Kho liên kết.
                </>
              )}
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={form.defaultKeepSafetyBackup}
            onClick={() =>
              setForm((f) => ({
                ...f,
                defaultKeepSafetyBackup: !f.defaultKeepSafetyBackup,
              }))
            }
            className={cn(
              "relative inline-flex h-6 w-11 shrink-0 cursor-pointer rounded-full transition-colors",
              form.defaultKeepSafetyBackup
                ? "bg-blue-600"
                : "bg-slate-300 dark:bg-slate-700"
            )}
          >
            <span
              className={cn(
                "pointer-events-none inline-block h-5 w-5 transform rounded-full bg-white shadow transition-transform mt-0.5",
                form.defaultKeepSafetyBackup ? "translate-x-5.5" : "translate-x-0.5"
              )}
            />
          </button>
        </div>

        {/* Explorer Context Menu (HKCU asInvoker + Single-Instance Named Pipe) */}
        <div className="space-y-2 rounded-xl border border-slate-200/80 bg-slate-50/70 p-3.5 dark:border-slate-700/60 dark:bg-slate-900/50">
          <div className="flex items-center justify-between gap-4">
            <div className="space-y-0.5">
              <p className="flex items-center gap-1.5 text-xs font-bold text-slate-800 dark:text-slate-100">
                <MousePointerClick className="h-3.5 w-3.5 text-blue-500" />
                {tSettings.explorerTitle}
              </p>
              <p className="text-[11px] text-slate-500 dark:text-slate-400">
                {tSettings.explorerDesc}
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={contextMenuEnabled}
              onClick={() => void toggleExplorerContextMenu(!contextMenuEnabled)}
              className={cn(
                "relative inline-flex h-6 w-11 shrink-0 cursor-pointer rounded-full transition-colors",
                contextMenuEnabled
                  ? "bg-blue-600"
                  : "bg-slate-300 dark:bg-slate-700"
              )}
            >
              <span
                className={cn(
                  "pointer-events-none inline-block h-5 w-5 transform rounded-full bg-white shadow transition-transform mt-0.5",
                  contextMenuEnabled ? "translate-x-5.5" : "translate-x-0.5"
                )}
              />
            </button>
          </div>

          {contextMenuDetails?.isEphemeralExe && (
            <p className="flex items-start gap-2 rounded-lg bg-amber-500/12 px-2.5 py-2 text-[11px] text-amber-800 dark:text-amber-300">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span>
                {isEn
                  ? "You are running a portable binary inside Downloads/Temp. Install via the .msi installer or move the .exe to a permanent folder before enabling the Explorer menu so the link never breaks."
                  : "Bạn đang chạy bản Portable trong Downloads/Temp. Hãy cài bản .msi hoặc đặt .exe ở thư mục cố định để menu chuột phải không bị gãy nếu bạn dọn Downloads."}
              </span>
            </p>
          )}
        </div>

        {/* Language Switcher (VI / EN) */}
        <div className="space-y-2">
          <label className="flex items-center gap-1.5 text-xs font-bold text-slate-800 dark:text-slate-100">
            <Globe className="h-3.5 w-3.5 text-blue-500" />
            {tSettings.languageTitle}
          </label>
          <p className="text-[11px] text-slate-500 dark:text-slate-400">
            {tSettings.languageDesc}
          </p>
          <div className="grid grid-cols-2 gap-2.5">
            {(
              [
                { value: "vi" as Language, label: "Tiếng Việt" },
                { value: "en" as Language, label: "English (Global)" },
              ] as const
            ).map((opt) => (
              <button
                key={opt.value}
                type="button"
                onClick={() => setForm((f) => ({ ...f, language: opt.value }))}
                className={cn(
                  "rounded-xl border px-3 py-2.5 text-xs font-semibold transition",
                  form.language === opt.value
                    ? "border-blue-500 bg-blue-500/10 text-blue-700 dark:text-blue-300"
                    : "border-slate-200 bg-slate-50 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900/50 dark:text-slate-300"
                )}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>

        {/* Theme cards */}
        <div className="space-y-2">
          <label className="text-xs font-bold text-slate-800 dark:text-slate-100">
            {isEn ? "Appearance Theme" : "Giao diện hiển thị"}
          </label>
          <div className="grid grid-cols-3 gap-2.5">
            {(
              [
                { value: "system", label: isEn ? "System" : "Theo Windows", icon: Monitor },
                { value: "light", label: isEn ? "Light" : "Sáng (Light)", icon: Sun },
                { value: "dark", label: isEn ? "Dark" : "Tối (Dark)", icon: Moon },
              ] as const
            ).map((opt) => {
              const Icon = opt.icon;
              const active = form.theme === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => setForm((f) => ({ ...f, theme: opt.value }))}
                  className={cn(
                    "flex items-center justify-center gap-2 rounded-xl border px-3 py-2.5 text-xs font-semibold transition",
                    active
                      ? "border-blue-500 bg-blue-500/10 text-blue-700 dark:text-blue-300"
                      : "border-slate-200 bg-slate-50 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900/50 dark:text-slate-300"
                  )}
                >
                  <Icon className="h-4 w-4" />
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="flex justify-end border-t border-slate-200/80 pt-4 dark:border-slate-700/60">
          <button
            type="button"
            onClick={() => void saveSettings(form)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-blue-600 px-5 py-2.5 text-xs font-bold text-white shadow-sm shadow-blue-600/25 hover:bg-blue-700 transition"
          >
            <Save className="h-4 w-4" />
            {isEn ? "Save Settings" : "Lưu thay đổi"}
          </button>
        </div>
      </div>

      {/* Engine Diagnostics */}
      <div className="surface-card rounded-2xl p-4 space-y-2.5 text-xs">
        <div className="flex items-center gap-2 font-bold text-slate-800 dark:text-slate-100">
          <Database className="h-4 w-4 text-blue-500" />
          {isEn ? "Core Engine & Integrity Guarantees" : "Động cơ lõi & Bảo toàn dữ liệu"}
        </div>
        <div className="space-y-1.5 text-[11px] text-slate-500 dark:text-slate-400">
          <p>
            <strong>{isEn ? "Version:" : "Phiên bản:"}</strong> DriveShift v
            {bootstrap?.appVersion ?? "2.0.0"} • Pure Rust Core •{" "}
            <code>asInvoker</code> • Single-Instance IPC
          </p>
          <p className="truncate font-mono">
            <strong className="font-sans">SQLite WAL (`synchronous = FULL`):</strong>{" "}
            {bootstrap?.dbPath ?? "%LOCALAPPDATA%\\DriveShift\\state.db"}
          </p>
          <p className="flex items-center gap-1.5 pt-1 font-medium text-emerald-600 dark:text-emerald-400">
            <ShieldCheck className="h-4 w-4" />
            BLAKE3 Disk Verify • Zero-TOCTOU 100ns Delta Sync • NTFS Sparse & Hardlink • Portable Vault
          </p>
        </div>
      </div>
    </div>
  );
}
