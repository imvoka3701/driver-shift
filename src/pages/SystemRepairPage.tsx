import { useEffect, useMemo, useState } from "react";
import {
  CheckCircle2,
  ExternalLink,
  FileWarning,
  FolderOpen,
  MousePointerClick,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  ShieldEllipsis,
  Sliders,
  Sparkles,
  Wrench,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { ContextMenuLocation, SurgicalRepairKind } from "../types";

type RepairTab = "context" | "surgical" | "tweaks";

const KIND_BADGE: Record<SurgicalRepairKind, { vi: string; en: string }> = {
  BROKEN_SHORTCUT: { vi: "Lối tắt hỏng (.lnk)", en: "Broken Shortcut" },
  GHOST_UNINSTALL: { vi: "Mục Uninstall ma", en: "Ghost Uninstall" },
  DEAD_APP_PATH: { vi: "App Paths chết", en: "Dead App Path" },
};

const LOCATION_LABEL: Record<ContextMenuLocation, { vi: string; en: string }> = {
  FILES: { vi: "Tệp", en: "Files" },
  FOLDERS: { vi: "Thư mục", en: "Folders" },
  BACKGROUND: { vi: "Nền màn hình", en: "Background" },
};

export function SystemRepairPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const contextMenus = useAppStore((s) => s.shellContextMenus);
  const contextLoading = useAppStore((s) => s.shellContextLoading);
  const contextBusyId = useAppStore((s) => s.shellContextBusyId);
  const loadShellContextMenus = useAppStore((s) => s.loadShellContextMenus);
  const toggleShellContextMenu = useAppStore((s) => s.toggleShellContextMenu);

  const surgicalReport = useAppStore((s) => s.surgicalReport);
  const surgicalToken = useAppStore((s) => s.surgicalToken);
  const surgicalScanning = useAppStore((s) => s.surgicalScanning);
  const surgicalApplying = useAppStore((s) => s.surgicalApplying);
  const surgicalLastResult = useAppStore((s) => s.surgicalLastResult);
  const regSnapshots = useAppStore((s) => s.regSnapshots);
  const regRestoringId = useAppStore((s) => s.regRestoringId);
  const runSurgicalRepairScan = useAppStore((s) => s.runSurgicalRepairScan);
  const applySelectedSurgicalRepairs = useAppStore(
    (s) => s.applySelectedSurgicalRepairs
  );
  const restoreRegBackupSnapshot = useAppStore(
    (s) => s.restoreRegBackupSnapshot
  );

  const safeTweaks = useAppStore((s) => s.safeTweaks);
  const safeTweaksLoading = useAppStore((s) => s.safeTweaksLoading);
  const safeTweakBusyId = useAppStore((s) => s.safeTweakBusyId);
  const loadSafeSystemTweaks = useAppStore((s) => s.loadSafeSystemTweaks);
  const toggleSafeSystemTweak = useAppStore((s) => s.toggleSafeSystemTweak);

  const [tab, setTab] = useState<RepairTab>("context");
  const [locFilter, setLocFilter] = useState<ContextMenuLocation | "ALL">("ALL");
  const [selectedRepairIds, setSelectedRepairIds] = useState<string[]>([]);

  useEffect(() => {
    if (tab === "context" && contextMenus.length === 0 && !contextLoading) {
      void loadShellContextMenus();
    }
    if (tab === "surgical" && !surgicalReport && !surgicalScanning) {
      void runSurgicalRepairScan();
    }
    if (tab === "tweaks" && safeTweaks.length === 0 && !safeTweaksLoading) {
      void loadSafeSystemTweaks();
    }
  }, [
    tab,
    contextMenus.length,
    contextLoading,
    loadShellContextMenus,
    surgicalReport,
    surgicalScanning,
    runSurgicalRepairScan,
    safeTweaks.length,
    safeTweaksLoading,
    loadSafeSystemTweaks,
  ]);

  useEffect(() => {
    if (!surgicalReport) return;
    setSelectedRepairIds(surgicalReport.items.map((i) => i.id));
  }, [surgicalReport]);

  const { userCtx, systemCtx } = useMemo(() => {
    const filtered = contextMenus.filter(
      (e) => locFilter === "ALL" || e.location === locFilter
    );
    return {
      userCtx: filtered.filter((e) => e.editableAsInvoker),
      systemCtx: filtered.filter((e) => !e.editableAsInvoker),
    };
  }, [contextMenus, locFilter]);

  const selectedRepairSet = useMemo(
    () => new Set(selectedRepairIds),
    [selectedRepairIds]
  );

  const toggleRepairId = (id: string) => {
    setSelectedRepairIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  return (
    <div className="space-y-6">
      <PageMascotHero
        variant="repair"
        state={
          contextLoading ||
          surgicalScanning ||
          surgicalApplying ||
          safeTweaksLoading
            ? "scanning"
            : surgicalLastResult
              ? "done"
              : "idle"
        }
        eyebrow={
          isEn
            ? "100% Reversible HKCU · Automatic .reg Backup"
            : "Hoàn tác 100% chuẩn HKCU · Tự sao lưu tệp .reg"
        }
        title={
          isEn
            ? "Context Menu, Surgical Repair & Tweaks"
            : "Menu chuột phải, Sửa lỗi nhẹ & Tùy chỉnh Win"
        }
        subtitle={
          isEn
            ? "Disable cluttered right-click items via LegacyDisable, fix broken shortcuts with auto .reg undo, and tune Windows safely."
            : "Bật/tắt menu chuột phải chuẩn LegacyDisable, sửa lối tắt hỏng có tự sao lưu .reg và tùy biến Windows an toàn."
        }
        actions={
          <>
            {tab === "context" && (
              <button
                type="button"
                disabled={contextLoading}
                onClick={() => void loadShellContextMenus()}
                className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
              >
                <RefreshCw className={cn("h-3.5 w-3.5", contextLoading && "animate-spin")} />
                <span>{isEn ? "Refresh" : "Làm mới"}</span>
              </button>
            )}
            {tab === "surgical" && (
              <button
                type="button"
                disabled={surgicalScanning}
                onClick={() => void runSurgicalRepairScan()}
                className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
              >
                <RefreshCw className={cn("h-3.5 w-3.5", surgicalScanning && "animate-spin")} />
                <span>
                  {surgicalScanning
                    ? isEn
                      ? "Scanning..."
                      : "Đang quét..."
                    : isEn
                      ? "Rescan"
                      : "Quét lại"}
                </span>
              </button>
            )}
            {tab === "tweaks" && (
              <button
                type="button"
                disabled={safeTweaksLoading}
                onClick={() => void loadSafeSystemTweaks()}
                className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
              >
                <RefreshCw className={cn("h-3.5 w-3.5", safeTweaksLoading && "animate-spin")} />
                <span>{isEn ? "Refresh" : "Làm mới"}</span>
              </button>
            )}
          </>
        }
        bottomBar={
          <div className="flex flex-wrap items-center justify-between gap-3">
            <IosSegmentedControl<RepairTab>
              value={tab}
              onChange={setTab}
              options={[
                { id: "context", label: isEn ? "Context Menu" : "Menu chuột phải" },
                { id: "surgical", label: isEn ? "Safe Repair" : "Sửa lỗi nhẹ" },
                { id: "tweaks", label: isEn ? "Win Tweaks" : "Tùy chỉnh Win" },
              ]}
            />
            <span className="text-[12px] text-[var(--text-secondary)]">
              {isEn
                ? "Never touches risky COM, DLL, or HKLM system keys"
                : "Tuyệt đối không đụng khóa COM/DLL rủi ro hay HKLM hệ thống"}
            </span>
          </div>
        }
      />

      {/* TAB 1: CONTEXT MENU MANAGER (`LegacyDisable`) */}
      {tab === "context" && (
        <div className="space-y-5">
          {/* Scope Filter Chips */}
          <div className="flex flex-wrap items-center gap-2">
            {(["ALL", "FILES", "FOLDERS", "BACKGROUND"] as const).map((loc) => (
              <button
                key={loc}
                type="button"
                onClick={() => setLocFilter(loc)}
                className={cn(
                  "rounded-full px-3.5 py-1.5 text-[12.5px] font-semibold transition",
                  locFilter === loc
                    ? "bg-[var(--accent)] text-white shadow-xs"
                    : "surface-card text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {loc === "ALL"
                  ? isEn
                    ? "All"
                    : "Tất cả"
                  : isEn
                    ? LOCATION_LABEL[loc].en
                    : LOCATION_LABEL[loc].vi}
              </button>
            ))}
          </div>

          <IosSection
            title={
              isEn
                ? `Your Context Menu Entries (${userCtx.length} · Instant LegacyDisable)`
                : `Menu chuột phải của bạn (${userCtx.length} · Bật/tắt chuẩn LegacyDisable)`
            }
            footer={
              isEn
                ? "Toggling OFF only writes Windows' LegacyDisable flag — the original Registry command is never deleted."
                : "Tắt công tắc chỉ ghi cờ LegacyDisable chuẩn Windows — khóa lệnh gốc luôn được giữ nguyên 100% để bật lại bất kỳ lúc nào."
            }
          >
            {userCtx.length === 0 ? (
              <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                {contextLoading
                  ? isEn
                    ? "Reading File Explorer context menu keys..."
                    : "Đang đọc danh sách menu chuột phải..."
                  : isEn
                    ? "No per-user context menu entries in this category."
                    : "Không có mục menu chuột phải cá nhân nào trong nhóm này."}
              </div>
            ) : (
              userCtx.map((entry) => {
                const loc = LOCATION_LABEL[entry.location];
                return (
                  <IosListRow
                    key={entry.id}
                    icon={
                      <MousePointerClick
                        className={cn(
                          "h-[18px] w-[18px]",
                          entry.enabled
                            ? "text-[var(--accent)]"
                            : "text-[var(--text-muted)]"
                        )}
                      />
                    }
                    title={
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate font-semibold">
                          {entry.displayName}
                        </span>
                        <span className="text-[11.5px] font-medium text-[var(--text-muted)]">
                          · {isEn ? loc.en : loc.vi}
                        </span>
                      </div>
                    }
                    subtitle={
                      <span className="block truncate">
                        {entry.command || entry.registryPath}
                      </span>
                    }
                    trailing={
                      <IosSwitch
                        checked={entry.enabled}
                        disabled={contextBusyId === entry.id}
                        onChange={(next) =>
                          void toggleShellContextMenu(entry.id, next)
                        }
                        ariaLabel={entry.displayName}
                      />
                    }
                  />
                );
              })
            )}
          </IosSection>

          {systemCtx.length > 0 && (
            <IosSection
              title={
                isEn
                  ? `System-Wide Entries (${systemCtx.length} · Read-Only)`
                  : `Menu chuột phải toàn máy (${systemCtx.length} · Chỉ xem)`
              }
            >
              {systemCtx.map((entry) => (
                <IosListRow
                  key={entry.id}
                  icon={
                    <ShieldEllipsis className="h-[18px] w-[18px] text-[var(--text-muted)]" />
                  }
                  title={entry.displayName}
                  subtitle={
                    <span className="block truncate">
                      {entry.command || entry.registryPath}
                    </span>
                  }
                  trailing={
                    <span className="text-[11.5px] font-medium text-[var(--text-muted)]">
                      {isEn ? "HKLM · Read-only" : "Chỉ xem"}
                    </span>
                  }
                />
              ))}
            </IosSection>
          )}
        </div>
      )}

      {/* TAB 2: SURGICAL ORPHAN REPAIR + UTF-16LE .REG SNAPSHOT UNDO */}
      {tab === "surgical" && (
        <div className="space-y-5">
          <section className="surface-card rounded-2xl p-5 flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-1">
              <p className="text-[12px] font-medium text-[var(--text-muted)]">
                {isEn
                  ? "Safe surgical issues ready to clean"
                  : "Lỗi nhẹ an toàn sẵn sàng dọn sạch"}
              </p>
              <p className="text-[26px] font-bold leading-none tracking-tight text-[var(--text-primary)] tabular-nums">
                {selectedRepairIds.length}{" "}
                <span className="text-[15px] font-semibold text-[var(--text-secondary)]">
                  {isEn ? "selected item(s)" : "mục đã chọn"}
                </span>
              </p>
              <p className="text-[12px] text-[var(--text-secondary)]">
                {isEn
                  ? "Shortcuts go to Recycle Bin · HKCU keys auto-export to UTF-16LE .reg backup first."
                  : "Lối tắt hỏng vào Thùng rác · Khóa Registry HKCU luôn tự sao lưu .reg trước khi dọn."}
              </p>
            </div>

            <button
              type="button"
              disabled={
                surgicalScanning ||
                surgicalApplying ||
                !surgicalToken ||
                selectedRepairIds.length === 0
              }
              onClick={() => void applySelectedSurgicalRepairs(selectedRepairIds)}
              className="btn-ios-primary inline-flex items-center gap-2 px-5 py-2.5 text-[13.5px]"
            >
              <Sparkles className="h-4 w-4" />
              <span>
                {surgicalApplying
                  ? isEn
                    ? "Repairing..."
                    : "Đang sửa..."
                  : isEn
                    ? "Repair & Auto-Backup .reg"
                    : "Sửa & Tự sao lưu .reg"}
              </span>
            </button>
          </section>

          {(surgicalReport?.skippedOfflineDriveCount ?? 0) > 0 && (
            <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3">
              <ShieldCheck className="h-4 w-4 shrink-0 text-[var(--ok)]" />
              <p className="text-[12.5px] text-[var(--text-secondary)]">
                {isEn
                  ? `Safely skipped ${surgicalReport?.skippedOfflineDriveCount} shortcut/entry pointing to disconnected external drives.`
                  : `Đã bỏ qua an toàn ${surgicalReport?.skippedOfflineDriveCount} mục trỏ tới ổ đĩa rời hiện chưa cắm vào máy.`}
              </p>
            </div>
          )}

          {surgicalLastResult && (
            <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
              <CheckCircle2 className="h-5 w-5 shrink-0 text-[var(--ok)]" />
              <div className="min-w-0 flex-1">
                <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `Cleaned ${surgicalLastResult.repairedShortcuts} shortcut(s) & ${surgicalLastResult.repairedRegistryKeys} HKCU key(s)`
                    : `Đã sửa ${surgicalLastResult.repairedShortcuts} lối tắt hỏng & ${surgicalLastResult.repairedRegistryKeys} khóa Registry HKCU`}
                </p>
                {surgicalLastResult.backupSnapshot && (
                  <p className="truncate text-[12px] text-[var(--text-secondary)]">
                    {surgicalLastResult.backupSnapshot.regBackupPath}
                  </p>
                )}
              </div>
            </div>
          )}

          {(surgicalReport?.items ?? []).length === 0 && !surgicalScanning ? (
            <MascotEmptyState
              variant="repair"
              title={
                isEn
                  ? "System shortcuts & HKCU registry are spotless"
                  : "Hệ thống lối tắt và Registry HKCU rất sạch"
              }
              description={
                isEn
                  ? "Zero broken desktop shortcuts, ghost uninstallers, or dead App Paths were found."
                  : "Không phát hiện lối tắt .lnk hỏng, mục Uninstall ma hay App Paths chết nào cần dọn."
              }
            />
          ) : (
            <IosSection
              title={
                isEn
                  ? "Verified Safe Repair Candidates"
                  : "Danh sách 3 nhóm lỗi an toàn đã kiểm tra"
              }
            >
              {surgicalScanning ? (
                <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                  {isEn
                    ? "Scanning broken shortcuts, ghost uninstall entries & dead App Paths..."
                    : "Đang kiểm tra lối tắt hỏng, mục Uninstall ma và App Paths chết..."}
                </div>
              ) : (
                (surgicalReport?.items ?? []).map((item) => {
                  const checked = selectedRepairSet.has(item.id);
                  const badge = KIND_BADGE[item.kind];
                  return (
                    <IosListRow
                      key={item.id}
                      icon={
                        item.kind === "BROKEN_SHORTCUT" ? (
                          <FileWarning
                            className={cn(
                              "h-[18px] w-[18px]",
                              checked
                                ? "text-[var(--accent)]"
                                : "text-[var(--text-muted)]"
                            )}
                          />
                        ) : (
                          <Wrench
                            className={cn(
                              "h-[18px] w-[18px]",
                              checked
                                ? "text-[var(--accent)]"
                                : "text-[var(--text-muted)]"
                            )}
                          />
                        )
                      }
                      title={
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate font-semibold">
                            {item.title}
                          </span>
                          <span className="text-[11.5px] font-medium text-[var(--text-muted)]">
                            · {isEn ? badge.en : badge.vi}
                          </span>
                        </div>
                      }
                      subtitle={
                        <span className="block truncate">
                          {item.brokenReference} ·{" "}
                          {isEn ? item.reasonEn : item.reasonVi}
                        </span>
                      }
                      onClick={() => toggleRepairId(item.id)}
                      trailing={
                        <IosSwitch
                          checked={checked}
                          onChange={() => toggleRepairId(item.id)}
                          ariaLabel={item.title}
                        />
                      }
                    />
                  );
                })
              )}
            </IosSection>
          )}

          {/* Recent .reg Undo Snapshots */}
          {regSnapshots.length > 0 && (
            <IosSection
              title={
                isEn
                  ? `Recent .reg Backups (${regSnapshots.length} · 1-Click Undo)`
                  : `Bản sao lưu .reg gần đây (${regSnapshots.length} · Hoàn tác 1 chạm)`
              }
            >
              {regSnapshots.map((snap) => (
                <IosListRow
                  key={snap.id}
                  icon={
                    <RotateCcw className="h-[18px] w-[18px] text-[var(--text-secondary)]" />
                  }
                  title={snap.label}
                  subtitle={
                    <span className="block truncate">
                      {snap.regBackupPath}
                    </span>
                  }
                  trailing={
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() =>
                          void api.openPathInExplorer(snap.regBackupPath)
                        }
                        className="btn-ios-secondary p-2"
                        aria-label={isEn ? "Open backup folder" : "Mở tệp .reg"}
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        disabled={regRestoringId === snap.id}
                        onClick={() => void restoreRegBackupSnapshot(snap.id)}
                        className="btn-ios-secondary inline-flex items-center gap-1 px-3 py-1.5 text-[12px]"
                      >
                        <RotateCcw className="h-3.5 w-3.5" />
                        <span>
                          {snap.restoredAt
                            ? isEn
                              ? "Restore Again"
                              : "Khôi phục lại"
                            : isEn
                              ? "Undo"
                              : "Hoàn tác"}
                        </span>
                      </button>
                    </div>
                  }
                />
              ))}
            </IosSection>
          )}
        </div>
      )}

      {/* TAB 3: WINDOWS 11 SAFE SYSTEM TWEAKS (`HKCU` 100% REVERSIBLE) */}
      {tab === "tweaks" && (
        <div className="space-y-5">
          <IosSection
            title={
              isEn
                ? "Safe Reversible Windows Tweaks (HKCU)"
                : "Tinh chỉnh tiện lợi Windows 10/11 (Tự lưu tức thì)"
            }
            footer={
              isEn
                ? "Some File Explorer appearance tweaks (like Classic Win 11 Right-Click Menu) take effect after restarting File Explorer or signing back in."
                : "Riêng tùy chọn Menu chuột phải cổ điển Windows 11 sẽ có hiệu lực ngay sau khi khởi động lại File Explorer."
            }
          >
            {safeTweaks.map((tw) => (
              <IosListRow
                key={tw.id}
                icon={
                  <Sliders
                    className={cn(
                      "h-[18px] w-[18px]",
                      tw.enabled
                        ? "text-[var(--accent)]"
                        : "text-[var(--text-muted)]"
                    )}
                  />
                }
                title={isEn ? tw.titleEn : tw.titleVi}
                subtitle={isEn ? tw.descriptionEn : tw.descriptionVi}
                trailing={
                  <IosSwitch
                    checked={tw.enabled}
                    disabled={safeTweakBusyId === tw.id}
                    onChange={(next) => void toggleSafeSystemTweak(tw.id, next)}
                    ariaLabel={tw.titleVi}
                  />
                }
              />
            ))}
          </IosSection>

          <IosSection title={isEn ? "Windows Settings Shortcuts" : "Lối tắt Hệ thống"}>
            <IosListRow
              icon={
                <ExternalLink className="h-[18px] w-[18px] text-[var(--text-secondary)]" />
              }
              title={
                isEn
                  ? "Open Windows Default Apps Settings"
                  : "Mở cài đặt Ứng dụng mặc định của Windows"
              }
              subtitle={
                isEn
                  ? "Configure default browser, PDF reader & video player cleanly via Windows Settings"
                  : "Đổi trình duyệt, trình đọc PDF & phát video mặc định chuẩn Windows 10/11"
              }
              chevron
              onClick={() => void api.openWindowsDefaultApps()}
            />
          </IosSection>
        </div>
      )}
    </div>
  );
}
