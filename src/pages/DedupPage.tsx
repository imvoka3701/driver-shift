import { useEffect, useState } from "react";
import {
  CopyCheck,
  FolderSearch,
  Link2,
  Loader2,
  Search,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { cn, formatBytes } from "../lib/format";
import { useLanguage, useT } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { DedupAction, DuplicateGroup } from "../types";

export function DedupPage() {
  const lang = useLanguage();
  const t = useT().dedup;

  const bootstrap = useAppStore((s) => s.bootstrap);
  const drives = useAppStore((s) => s.drives);
  const dedupReport = useAppStore((s) => s.dedupReport);
  const dedupScanning = useAppStore((s) => s.dedupScanning);
  const runDuplicateScan = useAppStore((s) => s.runDuplicateScan);
  const pushToast = useAppStore((s) => s.pushToast);

  const [rootPath, setRootPath] = useState<string>(
    bootstrap?.userProfilePath || "C:\\Users"
  );
  const [minSizeMb, setMinSizeMb] = useState<number>(5);
  const [keepers, setKeepers] = useState<Record<string, string>>({});
  const [resolvingHash, setResolvingHash] = useState<string | null>(null);

  useEffect(() => {
    if (rootPath === "C:\\Users" && bootstrap?.userProfilePath) {
      setRootPath(bootstrap.userProfilePath);
    }
  }, [bootstrap?.userProfilePath, rootPath]);

  const handleBrowse = async () => {
    const picked = await pickSingleFolder(t.pickFolder);
    if (picked) setRootPath(picked);
  };

  const handleResolveGroup = async (group: DuplicateGroup, action: DedupAction) => {
    const keepPath = keepers[group.hashBlake3] ?? group.files[0]?.path;
    if (!keepPath) return;
    const duplicatePaths = group.files
      .map((f) => f.path)
      .filter((p) => p !== keepPath);
    if (duplicatePaths.length === 0) return;

    setResolvingHash(group.hashBlake3);
    try {
      const res = await api.resolveDuplicates({
        keepPath,
        duplicatePaths,
        action,
      });
      if (res.processedCount > 0) {
        pushToast(
          "success",
          action === "HARDLINK"
            ? lang === "en"
              ? `Merged ${res.processedCount} duplicate(s) via NTFS Hardlink (+${formatBytes(res.reclaimedBytes)} reclaimed).`
              : `Đã gộp ${res.processedCount} tệp trùng bằng NTFS Hardlink (thu hồi +${formatBytes(res.reclaimedBytes)}).`
            : lang === "en"
              ? `Moved ${res.processedCount} duplicate(s) to Recycle Bin (+${formatBytes(res.reclaimedBytes)}).`
              : `Đã chuyển ${res.processedCount} bản thừa vào Thùng rác (+${formatBytes(res.reclaimedBytes)}).`
        );
        // Re-scan cleanly so UI reflects real disk state
        await runDuplicateScan(rootPath, minSizeMb);
      } else if (res.failures.length > 0) {
        pushToast("warning", res.failures[0].reason);
      }
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setResolvingHash(null);
    }
  };

  return (
    <div className="space-y-6">
      <div>
        <div className="flex items-center gap-2">
          <CopyCheck className="h-5 w-5 text-blue-500" />
          <h2 className="text-xl font-bold tracking-tight text-slate-900 dark:text-white">
            {t.title}
          </h2>
        </div>
        <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
          {t.subtitle}
        </p>
      </div>

      {/* Scan Controls */}
      <div className="surface-card rounded-2xl p-4 space-y-3">
        <div className="flex flex-wrap gap-2">
          <input
            type="text"
            value={rootPath}
            onChange={(e) => setRootPath(e.target.value)}
            className="flex-1 min-w-[220px] rounded-xl border border-slate-200 bg-slate-50 px-3.5 py-2 font-mono text-xs text-slate-800 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-900/70 dark:text-slate-200"
          />
          <button
            type="button"
            onClick={() => void handleBrowse()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
          >
            <FolderSearch className="h-3.5 w-3.5 text-blue-500" />
            {lang === "en" ? "Browse..." : "Chọn..."}
          </button>
          <select
            value={minSizeMb}
            onChange={(e) => setMinSizeMb(Number(e.target.value))}
            className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-semibold text-slate-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
          >
            <option value={1}>≥ 1 MB</option>
            <option value={5}>≥ 5 MB</option>
            <option value={25}>≥ 25 MB</option>
            <option value={100}>≥ 100 MB</option>
          </select>
          <button
            type="button"
            disabled={dedupScanning || !rootPath.trim()}
            onClick={() => void runDuplicateScan(rootPath, minSizeMb)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-blue-600 px-4 py-2 text-xs font-bold text-white shadow-sm shadow-blue-600/25 hover:bg-blue-700 disabled:opacity-50 transition"
          >
            {dedupScanning ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Search className="h-3.5 w-3.5" />
            )}
            {dedupScanning ? t.scanning : t.scanBtn}
          </button>
        </div>

        {/* Quick-pick root chips */}
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[11px] font-semibold text-slate-500 dark:text-slate-400">
            {lang === "en" ? "Quick select:" : "Chọn nhanh:"}
          </span>
          {bootstrap?.userProfilePath && (
            <button
              type="button"
              onClick={() => setRootPath(bootstrap.userProfilePath)}
              className="rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-600 hover:border-blue-400 hover:text-blue-600 dark:border-slate-700 dark:bg-slate-800/80 dark:text-slate-300 transition"
            >
              {lang === "en" ? "User Profile" : "Hồ sơ cá nhân"}
            </button>
          )}
          {drives.map((d) => (
            <button
              key={d.letter}
              type="button"
              onClick={() => setRootPath(d.rootPath)}
              className="rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-600 hover:border-blue-400 hover:text-blue-600 dark:border-slate-700 dark:bg-slate-800/80 dark:text-slate-300 transition"
            >
              {lang === "en" ? `Drive ${d.letter}:` : `Ổ ${d.letter}:`}{" "}
              {d.label ? `(${d.label})` : ""}
            </button>
          ))}
        </div>

        <p className="flex items-center gap-1.5 text-[11px] text-emerald-700 dark:text-emerald-400">
          <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
          {lang === "en"
            ? "Zero-TOCTOU protection: re-verifies full BLAKE3 hash immediately before hardlinking or recycling."
            : "Bảo vệ Zero-TOCTOU: luôn đối chiếu lại toàn bộ mã băm BLAKE3 ngay trước khi gộp Hardlink hoặc đưa vào Thùng rác."}
        </p>
      </div>

      {/* Results Summary */}
      {dedupReport && (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="surface-card rounded-2xl p-4 tabular-nums">
            <p className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
              {t.scannedFiles} ({dedupReport.durationMs} ms)
            </p>
            <p className="mt-1 text-xl font-bold text-slate-900 dark:text-white">
              {dedupReport.scannedFiles.toLocaleString()}
            </p>
          </div>
          <div className="surface-card rounded-2xl p-4 tabular-nums">
            <p className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
              {t.dupGroups}
            </p>
            <p className="mt-1 text-xl font-bold text-slate-900 dark:text-white">
              {dedupReport.groups.length}
            </p>
          </div>
          <div className="surface-card rounded-2xl p-4 tabular-nums">
            <p className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
              {t.reclaimable}
            </p>
            <p className="mt-1 text-xl font-bold text-emerald-600 dark:text-emerald-400">
              {formatBytes(dedupReport.totalReclaimableBytes)}
            </p>
          </div>
        </div>
      )}

      {/* Duplicate Groups */}
      {!dedupReport || dedupReport.groups.length === 0 ? (
        <div className="surface-card rounded-2xl p-10 text-center space-y-2">
          <p className="text-sm font-bold text-slate-800 dark:text-slate-100">
            {t.emptyTitle}
          </p>
          <p className="text-xs text-slate-500 dark:text-slate-400">{t.emptyHint}</p>
        </div>
      ) : (
        <div className="space-y-3">
          {dedupReport.groups.map((group) => {
            const selectedKeep = keepers[group.hashBlake3] ?? group.files[0]?.path;
            const busy = resolvingHash === group.hashBlake3;
            return (
              <div
                key={group.hashBlake3}
                className="surface-card rounded-2xl p-4 space-y-3"
              >
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200/70 pb-3 dark:border-slate-800">
                  <div className="flex flex-wrap items-center gap-2 text-xs">
                    <span className="rounded-lg bg-blue-500/10 px-2 py-0.5 font-mono text-[11px] font-bold text-blue-700 dark:text-blue-300">
                      BLAKE3: {group.hashBlake3.slice(0, 12)}…
                    </span>
                    <span className="font-bold text-slate-900 dark:text-white tabular-nums">
                      {formatBytes(group.fileSize)} × {group.files.length}
                    </span>
                    <span className="font-semibold text-emerald-600 dark:text-emerald-400 tabular-nums">
                      (+{formatBytes(group.reclaimableBytes)})
                    </span>
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      disabled={busy || !group.canHardlinkAll}
                      onClick={() => void handleResolveGroup(group, "HARDLINK")}
                      title={group.canHardlinkAll ? t.hardlinkBtn : t.crossDriveHint}
                      className={cn(
                        "inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-bold transition",
                        group.canHardlinkAll
                          ? "bg-blue-600 text-white hover:bg-blue-700 disabled:opacity-50"
                          : "cursor-not-allowed border border-slate-200 bg-slate-100 text-slate-400 dark:border-slate-700 dark:bg-slate-800"
                      )}
                    >
                      <Link2 className="h-3.5 w-3.5" />
                      {t.hardlinkBtn}
                    </button>

                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleResolveGroup(group, "RECYCLE_BIN")}
                      className="inline-flex items-center gap-1.5 rounded-xl border border-rose-300 bg-rose-50 px-3 py-1.5 text-xs font-bold text-rose-700 hover:bg-rose-100 dark:border-rose-800 dark:bg-rose-950/60 dark:text-rose-300 disabled:opacity-50 transition"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      {t.recycleBtn}
                    </button>
                  </div>
                </div>

                <div className="space-y-1.5">
                  {group.files.map((file) => {
                    const isKeep = file.path === selectedKeep;
                    return (
                      <label
                        key={file.path}
                        className={cn(
                          "flex cursor-pointer items-center justify-between gap-3 rounded-xl border px-3 py-2 text-xs transition",
                          isKeep
                            ? "border-emerald-400/70 bg-emerald-500/8 dark:border-emerald-700"
                            : "border-slate-200/70 bg-slate-50/60 hover:bg-slate-100/70 dark:border-slate-800 dark:bg-slate-900/40"
                        )}
                      >
                        <div className="flex min-w-0 items-center gap-2.5">
                          <input
                            type="radio"
                            name={`keep-${group.hashBlake3}`}
                            checked={isKeep}
                            onChange={() =>
                              setKeepers((k) => ({ ...k, [group.hashBlake3]: file.path }))
                            }
                            className="accent-emerald-600"
                          />
                          <span className="truncate font-mono text-[11px] text-slate-700 dark:text-slate-200">
                            {file.path}
                          </span>
                        </div>
                        <span
                          className={cn(
                            "shrink-0 rounded-md px-2 py-0.5 text-[10px] font-bold",
                            isKeep
                              ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                              : "bg-slate-200/80 text-slate-600 dark:bg-slate-800 dark:text-slate-400"
                          )}
                        >
                          {isKeep ? t.keepRadio : file.driveLetter}
                        </span>
                      </label>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
