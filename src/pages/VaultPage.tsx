import { useEffect, useState } from "react";
import { motion } from "motion/react";
import {
  Activity,
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Download,
  ExternalLink,
  FolderSync,
  History,
  Link2,
  Play,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  ShieldHalf,
  Trash2,
  Usb,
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
  WatchdogReport,
} from "../types";
import { HistoryPage } from "./HistoryPage";

function HealthPill({ status, lang }: { status: HealthStatus; lang: Language }) {
  const isEn = lang === "en";
  if (status === "HEALTHY") {
    return (
      <span className="inline-flex items-center gap-1.5 rounded border border-[var(--ok)]/30 bg-[var(--ok-soft)] px-2 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--ok)]">
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--ok)]" />
        {isEn ? "HEALTHY" : "HOẠT ĐỘNG TỐT"}
      </span>
    );
  }
  if (status === "DRIVE_OFFLINE") {
    return (
      <span className="inline-flex items-center gap-1.5 rounded border border-[var(--warn)]/35 bg-[var(--warn-soft)] px-2 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--warn)]">
        <AlertTriangle className="h-3 w-3" />
        {isEn ? "DRIVE OFFLINE" : "Ổ NGẮT KẾT NỐI"}
      </span>
    );
  }
  return (
    <span className="inline-flex items-center gap-1.5 rounded border border-[var(--danger)]/35 bg-[var(--danger-soft)] px-2 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--danger)]">
      <XCircle className="h-3 w-3" />
      {isEn ? "BROKEN LINK" : "LIÊN KẾT HỎNG"}
    </span>
  );
}

export function VaultPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const vaultSubTab = useAppStore((s) => s.vaultSubTab);
  const setVaultSubTab = useAppStore((s) => s.setVaultSubTab);
  const vaultAutoOpenSurvivalKit = useAppStore(
    (s) => s.vaultAutoOpenSurvivalKit
  );
  const setVaultAutoOpenSurvivalKit = useAppStore(
    (s) => s.setVaultAutoOpenSurvivalKit
  );
  const relocated = useAppStore((s) => s.relocatedItems);
  const jobs = useAppStore((s) => s.jobs);
  const planSessions = useAppStore((s) => s.planSessions);
  const volumeRelinkCandidates = useAppStore((s) => s.volumeRelinkCandidates);
  const refreshVault = useAppStore((s) => s.refreshVault);
  const refreshJobs = useAppStore((s) => s.refreshJobs);
  const loadPlanSessions = useAppStore((s) => s.loadPlanSessions);
  const scanVolumeRelink = useAppStore((s) => s.scanVolumeRelink);
  const applyVolumeRelinkAll = useAppStore((s) => s.applyVolumeRelinkAll);
  const purgeSafetyBackup = useAppStore((s) => s.purgeSafetyBackup);
  const relinkVaultItem = useAppStore((s) => s.relinkVaultItem);
  const restoreVaultItem = useAppStore((s) => s.restoreVaultItem);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const pushToast = useAppStore((s) => s.pushToast);
  const tVault = useT().vaultPortable;

  useEffect(() => {
    void Promise.all([
      refreshVault(),
      refreshJobs(),
      loadPlanSessions(),
      scanVolumeRelink(),
    ]);
  }, [refreshVault, refreshJobs, loadPlanSessions, scanVolumeRelink]);

  const [confirmRestore, setConfirmRestore] = useState<RelocatedItem | null>(
    null
  );
  const [refreshing, setRefreshing] = useState(false);
  const [showPortablePanel, setShowPortablePanel] = useState(false);
  const [portableInspection, setPortableInspection] =
    useState<PortableVaultInspection | null>(null);
  const [portableBusy, setPortableBusy] = useState(false);

  // Per-item 15s Crash Watchdog state
  const [watchdogBusyId, setWatchdogBusyId] = useState<string | null>(null);
  const [watchdogResults, setWatchdogResults] = useState<
    Record<string, WatchdogReport>
  >({});

  useEffect(() => {
    if (vaultAutoOpenSurvivalKit) {
      setShowPortablePanel(true);
      setVaultAutoOpenSurvivalKit(false);
    }
  }, [vaultAutoOpenSurvivalKit, setVaultAutoOpenSurvivalKit]);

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
        isEn
          ? `Manifest sync error: ${String(err)}`
          : `Lỗi xuất manifest: ${String(err)}`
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
        isEn
          ? `Vault inspect error: ${String(err)}`
          : `Lỗi kiểm tra Vault: ${String(err)}`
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
      const updated = await api.inspectPortableVault(
        portableInspection.vaultRoot
      );
      setPortableInspection(updated);
      await refreshVault();
    } catch (err) {
      pushToast(
        "error",
        isEn
          ? `Vault re-attach error: ${String(err)}`
          : `Lỗi gắn lại Vault: ${String(err)}`
      );
    } finally {
      setPortableBusy(false);
    }
  };

  const handleTestLaunchWatchdog = async (item: RelocatedItem) => {
    setWatchdogBusyId(item.id);
    try {
      const exe = await api.discoverRelocatedExe(item.originalPath);
      if (!exe) {
        setWatchdogResults((prev) => ({
          ...prev,
          [item.id]: {
            status: "NO_EXECUTABLE_FOUND",
            exePath: null,
            exitCode: null,
            watchedMs: 0,
            eventLogExcerpt: null,
            messageVi:
              "Thư mục này chỉ chứa dữ liệu/cache (không có tệp .exe chính để khởi chạy).",
            messageEn:
              "This folder contains data/cache only (no primary .exe found to launch).",
          },
        }));
        return;
      }
      const report = await api.runCrashWatchdog(exe, 8);
      setWatchdogResults((prev) => ({ ...prev, [item.id]: report }));
      pushToast(
        report.status === "CRASH_DETECTED" ? "error" : "success",
        isEn ? report.messageEn : report.messageVi
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setWatchdogBusyId(null);
    }
  };

  const heldBackups = jobs.filter((j) => j.status === "SAFETY_HOLD");
  const totalSaved = relocated.reduce((acc, i) => acc + i.sizeBytes, 0);
  const healthyCount = relocated.filter(
    (i) => i.healthStatus === "HEALTHY"
  ).length;

  const handleRecheck = async () => {
    setRefreshing(true);
    await Promise.all([refreshVault(), scanVolumeRelink()]);
    setRefreshing(false);
    pushToast(
      "info",
      isEn
        ? "Verified Link Health & Win32 Volume Serials."
        : "Đã xác minh sức khỏe liên kết & Volume Serial Win32."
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
    <div className="space-y-5">
      {/* Top Sub-Tab Switcher: Links & Survival Kit | Plan Sessions & History */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] p-1">
          <button
            type="button"
            onClick={() => setVaultSubTab("links")}
            className={cn(
              "inline-flex items-center gap-2 rounded-md px-3 py-1.5 text-[12.5px] font-semibold transition",
              vaultSubTab === "links"
                ? "bg-[var(--accent)] text-white"
                : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            )}
          >
            <ShieldCheck className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? `Vault & Survival Kit (${relocated.length})`
                : `Kho liên kết & Cứu hộ (${relocated.length})`}
            </span>
          </button>
          <button
            type="button"
            onClick={() => setVaultSubTab("history")}
            className={cn(
              "inline-flex items-center gap-2 rounded-md px-3 py-1.5 text-[12.5px] font-semibold transition",
              vaultSubTab === "history"
                ? "bg-[var(--accent)] text-white"
                : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            )}
          >
            <History className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? `Plan Sessions & History (${planSessions.length + jobs.length})`
                : `Phiên Autopilot & Lịch sử (${planSessions.length + jobs.length})`}
            </span>
          </button>
        </div>

        {vaultSubTab === "links" && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => void handleExportManifest()}
              className="surface-card inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition"
            >
              <Download className="h-3.5 w-3.5 text-[var(--accent)]" />
              {tVault.exportBtn}
            </button>
            <button
              type="button"
              onClick={() => setShowPortablePanel((v) => !v)}
              className="surface-card inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12px] font-semibold text-[var(--accent)] hover:bg-[var(--accent-soft)] transition"
            >
              <FolderSync className="h-3.5 w-3.5" />
              {tVault.importBtn}
            </button>
            <button
              type="button"
              onClick={() => void handleRecheck()}
              className="surface-card inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition"
            >
              <RefreshCw
                className={cn("h-3.5 w-3.5", refreshing && "animate-spin")}
              />
              {isEn ? "Verify Health" : "Kiểm tra Health"}
            </button>
          </div>
        )}
      </div>

      {vaultSubTab === "history" ? (
        <div className="space-y-6">
          {/* v3.0 Autopilot Plan Sessions Audit Log */}
          {planSessions.length > 0 && (
            <section className="surface-card overflow-hidden rounded-xl">
              <div className="hairline-b bg-[var(--bg-elevated)] px-4 py-2.5 text-[12px] font-semibold text-[var(--text-primary)]">
                {isEn
                  ? `Autopilot Plan Sessions (${planSessions.length})`
                  : `Nhật ký phiên Autopilot (${planSessions.length})`}
              </div>
              <div className="divide-y divide-[var(--border-subtle)]">
                {planSessions.map((s) => (
                  <div
                    key={s.id}
                    className="flex flex-wrap items-center justify-between gap-3 px-4 py-2.5 text-[12px]"
                  >
                    <div>
                      <span className="font-semibold text-[var(--text-primary)]">
                        {s.goalLabel}
                      </span>
                      <span className="ml-2 font-mono text-[11px] text-[var(--text-muted)]">
                        {formatDateTimeVi(s.createdAt, lang)}
                      </span>
                    </div>
                    <div className="flex items-center gap-3 font-mono">
                      <span className="font-bold text-[var(--ok)] tabular-nums">
                        +{formatBytes(s.reclaimedBytes)}
                      </span>
                      <span
                        className={cn(
                          "rounded px-2 py-0.5 text-[10px] font-bold",
                          s.status === "COMPLETED"
                            ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                            : "bg-[var(--warn-soft)] text-[var(--warn)]"
                        )}
                      >
                        {s.status}
                      </span>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}
          <HistoryPage />
        </div>
      ) : (
        <>
          {/* Compact Telemetry Ribbon — ZERO AI-slop rainbow icon cards */}
          <div className="surface-card flex flex-wrap items-center justify-between gap-4 rounded-xl px-4 py-3 font-mono text-[12px]">
            <div className="flex flex-wrap items-center gap-6">
              <div>
                <span className="block text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                  {isEn ? "Space Freed on Source" : "Đã giải phóng trên ổ gốc"}
                </span>
                <span className="text-[17px] font-bold tabular-nums text-[var(--ok)]">
                  {formatBytes(totalSaved)}
                </span>
              </div>
              <div className="h-7 w-px bg-[var(--border-subtle)]" />
              <div>
                <span className="block text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                  {isEn ? "Link Health" : "Sức khỏe liên kết"}
                </span>
                <span className="text-[17px] font-bold tabular-nums text-[var(--text-primary)]">
                  {healthyCount}
                  <span className="text-[12px] text-[var(--text-muted)]">
                    {" "}
                    / {relocated.length}
                  </span>
                </span>
              </div>
              <div className="h-7 w-px bg-[var(--border-subtle)]" />
              <div>
                <span className="block text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                  {isEn ? "24h Backups Held" : "Dự phòng 24h chờ dọn"}
                </span>
                <span className="text-[17px] font-bold tabular-nums text-[var(--text-primary)]">
                  {heldBackups.length}
                </span>
              </div>
            </div>
            <span className="text-[11px] text-[var(--text-muted)]">
              NTFS Reparse · Win32 Volume Serial · Atomic Rollback
            </span>
          </div>

          {/* USB Volume Serial Auto-Relink Banner */}
          {volumeRelinkCandidates.length > 0 && (
            <section className="rounded-xl border border-[var(--accent)]/50 bg-[var(--accent-soft)] p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-start gap-2.5">
                  <Usb className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent)]" />
                  <div>
                    <h3 className="text-[13.5px] font-bold text-[var(--text-primary)]">
                      {isEn
                        ? `Detected ${volumeRelinkCandidates.length} moved drive letter(s) via Win32 Volume Serial`
                        : `Phát hiện ${volumeRelinkCandidates.length} ổ đĩa đổi ký tự qua Win32 Volume Serial`}
                    </h3>
                    <p className="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                      {isEn
                        ? "DriveShift located your exact Vault folders on their new drive letters and can re-point every NTFS Junction in 1 click."
                        : "DriveShift đã tìm thấy chính xác dữ liệu Vault trên ký tự ổ đĩa mới và có thể nối lại mọi NTFS Junction trong 1 chạm."}
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => void applyVolumeRelinkAll()}
                  className="btn-vermilion inline-flex shrink-0 items-center gap-1.5 rounded-lg px-3.5 py-2 text-[12px]"
                >
                  <Link2 className="h-3.5 w-3.5" />
                  <span>
                    {isEn ? "Auto-Relink All" : "Tự nối lại tất cả"}
                  </span>
                </button>
              </div>

              <div className="space-y-1.5 font-mono text-[11px]">
                {volumeRelinkCandidates.map((c) => (
                  <div
                    key={c.relocatedId}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-3 py-2"
                  >
                    <span className="truncate text-[var(--text-secondary)]">
                      {c.oldTargetPath} →{" "}
                      <strong className="text-[var(--ok)]">
                        {c.detectedNewTargetPath}
                      </strong>
                    </span>
                    <span className="text-[10px] text-[var(--text-muted)]">
                      SERIAL {c.volumeSerial.toString(16).toUpperCase().padStart(8, "0")}
                    </span>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* Reinstall Windows Survival Kit (Portable Vault Re-Attach) */}
          {showPortablePanel && (
            <section className="surface-card rounded-xl border-[var(--accent)]/40 p-4 space-y-4">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="max-w-2xl space-y-1">
                  <h3 className="flex items-center gap-2 text-[13.5px] font-bold text-[var(--text-primary)]">
                    <FolderSync className="h-4 w-4 text-[var(--accent)]" />
                    {tVault.panelTitle}
                  </h3>
                  <p className="text-[12px] leading-relaxed text-[var(--text-secondary)]">
                    {tVault.panelDesc}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={portableBusy}
                  onClick={() => void handleInspectPortableVault()}
                  className="btn-vermilion inline-flex items-center gap-1.5 rounded-lg px-3.5 py-2 text-[12px]"
                >
                  {tVault.pickVault}
                </button>
              </div>

              {portableInspection && (
                <div className="hairline-t space-y-3 pt-3">
                  {!portableInspection.manifestFound ? (
                    <p className="text-[12px] text-[var(--warn)]">
                      {tVault.noManifest} ({portableInspection.manifestPath})
                    </p>
                  ) : (
                    <>
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="font-mono text-[11px] text-[var(--text-muted)]">
                          {portableInspection.manifestPath} (
                          {portableInspection.items.length}{" "}
                          {isEn ? "items" : "mục"})
                        </span>
                        {portableInspection.items.some(
                          (i) => i.status === "READY_TO_REATTACH"
                        ) && (
                          <button
                            type="button"
                            disabled={portableBusy}
                            onClick={() => void handleReattachReady()}
                            className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--ok)] px-3 py-1.5 text-[12px] font-semibold text-white hover:opacity-90 disabled:opacity-50"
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
                            className="surface-elevated flex flex-wrap items-center justify-between gap-2 rounded-lg px-3.5 py-2.5 text-[12px]"
                          >
                            <div className="min-w-0 flex-1">
                              <p className="font-bold text-[var(--text-primary)]">
                                {it.entry.label}{" "}
                                <span className="font-mono text-[10.5px] font-normal text-[var(--text-muted)]">
                                  ({formatBytes(it.entry.sizeBytes)})
                                </span>
                              </p>
                              <p className="truncate font-mono text-[10.5px] text-[var(--text-secondary)]">
                                {it.entry.originalSourcePath} →{" "}
                                {it.resolvedVaultPath}
                              </p>
                              <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                {it.reason}
                              </p>
                            </div>
                            <span className="shrink-0 rounded border border-[var(--border-strong)] bg-[var(--bg-card)] px-2 py-0.5 font-mono text-[10px] font-bold text-[var(--text-primary)]">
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

          {/* Safety Net 24h Backups waiting for cleanup */}
          {heldBackups.length > 0 && (
            <section className="space-y-2.5">
              <h3 className="flex items-center gap-1.5 font-mono text-[11px] font-bold uppercase tracking-wider text-[var(--warn)]">
                <ShieldHalf className="h-3.5 w-3.5" />
                {isEn
                  ? `24h Safety Backups Awaiting Cleanup (${heldBackups.length})`
                  : `Bản dự phòng 24h chờ dọn (${heldBackups.length})`}
              </h3>
              <div className="space-y-2">
                {heldBackups.map((job) => (
                  <div
                    key={job.id}
                    className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--warn)]/40 bg-[var(--warn-soft)] p-3.5"
                  >
                    <div className="min-w-0">
                      <p className="text-[13px] font-bold text-[var(--text-primary)]">
                        {baseName(job.sourcePath)} —{" "}
                        <span className="font-mono tabular-nums">
                          {formatBytes(job.totalBytes)}
                        </span>
                      </p>
                      <p className="truncate font-mono text-[11px] text-[var(--text-secondary)]">
                        {job.backupTempPath || job.sourcePath}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => void purgeSafetyBackup(job.id)}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--warn)] px-3 py-1.5 text-[12px] font-semibold text-white hover:opacity-90"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      {isEn ? "Purge Backup" : "Dọn dự phòng"}
                    </button>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* Relocated Items List */}
          <section className="space-y-2.5">
            {relocated.length === 0 ? (
              <div className="surface-card rounded-xl px-6 py-14 text-center space-y-1.5">
                <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                  {isEn ? "Link Vault is empty" : "Kho liên kết đang trống"}
                </p>
                <p className="text-[12px] text-[var(--text-secondary)]">
                  {isEn
                    ? "Relocated apps and Known Folders appear here for live health monitoring, 15s Crash Watchdog testing, and 1-click restore."
                    : "Các ứng dụng và thư mục đã chuyển sẽ hiện tại đây để theo dõi sức khỏe, test chạy thử Watchdog 15s và hoàn tác 1 chạm."}
                </p>
              </div>
            ) : (
              <div className="space-y-2.5">
                {relocated.map((item) => {
                  const wd = watchdogResults[item.id];
                  const wdBusy = watchdogBusyId === item.id;
                  return (
                    <div
                      key={item.id}
                      className="surface-card rounded-xl p-4 space-y-3"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="truncate text-[14px] font-bold text-[var(--text-primary)]">
                              {baseName(item.originalPath)}
                            </span>
                            <span className="rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--text-secondary)]">
                              {item.linkType === "JUNCTION"
                                ? "NTFS JUNCTION"
                                : "KNOWN FOLDER"}
                            </span>
                            <span className="font-mono text-[12px] font-bold tabular-nums text-[var(--ok)]">
                              {formatBytes(item.sizeBytes)}
                            </span>
                          </div>
                          <p className="mt-0.5 font-mono text-[11px] text-[var(--text-muted)]">
                            {isEn ? "Moved" : "Chuyển lúc"}{" "}
                            {formatDateTimeVi(item.movedAt, lang)}
                          </p>
                        </div>
                        <HealthPill status={item.healthStatus} lang={lang} />
                      </div>

                      {/* Source -> Target link path strip */}
                      <div className="surface-elevated flex flex-wrap items-center gap-2 rounded-lg px-3 py-2 font-mono text-[11px]">
                        <span
                          className="truncate max-w-[46%] text-[var(--text-secondary)]"
                          title={item.originalPath}
                        >
                          {item.originalPath}
                        </span>
                        <ArrowRight className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                        <span
                          className="truncate max-w-[46%] font-semibold text-[var(--text-primary)]"
                          title={item.currentTargetPath}
                        >
                          {item.currentTargetPath}
                        </span>
                      </div>

                      {/* Inline Post-Move Crash Watchdog Result */}
                      {wd && (
                        <div
                          className={cn(
                            "flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2 text-[12px]",
                            wd.status === "CRASH_DETECTED" &&
                              "border-[var(--danger)]/40 bg-[var(--danger-soft)] text-[var(--danger)]",
                            wd.status === "HEALTHY" &&
                              "border-[var(--ok)]/40 bg-[var(--ok-soft)] text-[var(--ok)]",
                            wd.status === "NO_EXECUTABLE_FOUND" &&
                              "border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                          )}
                        >
                          <span className="flex items-center gap-2 font-medium">
                            {wd.status === "HEALTHY" ? (
                              <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
                            ) : (
                              <Activity className="h-3.5 w-3.5 shrink-0" />
                            )}
                            <span>{isEn ? wd.messageEn : wd.messageVi}</span>
                          </span>
                          {wd.status === "CRASH_DETECTED" && (
                            <button
                              type="button"
                              onClick={() => setConfirmRestore(item)}
                              className="rounded bg-[var(--danger)] px-2.5 py-1 text-[11px] font-bold text-white"
                            >
                              {isEn ? "1-Click Rollback" : "Hoàn tác ngay"}
                            </button>
                          )}
                        </div>
                      )}

                      {/* Action Row */}
                      <div className="flex flex-wrap items-center justify-end gap-2">
                        <button
                          type="button"
                          disabled={wdBusy || item.healthStatus !== "HEALTHY"}
                          onClick={() => void handleTestLaunchWatchdog(item)}
                          className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--ok)] disabled:opacity-45 transition"
                          title={
                            isEn
                              ? "Launch the app via its original path and monitor for crashes (Event ID 1000/1001)"
                              : "Khởi chạy thử app qua đường dẫn gốc và giám sát crash trong 8 giây"
                          }
                        >
                          {wdBusy ? (
                            <RefreshCw className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />
                          ) : (
                            <Play className="h-3 w-3 text-[var(--ok)]" />
                          )}
                          {wdBusy
                            ? isEn
                              ? "Watching..."
                              : "Đang giám sát..."
                            : isEn
                              ? "Test Launch"
                              : "Chạy thử Watchdog"}
                        </button>

                        <button
                          type="button"
                          onClick={() =>
                            void api.openPathInExplorer(item.currentTargetPath)
                          }
                          className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
                        >
                          <ExternalLink className="h-3.5 w-3.5" />
                          {isEn ? "Open Vault" : "Mở thư mục"}
                        </button>

                        <button
                          type="button"
                          onClick={() => void handleRelink(item)}
                          className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
                        >
                          <Link2 className="h-3.5 w-3.5" />
                          {isEn ? "Relink" : "Nối lại"}
                        </button>

                        <button
                          type="button"
                          disabled={item.healthStatus !== "HEALTHY"}
                          onClick={() => setConfirmRestore(item)}
                          className="btn-vermilion inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12px]"
                        >
                          <RotateCcw className="h-3.5 w-3.5" />
                          {isEn ? "Restore" : "Hoàn tác"}
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </>
      )}

      {/* Restore Confirmation Dialog */}
      {confirmRestore && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-[2px]">
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: 6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            className="surface-card w-full max-w-md rounded-xl p-5 shadow-2xl space-y-4"
          >
            <div className="flex items-center gap-2.5">
              <RotateCcw className="h-5 w-5 text-[var(--accent)]" />
              <h4 className="text-[15px] font-bold text-[var(--text-primary)]">
                {isEn
                  ? "Restore to original drive?"
                  : "Hoàn tác về vị trí ban đầu?"}
              </h4>
            </div>
            <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
              {isEn ? (
                <>
                  DriveShift will safely copy{" "}
                  <strong className="font-mono text-[var(--text-primary)]">
                    {formatBytes(confirmRestore.sizeBytes)}
                  </strong>{" "}
                  back from{" "}
                  <code className="font-mono text-[var(--text-primary)]">
                    {confirmRestore.currentTargetPath}
                  </code>
                  , verify <strong>BLAKE3</strong> 100%, then swap the Junction
                  and clean up the vault copy.
                </>
              ) : (
                <>
                  DriveShift sẽ sao chép ngược an toàn{" "}
                  <strong className="font-mono text-[var(--text-primary)]">
                    {formatBytes(confirmRestore.sizeBytes)}
                  </strong>{" "}
                  từ{" "}
                  <code className="font-mono text-[var(--text-primary)]">
                    {confirmRestore.currentTargetPath}
                  </code>{" "}
                  về ổ gốc, xác minh <strong>BLAKE3</strong> khớp 100% rồi mới
                  thay thế Junction và dọn bản trên ổ phụ.
                </>
              )}
            </p>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setConfirmRestore(null)}
                className="rounded-lg border border-[var(--border-strong)] px-4 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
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
                className="btn-vermilion rounded-lg px-4 py-2 text-[12px]"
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
