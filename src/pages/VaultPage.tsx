import { useEffect, useState } from "react";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  FolderSync,
  HardDrive,
  Play,
  RotateCcw,
  ShieldCheck,
  Trash2,
  Usb,
  XCircle,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSegmentedControl,
} from "../components/ios/IosPrimitives";
import { baseName, cn, formatBytes } from "../lib/format";
import { useLanguage, useT } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type {
  PortableVaultInspection,
  RelocatedItem,
  VaultSubTab,
  WatchdogReport,
} from "../types";
import { HistoryPage } from "./HistoryPage";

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

  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [confirmRestore, setConfirmRestore] = useState<RelocatedItem | null>(
    null
  );
  const [showSurvival, setShowSurvival] = useState(false);
  const [portableInspection, setPortableInspection] =
    useState<PortableVaultInspection | null>(null);
  const [portableBusy, setPortableBusy] = useState(false);
  const [watchdogBusyId, setWatchdogBusyId] = useState<string | null>(null);
  const [watchdogResults, setWatchdogResults] = useState<
    Record<string, WatchdogReport>
  >({});

  useEffect(() => {
    if (vaultAutoOpenSurvivalKit) {
      setShowSurvival(true);
      setVaultAutoOpenSurvivalKit(false);
    }
  }, [vaultAutoOpenSurvivalKit, setVaultAutoOpenSurvivalKit]);

  const safetyHoldJobs = jobs.filter((j) => j.status === "SAFETY_HOLD");
  const totalMovedBytes = relocated.reduce((sum, i) => sum + i.sizeBytes, 0);

  const handleRunWatchdog = async (item: RelocatedItem) => {
    setWatchdogBusyId(item.id);
    try {
      const exe = await api.discoverRelocatedExe(item.originalPath);
      if (!exe) {
        pushToast(
          "info",
          isEn
            ? "Data folder verified (no .exe to launch)."
            : "Đây là thư mục dữ liệu (không có tệp .exe để chạy thử)."
        );
        setWatchdogBusyId(null);
        return;
      }
      const report = await api.runCrashWatchdog(exe, 6);
      setWatchdogResults((prev) => ({ ...prev, [item.id]: report }));
      pushToast(
        report.status === "HEALTHY" ? "success" : "warning",
        isEn ? report.messageEn : report.messageVi
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setWatchdogBusyId(null);
    }
  };

  const handleRelinkPick = async (item: RelocatedItem) => {
    const picked = await pickSingleFolder(
      isEn ? "Locate moved folder" : "Chọn vị trí mới của thư mục"
    );
    if (picked) {
      await relinkVaultItem(item.id, picked);
    }
  };

  const handleInspectPortableVault = async () => {
    const picked = await pickSingleFolder(tVault.pickVault);
    if (!picked) return;
    setPortableBusy(true);
    try {
      const res = await api.inspectPortableVault(picked);
      setPortableInspection(res);
      setShowSurvival(true);
    } catch (err) {
      pushToast("error", String(err));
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
      const res = await api.reattachPortableVault(
        portableInspection.vaultRoot,
        readyIds
      );
      pushToast(
        res.failures.length === 0 ? "success" : "warning",
        isEn
          ? `Reconnected ${res.reattachedCount} folder(s).`
          : `Đã gắn lại ${res.reattachedCount} thư mục thành công.`
      );
      await refreshVault();
      const updated = await api.inspectPortableVault(
        portableInspection.vaultRoot
      );
      setPortableInspection(updated);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setPortableBusy(false);
    }
  };

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="mover"
        state={watchdogBusyId || portableBusy ? "running" : "idle"}
        eyebrow={
          isEn
            ? "Protected Junctions · 1-Tap Restore"
            : "Liên kết bảo vệ · Hoàn tác 1 chạm"
        }
        title={isEn ? "Moved Folders" : "Thư mục đã chuyển"}
        subtitle={
          relocated.length > 0
            ? isEn
              ? `${relocated.length} folders protected · ${formatBytes(totalMovedBytes)} saved on C: with live health & crash watchdog.`
              : `${relocated.length} thư mục đang bảo vệ · tiết kiệm ${formatBytes(totalMovedBytes)} cho ổ C:, có thể kiểm tra chạy thử hoặc trả về ổ gốc bất kỳ lúc nào.`
            : isEn
              ? "Folders moved to another drive appear here for health checks, test launch, and 1-tap restore."
              : "Các thư mục đã chuyển sang ổ khác xuất hiện ở đây để bạn kiểm tra tình trạng, chạy thử hoặc trả về ổ gốc."
        }
        actions={
          <IosSegmentedControl<VaultSubTab>
            value={vaultSubTab}
            onChange={setVaultSubTab}
            options={[
              { id: "links", label: isEn ? "Active" : "Đang quản lý" },
              { id: "history", label: isEn ? "History" : "Lịch sử" },
            ]}
          />
        }
      />

      {vaultSubTab === "history" ? (
        <HistoryPage />
      ) : (
        <div className="space-y-5">
          {/* USB Drive Letter Reassignment Auto-Relink Banner */}
          {volumeRelinkCandidates.length > 0 && (
            <div className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-[12px] p-4">
              <div className="flex items-center gap-3">
                <Usb className="h-5 w-5 shrink-0 text-[var(--accent)]" />
                <div>
                  <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                    {isEn
                      ? `${volumeRelinkCandidates.length} external drive link(s) changed drive letter`
                      : `Phát hiện ${volumeRelinkCandidates.length} thư mục trên ổ rời đổi chữ cái`}
                  </p>
                  <p className="text-[12.5px] text-[var(--text-secondary)]">
                    {isEn
                      ? "Reconnect automatically without moving any files."
                      : "Tự nối lại ngay trong 1 chạm mà không cần copy lại dữ liệu."}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => void applyVolumeRelinkAll()}
                className="btn-ios-primary px-4 py-2 text-[13px]"
              >
                {isEn ? "Reconnect All" : "Tự nối lại"}
              </button>
            </div>
          )}

          {/* 24h Safety Backups Ready to Purge */}
          {safetyHoldJobs.length > 0 && (
            <IosSection
              title={
                isEn ? "24-Hour Safety Backups" : "Bản dự phòng 24 giờ sẵn sàng dọn"
              }
            >
              {safetyHoldJobs.map((job) => (
                <IosListRow
                  key={job.id}
                  icon={<Trash2 className="h-[17px] w-[17px] text-[var(--accent)]" />}
                  title={baseName(job.sourcePath)}
                  subtitle={
                    isEn
                      ? "Original backup copy on source drive"
                      : "Bản gốc dự phòng trên ổ nguồn — xóa để lấy lại dung lượng ngay"
                  }
                  value={formatBytes(job.totalBytes)}
                  trailing={
                    <button
                      type="button"
                      onClick={() => void purgeSafetyBackup(job.id)}
                      className="btn-ios-secondary px-3.5 py-1.5 text-[12.5px]"
                    >
                      {isEn ? "Free Now" : "Dọn ngay"}
                    </button>
                  }
                />
              ))}
            </IosSection>
          )}

          {/* Active Managed Folders — Tap Row to Reveal Calm Actions */}
          {relocated.length === 0 ? (
            <MascotEmptyState
              variant="mover"
              title={
                isEn ? "No moved folders yet" : "Chưa có thư mục nào được chuyển"
              }
              description={
                isEn
                  ? "Move heavy apps, games, or project folders from C: to D: with BLAKE3 verification — they will show up here for 1-tap restore."
                  : "Hãy chuyển các thư mục nặng (Game, Android SDK, AI Models, Downloads...) sang ổ D: có kiểm định BLAKE3 — mọi liên kết sẽ được quản lý an toàn tại đây."
              }
              highlights={
                isEn
                  ? ["BLAKE3 100% verified", "App paths unchanged", "1-tap undo anytime"]
                  : ["Kiểm định BLAKE3 100%", "Ứng dụng mở bình thường", "Trả về ổ gốc 1 chạm"]
              }
            />
          ) : (
          <IosSection
            title={isEn ? "Protected Links" : "Thư mục đang bảo vệ"}
            footer={
              isEn
                ? "Tap any folder to test launch, open in Explorer, or move back to C: anytime."
                : "Chạm vào bất kỳ mục nào để mở thư mục, kiểm tra chạy thử hoặc trả về ổ C:."
            }
          >
            {relocated.map((item) => {
                const isExpanded = expandedId === item.id;
                const wd = watchdogResults[item.id];
                const healthy = item.healthStatus === "HEALTHY";
                const offline = item.healthStatus === "DRIVE_OFFLINE";

                return (
                  <div key={item.id}>
                    <IosListRow
                      icon={
                        healthy ? (
                          <CheckCircle2 className="h-[18px] w-[18px] text-[var(--ok)]" />
                        ) : offline ? (
                          <AlertTriangle className="h-[18px] w-[18px] text-[var(--warn)]" />
                        ) : (
                          <XCircle className="h-[18px] w-[18px] text-[var(--danger)]" />
                        )
                      }
                      title={baseName(item.originalPath)}
                      subtitle={`${item.originalPath} → ${item.currentTargetPath}`}
                      value={formatBytes(item.sizeBytes)}
                      chevron
                      onClick={() =>
                        setExpandedId(isExpanded ? null : item.id)
                      }
                    />

                    {isExpanded && (
                      <div className="bg-[var(--bg-elevated)]/60 px-4 py-3.5 space-y-3">
                        {wd && (
                          <div
                            className={cn(
                              "flex items-center gap-2 rounded-xl px-3 py-2 text-[12.5px]",
                              wd.status === "HEALTHY"
                                ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                                : "bg-[var(--danger-soft)] text-[var(--danger)]"
                            )}
                          >
                            <Activity className="h-4 w-4 shrink-0" />
                            <span>{isEn ? wd.messageEn : wd.messageVi}</span>
                          </div>
                        )}

                        <div className="flex flex-wrap items-center gap-2">
                          <button
                            type="button"
                            onClick={() =>
                              void api.openPathInExplorer(
                                item.currentTargetPath
                              )
                            }
                            className="btn-ios-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 text-[12.5px]"
                          >
                            <FolderOpen className="h-3.5 w-3.5" />
                            <span>{isEn ? "Open Folder" : "Mở thư mục"}</span>
                          </button>

                          <button
                            type="button"
                            disabled={watchdogBusyId === item.id}
                            onClick={() => void handleRunWatchdog(item)}
                            className="btn-ios-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 text-[12.5px]"
                          >
                            <Play className="h-3.5 w-3.5" />
                            <span>
                              {watchdogBusyId === item.id
                                ? isEn
                                  ? "Testing..."
                                  : "Đang kiểm tra..."
                                : isEn
                                  ? "Test Launch"
                                  : "Chạy thử"}
                            </span>
                          </button>

                          {!healthy && (
                            <button
                              type="button"
                              onClick={() => void handleRelinkPick(item)}
                              className="btn-ios-secondary inline-flex items-center gap-1.5 px-3.5 py-1.5 text-[12.5px]"
                            >
                              <FolderSync className="h-3.5 w-3.5" />
                              <span>{isEn ? "Relink..." : "Nối lại..."}</span>
                            </button>
                          )}

                          <button
                            type="button"
                            onClick={() => setConfirmRestore(item)}
                            className="ml-auto inline-flex items-center gap-1.5 rounded-full bg-[var(--accent-soft)] px-3.5 py-1.5 text-[12.5px] font-semibold text-[var(--accent)] hover:opacity-85 transition"
                          >
                            <RotateCcw className="h-3.5 w-3.5" />
                            <span>
                              {isEn ? "Restore to C:" : "Trả về ổ gốc"}
                            </span>
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}
          </IosSection>
          )}

          {/* Reinstall Windows Survival Kit (Clean Collapsible iOS Row) */}
          <IosSection
            title={
              isEn
                ? "Windows Reinstall Recovery"
                : "Cứu hộ sau khi cài lại Windows"
            }
          >
            <IosListRow
              icon={<HardDrive className="h-[18px] w-[18px] text-[var(--accent)]" />}
              title={
                isEn
                  ? "Reconnect Vault After Reinstalling Windows"
                  : "Gắn lại toàn bộ ứng dụng sau cài lại Win"
              }
              subtitle={
                isEn
                  ? "Reads your signed .driveshift-vault.json manifest to reattach links in 1 tap"
                  : "Đọc tệp sao lưu trên ổ D: và gắn lại toàn bộ thư mục chỉ trong 2 giây"
              }
              chevron
              onClick={() => setShowSurvival((v) => !v)}
            />

            {showSurvival && (
              <div className="bg-[var(--bg-elevated)]/50 p-4 space-y-3">
                <div className="flex flex-wrap items-center gap-2.5">
                  <button
                    type="button"
                    disabled={portableBusy}
                    onClick={() => void handleInspectPortableVault()}
                    className="btn-ios-primary px-4 py-2 text-[13px]"
                  >
                    {isEn ? "Select Vault Folder..." : "Chọn thư mục Vault..."}
                  </button>
                  {targetRoot && (
                    <button
                      type="button"
                      onClick={() =>
                        void api
                          .exportPortableVaultManifest(targetRoot)
                          .then(() =>
                            pushToast(
                              "success",
                              isEn
                                ? "Updated recovery manifest."
                                : "Đã cập nhật tệp cứu hộ trên ổ Vault."
                            )
                          )
                      }
                      className="btn-ios-secondary px-4 py-2 text-[13px]"
                    >
                      {isEn ? "Save Recovery File" : "Cập nhật tệp cứu hộ"}
                    </button>
                  )}
                </div>

                {portableInspection && (
                  <div className="space-y-2 pt-1">
                    <div className="flex items-center justify-between text-[12.5px]">
                      <span className="inline-flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                        <ShieldCheck className="h-4 w-4 text-[var(--ok)]" />
                        {portableInspection.integrityStatus === "TAMPERED"
                          ? isEn
                            ? "Warning: Manifest signature mismatch!"
                            : "Cảnh báo: Chữ ký tệp cứu hộ không khớp!"
                          : `${portableInspection.items.length} ${
                              isEn ? "items found" : "mục tìm thấy"
                            }`}
                      </span>
                      {portableInspection.items.some(
                        (i) => i.status === "READY_TO_REATTACH"
                      ) &&
                        portableInspection.integrityStatus !== "TAMPERED" && (
                          <button
                            type="button"
                            disabled={portableBusy}
                            onClick={() => void handleReattachReady()}
                            className="btn-ios-primary px-3.5 py-1.5 text-[12px]"
                          >
                            {isEn ? "Reconnect Ready Items" : "Gắn lại ngay"}
                          </button>
                        )}
                    </div>
                  </div>
                )}
              </div>
            )}
          </IosSection>
        </div>
      )}

      {/* Calm iOS Confirmation Sheet for Restore */}
      {confirmRestore && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-xs"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setConfirmRestore(null);
          }}
        >
          <div className="surface-card w-full max-w-[380px] rounded-2xl p-6 text-center space-y-4 shadow-2xl">
            <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-full bg-[var(--accent-soft)] text-[var(--accent)]">
              <RotateCcw className="h-6 w-6" />
            </div>
            <div className="space-y-1">
              <h3 className="text-[17px] font-semibold text-[var(--text-primary)]">
                {isEn
                  ? `Restore "${baseName(confirmRestore.originalPath)}"?`
                  : `Trả "${baseName(confirmRestore.originalPath)}" về ổ gốc?`}
              </h3>
              <p className="text-[13px] text-[var(--text-secondary)]">
                {isEn
                  ? "Files will be copied back cleanly and verified before removing the link."
                  : "Dữ liệu sẽ được chép lại nguyên vẹn và kiểm tra trước khi gỡ liên kết."}
              </p>
            </div>
            <div className="flex gap-2.5 pt-1">
              <button
                type="button"
                onClick={() => setConfirmRestore(null)}
                className="btn-ios-secondary flex-1 py-2.5 text-[14px]"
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
                className="btn-ios-primary flex-1 py-2.5 text-[14px]"
              >
                {isEn ? "Restore" : "Trả về"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
