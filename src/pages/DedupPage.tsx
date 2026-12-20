import { useEffect, useState } from "react";
import {
  FolderSearch,
  Link2,
  Loader2,
  Search,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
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
    <div className="space-y-5">
      <PageMascotHero
        variant="photos"
        state={dedupScanning ? "scanning" : dedupReport ? "done" : "idle"}
        eyebrow={
          lang === "en"
            ? "3-Stage BLAKE3 Dedup · Zero-TOCTOU NTFS Hardlinks"
            : "Lọc trùng 3 tầng BLAKE3 · Gộp Hardlink không mất đường dẫn"
        }
        title={t.title}
        subtitle={t.subtitle}
        actions={
          <button
            type="button"
            disabled={dedupScanning || !rootPath.trim()}
            onClick={() => void runDuplicateScan(rootPath, minSizeMb)}
            className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-4 py-2 text-[13px] font-semibold"
          >
            {dedupScanning ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <Search className="h-4 w-4" />
            )}
            {dedupScanning ? t.scanning : t.scanBtn}
          </button>
        }
      >
        <div className="space-y-3">
          <div className="flex flex-wrap gap-2">
            <input
              type="text"
              value={rootPath}
              onChange={(e) => setRootPath(e.target.value)}
              className="min-w-[220px] flex-1 rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void handleBrowse()}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
            >
              <FolderSearch className="h-3.5 w-3.5" />
              {lang === "en" ? "Browse..." : "Chọn..."}
            </button>
            <select
              value={minSizeMb}
              onChange={(e) => setMinSizeMb(Number(e.target.value))}
              className="rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-[12.5px] font-semibold text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            >
              <option value={1}>≥ 1 MB</option>
              <option value={5}>≥ 5 MB</option>
              <option value={25}>≥ 25 MB</option>
              <option value={100}>≥ 100 MB</option>
            </select>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {bootstrap?.userProfilePath && (
                <button
                  type="button"
                  onClick={() => setRootPath(bootstrap.userProfilePath)}
                  className={cn(
                    "rounded-[7px] px-2.5 py-1 text-[11.5px] font-semibold transition",
                    rootPath === bootstrap.userProfilePath
                      ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {lang === "en" ? "User Profile" : "Hồ sơ cá nhân"}
                </button>
              )}
              {drives.map((d) => (
                <button
                  key={d.letter}
                  type="button"
                  onClick={() => setRootPath(d.rootPath)}
                  className={cn(
                    "rounded-[7px] px-2.5 py-1 font-mono text-[11.5px] font-semibold transition",
                    rootPath === d.rootPath
                      ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {lang === "en" ? `Drive ${d.letter}:` : `Ổ ${d.letter}:`}{" "}
                  {d.label ? `(${d.label})` : ""}
                </button>
              ))}
            </div>

            <p className="flex items-center gap-1.5 text-[11.5px] text-[var(--ok)]">
              <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
              {lang === "en"
                ? "Zero-TOCTOU BLAKE3 re-verify before hardlinking"
                : "Đối chiếu lại BLAKE3 trước khi gộp Hardlink"}
            </p>
          </div>
        </div>
      </PageMascotHero>

      {/* Results Summary */}
      {dedupReport && (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="surface-card rounded-[12px] p-4 tabular-nums">
            <p className="text-[11px] font-medium text-[var(--text-muted)]">
              {t.scannedFiles} ({dedupReport.durationMs} ms)
            </p>
            <p className="mt-1 text-xl font-bold text-[var(--text-primary)]">
              {dedupReport.scannedFiles.toLocaleString()}
            </p>
          </div>
          <div className="surface-card rounded-[12px] p-4 tabular-nums">
            <p className="text-[11px] font-medium text-[var(--text-muted)]">
              {t.dupGroups}
            </p>
            <p className="mt-1 text-xl font-bold text-[var(--text-primary)]">
              {dedupReport.groups.length}
            </p>
          </div>
          <div className="surface-card rounded-[12px] p-4 tabular-nums">
            <p className="text-[11px] font-medium text-[var(--text-muted)]">
              {t.reclaimable}
            </p>
            <p className="mt-1 text-xl font-bold text-[var(--ok)]">
              {formatBytes(dedupReport.totalReclaimableBytes)}
            </p>
          </div>
        </div>
      )}

      {/* Duplicate Groups */}
      {!dedupReport || dedupReport.groups.length === 0 ? (
        <MascotEmptyState
          variant="photos"
          state={dedupScanning ? "scanning" : "idle"}
          title={t.emptyTitle}
          description={t.emptyHint}
          highlights={
            lang === "en"
              ? ["3-stage Size → Sample → BLAKE3", "NTFS Hardlinks keep all paths valid", "100% offline"]
              : ["Lọc 3 tầng Kích thước → Mẫu → BLAKE3", "NTFS Hardlink giữ nguyên mọi đường dẫn", "100% ngoại tuyến"]
          }
        />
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
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-3 ">
                  <div className="flex flex-wrap items-center gap-2 text-xs">
                    <span className="rounded-lg bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[11px] font-bold text-[var(--accent)]">
                      BLAKE3: {group.hashBlake3.slice(0, 12)}…
                    </span>
                    <span className="font-bold text-[var(--text-primary)] tabular-nums">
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
                          ? "bg-[var(--accent)] text-white hover:bg-[var(--accent-hover)] disabled:opacity-50"
                          : "cursor-not-allowed border border-[var(--border-subtle)] bg-[var(--fill-tertiary)] text-[var(--text-muted)]  "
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
                            : "border-transparent bg-[var(--bg-elevated)] hover:bg-[var(--fill-tertiary)]  "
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
                          <span className="truncate font-mono text-[11px] text-[var(--text-primary)]">
                            {file.path}
                          </span>
                        </div>
                        <span
                          className={cn(
                            "shrink-0 rounded-md px-2 py-0.5 text-[10px] font-bold",
                            isKeep
                              ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                              : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)]  dark:text-[var(--text-muted)]"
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
