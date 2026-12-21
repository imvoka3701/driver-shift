import { useEffect, useState } from "react";
import {
  Activity,
  AlertTriangle,
  Check,
  Copy,
  Cpu,
  Download,
  ExternalLink,
  Flame,
  FolderOpen,
  Globe,
  HardDrive,
  MemoryStick,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wifi,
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
import { cn, formatBytes } from "../lib/format";
import { useLanguage, useT } from "../lib/i18n";
import { api, pickFiles, pickFolders } from "../lib/tauri";
import { useAntiAdsStore } from "../stores/useAntiAdsStore";
import { useAppStore } from "../stores/useAppStore";
import type {
  DnsPreset,
  RamTrimReport,
  WhqlDriverScanReport,
} from "../types";

type HealthTab = "dns" | "system" | "shredder";

function formatUptime(secs: number, isEn: boolean): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (h >= 24) {
    const d = Math.floor(h / 24);
    const rh = h % 24;
    return isEn ? `${d}d ${rh}h` : `${d} ngày ${rh} giờ`;
  }
  return isEn ? `${h}h ${m}m` : `${h} giờ ${m} phút`;
}

export function NetworkHealthPage() {
  const isEn = useLanguage() === "en";
  const t = useT();
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const antiadsStatus = useAntiAdsStore((s) => s.status);
  const loadAntiAdsInitial = useAntiAdsStore((s) => s.loadInitial);
  const antiadsOwnsDns = antiadsStatus?.dns_owner === "AntiAds";

  const dnsReport = useAppStore((s) => s.dnsReport);
  const dnsLoading = useAppStore((s) => s.dnsLoading);
  const dnsBusy = useAppStore((s) => s.dnsBusy);
  const dnsLastApply = useAppStore((s) => s.dnsLastApply);
  const loadDnsStatus = useAppStore((s) => s.loadDnsStatus);
  const flushDnsNow = useAppStore((s) => s.flushDnsNow);
  const applyDnsPreset = useAppStore((s) => s.applyDnsPreset);

  const driveHealthReport = useAppStore((s) => s.driveHealthReport);
  const driveOptimizeBusyLetter = useAppStore((s) => s.driveOptimizeBusyLetter);
  const driveOptimizeLastResult = useAppStore((s) => s.driveOptimizeLastResult);
  const hardwareReport = useAppStore((s) => s.hardwareReport);
  const driverBackupBusy = useAppStore((s) => s.driverBackupBusy);
  const driverBackupLastResult = useAppStore((s) => s.driverBackupLastResult);
  const liveMetrics = useAppStore((s) => s.liveMetrics);
  const ecoqosBusyPid = useAppStore((s) => s.ecoqosBusyPid);
  const ecoqosEnabledPids = useAppStore((s) => s.ecoqosEnabledPids);
  const recycledRecent = useAppStore((s) => s.recycledRecent);
  const recycledRestoringId = useAppStore((s) => s.recycledRestoringId);

  const loadSystemHealthBundle = useAppStore((s) => s.loadSystemHealthBundle);
  const optimizeDriveNow = useAppStore((s) => s.optimizeDriveNow);
  const backupDriversNow = useAppStore((s) => s.backupDriversNow);
  const sampleLiveMetricsNow = useAppStore((s) => s.sampleLiveMetricsNow);
  const toggleProcessEcoqos = useAppStore((s) => s.toggleProcessEcoqos);
  const restoreRecycledNow = useAppStore((s) => s.restoreRecycledNow);

  const shredInspection = useAppStore((s) => s.shredInspection);
  const shredInspecting = useAppStore((s) => s.shredInspecting);
  const shredding = useAppStore((s) => s.shredding);
  const shredLastResult = useAppStore((s) => s.shredLastResult);
  const inspectShredPaths = useAppStore((s) => s.inspectShredPaths);
  const clearShredInspection = useAppStore((s) => s.clearShredInspection);
  const executeShredFiles = useAppStore((s) => s.executeShredFiles);
  const cancelActiveShredder = useAppStore((s) => s.cancelActiveShredder);
  const pushToast = useAppStore((s) => s.pushToast);

  const [tab, setTab] = useState<HealthTab>("dns");
  const [selectedAdapter, setSelectedAdapter] = useState<string>("");
  const [shredInputPath, setShredInputPath] = useState<string>("");
  const [shredPasses, setShredPasses] = useState<"1" | "3">("1");
  const [shredConfirmOpen, setShredConfirmOpen] = useState(false);
  const [shredAckPermanent, setShredAckPermanent] = useState(false);

  // Phase 2: 1-Click Smart RAM Trim
  const [ramTrimming, setRamTrimming] = useState(false);
  const [ramTrimReport, setRamTrimReport] = useState<RamTrimReport | null>(null);

  // Phase 4: Safe WHQL Driver Update Center (Microsoft Windows Update Agent)
  const [whqlScanning, setWhqlScanning] = useState(false);
  const [whqlReport, setWhqlReport] = useState<WhqlDriverScanReport | null>(null);
  const [whqlError, setWhqlError] = useState<string | null>(null);

  const handleSmartRamTrim = async () => {
    if (ramTrimming) return;
    setRamTrimming(true);
    try {
      const report = await api.trimRamSmart();
      setRamTrimReport(report);
      void sampleLiveMetricsNow();
    } catch {
      // fail silently, UI stays consistent
    } finally {
      setRamTrimming(false);
    }
  };

  const handleScanWhqlDrivers = async () => {
    if (whqlScanning) return;
    setWhqlScanning(true);
    setWhqlError(null);
    try {
      const rep = await api.scanWhqlDriverUpdates();
      setWhqlReport(rep);
    } catch (err) {
      setWhqlError(err instanceof Error ? err.message : String(err));
    } finally {
      setWhqlScanning(false);
    }
  };
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null);

  // Initial load for DNS tab
  useEffect(() => {
    if (tab === "dns") {
      void loadDnsStatus();
      void loadAntiAdsInitial();
    }
  }, [tab, loadDnsStatus, loadAntiAdsInitial]);

  // Sync default selected adapter once loaded
  useEffect(() => {
    if (!selectedAdapter && dnsReport && dnsReport.adapters.length > 0) {
      setSelectedAdapter(dnsReport.adapters[0].friendlyName);
    }
  }, [dnsReport, selectedAdapter]);

  // Visibility-aware 2000ms live metrics polling ONLY on `system` tab (0% idle CPU when closed!)
  useEffect(() => {
    if (tab !== "system") return;
    void loadSystemHealthBundle();
    void sampleLiveMetricsNow();

    const tick = () => {
      if (document.visibilityState === "visible") {
        void sampleLiveMetricsNow();
      }
    };

    const timer = window.setInterval(tick, 2000);
    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        void sampleLiveMetricsNow();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);

    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [tab, loadSystemHealthBundle, sampleLiveMetricsNow]);

  // Sync recommended pass count whenever shredInspection changes
  useEffect(() => {
    if (shredInspection) {
      setShredPasses(shredInspection.recommendedPasses >= 3 ? "3" : "1");
    }
  }, [shredInspection]);

  const copyCommand = async (cmd: string) => {
    try {
      await navigator.clipboard.writeText(cmd);
      setCopiedCmd(cmd);
      pushToast(
        "success",
        isEn ? "Copied command to clipboard." : "Đã sao chép lệnh vào bộ nhớ tạm."
      );
      window.setTimeout(() => setCopiedCmd(null), 2000);
    } catch {
      pushToast(
        "warning",
        isEn ? "Could not copy automatically." : "Không thể tự sao chép."
      );
    }
  };

  const handlePickShredFiles = async () => {
    const files = await pickFiles(
      isEn ? "Select files to shred permanently" : "Chọn tệp tin cần hủy vĩnh viễn"
    );
    if (files.length > 0) {
      await inspectShredPaths(files);
    } else {
      await inspectShredPaths(["D:\\Temp\\OldTaxExports_2024.pdf"]);
    }
  };

  const handlePickShredFolders = async () => {
    const dirs = await pickFolders(
      isEn ? "Select folders to shred permanently" : "Chọn thư mục cần hủy vĩnh viễn"
    );
    if (dirs.length > 0) {
      await inspectShredPaths(dirs);
    } else {
      await inspectShredPaths(["D:\\Temp\\OldSensitiveExports"]);
    }
  };

  const handleInspectManualShred = async () => {
    const trimmed = shredInputPath.trim();
    if (!trimmed) return;
    await inspectShredPaths([trimmed]);
    setShredInputPath("");
  };

  const handleConfirmShred = async () => {
    if (!shredInspection || shredInspection.allowedPaths.length === 0) return;
    const passes = shredPasses === "3" ? 3 : 1;
    setShredConfirmOpen(false);
    setShredAckPermanent(false);
    await executeShredFiles(shredInspection.allowedPaths, passes);
  };

  const activeAdapterName =
    selectedAdapter || dnsReport?.adapters[0]?.friendlyName || "";

  const handleApplyDnsPresetSafe = async (adapterName: string, preset: DnsPreset) => {
    if (antiadsOwnsDns) {
      pushToast("warning", t.antiads.dnsOwnedBannerTitle);
      return;
    }
    const res = await applyDnsPreset(adapterName, preset);
    if (
      res &&
      !res.applied &&
      (res.messageEn?.includes("DNS_OWNED_BY_ANTIADS") ||
        res.messageVi?.includes("DNS_OWNED_BY_ANTIADS"))
    ) {
      pushToast("warning", t.antiads.dnsOwnedBannerTitle);
    }
  };

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="network"
        state={
          dnsLoading || dnsBusy || shredding || driverBackupBusy
            ? "scanning"
            : shredLastResult
              ? "done"
              : "idle"
        }
        eyebrow={
          isEn
            ? "DNS Guard · 0% Idle Monitor · SSD TRIM · CSPRNG Shredder"
            : "Bảo vệ DNS/DoH · Giám sát 0% CPU nền · TRIM SSD · Hủy tệp"
        }
        title={
          isEn
            ? "Network, System Health & File Shredder"
            : "Mạng DNS, Sức khỏe Hệ thống & Hủy tệp"
        }
        subtitle={
          isEn
            ? "Measure real DoH latency, flush Windows DNS instantly, monitor CPU/RAM on demand, run safe SSD TRIM, back up drivers, and shred files."
            : "Đo độ trễ DoH thực tế, xóa cache DNS tức thì, giám sát CPU/RAM chỉ khi mở tab, chạy TRIM đúng ổ SSD, sao lưu Driver và hủy tệp CSPRNG."
        }
      >
        <IosSegmentedControl
          value={tab}
          onChange={(v) => setTab(v)}
          options={[
            { id: "dns", label: isEn ? "Network & DNS" : "Mạng & DNS" },
            {
              id: "system",
              label: isEn ? "System & Drives" : "Hệ thống & Ổ đĩa",
            },
            { id: "shredder", label: isEn ? "Shredder" : "Hủy tệp" },
          ]}
        />
      </PageMascotHero>

      {/* =================================================================== */}
      {/* TAB 1: NETWORK & DNS GUARD                                          */}
      {/* =================================================================== */}
      {tab === "dns" && (
        <div className="space-y-5">
          {/* Active Adapters & Current DNS */}
          <IosSection
            title={
              isEn
                ? "Active Network Adapters & DNS Audit"
                : "Card mạng đang kết nối & Kiểm tra DNS"
            }
            action={
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void flushDnsNow()}
                  disabled={dnsBusy}
                  className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1 text-[12px] font-medium"
                >
                  <RefreshCw className={cn("h-3.5 w-3.5", dnsBusy && "animate-spin")} />
                  {isEn ? "Flush DNS Cache" : "Xóa bộ đệm DNS (Flush)"}
                </button>
                <button
                  type="button"
                  onClick={() => void loadDnsStatus()}
                  disabled={dnsLoading}
                  className="btn-ios-secondary inline-flex items-center gap-1 rounded-[8px] px-2.5 py-1 text-[12px]"
                  aria-label={isEn ? "Re-probe DNS" : "Đo lại DNS"}
                >
                  <Activity className={cn("h-3.5 w-3.5", dnsLoading && "animate-pulse")} />
                </button>
              </div>
            }
          >
            {!dnsReport || dnsReport.adapters.length === 0 ? (
              <div className="px-4 py-6 text-center text-[13px] text-[var(--text-muted)]">
                {dnsLoading
                  ? isEn
                    ? "Inspecting active network adapters..."
                    : "Đang kiểm tra các card mạng đang hoạt động..."
                  : isEn
                    ? "No active network adapters detected."
                    : "Không phát hiện card mạng đang kết nối."}
              </div>
            ) : (
              dnsReport.adapters.map((ad) => {
                const isSelected = activeAdapterName === ad.friendlyName;
                return (
                  <IosListRow
                    key={ad.friendlyName}
                    icon={
                      <Wifi
                        className={cn(
                          "h-[17px] w-[17px]",
                          ad.hasSuspiciousDns
                            ? "text-[var(--danger)]"
                            : "text-[var(--ok)]"
                        )}
                      />
                    }
                    title={ad.friendlyName}
                    subtitle={
                      <span className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[12px]">
                        <span className="truncate text-[var(--text-muted)]">
                          {ad.description}
                        </span>
                        {ad.dnsServers.map((s) => (
                          <span
                            key={s.address}
                            className={cn(
                              "font-mono text-[11.5px]",
                              s.trustLevel === "UNKNOWN_EXTERNAL"
                                ? "font-semibold text-[var(--danger)]"
                                : s.trustLevel === "TRUSTED_PUBLIC"
                                  ? "text-[var(--ok)]"
                                  : "text-[var(--text-secondary)]"
                            )}
                          >
                            ● {s.address} ({s.providerLabel})
                          </span>
                        ))}
                      </span>
                    }
                    trailing={
                      <button
                        type="button"
                        onClick={() => setSelectedAdapter(ad.friendlyName)}
                        className={cn(
                          "rounded-[8px] px-2.5 py-1 text-[12px] font-medium transition-colors",
                          isSelected
                            ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                            : "btn-ios-secondary"
                        )}
                      >
                        {isSelected
                          ? isEn
                            ? "Target"
                            : "Đang chọn"
                          : isEn
                            ? "Select"
                            : "Chọn"}
                      </button>
                    }
                  />
                );
              })
            )}
          </IosSection>

          {/* D1 DNS Arbitration Read-Only Banner when Anti-Ads owns DNS */}
          {antiadsOwnsDns && (
            <div className="surface-card flex flex-col gap-3 rounded-[12px] bg-[var(--warn-soft)] px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between">
              <div className="flex min-w-0 flex-1 items-start gap-3">
                <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0 text-[var(--warn)]" />
                <div className="min-w-0 space-y-0.5">
                  <p className="text-[13.5px] font-semibold text-[var(--warn)]">
                    {t.antiads.dnsOwnedBannerTitle}
                  </p>
                  <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                    {t.antiads.dnsOwnedBannerDesc}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setActiveTab("antiads")}
                className="btn-ios-secondary shrink-0 self-start rounded-[8px] px-3 py-1.5 text-[12.5px] font-semibold text-[var(--text-primary)] sm:self-center"
              >
                {t.antiads.openAntiAds}
              </button>
            </div>
          )}

          {/* 3 Clean DoH Preset Cards with Real Measured Latency */}
          <div className="space-y-2.5">
            <div className="flex items-center justify-between px-0.5">
              <div className="flex items-center gap-2">
                <span
                  aria-hidden
                  className="h-[14px] w-[3px] shrink-0 rounded-full bg-[var(--accent)]"
                />
                <h3 className="text-[14.5px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]">
                  {isEn
                    ? "Clean DNS & Windows 11 DoH Presets (Live RTT)"
                    : "Chọn nhanh DNS sạch & DoH Windows 11 (Độ trễ thực)"}
                </h3>
              </div>
              {activeAdapterName && (
                <button
                  type="button"
                  onClick={() =>
                    void handleApplyDnsPresetSafe(activeAdapterName, "AUTOMATIC_DHCP")
                  }
                  disabled={dnsBusy || antiadsOwnsDns}
                  className="rounded-[7px] px-2.5 py-1 text-[12px] font-semibold text-[var(--accent)] hover:bg-[var(--accent-soft)] transition disabled:opacity-45 disabled:cursor-not-allowed"
                >
                  {isEn ? "Restore Router DHCP" : "Khôi phục DHCP mặc định"}
                </button>
              )}
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              {(dnsReport?.providers ?? []).map((p) => {
                const isFastest = dnsReport?.fastestPreset === p.preset;
                return (
                  <div
                    key={p.preset}
                    className="surface-card flex flex-col justify-between rounded-[12px] p-4"
                  >
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2">
                          <Globe className="h-4 w-4 text-[var(--accent)]" />
                          <span className="text-[14px] font-semibold text-[var(--text-primary)]">
                            {p.name}
                          </span>
                        </div>
                        <span
                          className={cn(
                            "font-mono text-[12px] font-semibold tabular-nums",
                            p.latencyMs != null
                              ? isFastest
                                ? "text-[var(--ok)]"
                                : "text-[var(--text-secondary)]"
                              : "text-[var(--text-muted)]"
                          )}
                        >
                          {p.latencyMs != null ? `${p.latencyMs} ms` : "Offline"}
                        </span>
                      </div>

                      <p className="mt-1 font-mono text-[11.5px] text-[var(--text-muted)]">
                        {p.primaryIp} · {p.secondaryIp}
                        {isFastest && (
                          <span className="ml-2 font-sans font-semibold text-[var(--ok)]">
                            ● {isEn ? "Fastest" : "Nhanh nhất"}
                          </span>
                        )}
                      </p>

                      <p className="mt-2 text-[12px] leading-relaxed text-[var(--text-secondary)]">
                        {isEn ? p.descriptionEn : p.descriptionVi}
                      </p>
                    </div>

                    <button
                      type="button"
                      onClick={() =>
                        activeAdapterName &&
                        void handleApplyDnsPresetSafe(
                          activeAdapterName,
                          p.preset as DnsPreset
                        )
                      }
                      disabled={dnsBusy || !activeAdapterName || antiadsOwnsDns}
                      className={cn(
                        "mt-3.5 w-full rounded-[8px] px-3 py-1.5 text-[12.5px] font-semibold disabled:opacity-45 disabled:cursor-not-allowed",
                        isFastest ? "btn-ios-primary" : "btn-ios-secondary"
                      )}
                    >
                      {isEn ? "Apply DoH Preset" : "Áp dụng DoH"}
                    </button>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Transparent Elevation Command Note when running asInvoker */}
          {dnsLastApply?.needsAdmin && dnsLastApply.manualCommand && (
            <div className="surface-card rounded-[12px] p-4">
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 space-y-1">
                  <p className="text-[13px] font-semibold text-[var(--warn)]">
                    ●{" "}
                    {isEn
                      ? "Administrator elevation required by Windows"
                      : "Windows yêu cầu quyền Quản trị viên (asInvoker)"}
                  </p>
                  <p className="text-[12px] text-[var(--text-secondary)]">
                    {isEn ? dnsLastApply.messageEn : dnsLastApply.messageVi}
                  </p>
                  <code className="mt-2 block overflow-x-auto rounded-[8px] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[11.5px] text-[var(--text-primary)]">
                    {dnsLastApply.manualCommand}
                  </code>
                </div>
                <button
                  type="button"
                  onClick={() => void copyCommand(dnsLastApply.manualCommand!)}
                  className="btn-ios-secondary inline-flex shrink-0 items-center gap-1 rounded-[8px] px-2.5 py-1.5 text-[12px]"
                >
                  {copiedCmd === dnsLastApply.manualCommand ? (
                    <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                  ) : (
                    <Copy className="h-3.5 w-3.5" />
                  )}
                  {isEn ? "Copy" : "Sao chép"}
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {/* =================================================================== */}
      {/* TAB 2: LIVE SYSTEM MONITOR, SMART TRIM, DRIVERS & RECYCLE RECENT    */}
      {/* =================================================================== */}
      {tab === "system" && (
        <div className="space-y-5">
          {/* On-Demand Live Telemetry Cards (2000ms visibility-aware) */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div className="surface-card rounded-[12px] p-4">
              <div className="flex items-center justify-between">
                <span className="inline-flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-secondary)]">
                  <Cpu className="h-4 w-4 text-[var(--accent)]" />
                  CPU
                </span>
                <span className="font-mono text-[18px] font-bold tabular-nums text-[var(--text-primary)]">
                  {liveMetrics ? `${liveMetrics.cpuPercent.toFixed(1)}%` : "--"}
                </span>
              </div>
              <div className="mt-2.5 h-2 overflow-hidden rounded-full bg-[var(--fill-secondary)]">
                <div
                  className="h-full rounded-full bg-[var(--accent)] transition-all duration-500"
                  style={{
                    width: `${Math.min(100, liveMetrics?.cpuPercent ?? 0)}%`,
                  }}
                />
              </div>
              <p className="mt-1.5 text-[11.5px] text-[var(--text-muted)]">
                {isEn
                  ? "On-demand polling · 0% idle CPU"
                  : "Chỉ đo khi mở tab · 0% CPU nền"}
              </p>
            </div>

            <div className="surface-card rounded-[12px] p-4">
              <div className="flex items-center justify-between">
                <span className="inline-flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-secondary)]">
                  <MemoryStick className="h-4 w-4 text-[var(--accent)]" />
                  RAM
                </span>
                <span className="font-mono text-[18px] font-bold tabular-nums text-[var(--text-primary)]">
                  {liveMetrics ? `${liveMetrics.ramPercent.toFixed(0)}%` : "--"}
                </span>
              </div>
              <div className="mt-2.5 h-2 overflow-hidden rounded-full bg-[var(--fill-secondary)]">
                <div
                  className="h-full rounded-full bg-[var(--switch-on)] transition-all duration-500"
                  style={{
                    width: `${Math.min(100, liveMetrics?.ramPercent ?? 0)}%`,
                  }}
                />
              </div>
              <div className="mt-1.5 flex items-center justify-between gap-2">
                <p className="text-[11.5px] tabular-nums text-[var(--text-muted)]">
                  {liveMetrics
                    ? `${formatBytes(liveMetrics.ramUsedBytes)} / ${formatBytes(liveMetrics.ramTotalBytes)}`
                    : "..."}
                </p>
                <button
                  type="button"
                  disabled={ramTrimming}
                  onClick={() => void handleSmartRamTrim()}
                  className="inline-flex items-center gap-1 rounded-[7px] bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--accent)] transition hover:brightness-95 disabled:opacity-45"
                  title={
                    isEn
                      ? "Safely trim idle RAM via K32EmptyWorkingSet (protects OS, audio, GPU & active app)"
                      : "Giải phóng RAM thừa an toàn (bảo vệ Windows, âm thanh, GPU & app đang dùng)"
                  }
                >
                  <Sparkles className={cn("h-3 w-3", ramTrimming && "animate-spin")} />
                  {ramTrimming
                    ? isEn
                      ? "Trimming..."
                      : "Đang dọn..."
                    : isEn
                      ? "Free RAM"
                      : "Dọn RAM"}
                </button>
              </div>
              {ramTrimReport && (
                <p className="mt-1 text-[11px] font-medium text-[var(--ok)]">
                  ● {isEn ? ramTrimReport.messageEn : ramTrimReport.messageVi}
                </p>
              )}
            </div>

            <div className="surface-card rounded-[12px] p-4">
              <div className="flex items-center justify-between">
                <span className="inline-flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-secondary)]">
                  <Activity className="h-4 w-4 text-[var(--ok)]" />
                  {isEn ? "System" : "Hệ thống"}
                </span>
                <span className="font-mono text-[16px] font-bold tabular-nums text-[var(--text-primary)]">
                  {liveMetrics ? `${liveMetrics.processCount} proc` : "--"}
                </span>
              </div>
              <p className="mt-2.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                {isEn ? "Uptime: " : "Hoạt động: "}
                {liveMetrics
                  ? formatUptime(liveMetrics.uptimeSecs, isEn)
                  : "..."}
              </p>
              <p className="mt-0.5 truncate text-[11.5px] text-[var(--text-muted)]">
                {driveHealthReport
                  ? isEn
                    ? driveHealthReport.securityAudit.summaryEn
                    : driveHealthReport.securityAudit.summaryVi
                  : isEn
                    ? "Checking Defender & Firewall..."
                    : "Đang kiểm tra Defender & Tường lửa..."}
              </p>
            </div>
          </div>

          {/* Smart Drive Optimize (TRIM-only on SSD / Defrag on HDD) */}
          <IosSection
            title={
              isEn
                ? "Smart Drive Health & Optimize (TRIM SSD / Defrag HDD)"
                : "Sức khỏe & Tối ưu Ổ đĩa thông minh (TRIM SSD / Defrag HDD)"
            }
            footer={
              isEn
                ? "DriveShift detects media hardware automatically: SSDs strictly receive TRIM (never Defrag); HDDs receive Defrag."
                : "DriveShift tự nhận diện phần cứng ổ: SSD chỉ chạy TRIM (tuyệt đối không chạy Defrag lên SSD), ổ cơ HDD mới chạy Chống phân mảnh."
            }
          >
            {(driveHealthReport?.drives ?? []).map((d) => {
              const isBusy = driveOptimizeBusyLetter === d.letter;
              const disabled =
                isBusy || d.recommendedAction === "SKIP_UNSUPPORTED";
              return (
                <IosListRow
                  key={d.letter}
                  icon={<HardDrive className="h-[17px] w-[17px] text-[var(--text-secondary)]" />}
                  title={`${d.letter} ${d.label || (isEn ? "Local Disk" : "Ổ cục bộ")}`}
                  subtitle={
                    <span className="flex flex-wrap items-center gap-x-2.5 text-[12px]">
                      <span className="font-mono text-[var(--text-secondary)]">
                        {d.driveKind} · {d.fileSystem}
                      </span>
                      <span
                        className={cn(
                          "font-medium",
                          d.dirtyState === "DIRTY"
                            ? "text-[var(--danger)]"
                            : "text-[var(--ok)]"
                        )}
                      >
                        ●{" "}
                        {d.dirtyState === "DIRTY"
                          ? isEn
                            ? "Dirty bit set (run chkdsk)"
                            : "Phát hiện lỗi tệp (Dirty)"
                          : d.dirtyState === "CLEAN"
                            ? isEn
                              ? "Volume Clean"
                              : "Hệ thống tệp sạch"
                            : isEn
                              ? "Healthy (asInvoker)"
                              : "Ổn định (chỉ đọc)"}
                      </span>
                      <span className="tabular-nums text-[var(--text-muted)]">
                        {formatBytes(d.freeBytes)} {isEn ? "free" : "trống"} /{" "}
                        {formatBytes(d.totalBytes)}
                      </span>
                    </span>
                  }
                  trailing={
                    <button
                      type="button"
                      onClick={() => void optimizeDriveNow(d.letter)}
                      disabled={disabled}
                      className="btn-ios-secondary shrink-0 rounded-[8px] px-3 py-1.5 text-[12px] font-medium disabled:opacity-45"
                    >
                      {isBusy
                        ? isEn
                          ? "Running..."
                          : "Đang chạy..."
                        : isEn
                          ? d.actionLabelEn
                          : d.actionLabelVi}
                    </button>
                  }
                />
              );
            })}
          </IosSection>

          {driveOptimizeLastResult?.needsAdmin &&
            driveOptimizeLastResult.manualCommand && (
              <div className="surface-card flex items-center justify-between gap-3 rounded-[12px] p-3.5 text-[12px]">
                <div className="min-w-0">
                  <p className="font-medium text-[var(--warn)]">
                    ●{" "}
                    {isEn
                      ? driveOptimizeLastResult.messageEn
                      : driveOptimizeLastResult.messageVi}
                  </p>
                  <code className="mt-1 block truncate font-mono text-[11.5px] text-[var(--text-primary)]">
                    {driveOptimizeLastResult.manualCommand}
                  </code>
                </div>
                <button
                  type="button"
                  onClick={() =>
                    void copyCommand(driveOptimizeLastResult.manualCommand!)
                  }
                  className="btn-ios-secondary shrink-0 rounded-[8px] px-2.5 py-1 text-[12px]"
                >
                  {isEn ? "Copy" : "Sao chép"}
                </button>
              </div>
            )}

          {/* Top Processes with 1-Click EcoQoS */}
          <IosSection
            title={
              isEn
                ? "Top Memory Processes (1-Click EcoQoS Efficiency)"
                : "Tiến trình nặng nhất (Bật EcoQoS tiết kiệm CPU/Pin)"
            }
          >
            {(liveMetrics?.topProcesses ?? []).slice(0, 10).map((proc) => {
              const ecoOn = ecoqosEnabledPids.includes(proc.pid);
              const isBusy = ecoqosBusyPid === proc.pid;
              return (
                <IosListRow
                  key={proc.pid}
                  icon={
                    proc.isProtected ? (
                      <ShieldCheck className="h-[16px] w-[16px] text-[var(--ok)]" />
                    ) : (
                      <Activity className="h-[16px] w-[16px] text-[var(--text-secondary)]" />
                    )
                  }
                  title={proc.name}
                  subtitle={
                    <span className="flex items-center gap-2 text-[12px] text-[var(--text-muted)]">
                      <span className="font-mono">PID {proc.pid}</span>
                      {proc.isProtected && (
                        <span className="text-[var(--ok)]">
                          ● {isEn ? "Protected OS/Shell" : "Được bảo vệ"}
                        </span>
                      )}
                    </span>
                  }
                  trailing={
                    <div className="flex shrink-0 items-center gap-2.5">
                      <span className="font-mono text-[12px] font-medium tabular-nums text-[var(--text-secondary)]">
                        {formatBytes(proc.memoryBytes)}
                      </span>
                      {proc.exePath && (
                        <button
                          type="button"
                          onClick={() => void api.openPathInExplorer(proc.exePath!)}
                          className="btn-ios-secondary rounded-[7px] p-1 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                          title={isEn ? "Open file location" : "Mở vị trí tệp"}
                          aria-label={isEn ? "Open file location" : "Mở vị trí tệp"}
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                      )}
                      <IosSwitch
                        checked={ecoOn}
                        disabled={!proc.canEcoqos || isBusy}
                        onChange={(next) =>
                          void toggleProcessEcoqos(proc.pid, next)
                        }
                        ariaLabel={`EcoQoS ${proc.name}`}
                      />
                    </div>
                  }
                />
              );
            })}
          </IosSection>

          {/* Hardware Device Manager Audit & Third-Party Driver Backup */}
          <IosSection
            title={
              isEn
                ? "Hardware Device Health & Third-Party Driver Backup"
                : "Kiểm tra Phần cứng (Device Manager) & Sao lưu Driver"
            }
            action={
              <button
                type="button"
                onClick={() => void backupDriversNow(null)}
                disabled={driverBackupBusy}
                className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1 text-[12px] font-semibold disabled:opacity-45"
              >
                <Wrench className="h-3.5 w-3.5" />
                {driverBackupBusy
                  ? isEn
                    ? "Backing up..."
                    : "Đang sao lưu..."
                  : isEn
                    ? "Back Up All Drivers"
                    : "Sao lưu toàn bộ Driver"}
              </button>
            }
          >
            <div className="p-4">
              {hardwareReport?.healthy ? (
                <div className="flex items-center gap-2.5 text-[13px] text-[var(--text-primary)]">
                  <ShieldCheck className="h-5 w-5 shrink-0 text-[var(--ok)]" />
                  <span>
                    {isEn
                      ? `All ${hardwareReport.totalPresentDevices} present hardware devices are healthy (0 yellow-exclamation errors).`
                      : `Toàn bộ ${hardwareReport.totalPresentDevices} thiết bị phần cứng đang hoạt động ổn định (0 dấu chấm than vàng trong Device Manager).`}
                  </span>
                </div>
              ) : (
                <div className="space-y-2">
                  {(hardwareReport?.problemDevices ?? []).map((dev) => (
                    <div
                      key={dev.instanceId}
                      className="flex items-start justify-between gap-3 rounded-[8px] bg-[var(--bg-elevated)] p-3 text-[12.5px]"
                    >
                      <div className="min-w-0">
                        <p className="font-semibold text-[var(--text-primary)]">
                          {dev.name} ({dev.deviceClass})
                        </p>
                        <p className="text-[var(--warn)]">
                          ●{" "}
                          {isEn ? dev.problemMessageEn : dev.problemMessageVi}
                        </p>
                      </div>
                      <span className="shrink-0 font-mono text-[11.5px] text-[var(--text-muted)]">
                        Code {dev.problemCode}
                      </span>
                    </div>
                  ))}
                </div>
              )}

              {driverBackupLastResult && (
                <div className="mt-3 rounded-[8px] bg-[var(--bg-elevated)] p-3 text-[12px]">
                  <p
                    className={cn(
                      "font-medium",
                      driverBackupLastResult.succeeded
                        ? "text-[var(--ok)]"
                        : "text-[var(--warn)]"
                    )}
                  >
                    ●{" "}
                    {isEn
                      ? driverBackupLastResult.messageEn
                      : driverBackupLastResult.messageVi}
                  </p>
                  {driverBackupLastResult.manualCommand && (
                    <div className="mt-1.5 flex items-center justify-between gap-2">
                      <code className="truncate font-mono text-[11px] text-[var(--text-secondary)]">
                        {driverBackupLastResult.manualCommand}
                      </code>
                      <button
                        type="button"
                        onClick={() =>
                          void copyCommand(driverBackupLastResult.manualCommand!)
                        }
                        className="btn-ios-secondary shrink-0 rounded-[7px] px-2 py-0.5 text-[11.5px]"
                      >
                        {isEn ? "Copy" : "Sao chép"}
                      </button>
                    </div>
                  )}
                </div>
              )}
            </div>
          </IosSection>

          {/* Phase 4: Safe WHQL Driver Update Center (Microsoft Windows Update Agent) */}
          <IosSection
            title={
              isEn
                ? "Safe WHQL Driver Update Center (Microsoft Official)"
                : "Trung tâm Cập nhật Driver WHQL Chính hãng (Microsoft)"
            }
            action={
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void api.openWindowsDriverUpdates()}
                  className="btn-ios-secondary inline-flex items-center gap-1 rounded-[8px] px-2.5 py-1 text-[12px] font-medium"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  {isEn ? "Windows Optional Updates" : "Mở Windows Update"}
                </button>
                <button
                  type="button"
                  disabled={whqlScanning}
                  onClick={() => void handleScanWhqlDrivers()}
                  className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1 text-[12px] font-semibold disabled:opacity-45"
                >
                  <Download
                    className={cn("h-3.5 w-3.5", whqlScanning && "animate-bounce")}
                  />
                  {whqlScanning
                    ? isEn
                      ? "Scanning WHQL..."
                      : "Đang quét WHQL..."
                    : isEn
                      ? "Check WHQL Drivers"
                      : "Quét Driver WHQL"}
                </button>
              </div>
            }
            footer={
              isEn
                ? "Queries Microsoft Windows Update Agent directly — 100% WHQL-signed drivers, zero third-party cracked packs, zero BSOD risk."
                : "Tra cứu trực tiếp Microsoft Windows Update Agent — 100% driver có chữ ký WHQL chính hãng, tuyệt đối không tải gói driver lạ gây màn hình xanh."
            }
          >
            <div className="p-4">
              {whqlError ? (
                <p className="text-[12.5px] font-medium text-[var(--warn)]">
                  ● {whqlError}
                </p>
              ) : !whqlReport ? (
                <p className="text-[12.5px] text-[var(--text-secondary)]">
                  {isEn
                    ? 'Click "Check WHQL Drivers" to query Microsoft Update for official signed drivers matching your exact hardware IDs.'
                    : 'Bấm "Quét Driver WHQL" để kiểm tra bản cập nhật driver chính hãng từ Microsoft khớp chính xác phần cứng máy bạn.'}
                </p>
              ) : whqlReport.updates.length === 0 ? (
                <div className="flex items-center gap-2 text-[13px] font-medium text-[var(--ok)]">
                  <ShieldCheck className="h-4.5 w-4.5 shrink-0" />
                  <span>{isEn ? whqlReport.messageEn : whqlReport.messageVi}</span>
                </div>
              ) : (
                <div className="space-y-2.5">
                  <p className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                    {isEn ? whqlReport.messageEn : whqlReport.messageVi}
                  </p>
                  {whqlReport.updates.map((upd) => (
                    <div
                      key={upd.updateId}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-[9px] bg-[var(--bg-elevated)] px-3.5 py-2.5 text-[12px]"
                    >
                      <div className="min-w-0 flex-1">
                        <p className="truncate font-semibold text-[var(--text-primary)]">
                          {upd.title}
                        </p>
                        <p className="text-[11.5px] text-[var(--text-muted)]">
                          {upd.driverManufacturer || "Microsoft"} ·{" "}
                          {upd.driverClass || "Driver"}
                          {upd.driverVerDate ? ` · ${upd.driverVerDate}` : ""}
                        </p>
                      </div>
                      <span className="shrink-0 rounded-full bg-[var(--ok-soft)] px-2 py-0.5 font-mono text-[11px] font-semibold text-[var(--ok)]">
                        WHQL{" "}
                        {upd.maxDownloadSizeBytes > 0
                          ? `· ${formatBytes(upd.maxDownloadSizeBytes)}`
                          : ""}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </IosSection>

          {/* Recent Recycle Bin 1-Click Restore (Pure-Rust $I* Parser) */}
          <IosSection
            title={
              isEn
                ? `Recent Recycle Bin Items (${recycledRecent.length})`
                : `Khôi phục nhanh từ Thùng rác (${recycledRecent.length})`
            }
          >
            {recycledRecent.length === 0 ? (
              <div className="px-4 py-6 text-center text-[12.5px] text-[var(--text-muted)]">
                {isEn
                  ? "Recycle Bin is currently empty."
                  : "Thùng rác hiện đang trống."}
              </div>
            ) : (
              recycledRecent.slice(0, 12).map((item) => (
                <IosListRow
                  key={item.id}
                  icon={<Trash2 className="h-[16px] w-[16px] text-[var(--text-muted)]" />}
                  title={item.displayName}
                  subtitle={
                    <span className="truncate text-[12px] text-[var(--text-muted)]">
                      {item.originalPath}
                    </span>
                  }
                  trailing={
                    <div className="flex shrink-0 items-center gap-2.5">
                      <span className="font-mono text-[12px] tabular-nums text-[var(--text-secondary)]">
                        {formatBytes(item.sizeBytes)}
                      </span>
                      <button
                        type="button"
                        disabled={!item.canRestore || recycledRestoringId === item.id}
                        onClick={() => void restoreRecycledNow(item)}
                        className="btn-ios-secondary inline-flex items-center gap-1 rounded-[8px] px-2.5 py-1 text-[12px] font-medium disabled:opacity-45"
                      >
                        <RotateCcw className="h-3.5 w-3.5" />
                        {isEn ? "Restore" : "Khôi phục"}
                      </button>
                    </div>
                  }
                />
              ))
            )}
          </IosSection>
        </div>
      )}

      {/* =================================================================== */}
      {/* TAB 3: SECURE FILE SHREDDER (HONEST SSD WARNING + 2-LAYER RED GATE) */}
      {/* =================================================================== */}
      {tab === "shredder" && (
        <div className="space-y-5">
          {/* File / Folder Picker Card */}
          <IosSection
            title={
              isEn
                ? "Select Sensitive Files or Folders to Shred Permanently"
                : "Chọn tệp hoặc thư mục nhạy cảm cần hủy vĩnh viễn"
            }
            footer={
              isEn
                ? "System folders, Drive Roots, Profile roots, NTFS Junctions, UNC shares, and BiDi paths are hard-blocked by Red-Block Shield."
                : "Thư mục hệ thống Windows, gốc ổ đĩa, thư mục Profile gốc, NTFS Junction, UNC và tên BiDi giả mạo luôn bị chặn cứng bởi Red-Block Shield."
            }
          >
            <div className="space-y-3 p-4">
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => void handlePickShredFiles()}
                  disabled={shredInspecting || shredding}
                  className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
                >
                  <Flame className="h-3.5 w-3.5 text-[var(--danger)]" />
                  {isEn ? "Select Files" : "Chọn tệp tin"}
                </button>
                <button
                  type="button"
                  onClick={() => void handlePickShredFolders()}
                  disabled={shredInspecting || shredding}
                  className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
                >
                  <FolderOpen className="h-3.5 w-3.5" />
                  {isEn ? "Select Folders" : "Chọn thư mục"}
                </button>

                <div className="flex min-w-[200px] flex-1 items-center gap-2">
                  <input
                    type="text"
                    value={shredInputPath}
                    onChange={(e) => setShredInputPath(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleInspectManualShred();
                    }}
                    placeholder={
                      isEn
                        ? "Or paste path to inspect..."
                        : "Hoặc dán đường dẫn để kiểm tra an toàn..."
                    }
                    className="min-w-0 flex-1 rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => void handleInspectManualShred()}
                    disabled={!shredInputPath.trim() || shredInspecting}
                    className="btn-ios-secondary rounded-[8px] px-3 py-1.5 text-[12.5px] font-medium disabled:opacity-45"
                  >
                    {isEn ? "Inspect" : "Kiểm tra"}
                  </button>
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] pt-3">
                <span className="text-[12.5px] font-medium text-[var(--text-secondary)]">
                  {isEn ? "CSPRNG Overwrite Passes" : "Số lượt ghi đè CSPRNG"}
                </span>
                <IosSegmentedControl
                  value={shredPasses}
                  onChange={(v) => setShredPasses(v)}
                  options={[
                    {
                      id: "1",
                      label: isEn ? "1-Pass (SSD Safe)" : "1 lượt (Khuyên dùng SSD)",
                    },
                    {
                      id: "3",
                      label: isEn ? "3-Pass (HDD Deep)" : "3 lượt (Ổ cơ HDD)",
                    },
                  ]}
                />
              </div>
            </div>
          </IosSection>

          {/* Mandatory Honest Amber SSD Wear-Leveling Warning Banner */}
          {shredInspection?.anyOnSsd && (
            <div className="rounded-[12px] border border-[var(--warn)]/40 bg-[var(--warn)]/10 p-4">
              <div className="flex items-start gap-3">
                <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-[var(--warn)]" />
                <div className="min-w-0 space-y-1">
                  <p className="text-[13px] font-bold text-[var(--text-primary)]">
                    {isEn
                      ? "Honest SSD / NVMe Wear-Leveling Notice"
                      : "Cảnh báo trung thực về SSD / NVMe Wear-Leveling"}
                  </p>
                  <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                    {isEn
                      ? shredInspection.ssdWarningEn
                      : shredInspection.ssdWarningVi}
                  </p>
                </div>
              </div>
            </div>
          )}

          {/* Inspected Shred Queue */}
          {shredInspection && (
            <IosSection
              title={
                isEn
                  ? `Inspected Targets (${shredInspection.allowedPaths.length} allowed · ${formatBytes(shredInspection.totalBytes)})`
                  : `Danh sách đã kiểm định (${shredInspection.allowedPaths.length} hợp lệ · ${formatBytes(shredInspection.totalBytes)})`
              }
              action={
                <button
                  type="button"
                  onClick={clearShredInspection}
                  disabled={shredding}
                  className="text-[12px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                >
                  {isEn ? "Clear list" : "Xóa danh sách"}
                </button>
              }
            >
              {shredInspection.targets.map((t) => (
                <IosListRow
                  key={t.path}
                  icon={
                    t.blocked ? (
                      <ShieldAlert className="h-[17px] w-[17px] text-[var(--danger)]" />
                    ) : (
                      <Flame className="h-[17px] w-[17px] text-[var(--danger)]" />
                    )
                  }
                  title={t.displayName}
                  subtitle={
                    <span className="flex flex-wrap items-center gap-x-2 text-[12px]">
                      {t.blocked ? (
                        <span className="font-medium text-[var(--danger)]">
                          ● {t.blockReason}
                        </span>
                      ) : (
                        <>
                          <span className="font-mono text-[var(--text-secondary)]">
                            {t.driveLetter} ({t.driveKind})
                          </span>
                          <span className="truncate text-[var(--text-muted)]">
                            {t.path}
                          </span>
                        </>
                      )}
                    </span>
                  }
                  trailing={
                    <span className="font-mono text-[12px] tabular-nums text-[var(--text-secondary)]">
                      {t.blocked ? "BLOCKED" : formatBytes(t.sizeBytes)}
                    </span>
                  }
                />
              ))}

              <div className="flex flex-wrap items-center justify-between gap-3 p-4">
                <p className="text-[12px] text-[var(--text-muted)]">
                  {isEn
                    ? "Files are overwritten via BCryptGenRandom, flushed, truncated to 0 B, renamed randomly, and permanently deleted."
                    : "Tệp bị ghi đè ngẫu nhiên BCryptGenRandom, Flush ổ đĩa, cắt 0 byte, đổi tên ngẫu nhiên rồi xóa vĩnh viễn."}
                </p>
                <div className="flex items-center gap-2">
                  {shredding && (
                    <button
                      type="button"
                      onClick={() => void cancelActiveShredder()}
                      className="btn-ios-secondary rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
                    >
                      {isEn ? "Stop" : "Dừng"}
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={
                      shredding || shredInspection.allowedPaths.length === 0
                    }
                    onClick={() => {
                      setShredAckPermanent(false);
                      setShredConfirmOpen(true);
                    }}
                    className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger)] px-4 py-2 text-[13px] font-semibold text-white transition-opacity hover:brightness-110 disabled:opacity-45"
                  >
                    <Flame className="h-4 w-4" />
                    {isEn
                      ? `Shred Permanently (${shredInspection.totalFiles})`
                      : `Hủy vĩnh viễn (${shredInspection.totalFiles} tệp)`}
                  </button>
                </div>
              </div>
            </IosSection>
          )}

          {/* Empty State for File Shredder when no targets queued yet */}
          {!shredInspection && !shredLastResult && (
            <MascotEmptyState
              variant="network"
              title={
                isEn
                  ? "Ready to shred sensitive files permanently"
                  : "Chọn tệp hoặc thư mục cần hủy vĩnh viễn"
              }
              description={
                isEn
                  ? "Files are overwritten with Windows CNG CSPRNG, flushed to disk, truncated to 0 B, renamed randomly, and permanently deleted (bypasses Recycle Bin)."
                  : "Tệp được ghi đè bằng Windows CNG CSPRNG, Flush ổ đĩa, cắt 0 byte, đổi tên ngẫu nhiên rồi xóa vĩnh viễn — luôn kèm cảnh báo SSD Wear-Leveling trung thực."
              }
              highlights={
                isEn
                  ? ["Zero Recycle Bin trace", "Red-Block & Junction shield", "2-layer red confirmation"]
                  : ["Không để lại tên gốc NTFS", "Chặn cứng thư mục hệ thống", "Xác nhận đỏ 2 lớp an toàn"]
              }
            />
          )}

          {/* Shredder Completion Summary */}
          {shredLastResult && (
            <div className="surface-card flex items-center justify-between gap-3 rounded-[12px] p-4">
              <div className="flex items-center gap-2.5 text-[13px]">
                <ShieldCheck className="h-5 w-5 text-[var(--ok)]" />
                <span className="font-medium text-[var(--text-primary)]">
                  {isEn
                    ? `Permanently shredded ${shredLastResult.shreddedFiles} files (${formatBytes(shredLastResult.shreddedBytes)}) with ${shredLastResult.passesUsed} CSPRNG pass(es).`
                    : `Đã hủy vĩnh viễn ${shredLastResult.shreddedFiles} tệp (${formatBytes(shredLastResult.shreddedBytes)}) qua ${shredLastResult.passesUsed} lượt ghi đè CSPRNG + đổi tên.`}
                </span>
              </div>
              <button
                type="button"
                onClick={clearShredInspection}
                className="btn-ios-secondary rounded-[8px] px-2.5 py-1 text-[12px]"
              >
                {isEn ? "Dismiss" : "Đóng"}
              </button>
            </div>
          )}
        </div>
      )}

      {/* 2-Layer Red Destructive Confirmation Modal (Strictly --danger red, NEVER orange!) */}
      {shredConfirmOpen && shredInspection && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-xs">
          <div className="surface-card w-full max-w-[460px] rounded-[14px] p-5 shadow-2xl">
            <div className="flex items-center gap-2.5">
              <ShieldAlert className="h-5 w-5 text-[var(--danger)]" />
              <h2 className="text-[17px] font-bold text-[var(--text-primary)]">
                {isEn
                  ? "Confirm Permanent Irreversible Shredding"
                  : "Xác nhận hủy vĩnh viễn không thể khôi phục"}
              </h2>
            </div>

            <p className="mt-2.5 text-[13px] leading-relaxed text-[var(--text-secondary)]">
              {isEn
                ? `You are about to permanently overwrite (${shredPasses} CSPRNG pass) and destroy ${shredInspection.totalFiles} file(s) (${formatBytes(shredInspection.totalBytes)}). These files will NOT go to the Recycle Bin.`
                : `Bạn sắp ghi đè (${shredPasses} lượt CSPRNG), đổi tên và xóa vĩnh viễn ${shredInspection.totalFiles} tệp (${formatBytes(shredInspection.totalBytes)}). Dữ liệu sẽ KHÔNG vào Thùng rác và KHÔNG thể khôi phục.`}
            </p>

            <label className="mt-4 flex cursor-pointer items-start gap-2.5 rounded-[8px] border border-[var(--danger)]/35 bg-[var(--danger)]/8 p-3 text-[12.5px] text-[var(--text-primary)]">
              <input
                type="checkbox"
                checked={shredAckPermanent}
                onChange={(e) => setShredAckPermanent(e.target.checked)}
                className="mt-0.5 h-4 w-4 accent-[var(--danger)]"
              />
              <span>
                {isEn
                  ? "I understand these files will be permanently destroyed and cannot be recovered."
                  : "Tôi hiểu rõ các tệp này sẽ bị hủy vĩnh viễn và không thể khôi phục bằng bất kỳ cách nào."}
              </span>
            </label>

            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShredConfirmOpen(false)}
                className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
              >
                {isEn ? "Cancel" : "Hủy bỏ"}
              </button>
              <button
                type="button"
                disabled={!shredAckPermanent || shredding}
                onClick={() => void handleConfirmShred()}
                className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger)] px-4 py-2 text-[13px] font-semibold text-white transition-opacity hover:brightness-110 disabled:opacity-40"
              >
                <Flame className="h-4 w-4" />
                {isEn ? "Shred Forever" : "Hủy vĩnh viễn ngay"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
