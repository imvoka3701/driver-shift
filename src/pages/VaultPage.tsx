import { useEffect, useState } from "react";
import { motion } from "motion/react";
import {
  AlertTriangle,
  ArrowRight,
  Download,
  ExternalLink,
  FolderSync,
  HardDriveDownload,
  Link2,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  ShieldHalf,
  Trash2,
  XCircle,
} from "lucide-react";
import { baseName, cn, formatBytes, formatDateTimeVi } from "../lib/format";
import { useLanguage, useT } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type {
  HealthStatus,
  Language,
  PortableVaultInspection,
  RelocatedItem,
} from "../types";

function HealthPill({ status, lang }: { status: HealthStatus; lang: Language }) {
  const isEn = lang === "en";
  if (status === "HEALTHY") {
    return (
      <span className="inline-flex items-center gap-1.5 rounded-full bg-emerald-500/12 px-2.5 py-1 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
        <span className="relative flex h-2 w-2">
          <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-emerald-400 opacity-70" />
          <span className="relative inline-flex h-2 w-2 rounded-full bg-emerald-500" />
        </span>
        {isEn ? "Healthy" : "Hoạt động tốt"}
      </span>
    );
  }
  if (status === "DRIVE_OFFLINE") {
    return (
      <span className="inline-flex items-center gap-1.5 rounded-full bg-amber-500/15 px-2.5 py-1 text-[11px] font-semibold text-amber-700 dark:text-amber-300">
        <AlertTriangle className="h-3.5 w-3.5" />
        {isEn ? "Drive Offline" : "Ổ đĩa ngắt kết nối"}
      </span>
    );
  }
  return (
    <span className="inline-flex items-center gap-1.5 rounded-full bg-rose-500/15 px-2.5 py-1 text-[11px] font-semibold text-rose-700 dark:text-rose-300">
      <XCircle className="h-3.5 w-3.5" />
      {isEn ? "Broken Link" : "Liên kết bị hỏng"}
    </span>
  );
}

export function VaultPage() {
  const lang = useLanguage();
  const isEn = lang === "en";
  const relocated = useAppStore((s) => s.relocatedItems);
  const jobs = useAppStore((s) => s.jobs);
  const refreshVault = useAppStore((s) => s.refreshVault);
  const refreshJobs = useAppStore((s) => s.refreshJobs);
  const purgeSafetyBackup = useAppStore((s) => s.purgeSafetyBackup);
  const relinkVaultItem = useAppStore((s) => s.relinkVaultItem);
  const restoreVaultItem = useAppStore((s) => s.restoreVaultItem);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const pushToast = useAppStore((s) => s.pushToast);
  const tVault = useT().vaultPortable;

  useEffect(() => {
    void Promise.all([refreshVault(), refreshJobs()]);
  }, [refreshVault, refreshJobs]);

  const [confirmRestore, setConfirmRestore] = useState<RelocatedItem | null>(
    null
  );
  const [refreshing, setRefreshing] = useState(false);
  const [showPortablePanel, setShowPortablePanel] = useState(false);
  const [portableInspection, setPortableInspection] =
    useState<PortableVaultInspection | null>(null);
  const [portableBusy, setPortableBusy] = useState(false);

  const handleExportManifest = async () => {
    try {
      const path = await api.exportPortableVaultManifest(targetRoot);
      pushToast(
        "success",
        isEn
          ? `Synced Portable Vault manifest at ${path}`
          : `Đã đồng bộ Portable Manifest tại ${path}`
      );
    } catch (err) {
      pushToast(
        "error",
        isEn ? `Manifest sync error: ${String(err)}` : `Lỗi xuất manifest: ${String(err)}`
      );
    }
  };

  const handleInspectPortableVault = async () => {
    const picked = await pickSingleFolder(tVault.pickVault);
    if (!picked) return;
    setPortableBusy(true);
    try {
      const res = await api.inspectPortableVault(picked);
      setPortableInspection(res);
      setShowPortablePanel(true);
    } catch (err) {
      pushToast(
        "error",
        isEn ? `Vault inspect error: ${String(err)}` : `Lỗi kiểm tra Vault: ${String(err)}`
      );
    } finally {
      setPortableBusy(false);
    }
  };

  const handleReattachReady = async () => {
    if (!portableInspection) return;
    const readyIds = portableInspection.items
      .filter((i) => i.status === "READY_TO_REATTACH")
      .map((i) => i.entry.id);
    if (readyIds.length === 0) return;
    setPortableBusy(true);
    try {
      const sum = await api.reattachPortableVault(
        portableInspection.vaultRoot,
        readyIds
      );
      pushToast(
        sum.failures.length === 0 ? "success" : "warning",
        isEn
          ? `Re-attached ${sum.reattachedCount} link(s)${sum.failures.length > 0 ? ` (${sum.failures.length} failed)` : ""}.`
          : `Đã gắn lại ${sum.reattachedCount} liên kết${sum.failures.length > 0 ? ` (${sum.failures.length} lỗi)` : ""}.`
      );
      const updated = await api.inspectPortableVault(portableInspection.vaultRoot);
      setPortableInspection(updated);
      await refreshVault();
    } catch (err) {
      pushToast(
        "error",
        isEn ? `Vault re-attach error: ${String(err)}` : `Lỗi gắn lại Vault: ${String(err)}`
      );
    } finally {
      setPortableBusy(false);
    }
  };

  const heldBackups = jobs.filter((j) => j.status === "SAFETY_HOLD");
  const totalSaved = relocated.reduce((acc, i) => acc + i.sizeBytes, 0);
  const healthyCount = relocated.filter((i) => i.healthStatus === "HEALTHY").length;

  const handleRecheck = async () => {
    setRefreshing(true);
    await refreshVault();
    setRefreshing(false);
    pushToast(
      "info",
      isEn
        ? "Verified health of all links in Vault."
        : "Đã xác minh sức khỏe toàn bộ liên kết trong Vault."
    );
  };

  const handleRelink = async (item: RelocatedItem) => {
    const picked = await pickSingleFolder(
      isEn
        ? `Select new target folder for ${baseName(item.originalPath)}`
        : `Chọn thư mục đích mới cho ${baseName(item.originalPath)}`
    );
    if (!picked) return;
    await relinkVaultItem(item.id, picked);
  };

  return (
    <div className="space-y-6">
      {/* Page Title */}
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="text-xl font-bold tracking-tight text-slate-900 dark:text-white">
            {isEn ? "Link Vault" : "Kho liên kết (Vault)"}
          </h2>
          <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
            {isEn
              ? "Monitor NTFS Junction & Known Folder health, sync Portable Vault Survival Kit, or restore in 1 click."
              : "Theo dõi sức khỏe các thư mục đã chuyển bằng NTFS Junction / Known Folder và hoàn tác 1 chạm bất kỳ lúc nào."}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void handleExportManifest()}
            className="surface-card inline-flex items-center gap-1.5 rounded-xl px-3 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-slate-800 transition"
          >
            <Download className="h-3.5 w-3.5 text-blue-500" />
            {tVault.exportBtn}
          </button>
          <button
            type="button"
            onClick={() => setShowPortablePanel((v) => !v)}
            className="surface-card inline-flex items-center gap-1.5 rounded-xl px-3 py-2 text-xs font-semibold text-blue-700 hover:bg-blue-50 dark:text-blue-300 dark:hover:bg-blue-950/40 transition"
          >
            <FolderSync className="h-3.5 w-3.5" />
            {tVault.importBtn}
          </button>
          <button
            type="button"
            onClick={() => void handleRecheck()}
            className="surface-card inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-slate-800 transition"
          >
            <RefreshCw className={cn("h-3.5 w-3.5", refreshing && "animate-spin")} />
            {isEn ? "Check Link Health" : "Kiểm tra Link Health"}
          </button>
        </div>
      </div>

      {/* Reinstall Windows Survival Kit (Portable Vault Re-Attach) */}
      {showPortablePanel && (
        <section className="surface-card rounded-2xl !border-blue-400/60 p-5 space-y-4">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="max-w-2xl space-y-1">
              <h3 className="flex items-center gap-2 text-sm font-bold text-slate-900 dark:text-white">
                <FolderSync className="h-4 w-4 text-blue-500" />
                {tVault.panelTitle}
              </h3>
              <p className="text-xs leading-relaxed text-slate-500 dark:text-slate-400">
                {tVault.panelDesc}
              </p>
            </div>
            <button
              type="button"
              disabled={portableBusy}
              onClick={() => void handleInspectPortableVault()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-blue-600 px-3.5 py-2 text-xs font-bold text-white shadow-xs hover:bg-blue-700 disabled:opacity-50 transition"
            >
              {tVault.pickVault}
            </button>
          </div>

          {portableInspection && (
            <div className="space-y-3 border-t border-slate-200/70 pt-3 dark:border-slate-800">
              {!portableInspection.manifestFound ? (
                <p className="text-xs text-amber-600 dark:text-amber-400">
                  {tVault.noManifest} ({portableInspection.manifestPath})
                </p>
              ) : (
                <>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-mono text-[11px] text-slate-500">
                      {portableInspection.manifestPath} ({portableInspection.items.length}{" "}
                      {isEn ? "items" : "mục"})
                    </span>
                    {portableInspection.items.some(
                      (i) => i.status === "READY_TO_REATTACH"
                    ) && (
                      <button
                        type="button"
                        disabled={portableBusy}
                        onClick={() => void handleReattachReady()}
                        className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-3.5 py-1.5 text-xs font-bold text-white hover:bg-emerald-700 disabled:opacity-50 transition"
                      >
                        <Link2 className="h-3.5 w-3.5" />
                        {tVault.reattachAll}
                      </button>
                    )}
                  </div>
                  <div className="space-y-2">
                    {portableInspection.items.map((it) => (
                      <div
                        key={it.entry.id}
                        className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-200/70 bg-slate-50/70 px-3.5 py-2.5 text-xs dark:border-slate-800 dark:bg-slate-900/50"
                      >
                        <div className="min-w-0 flex-1">
                          <p className="font-bold text-slate-900 dark:text-white">
                            {it.entry.label}{" "}
                            <span className="font-mono text-[10px] font-normal text-slate-400">
                              ({formatBytes(it.entry.sizeBytes)})
                            </span>
                          </p>
                          <p className="truncate font-mono text-[10.5px] text-slate-500">
                            {it.entry.originalSourcePath} → {it.resolvedVaultPath}
                          </p>
                          <p className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                            {it.reason}
                          </p>
                        </div>
                        <span
                          className={cn(
                            "shrink-0 rounded-full px-2.5 py-0.5 text-[10px] font-bold",
                            it.status === "READY_TO_REATTACH" &&
                              "bg-blue-500/15 text-blue-700 dark:text-blue-300",
                            it.status === "ALREADY_HEALTHY" &&
                              "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300",
                            it.status === "CONFLICT_SOURCE_EXISTS" &&
                              "bg-amber-500/15 text-amber-700 dark:text-amber-300",
                            (it.status === "MISSING_VAULT_DATA" ||
                              it.status === "BLOCKED_BY_SAFETY") &&
                              "bg-rose-500/15 text-rose-700 dark:text-rose-300"
                          )}
                        >
                          {it.status}
                        </span>
                      </div>
                    ))}
                  </div>
                </>
              )}
            </div>
          )}
        </section>
      )}

      {/* 3 Executive Summary Metrics */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div className="surface-card flex items-center gap-3.5 rounded-2xl p-4">
          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-emerald-500/12 text-emerald-600 dark:text-emerald-400">
            <HardDriveDownload className="h-5 w-5" />
          </div>
          <div className="tabular-nums">
            <p className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
              {isEn ? "Space Freed on Source" : "Đã giải phóng trên ổ gốc"}
            </p>
            <p className="text-xl font-bold text-slate-900 dark:text-white">
              {formatBytes(totalSaved)}
            </p>
          </div>
        </div>

        <div className="surface-card flex items-center gap-3.5 rounded-2xl p-4">
          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-blue-500/12 text-blue-600 dark:text-blue-400">
            <ShieldCheck className="h-5 w-5" />
          </div>
          <div className="tabular-nums">
            <p className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
              {isEn ? "Healthy Active Links" : "Liên kết đang hoạt động tốt"}
            </p>
            <p className="text-xl font-bold text-slate-900 dark:text-white">
              {healthyCount}{" "}
              <span className="text-sm font-medium text-slate-400">
                / {relocated.length}
              </span>
            </p>
          </div>
        </div>

        <div className="surface-card flex items-center gap-3.5 rounded-2xl p-4">
          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-amber-500/12 text-amber-600 dark:text-amber-400">
            <ShieldHalf className="h-5 w-5" />
          </div>
          <div className="tabular-nums">
            <p className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
              {isEn ? "24h Backups Pending" : "Dự phòng 24h chờ dọn"}
            </p>
            <p className="text-xl font-bold text-slate-900 dark:text-white">
              {heldBackups.length}
            </p>
          </div>
        </div>
      </div>

      {/* Safety Net 24h Backups waiting for cleanup */}
      {heldBackups.length > 0 && (
        <section className="space-y-2.5">
          <h3 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-amber-600 dark:text-amber-400">
            <ShieldHalf className="h-4 w-4" />
            {isEn
              ? `24h Safety Backups Awaiting Cleanup (${heldBackups.length})`
              : `Bản dự phòng 24h đang chờ xác nhận dọn (${heldBackups.length})`}
          </h3>
          <div className="space-y-2.5">
            {heldBackups.map((job) => (
              <div
                key={job.id}
                className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-2xl !border-amber-300/80 !bg-amber-50/45 p-4 dark:!border-amber-700/60 dark:!bg-amber-950/20"
              >
                <div className="min-w-0">
                  <p className="text-sm font-bold text-slate-900 dark:text-white">
                    {baseName(job.sourcePath)} —{" "}
                    {isEn ? "holding" : "đang giữ"}{" "}
                    <span className="tabular-nums">{formatBytes(job.totalBytes)}</span>{" "}
                    {isEn ? "on source drive" : "trên ổ gốc"}
                  </p>
                  <p className="truncate font-mono text-[11px] text-slate-500 dark:text-slate-400">
                    {job.backupTempPath || job.sourcePath}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => void purgeSafetyBackup(job.id)}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-amber-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-amber-700"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {isEn ? "Purge Backup & Free Space" : "Dọn bản dự phòng & giải phóng"}
                </button>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Relocated Items List */}
      <section className="space-y-3">
        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
          {isEn
            ? `Linked Vault Entries (${relocated.length})`
            : `Danh sách mục đang liên kết (${relocated.length})`}
        </h3>

        {relocated.length === 0 ? (
          <div className="surface-card rounded-2xl px-6 py-14 text-center space-y-1.5">
            <p className="text-sm font-semibold text-slate-700 dark:text-slate-200">
              {isEn ? "Link Vault is empty" : "Kho liên kết đang trống"}
            </p>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              {isEn
                ? "Items moved with Smart Junction or Known Folder appear here for live health monitoring and 1-click restore."
                : "Khi bạn di chuyển ứng dụng hoặc thư mục bằng Liên kết thông minh, chúng sẽ xuất hiện tại đây để theo dõi và hoàn tác 1 chạm."}
            </p>
          </div>
        ) : (
          <div className="space-y-3">
            {relocated.map((item) => (
              <div
                key={item.id}
                className="surface-card rounded-2xl p-4 space-y-3 transition-all hover:border-slate-300 dark:hover:border-slate-600"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-blue-500/12 text-blue-600 dark:bg-blue-400/15 dark:text-blue-300">
                      <Link2 className="h-4.5 w-4.5" />
                    </div>
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-sm font-bold text-slate-900 dark:text-white">
                          {baseName(item.originalPath)}
                        </span>
                        <span className="rounded-md bg-slate-100 px-2 py-0.5 text-[10px] font-semibold text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                          {item.linkType === "JUNCTION"
                            ? "NTFS Junction"
                            : "Known Folder"}
                        </span>
                        <span className="rounded-md bg-emerald-500/12 px-2 py-0.5 text-[11px] font-bold tabular-nums text-emerald-700 dark:text-emerald-400">
                          {formatBytes(item.sizeBytes)}
                        </span>
                      </div>
                      <p className="mt-0.5 text-[11px] text-slate-400">
                        {isEn ? "Moved on" : "Chuyển lúc"}{" "}
                        {formatDateTimeVi(item.movedAt, lang)}
                      </p>
                    </div>
                  </div>
                  <HealthPill status={item.healthStatus} lang={lang} />
                </div>

                {/* Source -> Target link bar */}
                <div className="flex flex-wrap items-center gap-2 rounded-xl bg-slate-50/90 px-3 py-2 font-mono text-[11px] text-slate-600 dark:bg-slate-900/60 dark:text-slate-300">
                  <span className="truncate max-w-[46%]" title={item.originalPath}>
                    {item.originalPath}
                  </span>
                  <ArrowRight className="h-3.5 w-3.5 shrink-0 text-blue-500" />
                  <span
                    className="truncate max-w-[46%] font-semibold text-blue-700 dark:text-blue-300"
                    title={item.currentTargetPath}
                  >
                    {item.currentTargetPath}
                  </span>
                </div>

                <div className="flex flex-wrap items-center justify-end gap-2">
                  <button
                    type="button"
                    onClick={() => void api.openPathInExplorer(item.currentTargetPath)}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700 transition"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    {isEn ? "Open Target" : "Mở thư mục đích"}
                  </button>

                  <button
                    type="button"
                    onClick={() => void handleRelink(item)}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700 transition"
                    title={
                      isEn
                        ? "Use if a removable drive letter changed or target folder was moved manually"
                        : "Dùng khi đổi ký tự ổ đĩa rời hoặc di chuyển thủ công thư mục đích"
                    }
                  >
                    <Link2 className="h-3.5 w-3.5" />
                    {isEn ? "Relink" : "Cập nhật liên kết"}
                  </button>

                  <button
                    type="button"
                    disabled={item.healthStatus !== "HEALTHY"}
                    onClick={() => setConfirmRestore(item)}
                    className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3.5 py-1.5 text-xs font-semibold text-white shadow-xs hover:bg-indigo-700 disabled:opacity-45 transition"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    {isEn ? "Restore to Source" : "Hoàn tác về ổ cũ"}
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Restore Confirmation Dialog */}
      {confirmRestore && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/60 p-4 backdrop-blur-sm">
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            className="surface-card w-full max-w-md rounded-2xl p-5 shadow-2xl space-y-4"
          >
            <div className="flex items-center gap-3">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-600 dark:text-indigo-400">
                <RotateCcw className="h-5 w-5" />
              </div>
              <h4 className="text-base font-bold text-slate-900 dark:text-white">
                {isEn ? "Restore to original drive?" : "Hoàn tác về vị trí ban đầu?"}
              </h4>
            </div>
            <p className="text-xs leading-relaxed text-slate-600 dark:text-slate-300">
              {isEn ? (
                <>
                  DriveShift will safely copy{" "}
                  <strong className="tabular-nums">
                    {formatBytes(confirmRestore.sizeBytes)}
                  </strong>{" "}
                  back from{" "}
                  <code className="font-mono">{confirmRestore.currentTargetPath}</code>,
                  verify <strong>BLAKE3</strong> 100%, then replace the Junction and clean
                  up the vault copy.
                </>
              ) : (
                <>
                  DriveShift sẽ sao chép ngược an toàn{" "}
                  <strong className="tabular-nums">
                    {formatBytes(confirmRestore.sizeBytes)}
                  </strong>{" "}
                  từ{" "}
                  <code className="font-mono">{confirmRestore.currentTargetPath}</code> về
                  vùng đệm trên ổ gốc, xác minh <strong>BLAKE3</strong> khớp 100% rồi mới
                  thay thế Junction và dọn bản trên ổ phụ.
                </>
              )}
            </p>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setConfirmRestore(null)}
                className="rounded-xl border border-slate-200 px-4 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
              >
                {isEn ? "Cancel" : "Hủy"}
              </button>
              <button
                type="button"
                onClick={() => {
                  const target = confirmRestore;
                  setConfirmRestore(null);
                  void restoreVaultItem(target.id);
                }}
                className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-700"
              >
                {isEn ? "Confirm Restore" : "Xác nhận hoàn tác"}
              </button>
            </div>
          </motion.div>
        </div>
      )}
    </div>
  );
}
