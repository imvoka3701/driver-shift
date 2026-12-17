import { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowRight,
  CheckCircle2,
  Download,
  Eye,
  FolderOpen,
  Package,
  PackageCheck,
  Search,
  ShieldAlert,
  ShieldCheck,
  Square,
  Trash2,
} from "lucide-react";
import {
  IosGlassIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickFiles } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { InstalledAppInfo, InstalledAppSource } from "../types";

type UninstallerTab = "installed" | "monitor" | "updates";
type SourceFilter = "ALL" | "CLASSIC" | "STORE";

export function UninstallerPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const appsReport = useAppStore((s) => s.installedAppsReport);
  const appsLoading = useAppStore((s) => s.installedAppsLoading);
  const uninstallingId = useAppStore((s) => s.uninstallingAppId);
  const followup = useAppStore((s) => s.uninstallFollowup);
  const leftoverToken = useAppStore((s) => s.uninstallLeftoverToken);
  const cleaningLeftovers = useAppStore((s) => s.uninstallCleaningLeftovers);
  const loadInstalledApps = useAppStore((s) => s.loadInstalledApps);
  const uninstallAppAndScanLeftovers = useAppStore(
    (s) => s.uninstallAppAndScanLeftovers
  );
  const clearUninstallFollowup = useAppStore((s) => s.clearUninstallFollowup);
  const recycleFollowupLeftovers = useAppStore(
    (s) => s.recycleFollowupLeftovers
  );

  const manifests = useAppStore((s) => s.installManifests);
  const manifestsLoading = useAppStore((s) => s.installManifestsLoading);
  const monitorRunning = useAppStore((s) => s.installMonitorRunning);
  const loadInstallManifests = useAppStore((s) => s.loadInstallManifests);
  const runMonitoredInstaller = useAppStore((s) => s.runMonitoredInstaller);
  const removeInstallManifest = useAppStore((s) => s.removeInstallManifest);

  const wingetReport = useAppStore((s) => s.wingetReport);
  const wingetToken = useAppStore((s) => s.wingetToken);
  const wingetChecking = useAppStore((s) => s.wingetChecking);
  const wingetUpgrading = useAppStore((s) => s.wingetUpgrading);
  const wingetLastExecution = useAppStore((s) => s.wingetLastExecution);
  const checkAppUpdates = useAppStore((s) => s.checkAppUpdates);
  const cancelWingetOp = useAppStore((s) => s.cancelWingetOp);
  const upgradeSelectedApps = useAppStore((s) => s.upgradeSelectedApps);

  const [tab, setTab] = useState<UninstallerTab>("installed");
  const [search, setSearch] = useState("");
  const [sourceFilter, setSourceFilter] = useState<SourceFilter>("ALL");
  const [expandedAppId, setExpandedAppId] = useState<string | null>(null);
  const [selectedLeftoverPaths, setSelectedLeftoverPaths] = useState<string[]>(
    []
  );
  const [monitorAppHint, setMonitorAppHint] = useState("");
  const [expandedManifestId, setExpandedManifestId] = useState<string | null>(
    null
  );
  const [selectedWingetIds, setSelectedWingetIds] = useState<string[]>([]);

  useEffect(() => {
    if (tab === "installed" && !appsReport && !appsLoading) {
      void loadInstalledApps();
    }
    if (tab === "monitor" && manifests.length === 0 && !manifestsLoading) {
      void loadInstallManifests();
    }
    if (tab === "updates" && !wingetReport && !wingetChecking) {
      void checkAppUpdates();
    }
  }, [
    tab,
    appsReport,
    appsLoading,
    loadInstalledApps,
    manifests.length,
    manifestsLoading,
    loadInstallManifests,
    wingetReport,
    wingetChecking,
    checkAppUpdates,
  ]);

  useEffect(() => {
    if (!followup) {
      setSelectedLeftoverPaths([]);
      return;
    }
    setSelectedLeftoverPaths(followup.leftovers.map((l) => l.path));
  }, [followup]);

  useEffect(() => {
    if (!wingetReport) return;
    setSelectedWingetIds(wingetReport.packages.map((p) => p.id));
  }, [wingetReport]);

  const filteredApps = useMemo(() => {
    const list = appsReport?.apps ?? [];
    const q = search.trim().toLowerCase();
    return list.filter((app) => {
      if (sourceFilter === "CLASSIC" && app.source === "STORE_UWP") return false;
      if (sourceFilter === "STORE" && app.source !== "STORE_UWP") return false;
      if (q) {
        const hay = `${app.name} ${app.publisher} ${app.version}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }, [appsReport, search, sourceFilter]);

  const selectedLeftoverSet = useMemo(
    () => new Set(selectedLeftoverPaths),
    [selectedLeftoverPaths]
  );

  const selectedLeftoverBytes = useMemo(() => {
    return (followup?.leftovers ?? [])
      .filter((l) => selectedLeftoverSet.has(l.path))
      .reduce((acc, l) => acc + l.sizeBytes, 0);
  }, [followup, selectedLeftoverSet]);

  const selectedWingetSet = useMemo(
    () => new Set(selectedWingetIds),
    [selectedWingetIds]
  );

  const handlePickAndMonitorInstaller = async () => {
    const picked = await pickFiles(
      isEn
        ? "Select .exe or .msi installer to monitor"
        : "Chọn tệp bộ cài (.exe / .msi) để giám sát"
    );
    if (picked[0]) {
      await runMonitoredInstaller(picked[0], monitorAppHint.trim() || undefined);
      setMonitorAppHint("");
    }
  };

  const sourceBadge = (src: InstalledAppSource) => {
    if (src === "STORE_UWP") return "Microsoft Store";
    if (src === "CLASSIC_USER") return isEn ? "User App" : "Ứng dụng người dùng";
    return isEn ? "Classic Win32" : "Cổ điển";
  };

  const handleUninstallClick = async (app: InstalledAppInfo) => {
    setExpandedAppId(null);
    await uninstallAppAndScanLeftovers(app);
  };

  return (
    <div className="space-y-6">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="text-[26px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn
              ? "Clean Uninstaller, Monitor & Updates"
              : "Gỡ sạch App, Giám sát Cài đặt & Cập nhật"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Uninstall Classic & Store apps with leftover preview, monitor new setups with zero kernel driver, and update apps via official Microsoft winget."
              : "Gỡ ứng dụng kèm xem trước tàn dư vào Thùng rác, giám sát cài đặt không cần driver và cập nhật chính hãng qua Microsoft winget."}
          </p>
        </div>

        <div className="shrink-0 pt-1.5">
          {tab === "installed" && (
            <button
              type="button"
              disabled={appsLoading}
              onClick={() => void loadInstalledApps()}
              className="text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 disabled:opacity-40 transition"
            >
              {appsLoading
                ? isEn
                  ? "Scanning..."
                  : "Đang tải..."
                : isEn
                  ? "Refresh"
                  : "Quét lại"}
            </button>
          )}
          {tab === "monitor" && (
            <button
              type="button"
              disabled={manifestsLoading}
              onClick={() => void loadInstallManifests()}
              className="text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 disabled:opacity-40 transition"
            >
              {isEn ? "Refresh" : "Làm mới"}
            </button>
          )}
          {tab === "updates" &&
            (wingetChecking || wingetUpgrading ? (
              <button
                type="button"
                onClick={() => void cancelWingetOp()}
                className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger-soft)] px-4 py-1.5 text-[13px] font-semibold text-[var(--danger)]"
              >
                <Square className="h-3 w-3" />
                <span>{isEn ? "Stop" : "Dừng"}</span>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void checkAppUpdates()}
                className="text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 transition"
              >
                {isEn ? "Check Updates" : "Kiểm tra lại"}
              </button>
            ))}
        </div>
      </div>

      {/* 3-Tab Single-Line Segmented Control */}
      <IosSegmentedControl<UninstallerTab>
        value={tab}
        onChange={setTab}
        className="w-full"
        options={[
          { id: "installed", label: isEn ? "Installed" : "Đã cài" },
          { id: "monitor", label: isEn ? "Install Monitor" : "Cài đặt sạch" },
          { id: "updates", label: isEn ? "Updates" : "Cập nhật" },
        ]}
      />

      {/* TAB 1: INSTALLED APPS & POST-UNINSTALL LEFTOVER PREVIEW */}
      {tab === "installed" && (
        <div className="space-y-5">
          {/* Post-Uninstall Dry-Run Leftover Cleanup Drawer */}
          {followup && (
            <section className="surface-hero-glass rounded-2xl p-5 space-y-4">
              <div className="relative z-10 flex flex-wrap items-center justify-between gap-3">
                <div>
                  <p className="text-[15.5px] font-bold text-[var(--text-primary)]">
                    {isEn ? followup.messageEn : followup.messageVi}
                  </p>
                  <p className="text-[12.5px] text-[var(--text-secondary)]">
                    {followup.leftovers.length > 0
                      ? isEn
                        ? "Review leftover items below — confirmed items move safely to Windows Recycle Bin."
                        : "Kiểm tra các thư mục tàn dư bên dưới — mục đã chọn sẽ đưa an toàn vào Thùng rác Windows."
                      : isEn
                        ? "No leftover folders detected."
                        : "Không còn thư mục thừa nào."}
                  </p>
                </div>

                <div className="flex items-center gap-2">
                  {followup.leftovers.length > 0 && (
                    <button
                      type="button"
                      disabled={
                        cleaningLeftovers ||
                        !leftoverToken ||
                        selectedLeftoverPaths.length === 0
                      }
                      onClick={() =>
                        void recycleFollowupLeftovers(selectedLeftoverPaths)
                      }
                      className="btn-ios-primary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      <span>
                        {isEn
                          ? `To Recycle Bin (${formatBytes(selectedLeftoverBytes)})`
                          : `Đưa vào Thùng rác (${formatBytes(selectedLeftoverBytes)})`}
                      </span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={clearUninstallFollowup}
                    className="btn-ios-secondary px-3.5 py-2 text-[12.5px]"
                  >
                    {isEn ? "Dismiss" : "Đóng"}
                  </button>
                </div>
              </div>

              {followup.leftovers.length > 0 && (
                <div className="relative z-10 divide-y divide-[var(--border-subtle)] rounded-xl bg-[var(--bg-elevated)]">
                  {followup.leftovers.map((item) => {
                    const checked = selectedLeftoverSet.has(item.path);
                    return (
                      <IosListRow
                        key={item.path}
                        icon={
                          <IosGlassIcon active={item.fromInstallMonitor}>
                            <FolderOpen className="h-4 w-4" />
                          </IosGlassIcon>
                        }
                        title={
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="truncate font-semibold">
                              {item.path}
                            </span>
                            {item.fromInstallMonitor && (
                              <span className="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--accent)]">
                                Install Monitor
                              </span>
                            )}
                          </div>
                        }
                        subtitle={`${item.label} · ${item.fileCount} ${isEn ? "files" : "tệp"}`}
                        value={formatBytes(item.sizeBytes)}
                        onClick={() =>
                          setSelectedLeftoverPaths((prev) =>
                            prev.includes(item.path)
                              ? prev.filter((p) => p !== item.path)
                              : [...prev, item.path]
                          )
                        }
                        trailing={
                          <IosSwitch
                            checked={checked}
                            onChange={() =>
                              setSelectedLeftoverPaths((prev) =>
                                prev.includes(item.path)
                                  ? prev.filter((p) => p !== item.path)
                                  : [...prev, item.path]
                              )
                            }
                            ariaLabel={item.path}
                          />
                        }
                      />
                    );
                  })}
                </div>
              )}
            </section>
          )}

          {/* Instant Search + Source Filter Pills */}
          <div className="flex flex-wrap items-center gap-3">
            <div className="relative min-w-[220px] flex-1">
              <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={
                  isEn
                    ? "Search installed apps or publisher..."
                    : "Tìm ứng dụng đã cài hoặc nhà phát hành..."
                }
                className="w-full rounded-xl bg-[var(--fill-tertiary)] py-2.5 pl-10 pr-3.5 text-[13.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]/40"
              />
            </div>

            <div className="flex items-center gap-1.5">
              {(
                [
                  { id: "ALL", label: isEn ? "All" : "Tất cả" },
                  { id: "CLASSIC", label: isEn ? "Classic" : "Cổ điển" },
                  { id: "STORE", label: "Store" },
                ] as { id: SourceFilter; label: string }[]
              ).map((f) => (
                <button
                  key={f.id}
                  type="button"
                  onClick={() => setSourceFilter(f.id)}
                  className={cn(
                    "rounded-full px-3.5 py-1.5 text-[12.5px] font-semibold transition",
                    sourceFilter === f.id
                      ? "bg-[var(--accent)] text-white shadow-xs"
                      : "surface-card text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {f.label}
                </button>
              ))}
            </div>
          </div>

          <IosSection
            title={
              isEn
                ? `Installed Applications (${filteredApps.length})`
                : `Ứng dụng đã cài trên máy (${filteredApps.length})`
            }
            footer={
              isEn
                ? "Tap any app to reveal Uninstall & Leftover Scan. Core Windows Store components are locked permanently."
                : "Chạm vào ứng dụng bất kỳ để mở tùy chọn Gỡ & Quét rác. Các gói lõi Windows Store luôn bị khóa bảo vệ cứng."
            }
          >
            {filteredApps.length === 0 ? (
              <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                {appsLoading
                  ? isEn
                    ? "Reading installed Classic & Store applications..."
                    : "Đang quét danh sách ứng dụng Classic & Microsoft Store..."
                  : isEn
                    ? "No matching applications found."
                    : "Không tìm thấy ứng dụng phù hợp."}
              </div>
            ) : (
              filteredApps.slice(0, 80).map((app) => {
                const expanded = expandedAppId === app.id;
                const busy = uninstallingId === app.id;
                return (
                  <div key={app.id}>
                    <IosListRow
                      icon={
                        <IosGlassIcon active={Boolean(app.monitoredManifestId)}>
                          {app.isProtectedSystem ? (
                            <ShieldAlert className="h-4 w-4 text-[var(--ok)]" />
                          ) : (
                            <Package className="h-4 w-4" />
                          )}
                        </IosGlassIcon>
                      }
                      title={
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate font-semibold">
                            {app.name}
                          </span>
                          {app.version && (
                            <span className="text-[11.5px] text-[var(--text-muted)]">
                              v{app.version}
                            </span>
                          )}
                          {app.monitoredManifestId && (
                            <span className="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--accent)]">
                              {isEn ? "Monitored" : "Đã giám sát"}
                            </span>
                          )}
                          {app.isProtectedSystem && (
                            <span className="rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)]">
                              {isEn ? "Protected System" : "Lõi Windows · Khóa cứng"}
                            </span>
                          )}
                        </div>
                      }
                      subtitle={`${app.publisher || sourceBadge(app.source)} · ${sourceBadge(app.source)}`}
                      value={
                        app.estimatedBytes > 0
                          ? formatBytes(app.estimatedBytes)
                          : undefined
                      }
                      chevron={!app.isProtectedSystem}
                      onClick={() =>
                        setExpandedAppId(expanded ? null : app.id)
                      }
                    />

                    <AnimatePresence initial={false}>
                      {expanded && (
                        <motion.div
                          initial={{ height: 0, opacity: 0 }}
                          animate={{ height: "auto", opacity: 1 }}
                          exit={{ height: 0, opacity: 0 }}
                          transition={{ duration: 0.18 }}
                          className="overflow-hidden bg-[var(--bg-elevated)]/65"
                        >
                          <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                            <p className="min-w-0 flex-1 truncate text-[12px] text-[var(--text-secondary)]">
                              {app.isProtectedSystem
                                ? app.protectionReason ||
                                  (isEn
                                    ? "Protected core Windows component."
                                    : "Thành phần lõi hệ thống được bảo vệ cứng.")
                                : app.installLocation ||
                                  app.packageFullName ||
                                  app.id}
                            </p>
                            <div className="flex items-center gap-2">
                              {app.installLocation && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    void api.openPathInExplorer(
                                      app.installLocation!
                                    )
                                  }
                                  className="btn-ios-secondary inline-flex items-center gap-1 px-3 py-1.5 text-[12px]"
                                >
                                  <FolderOpen className="h-3.5 w-3.5" />
                                  <span>{isEn ? "Folder" : "Mở thư mục"}</span>
                                </button>
                              )}
                              <button
                                type="button"
                                disabled={
                                  app.isProtectedSystem ||
                                  busy ||
                                  Boolean(uninstallingId)
                                }
                                onClick={() => void handleUninstallClick(app)}
                                className={cn(
                                  "inline-flex items-center gap-1.5 rounded-full px-4 py-1.5 text-[12.5px] font-semibold transition",
                                  app.isProtectedSystem
                                    ? "bg-[var(--fill-tertiary)] text-[var(--text-muted)] cursor-not-allowed"
                                    : "bg-[var(--danger)] text-white hover:opacity-90 disabled:opacity-45"
                                )}
                              >
                                <Trash2 className="h-3.5 w-3.5" />
                                <span>
                                  {busy
                                    ? isEn
                                      ? "Uninstalling..."
                                      : "Đang gỡ..."
                                    : app.isProtectedSystem
                                      ? isEn
                                        ? "Locked"
                                        : "Đã khóa bảo vệ"
                                      : isEn
                                        ? "Uninstall & Scan Leftovers"
                                        : "Gỡ & Quét rác"}
                                </span>
                              </button>
                            </div>
                          </div>
                        </motion.div>
                      )}
                    </AnimatePresence>
                  </div>
                );
              })
            )}
          </IosSection>
        </div>
      )}

      {/* TAB 2: INSTALL MONITOR (`Pre/Post Snapshot Diff` — 0 Kernel Driver) */}
      {tab === "monitor" && (
        <div className="space-y-5">
          <section className="surface-hero-glass rounded-2xl p-6 space-y-4">
            <div className="relative z-10 flex items-start gap-3.5">
              <IosGlassIcon active>
                <Eye className="h-4 w-4" />
              </IosGlassIcon>
              <div className="space-y-1">
                <h2 className="text-[16.5px] font-bold text-[var(--text-primary)]">
                  {isEn
                    ? "Zero-Driver Install Monitor (Pre/Post Snapshot)"
                    : "Giám sát Cài đặt sạch (Chụp sai khác trước/sau)"}
                </h2>
                <p className="text-[13px] leading-relaxed text-[var(--text-secondary)]">
                  {isEn
                    ? "DriveShift snapshots AppData, Shortcuts & HKCU Registry before and after running an installer — recording every created folder with zero risky kernel hooks."
                    : "DriveShift chụp nhanh AppData, Lối tắt & Registry HKCU trước và sau khi chạy bộ cài .exe/.msi để ghi nhận chính xác từng thư mục sinh ra mà không cần nạp driver kernel."}
                </p>
              </div>
            </div>

            <div className="relative z-10 flex flex-wrap items-center gap-2.5 pt-1">
              <input
                type="text"
                value={monitorAppHint}
                onChange={(e) => setMonitorAppHint(e.target.value)}
                placeholder={
                  isEn
                    ? "Optional label (e.g. Blender 4.3)..."
                    : "Tên gợi nhớ tùy chọn (vd: CapCut, OBS)..."
                }
                className="min-w-[200px] flex-1 rounded-xl bg-[var(--fill-tertiary)] px-3.5 py-2.5 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]/40"
              />
              <button
                type="button"
                disabled={monitorRunning}
                onClick={() => void handlePickAndMonitorInstaller()}
                className="btn-ios-primary inline-flex items-center gap-2 px-5 py-2.5 text-[13.5px]"
              >
                <PackageCheck className="h-4 w-4" />
                <span>
                  {monitorRunning
                    ? isEn
                      ? "Monitoring Setup..."
                      : "Đang giám sát cài đặt..."
                    : isEn
                      ? "Pick .exe / .msi & Monitor"
                      : "Chọn bộ cài (.exe / .msi)"}
                </span>
              </button>
            </div>
          </section>

          <IosSection
            title={
              isEn
                ? `Monitored Installations (${manifests.length})`
                : `Ứng dụng đã giám sát cài đặt (${manifests.length})`
            }
          >
            {manifests.length === 0 ? (
              <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                {manifestsLoading
                  ? isEn
                    ? "Loading Install Monitor records..."
                    : "Đang tải hồ sơ giám sát cài đặt..."
                  : isEn
                    ? "No installations monitored yet. Pick an installer above to record a clean uninstall blueprint."
                    : "Chưa có hồ sơ giám sát nào. Hãy chọn một tệp .exe/.msi phía trên khi cài phần mềm mới để sau này gỡ sạch 100%."}
              </div>
            ) : (
              manifests.map((m) => {
                const expanded = expandedManifestId === m.id;
                return (
                  <div key={m.id}>
                    <IosListRow
                      icon={
                        <IosGlassIcon active>
                          <PackageCheck className="h-4 w-4" />
                        </IosGlassIcon>
                      }
                      title={m.appName}
                      subtitle={`${m.createdDirs.length} ${isEn ? "folder(s)" : "thư mục"} · ${m.createdShortcuts.length} ${isEn ? "shortcut(s)" : "lối tắt"} · ${m.createdRegKeys.length} Registry`}
                      chevron
                      onClick={() =>
                        setExpandedManifestId(expanded ? null : m.id)
                      }
                    />
                    <AnimatePresence initial={false}>
                      {expanded && (
                        <motion.div
                          initial={{ height: 0, opacity: 0 }}
                          animate={{ height: "auto", opacity: 1 }}
                          exit={{ height: 0, opacity: 0 }}
                          transition={{ duration: 0.18 }}
                          className="overflow-hidden bg-[var(--bg-elevated)]/65 px-5 py-3.5 space-y-2.5 text-[12px]"
                        >
                          <p className="truncate text-[var(--text-muted)]">
                            {isEn ? "Installer:" : "Bộ cài:"} {m.installerPath}
                          </p>
                          {m.createdDirs.length > 0 && (
                            <div className="space-y-1">
                              <p className="font-semibold text-[var(--text-primary)]">
                                {isEn ? "Created Directories:" : "Thư mục đã tạo:"}
                              </p>
                              {m.createdDirs.map((d) => (
                                <p
                                  key={d}
                                  className="truncate text-[var(--text-secondary)]"
                                >
                                  · {d}
                                </p>
                              ))}
                            </div>
                          )}
                          <div className="flex justify-end pt-1">
                            <button
                              type="button"
                              onClick={() => void removeInstallManifest(m.id)}
                              className="text-[12px] font-medium text-[var(--danger)] hover:underline"
                            >
                              {isEn ? "Remove Record" : "Xóa hồ sơ ghi nhớ"}
                            </button>
                          </div>
                        </motion.div>
                      )}
                    </AnimatePresence>
                  </div>
                );
              })
            )}
          </IosSection>
        </div>
      )}

      {/* TAB 3: ZERO-SERVER SOFTWARE UPDATER (MICROSOFT WINGET) */}
      {tab === "updates" && (
        <div className="space-y-5">
          {wingetReport && !wingetReport.wingetAvailable ? (
            <div className="surface-card rounded-2xl p-6 text-center space-y-3">
              <IosGlassIcon>
                <Download className="h-4 w-4" />
              </IosGlassIcon>
              <h3 className="text-[16px] font-bold text-[var(--text-primary)]">
                {isEn
                  ? "Windows App Installer (winget) Not Found"
                  : "Máy chưa cài Windows App Installer (winget)"}
              </h3>
              <p className="mx-auto max-w-md text-[13px] text-[var(--text-secondary)]">
                {isEn ? wingetReport.noteEn : wingetReport.noteVi}
              </p>
            </div>
          ) : (
            <>
              <section className="surface-hero-glass rounded-2xl p-5 flex flex-wrap items-center justify-between gap-4">
                <div className="relative z-10 space-y-1">
                  <p className="text-[12.5px] font-medium text-[var(--text-muted)]">
                    {isEn
                      ? "Official Microsoft winget updates"
                      : "Cập nhật phần mềm chính hãng qua Microsoft winget"}
                  </p>
                  <p className="text-[28px] font-bold leading-none tracking-tight text-[var(--text-primary)] tabular-nums">
                    {selectedWingetIds.length}{" "}
                    <span className="text-[16px] font-semibold text-[var(--text-secondary)]">
                      {isEn ? "app(s) selected" : "ứng dụng đã chọn"}
                    </span>
                  </p>
                  <p className="text-[12px] text-[var(--text-secondary)]">
                    {isEn
                      ? "Direct official packages — zero 3rd-party mirror servers, command-injection protected."
                      : "Tải trực tiếp từ nguồn chính hãng Microsoft — không qua máy chủ trung gian."}
                  </p>
                </div>

                <button
                  type="button"
                  disabled={
                    wingetChecking ||
                    wingetUpgrading ||
                    !wingetToken ||
                    selectedWingetIds.length === 0
                  }
                  onClick={() => void upgradeSelectedApps(selectedWingetIds)}
                  className="btn-ios-primary relative z-10 inline-flex items-center gap-2 px-5 py-3 text-[14px]"
                >
                  <Download className="h-4 w-4" />
                  <span>
                    {wingetUpgrading
                      ? isEn
                        ? "Updating..."
                        : "Đang cập nhật..."
                      : isEn
                        ? "Update Selected"
                        : "Cập nhật đã chọn"}
                  </span>
                </button>
              </section>

              {wingetLastExecution && (
                <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
                  <IosGlassIcon active>
                    <CheckCircle2 className="h-4 w-4 text-[var(--ok)]" />
                  </IosGlassIcon>
                  <div className="min-w-0 flex-1">
                    <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                      {isEn
                        ? `Updated ${wingetLastExecution.upgradedCount} app(s) successfully`
                        : `Đã cập nhật thành công ${wingetLastExecution.upgradedCount} ứng dụng`}
                    </p>
                    {wingetLastExecution.failedCount > 0 && (
                      <p className="text-[12px] text-[var(--warn)]">
                        {wingetLastExecution.failedCount}{" "}
                        {isEn
                          ? "package(s) needed user interaction or were skipped."
                          : "gói cần xác nhận thủ công hoặc đã bỏ qua."}
                      </p>
                    )}
                  </div>
                </div>
              )}

              <IosSection
                title={
                  isEn
                    ? `Available App Updates (${wingetReport?.packages.length ?? 0})`
                    : `Ứng dụng có bản mới (${wingetReport?.packages.length ?? 0})`
                }
              >
                {(wingetReport?.packages ?? []).length === 0 ? (
                  <div className="flex flex-col items-center gap-2 px-5 py-8 text-center">
                    <ShieldCheck className="h-6 w-6 text-[var(--ok)]" />
                    <p className="text-[14px] text-[var(--text-secondary)]">
                      {wingetChecking
                        ? isEn
                          ? "Checking Microsoft winget catalog..."
                          : "Đang kiểm tra bản cập nhật mới qua Microsoft winget..."
                        : isEn
                          ? "All supported apps are already up to date!"
                          : "Tất cả ứng dụng hỗ trợ winget đều đang ở phiên bản mới nhất!"}
                    </p>
                  </div>
                ) : (
                  (wingetReport?.packages ?? []).map((pkg) => {
                    const checked = selectedWingetSet.has(pkg.id);
                    return (
                      <IosListRow
                        key={pkg.id}
                        icon={
                          <IosGlassIcon active={checked}>
                            <Download className="h-4 w-4" />
                          </IosGlassIcon>
                        }
                        title={
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="truncate font-semibold">
                              {pkg.name}
                            </span>
                            <span className="inline-flex items-center gap-1 rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 text-[11px] tabular-nums text-[var(--text-secondary)]">
                              <span>{pkg.currentVersion}</span>
                              <ArrowRight className="h-3 w-3 text-[var(--accent)]" />
                              <span className="font-semibold text-[var(--accent)]">
                                {pkg.availableVersion}
                              </span>
                            </span>
                          </div>
                        }
                        subtitle={`${pkg.id} · ${pkg.source}`}
                        onClick={() =>
                          setSelectedWingetIds((prev) =>
                            prev.includes(pkg.id)
                              ? prev.filter((id) => id !== pkg.id)
                              : [...prev, pkg.id]
                          )
                        }
                        trailing={
                          <IosSwitch
                            checked={checked}
                            disabled={wingetUpgrading}
                            onChange={() =>
                              setSelectedWingetIds((prev) =>
                                prev.includes(pkg.id)
                                  ? prev.filter((id) => id !== pkg.id)
                                  : [...prev, pkg.id]
                              )
                            }
                            ariaLabel={pkg.name}
                          />
                        }
                      />
                    );
                  })
                )}
              </IosSection>
            </>
          )}
        </div>
      )}
    </div>
  );
}
