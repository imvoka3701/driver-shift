import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useMotionValue } from "motion/react";
import {
  Activity,
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronDown,
  Cloud,
  Copy,
  Cpu,
  Download,
  ExternalLink,
  Globe,
  Headphones,
  Info,
  LifeBuoy,
  Loader2,
  Lock,
  Network,
  Pin,
  PlayCircle,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Wifi,
} from "lucide-react";
import { AntiAdsCaTrustModal } from "../components/AntiAdsCaTrustModal";
import { AntiAdsMascotStage } from "../components/AntiAdsMascotStage";
import { AntiAdsSlideControl } from "../components/AntiAdsSlideControl";
import { IosGlassIcon } from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { SPRING_FLUID, SPRING_SNAPPY } from "../lib/motionPresets";
import { useAntiAdsStore } from "../stores/useAntiAdsStore";
import { useAppStore } from "../stores/useAppStore";
import type { AntiAdsDnsOwner, AntiAdsLayerState } from "../types";

function getStateMeta(
  state: AntiAdsLayerState,
  isEn: boolean
): { label: string; shortLabel: string; className: string; dotColor: string } {
  switch (state) {
    case "ON":
      return {
        label: isEn ? "Active" : "Đang hoạt động",
        shortLabel: isEn ? "Active" : "Đang bật",
        className: "text-[var(--ok)] bg-[var(--ok-soft)]",
        dotColor: "var(--ok)",
      };
    case "STARTING":
      return {
        label: isEn ? "Starting..." : "Đang khởi động...",
        shortLabel: isEn ? "Starting" : "Đang bật...",
        className: "text-[var(--accent)] bg-[var(--accent-soft)]",
        dotColor: "var(--accent)",
      };
    case "DEGRADED":
      return {
        label: isEn ? "Degraded" : "Hoạt động giới hạn",
        shortLabel: isEn ? "Degraded" : "Giới hạn",
        className: "text-[var(--warn)] bg-[var(--warn-soft)]",
        dotColor: "var(--warn)",
      };
    case "BLOCKED_UAC":
      return {
        label: isEn ? "UAC Cancelled" : "Cần quyền Admin (UAC)",
        shortLabel: isEn ? "Needs UAC" : "Cần UAC",
        className: "text-[var(--warn)] bg-[var(--warn-soft)]",
        dotColor: "var(--warn)",
      };
    case "OVERRIDDEN":
      return {
        label: isEn ? "Overridden (WARP/VPN)" : "Bị ghi đè (WARP/VPN)",
        shortLabel: isEn ? "WARP/VPN" : "WARP/VPN",
        className: "text-[var(--warn)] bg-[var(--warn-soft)]",
        dotColor: "var(--warn)",
      };
    case "NOT_INSTALLED":
      return {
        label: isEn ? "Not Installed" : "Chưa cài Extension",
        shortLabel: isEn ? "Not installed" : "Chưa cài",
        className: "text-[var(--text-secondary)] bg-[var(--fill-tertiary)]",
        dotColor: "var(--text-muted)",
      };
    case "ERROR":
      return {
        label: isEn ? "Error" : "Lỗi",
        shortLabel: isEn ? "Error" : "Lỗi",
        className: "text-[var(--danger)] bg-[var(--danger-soft)]",
        dotColor: "var(--danger)",
      };
    default:
      return {
        label: isEn ? "Off" : "Đang tắt",
        shortLabel: isEn ? "Off" : "Chưa bật",
        className: "text-[var(--text-muted)] bg-[var(--fill-tertiary)]",
        dotColor: "var(--text-muted)",
      };
  }
}

function StatePill({
  state,
  isEn,
  compact = false,
}: {
  state: AntiAdsLayerState;
  isEn: boolean;
  compact?: boolean;
}) {
  const meta = getStateMeta(state, isEn);
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center gap-1.5 rounded-full font-semibold leading-none",
        compact ? "px-2.5 py-1 text-[11px]" : "px-2.5 py-1 text-[11.5px]",
        meta.className
      )}
    >
      {state === "STARTING" ? (
        <Loader2 className="h-3 w-3 animate-spin" />
      ) : (
        <span
          className="h-[6px] w-[6px] rounded-full"
          style={{ backgroundColor: meta.dotColor }}
        />
      )}
      {meta.label}
    </span>
  );
}

function getDnsOwnerShort(owner: AntiAdsDnsOwner, isEn: boolean): string {
  switch (owner) {
    case "AntiAds":
      return isEn ? "Anti-Ads DNS" : "DriveShift quản DNS";
    case "ExternalOverride":
      return isEn ? "WARP / VPN DNS" : "WARP / VPN quản DNS";
    case "NetworkDnsModule":
      return isEn ? "Custom DNS" : "DNS tùy chỉnh";
    default:
      return isEn ? "System DNS" : "DNS mặc định";
  }
}

function getSkippedReasonLabel(reasonCode: string, isEn: boolean): string {
  switch (reasonCode) {
    case "NO_GATEWAY_LOOPBACK":
      return isEn ? "Loopback" : "Card nội bộ";
    case "ADAPTER_DISCONNECTED":
      return isEn ? "Disconnected" : "Chưa kết nối";
    case "VIRTUAL_OR_VPN_ADAPTER":
      return isEn ? "Virtual / VPN" : "Card ảo / VPN";
    case "NO_DEFAULT_GATEWAY":
      return isEn ? "No gateway" : "Không có gateway";
    default:
      return reasonCode;
  }
}

function heroBloomGradient(master: AntiAdsLayerState): string {
  if (master === "ON") {
    return "radial-gradient(ellipse 46% 72% at 38% 50%, rgba(16,185,129,0.12) 0%, transparent 72%), radial-gradient(ellipse 46% 72% at 62% 50%, rgba(251,191,36,0.12) 0%, transparent 72%)";
  }
  if (
    master === "DEGRADED" ||
    master === "BLOCKED_UAC" ||
    master === "OVERRIDDEN"
  ) {
    return "radial-gradient(ellipse 65% 70% at 50% 45%, rgba(245,158,11,0.13) 0%, transparent 72%)";
  }
  if (master === "ERROR") {
    return "radial-gradient(ellipse 65% 70% at 50% 45%, rgba(239,68,68,0.11) 0%, transparent 72%)";
  }
  return "radial-gradient(ellipse 60% 72% at 50% 50%, rgba(223,74,22,0.08) 0%, transparent 70%)";
}

function getSpeechText(
  master: AntiAdsLayerState,
  browserActive: boolean,
  youtubeActive: boolean,
  reasonCode: string | null,
  isEn: boolean
): string {
  if (master === "STARTING") {
    return isEn
      ? "Raising the shield... setting up Web, YouTube & Watchdog!"
      : "Đang dựng khiên... tự thiết lập lọc Web, YouTube & Watchdog nhé!";
  }
  if (master === "ON" && browserActive && youtubeActive) {
    return isEn
      ? "Shields up! YouTube, Spotify Web & SoundCloud are ad-free!"
      : "Khiên sáng rồi! YouTube, Spotify Web & SoundCloud sạch bóng QC nhé!";
  }
  if (master === "ON" && browserActive && !youtubeActive) {
    return isEn
      ? "Web ads are blocked! Click below once to activate YouTube filtering too."
      : "Đã chặn QC web rồi! Bấm nút bên dưới 1 lần để bật lọc YouTube nha!";
  }
  if (reasonCode === "REFUSED_NO_WATCHDOG") {
    return isEn
      ? "Network Watchdog is offline — shield stayed safely OFF to protect your internet."
      : "Watchdog bảo vệ mạng chưa sẵn sàng — mình giữ khiên tắt để bảo vệ mạng cho bạn!";
  }
  if (master === "DEGRADED" || master === "BLOCKED_UAC") {
    return isEn
      ? "Running in limited mode — slide right to retry or check details below."
      : "Đang chạy chế độ giới hạn — kéo phải để thử bật lại nha.";
  }
  if (master === "ERROR") {
    return isEn
      ? "Something needs attention — check below or click Emergency Rescue."
      : "Có chút trục trặc — kiểm tra bên dưới hoặc bấm Khôi phục mạng nhé!";
  }
  return isEn
    ? "Resting right now... slide below for instant 1-click setup!"
    : "Mình đang nghỉ nè... kéo thanh dưới 1 phát là tự cài sạch quảng cáo!";
}

interface LiquidWingPillProps {
  label: string;
  value: string;
  state: AntiAdsLayerState;
  align: "left" | "right";
  onClick: () => void;
}

function LiquidWingPill({
  label,
  value,
  state,
  align,
  onClick,
}: LiquidWingPillProps) {
  const meta = getStateMeta(state, false);
  const isLit = state === "ON";
  const isWarn =
    state === "DEGRADED" ||
    state === "BLOCKED_UAC" ||
    state === "OVERRIDDEN";
  return (
    <motion.button
      type="button"
      whileHover={{ scale: 1.03, y: -1.5 }}
      whileTap={{ scale: 0.98 }}
      onClick={onClick}
      className={cn(
        "ds-liquid-pill group relative inline-flex w-full max-w-[220px] cursor-pointer items-center gap-2.5 rounded-full px-4 py-2.5 text-[12.5px] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/40",
        isLit && "ds-liquid-pill-active",
        isWarn && "ds-liquid-pill-warn",
        align === "left" ? "md:ml-auto" : "md:mr-auto"
      )}
    >
      <span
        className={cn(
          "relative z-10 h-2.5 w-2.5 shrink-0 rounded-full transition-all duration-300",
          isLit && "shadow-[0_0_10px_rgba(16,185,129,0.78)] ring-2 ring-emerald-200/70 dark:ring-emerald-400/30",
          isWarn && "shadow-[0_0_9px_rgba(245,158,11,0.68)]"
        )}
        style={{ backgroundColor: meta.dotColor }}
      />
      <span className="relative z-10 truncate text-[var(--text-secondary)]">
        {label}
      </span>
      <span className="relative z-10 text-[var(--border-strong)]">·</span>
      <span className="relative z-10 truncate font-semibold text-[var(--text-primary)] tabular-nums">
        {value}
      </span>
    </motion.button>
  );
}

export function AntiAdsPage() {
  const lang = useLanguage();
  const isEn = lang === "en";
  const reducedMotion = false;
  const pushToast = useAppStore((s) => s.pushToast);

  const status = useAntiAdsStore((s) => s.status);
  const inventory = useAntiAdsStore((s) => s.inventory);
  const diag = useAntiAdsStore((s) => s.diag);
  const listsMeta = useAntiAdsStore((s) => s.listsMeta);
  const loading = useAntiAdsStore((s) => s.loading);
  const busy = useAntiAdsStore((s) => s.busy);
  const updatingLists = useAntiAdsStore((s) => s.updatingLists);
  const launchingMedia = useAntiAdsStore((s) => s.launchingMedia);
  const diagLoading = useAntiAdsStore((s) => s.diagLoading);
  const checkingExtension = useAntiAdsStore((s) => s.checkingExtension);
  const loadInitial = useAntiAdsStore((s) => s.loadInitial);
  const enableMaster = useAntiAdsStore((s) => s.enableMaster);
  const disableMaster = useAntiAdsStore((s) => s.disableMaster);
  const storeCelebrationKey = useAntiAdsStore((s) => s.celebrationKey);
  const refreshStatusAndInventory = useAntiAdsStore(
    (s) => s.refreshStatusAndInventory
  );
  const loadDiag = useAntiAdsStore((s) => s.loadDiag);
  const installYoutubeCa = useAntiAdsStore((s) => s.installYoutubeCa);
  const removeYoutubeCa = useAntiAdsStore((s) => s.removeYoutubeCa);
  const runProxySelfTest = useAntiAdsStore((s) => s.runProxySelfTest);
  const emergencyRescue = useAntiAdsStore((s) => s.emergencyRescue);
  const updateListsNow = useAntiAdsStore((s) => s.updateListsNow);
  const launchCleanMedia = useAntiAdsStore((s) => s.launchCleanMedia);

  const [showSkipped, setShowSkipped] = useState(false);
  const [diagOpen, setDiagOpen] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [celebrationKey, setCelebrationKey] = useState(0);
  const [caModalOpen, setCaModalOpen] = useState(false);

  const onboardingRef = useRef<HTMLDivElement | null>(null);
  const layersRef = useRef<HTMLElement | null>(null);
  const prevMasterRef = useRef<AntiAdsLayerState | undefined>(undefined);
  // 60fps puppeteer link: dragging the Liquid Glass slider wakes & animates ShiftBot in real time!
  const dragProgress = useMotionValue(0);

  useEffect(() => {
    if (!status && !loading) {
      void loadInitial();
    }
  }, [status, loading, loadInitial]);

  // Live stats refresh every 5s while protection is ON so real Rust proxy counters tick up live
  useEffect(() => {
    if (status?.master !== "ON") return;
    const id = window.setInterval(() => {
      void refreshStatusAndInventory();
    }, 5000);
    return () => window.clearInterval(id);
  }, [status?.master, refreshStatusAndInventory]);

  useEffect(() => {
    const cur = status?.master;
    if (cur === "ON" && prevMasterRef.current && prevMasterRef.current !== "ON") {
      setCelebrationKey((k) => k + 1);
    }
    prevMasterRef.current = cur;
  }, [status?.master]);

  const master: AntiAdsLayerState = status?.master ?? "OFF";
  const layerA: AntiAdsLayerState = status?.layer_a ?? "OFF";
  const layerB: AntiAdsLayerState = status?.layer_b ?? "OFF";
  const layerC: AntiAdsLayerState = status?.layer_c ?? "NOT_INSTALLED";
  const layerD: AntiAdsLayerState = status?.layer_d ?? "NOT_INSTALLED";
  const proxyState: AntiAdsLayerState = status?.proxy_state ?? "OFF";
  const proxyActive = proxyState === "ON" && Boolean(status?.proxy_system_applied);
  const proxyStats = status?.proxy_stats;
  const youtubeMitmActive = Boolean(status?.youtube_mitm_active);
  const caTrusted = Boolean(status?.ca_trusted);
  const browsersDetected = status?.browsers_detected ?? [];
  const pipelineSteps = status?.pipeline_steps ?? [];
  const ext = status?.extension_status ?? null;
  const extConnected =
    Boolean(ext?.connected) &&
    layerC !== "NOT_INSTALLED" &&
    layerD !== "NOT_INSTALLED";

  const watchdogActive = Boolean(status?.watchdog_active);
  const watchdogPid = status?.watchdog_pid ?? null;
  const tier1EnforceableRules = status?.tier1_enforceable_rules ?? 0;

  const effectiveNetSafetyState: AntiAdsLayerState = watchdogActive
    ? "ON"
    : layerB === "ON"
      ? "ON"
      : status?.reason_code === "REFUSED_NO_WATCHDOG"
        ? "ERROR"
        : "OFF";

  const effectiveBrowserState: AntiAdsLayerState =
    proxyActive || (extConnected && layerC === "ON")
      ? "ON"
      : master === "STARTING"
        ? "STARTING"
        : "OFF";

  const effectiveYoutubeState: AntiAdsLayerState =
    youtubeMitmActive || (extConnected && layerD === "ON")
      ? "ON"
      : proxyActive
        ? "DEGRADED"
        : master === "STARTING"
          ? "STARTING"
          : "OFF";

  const isDegraded =
    master === "DEGRADED" ||
    master === "BLOCKED_UAC" ||
    master === "OVERRIDDEN";
  const toggleDisabled = busy || master === "STARTING";

  const activeLayersCount = [
    layerA,
    effectiveNetSafetyState,
    effectiveBrowserState,
    effectiveYoutubeState,
  ].filter((s) => s === "ON").length;

  const speechText = getSpeechText(
    master,
    effectiveBrowserState === "ON",
    effectiveYoutubeState === "ON",
    status?.reason_code ?? null,
    isEn
  );

  const handleEnableRequest = () => {
    if (toggleDisabled) return;
    if (!caTrusted) {
      setCaModalOpen(true);
      return;
    }
    void enableMaster({ installYoutubeCa: true });
  };

  const handleRetryEnable = async () => {
    if (toggleDisabled) return;
    await enableMaster({ installYoutubeCa: caTrusted });
  };

  const handleCopy = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      pushToast("success", isEn ? `Copied ${text}` : `Đã sao chép ${text}`);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === key ? null : prev));
      }, 1800);
    } catch {
      pushToast("error", isEn ? "Copy failed" : "Không thể sao chép");
    }
  };

  const handleToggleDiag = () => {
    const next = !diagOpen;
    setDiagOpen(next);
    if (next && !diag && !diagLoading) {
      void loadDiag();
    }
  };

  const scrollToOnboarding = () => {
    onboardingRef.current?.scrollIntoView({
      behavior: reducedMotion ? "auto" : "smooth",
      block: "center",
    });
  };

  const scrollToLayers = () => {
    layersRef.current?.scrollIntoView({
      behavior: reducedMotion ? "auto" : "smooth",
      block: "start",
    });
  };

  const hasElevationCancelled =
    status?.reason_code === "ELEVATION_CANCELLED" || layerB === "BLOCKED_UAC";
  // When Rust Local Proxy is active, it already filters browser traffic directly through WARP & DoH,
  // so Layer-B DNS warnings are superseded and only clutter the main screen.
  const hasWarpWarning =
    !proxyActive &&
    (Boolean(status?.warp_detected) ||
      status?.reason_code === "DNS_OVERRIDDEN_BY_WARP");
  const hasDohBypass = !proxyActive && Boolean(status?.doh_bypass_detected);
  const hasCriticalReason =
    status?.reason_code === "LISTS_MISSING" ||
    status?.reason_code === "PORT_53_HIJACKED" ||
    status?.reason_code === "REFUSED_NO_WATCHDOG" ||
    master === "ERROR";

  const connectorColor =
    master === "ON"
      ? "rgba(16,185,129,0.42)"
      : isDegraded
        ? "rgba(245,158,11,0.42)"
        : "var(--border-strong)";

  const layerARawCount =
    tier1EnforceableRules > 0
      ? tier1EnforceableRules
      : inventory?.layer_b_unique_domains || 0;
  const layerAValue =
    layerARawCount > 0
      ? layerARawCount.toLocaleString()
      : layerA === "ON"
        ? isEn
          ? "Active"
          : "Đang lọc"
        : isEn
          ? "Standby"
          : "Chờ bật";
  const watchdogValue = watchdogActive
    ? isEn
      ? "Safe"
      : "An toàn"
    : isEn
      ? "Ready"
      : "Sẵn sàng";
  const layerCValue =
    extConnected && ext
      ? ext.rules_loaded.toLocaleString()
      : proxyActive
        ? (proxyStats?.blocked_total ?? 0) > 0
          ? isEn
            ? `Blocked ${proxyStats!.blocked_total}`
            : `Chặn ${proxyStats!.blocked_total}`
          : "Proxy ON"
        : isEn
          ? "Standby"
          : "Chờ bật";
  const mediaAdsTotal =
    (proxyStats?.youtube_ads_pruned ?? 0) +
    (proxyStats?.spotify_ads_blocked ?? 0) +
    (proxyStats?.soundcloud_ads_blocked ?? 0);
  const layerDValue = youtubeMitmActive
    ? mediaAdsTotal > 0
      ? isEn
        ? `Cut ${mediaAdsTotal} ads`
        : `Cắt ${mediaAdsTotal} QC`
      : isEn
        ? "YT · Spot · SC"
        : "YT · Spot · SC"
    : extConnected && ext
      ? ext.yt_hook_loaded
        ? isEn
          ? "Active"
          : "Đang lọc"
        : isEn
          ? "Paused"
          : "Tạm tắt"
      : proxyActive
        ? isEn
          ? "Enable CA"
          : "Bật CA"
        : isEn
          ? "Off"
          : "Chưa bật";

  return (
    <div className="space-y-5 pb-2">
      {/* =================================================================== */}
      {/* KHỐI 1: CONSTELLATION LIQUID GLASS HERO + LIVING CHIBI SHIFTBOT     */}
      {/* =================================================================== */}
      <motion.section
        initial={reducedMotion ? false : { opacity: 0, y: 10 }}
        animate={{ opacity: 1, y: 0 }}
        transition={reducedMotion ? { duration: 0 } : SPRING_FLUID}
        className="surface-hero-glass relative overflow-hidden rounded-[24px] px-5 pt-4 pb-6 sm:px-7 sm:pt-5 sm:pb-7"
      >
        {/* Ambient Editorial Atmospheric Wash + Drifting Color Orbs for TRUE Optical Liquid Glass Refraction */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 transition-opacity duration-500"
          style={{ background: heroBloomGradient(master) }}
        />
        <div
          aria-hidden="true"
          className="ds-aura-drift pointer-events-none absolute -left-16 top-10 h-60 w-60 rounded-full blur-[54px] transition-colors duration-700"
          style={{
            background:
              master === "ON"
                ? "radial-gradient(circle, rgba(16,185,129,0.28) 0%, rgba(56,189,248,0.16) 60%, transparent 100%)"
                : isDegraded
                  ? "radial-gradient(circle, rgba(245,158,11,0.26) 0%, rgba(251,191,36,0.14) 60%, transparent 100%)"
                  : "radial-gradient(circle, rgba(251,146,60,0.24) 0%, rgba(253,186,116,0.16) 60%, transparent 100%)",
          }}
        />
        <div
          aria-hidden="true"
          className="ds-aura-drift-rev pointer-events-none absolute -right-14 bottom-4 h-64 w-64 rounded-full blur-[58px] transition-colors duration-700"
          style={{
            background:
              master === "ON"
                ? "radial-gradient(circle, rgba(251,191,36,0.28) 0%, rgba(16,185,129,0.16) 60%, transparent 100%)"
                : isDegraded
                  ? "radial-gradient(circle, rgba(234,88,12,0.22) 0%, rgba(245,158,11,0.14) 60%, transparent 100%)"
                  : "radial-gradient(circle, rgba(125,211,252,0.26) 0%, rgba(253,186,116,0.14) 65%, transparent 100%)",
          }}
        />
        <div
          aria-hidden="true"
          className="pointer-events-none absolute left-1/2 bottom-0 h-32 w-[420px] -translate-x-1/2 rounded-full blur-[46px] transition-colors duration-700"
          style={{
            background:
              master === "ON"
                ? "rgba(16,185,129,0.16)"
                : isDegraded
                  ? "rgba(245,158,11,0.18)"
                  : "rgba(234,88,12,0.14)",
          }}
        />

        {/* Quiet Minimal Top Bar */}
        <div className="relative z-20 flex items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <StatePill state={master} isEn={isEn} compact />
            {status?.reason_code && (
              <span className="rounded-full bg-white/60 px-2.5 py-0.5 font-mono text-[10.5px] font-medium text-[var(--text-secondary)] ring-1 ring-white/70 backdrop-blur-md dark:bg-white/[0.06] dark:ring-white/10">
                {status.reason_code}
              </span>
            )}
            {extConnected && ext && (
              <span className="inline-flex items-center gap-1.5 rounded-full bg-[var(--ok-soft)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--ok)]">
                <CheckCircle2 className="h-3 w-3" />
                {ext.browser_hint} · v{ext.extension_version}
              </span>
            )}
          </div>

          <button
            type="button"
            disabled={checkingExtension}
            onClick={() => void refreshStatusAndInventory()}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-white/60 px-3 py-1 text-[11.5px] font-medium text-[var(--text-secondary)] ring-1 ring-white/80 backdrop-blur-md transition-colors hover:bg-white/85 hover:text-[var(--text-primary)] dark:bg-white/[0.06] dark:ring-white/12 dark:hover:bg-white/[0.12]"
          >
            <RefreshCw
              className={cn("h-3 w-3", checkingExtension && "animate-spin")}
            />
            {isEn ? "Refresh" : "Làm mới"}
          </button>
        </div>

        {/* Mobile speech bubble (visible only on narrow screens where floating top-left bubble hides) */}
        <div className="relative z-20 mt-2 flex justify-center sm:hidden">
          <span className="rounded-full bg-white/75 px-3.5 py-1.5 text-[12px] font-medium text-[var(--text-primary)] shadow-sm ring-1 ring-white/85 backdrop-blur-xl dark:bg-white/[0.08] dark:ring-white/15">
            {speechText}
          </span>
        </div>

        {/* 3-Column Constellation Composition: Left Liquid Glass Wings — BIG ShiftBot — Right Liquid Glass Wings */}
        <div className="relative z-10 mx-auto mt-9 flex flex-col items-center gap-4 md:grid md:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] md:items-center md:gap-0">
          {/* LEFT WING + CURVED ARCHITECTURAL HAIRLINE CONNECTORS */}
          <div className="order-2 flex w-full items-center justify-end md:order-1">
            <div className="grid w-full grid-cols-2 gap-2.5 md:flex md:flex-col md:items-end md:gap-4">
              <LiquidWingPill
                label={isEn ? "Core" : "Lõi lọc"}
                value={layerAValue}
                state={layerA}
                align="left"
                onClick={scrollToLayers}
              />
              <LiquidWingPill
                label="Watchdog"
                value={watchdogValue}
                state={effectiveNetSafetyState}
                align="left"
                onClick={scrollToLayers}
              />
            </div>

            {/* Curved Left Connector Hairlines + Flowing Light Pulse when Active (md+) */}
            <svg
              aria-hidden="true"
              viewBox="0 0 64 116"
              className="hidden h-[116px] w-[54px] shrink-0 overflow-visible md:block lg:w-[68px]"
            >
              <path
                d="M 2 24 C 28 24, 30 58, 62 58"
                fill="none"
                stroke={connectorColor}
                strokeWidth={1.3}
                strokeLinecap="round"
              />
              <path
                d="M 2 92 C 28 92, 30 58, 62 58"
                fill="none"
                stroke={connectorColor}
                strokeWidth={1.3}
                strokeLinecap="round"
              />
              {!reducedMotion && (master === "ON" || isDegraded) && (
                <>
                  <path
                    d="M 2 24 C 28 24, 30 58, 62 58"
                    fill="none"
                    stroke={master === "ON" ? "#10B981" : "#F59E0B"}
                    strokeWidth={2}
                    strokeLinecap="round"
                    strokeDasharray="6 30"
                    className="ds-wire-flow opacity-80"
                  />
                  <path
                    d="M 2 92 C 28 92, 30 58, 62 58"
                    fill="none"
                    stroke={master === "ON" ? "#10B981" : "#F59E0B"}
                    strokeWidth={2}
                    strokeLinecap="round"
                    strokeDasharray="6 30"
                    className="ds-wire-flow opacity-80"
                  />
                </>
              )}
              <circle
                cx={62}
                cy={58}
                r={3}
                fill={
                  master === "ON"
                    ? "#10B981"
                    : isDegraded
                      ? "#F59E0B"
                      : "var(--border-strong)"
                }
              />
            </svg>
          </div>

          {/* CENTER: FULLY ARTICULATED 60FPS RIGGED SHIFTBOT + ENERGY SHIELD ZONE + GOLDEN STARS */}
          <div className="order-1 flex justify-center md:order-2">
            <AntiAdsMascotStage
              master={master}
              layers={[layerA, effectiveNetSafetyState, effectiveBrowserState, effectiveYoutubeState]}
              speechText={speechText}
              celebrationKey={celebrationKey + storeCelebrationKey}
              dragProgress={dragProgress}
              size={246}
            />
          </div>

          {/* RIGHT CURVED HAIRLINE CONNECTORS + RIGHT WING */}
          <div className="order-3 flex w-full items-center justify-start">
            {/* Curved Right Connector Hairlines + Flowing Light Pulse when Active (md+) */}
            <svg
              aria-hidden="true"
              viewBox="0 0 64 116"
              className="hidden h-[116px] w-[54px] shrink-0 overflow-visible md:block lg:w-[68px]"
            >
              <path
                d="M 62 24 C 36 24, 34 58, 2 58"
                fill="none"
                stroke={connectorColor}
                strokeWidth={1.3}
                strokeLinecap="round"
              />
              <path
                d="M 62 92 C 36 92, 34 58, 2 58"
                fill="none"
                stroke={connectorColor}
                strokeWidth={1.3}
                strokeLinecap="round"
              />
              {!reducedMotion && (master === "ON" || isDegraded) && (
                <>
                  <path
                    d="M 62 24 C 36 24, 34 58, 2 58"
                    fill="none"
                    stroke={master === "ON" ? "#10B981" : "#F59E0B"}
                    strokeWidth={2}
                    strokeLinecap="round"
                    strokeDasharray="6 30"
                    className="ds-wire-flow opacity-80"
                  />
                  <path
                    d="M 62 92 C 36 92, 34 58, 2 58"
                    fill="none"
                    stroke={master === "ON" ? "#10B981" : "#F59E0B"}
                    strokeWidth={2}
                    strokeLinecap="round"
                    strokeDasharray="6 30"
                    className="ds-wire-flow opacity-80"
                  />
                </>
              )}
              <circle
                cx={2}
                cy={58}
                r={3}
                fill={
                  master === "ON"
                    ? "#10B981"
                    : isDegraded
                      ? "#F59E0B"
                      : "var(--border-strong)"
                }
              />
            </svg>

            <div className="grid w-full grid-cols-2 gap-2.5 md:flex md:flex-col md:items-start md:gap-4">
              <LiquidWingPill
                label={isEn ? "Browser" : "Trình duyệt"}
                value={layerCValue}
                state={effectiveBrowserState}
                align="right"
                onClick={proxyActive || extConnected ? scrollToLayers : scrollToOnboarding}
              />
              <LiquidWingPill
                label="Media QC"
                value={layerDValue}
                state={effectiveYoutubeState}
                align="right"
                onClick={youtubeMitmActive || extConnected ? scrollToLayers : scrollToOnboarding}
              />
            </div>
          </div>
        </div>

        {/* ================================================================= */}
        {/* TACTILE 2026 LIQUID GLASS SLIDE CONTROL (OFF / ON / DEGRADED)     */}
        {/* ================================================================= */}
        <div className="relative z-20 mt-4">
          <AntiAdsSlideControl
            master={master}
            busy={busy}
            reasonCode={status?.reason_code ?? null}
            isEn={isEn}
            dragProgress={dragProgress}
            onEnable={handleEnableRequest}
            onDisable={() => void disableMaster()}
            onRefresh={() => void refreshStatusAndInventory()}
          />
        </div>
      </motion.section>

      <AntiAdsCaTrustModal
        open={caModalOpen}
        busy={busy}
        onClose={() => setCaModalOpen(false)}
        onConfirmFull={() => {
          setCaModalOpen(false);
          void enableMaster({ installYoutubeCa: true });
        }}
        onWebOnly={() => {
          setCaModalOpen(false);
          void enableMaster({ installYoutubeCa: false });
        }}
      />

      {/* =================================================================== */}
      {/* KHỐI 2: CONTEXT-AWARE COMPACT ALERT STRIPS (ONLY WHEN RELEVANT)     */}
      {/* =================================================================== */}
      <AnimatePresence initial={false}>
        {(hasElevationCancelled ||
          hasWarpWarning ||
          hasDohBypass ||
          hasCriticalReason) && (
          <motion.div
            key="antiads-alerts"
            initial={reducedMotion ? false : { opacity: 0, y: -4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reducedMotion ? undefined : { opacity: 0, y: -4 }}
            transition={reducedMotion ? { duration: 0 } : SPRING_SNAPPY}
            className="space-y-2"
          >
            {hasElevationCancelled && (
              <div className="surface-card flex flex-col gap-3 rounded-[14px] bg-[var(--warn-soft)] px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="flex min-w-0 flex-1 items-start gap-2.5">
                  <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-[var(--warn)]" />
                  <p className="text-[12.5px] leading-relaxed text-[var(--text-primary)]">
                    <strong className="font-semibold text-[var(--warn)]">
                      {isEn
                        ? "UAC cancelled — System DNS paused."
                        : "Bạn đã hủy hộp thoại UAC — Lớp B tạm dừng."}
                    </strong>{" "}
                    <span className="text-[var(--text-secondary)]">
                      {isEn
                        ? "Browser extension (Layers C/D) still blocks YouTube & web ads."
                        : "Tiện ích trình duyệt (Lớp C/D) vẫn hoạt động bình thường."}
                    </span>
                  </p>
                </div>
                <button
                  type="button"
                  disabled={toggleDisabled}
                  onClick={() => void handleRetryEnable()}
                  className="btn-ios-secondary shrink-0 self-start rounded-[9px] px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)] sm:self-center"
                >
                  {isEn ? "Retry Enable" : "Thử bật lại"}
                </button>
              </div>
            )}

            {hasWarpWarning && (
              <div className="surface-card flex items-start gap-2.5 rounded-[14px] bg-[var(--warn-soft)] px-4 py-2.5">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--warn)]" />
                <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                  <strong className="font-semibold text-[var(--warn)]">
                    {isEn
                      ? "Layer B does not filter DNS while Cloudflare WARP is active."
                      : "Lớp B không lọc DNS khi WARP đang bật."}
                  </strong>{" "}
                  {proxyActive
                    ? isEn
                      ? `DriveShift Rust Local Proxy (${status?.proxy_addr ?? "127.0.0.1"}) is actively filtering browser ads directly through WARP!`
                      : `Rust Local Proxy (${status?.proxy_addr ?? "127.0.0.1"}) đã tự động tiếp quản và đang chặn quảng cáo trực tiếp xuyên qua WARP!`
                    : isEn
                      ? "Slide the shield ON to filter browser traffic directly via Rust Local Proxy through WARP."
                      : "Trượt bật khiên để Rust Local Proxy tự động chặn quảng cáo trình duyệt xuyên qua WARP."}
                </p>
              </div>
            )}

            {hasDohBypass && (
              <div className="surface-card flex items-start gap-2.5 rounded-[14px] px-4 py-2.5">
                <Info className="mt-0.5 h-4 w-4 shrink-0 text-[var(--warn)]" />
                <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                  <strong className="font-semibold text-[var(--text-primary)]">
                    {status?.doh_warning_vi && !isEn
                      ? `${status.doh_warning_vi.replace(/\.+$/, "")}.`
                      : isEn
                        ? "Browser Secure DNS (DoH) bypasses Layer B."
                        : "DNS của bạn đang đi vòng qua lớp chặn tên miền."}
                  </strong>{" "}
                  {isEn
                    ? "Layers C & D still block inside the browser before DoH."
                    : "Lớp C & D vẫn chặn trực tiếp trong trình duyệt trước DoH."}
                </p>
              </div>
            )}

            {hasCriticalReason && (
              <div className="surface-card flex flex-col gap-3 rounded-[14px] bg-[var(--danger-soft)] px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="flex min-w-0 items-start gap-2.5">
                  <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-[var(--danger)]" />
                  <div className="min-w-0 space-y-0.5">
                    <p className="text-[12.5px] font-semibold text-[var(--danger)]">
                      {status?.reason_code === "REFUSED_NO_WATCHDOG"
                        ? isEn
                          ? "Network Watchdog not running — proxy refused safely"
                          : "Watchdog bảo vệ mạng chưa chạy — đã giữ proxy tắt để an toàn"
                        : status?.reason_code === "PORT_53_HIJACKED"
                          ? isEn
                            ? "Local DNS port 53 is occupied by another service"
                            : "Cổng DNS 53 đang bị ứng dụng khác chiếm giữ"
                          : status?.reason_code === "LISTS_MISSING"
                            ? isEn
                              ? "Local filter lists missing"
                              : "Thiếu tệp danh sách lọc cục bộ"
                            : isEn
                              ? "Anti-Ads service error"
                              : "Lỗi dịch vụ Anti-Ads"}
                    </p>
                    <p className="text-[12px] text-[var(--text-secondary)]">
                      {status?.detail}
                    </p>
                    {status?.reason_code === "PORT_53_HIJACKED" &&
                      status.port_53_shared_with.length > 0 && (
                        <p className="font-mono text-[11px] text-[var(--text-muted)]">
                          {status.port_53_shared_with
                            .map((p) => `${p.process_name ?? "unknown"} (PID ${p.pid})`)
                            .join(" · ")}
                        </p>
                      )}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void emergencyRescue()}
                  className="btn-ios-secondary inline-flex shrink-0 cursor-pointer items-center gap-1.5 self-start rounded-[9px] px-3 py-1.5 text-[12px] font-semibold sm:self-center"
                >
                  <LifeBuoy className="h-3.5 w-3.5 text-[var(--danger)]" />
                  {isEn ? "Restore Network" : "Khôi phục mạng"}
                </button>
              </div>
            )}
          </motion.div>
        )}
      </AnimatePresence>

      {/* =================================================================== */}
      {/* KHỐI 2.5: 1-CLICK AD-FREE STREAMING APP LAUNCHER (YT · SPOT · SC)   */}
      {/* =================================================================== */}
      <motion.section
        initial={reducedMotion ? false : { opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={reducedMotion ? { duration: 0 } : SPRING_FLUID}
        className="surface-card overflow-hidden rounded-[18px] p-4.5 space-y-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span
              aria-hidden
              className="h-[14px] w-[3px] shrink-0 rounded-full bg-[var(--accent)]"
            />
            <h2 className="font-display text-[14.5px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]">
              {isEn
                ? "1-Click Ad-Free Streaming Apps"
                : "Mở nhanh ứng dụng nghe nhạc & xem video sạch QC"}
            </h2>
          </div>
          <span className="text-[11.5px] text-[var(--text-muted)]">
            {isEn
              ? "Opens standalone window using your logged-in Chrome/Edge profile"
              : "Mở cửa sổ riêng gọn như app thật · tự bật khiên nếu đang tắt"}
          </span>
        </div>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
          {(
            [
              {
                id: "youtube" as const,
                name: "YouTube",
                sub: isEn ? "No pre-roll or sidebar ads" : "Sạch QC đầu video & cột phải",
                count: proxyStats?.youtube_ads_pruned ?? 0,
                icon: PlayCircle,
                tint: "bg-red-500/10 text-red-600 dark:text-red-400",
                btnLabel: isEn ? "Open YouTube" : "Mở YouTube",
              },
              {
                id: "spotify" as const,
                name: "Spotify Web",
                sub: isEn ? "App window · No audio ads" : "Cửa sổ App · Không QC âm thanh",
                count: proxyStats?.spotify_ads_blocked ?? 0,
                icon: Headphones,
                tint: "bg-emerald-500/12 text-emerald-600 dark:text-emerald-400",
                btnLabel: isEn ? "Open Spotify" : "Mở Spotify",
              },
              {
                id: "soundcloud" as const,
                name: "SoundCloud",
                sub: isEn ? "No audio-ads or promoted tracks" : "Chặn audio-ad & bài tài trợ",
                count: proxyStats?.soundcloud_ads_blocked ?? 0,
                icon: Cloud,
                tint: "bg-orange-500/12 text-orange-600 dark:text-orange-400",
                btnLabel: isEn ? "Open SoundCloud" : "Mở SoundCloud",
              },
            ] as const
          ).map((item) => {
            const Icon = item.icon;
            const isBusyItem = launchingMedia === item.id;
            return (
              <div
                key={item.id}
                className="flex flex-col justify-between gap-3 rounded-[14px] bg-[var(--bg-elevated)]/75 p-3.5 ring-1 ring-[var(--border-subtle)]/70 transition-all hover:ring-[var(--border-strong)]"
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span
                      className={cn(
                        "inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-[11px]",
                        item.tint
                      )}
                    >
                      <Icon className="h-4.5 w-4.5" />
                    </span>
                    <div className="min-w-0">
                      <p className="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                        {item.name}
                      </p>
                      <p className="truncate text-[11px] text-[var(--text-muted)]">
                        {item.sub}
                      </p>
                    </div>
                  </div>
                  {item.count > 0 && (
                    <span className="shrink-0 rounded-full bg-[var(--ok-soft)] px-2 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--ok)] tabular-nums">
                      -{item.count}
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={busy || Boolean(launchingMedia)}
                    onClick={() => void launchCleanMedia(item.id, { launch: true, createShortcut: false })}
                    className="btn-ios-primary inline-flex flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-[9px] px-3 py-1.5 text-[11.5px] font-semibold"
                  >
                    {isBusyItem ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <ExternalLink className="h-3.5 w-3.5" />
                    )}
                    {item.btnLabel}
                  </button>
                  <button
                    type="button"
                    title={isEn ? "Pin ad-free shortcut to Desktop" : "Ghim lối tắt sạch QC ra Desktop"}
                    disabled={busy || Boolean(launchingMedia)}
                    onClick={() => void launchCleanMedia(item.id, { launch: false, createShortcut: true })}
                    className="btn-ios-secondary inline-flex h-[30px] w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-[9px] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  >
                    <Pin className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </motion.section>

      {/* =================================================================== */}
      {/* KHỐI 3: ZERO-DEVMODE AUTOMATED ENGINE, YOUTUBE CA & STORE SYNC      */}
      {/* =================================================================== */}
      <motion.section
        ref={onboardingRef}
        initial={reducedMotion ? false : { opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={reducedMotion ? { duration: 0 } : SPRING_FLUID}
        className="surface-card overflow-hidden rounded-[18px] p-5 space-y-4"
      >
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-start gap-3">
            <IosGlassIcon active={proxyActive || youtubeMitmActive}>
              <ShieldCheck className="h-4 w-4" />
            </IosGlassIcon>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="font-display text-[15.5px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]">
                  {isEn
                    ? "Zero-DevMode Local Proxy (Web · YouTube · Spotify · SoundCloud)"
                    : "Proxy lọc cục bộ tự động (Web · YouTube · Spotify · SoundCloud)"}
                </h2>
                <span
                  className={cn(
                    "rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                    proxyActive
                      ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                      : "bg-[var(--accent-soft)] text-[var(--accent)]"
                  )}
                >
                  {proxyActive
                    ? isEn
                      ? `Rust Proxy · ${status?.proxy_addr ?? "127.0.0.1"}`
                      : `Proxy Rust · ${status?.proxy_addr ?? "127.0.0.1"}`
                    : isEn
                      ? "1-Slide Zero-Setup"
                      : "1 cú trượt tự động"}
                </span>
              </div>
              <p className="mt-0.5 text-[12.5px] text-[var(--text-secondary)]">
                {isEn
                  ? "Filters Chrome, Edge, Brave, and Cốc Cốc directly via Rust Local Proxy (even with Cloudflare WARP or Secure DNS ON). Banks, wallets & games bypass 100% untouched."
                  : "Chặn trực tiếp trên Chrome, Edge, Brave, Cốc Cốc qua Rust Local Proxy (chạy xuyên cả Cloudflare WARP & DoH). 100% ngân hàng, ví điện tử và game luôn đi thẳng không giải mã."}
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            {proxyActive && (
              <button
                type="button"
                disabled={busy}
                onClick={() => void runProxySelfTest()}
                className="btn-ios-secondary inline-flex cursor-pointer items-center gap-1.5 rounded-[9px] px-3 py-1.5 text-[11.5px] font-semibold"
              >
                <Activity className="h-3.5 w-3.5 text-[var(--ok)]" />
                {isEn ? "Live Self-Test" : "Kiểm chứng chặn thật"}
              </button>
            )}
            {caTrusted ? (
              <button
                type="button"
                disabled={busy}
                onClick={() => void removeYoutubeCa()}
                className="btn-ios-secondary inline-flex cursor-pointer items-center gap-1.5 rounded-[9px] px-3 py-1.5 text-[11.5px] font-semibold text-[var(--text-secondary)]"
              >
                <Lock className="h-3.5 w-3.5 text-[var(--ok)]" />
                {isEn ? "YouTube CA Trusted · Remove" : "CA YouTube đã tin cậy · Gỡ"}
              </button>
            ) : (
              <button
                type="button"
                disabled={busy}
                onClick={() => void installYoutubeCa()}
                className="btn-ios-primary inline-flex cursor-pointer items-center gap-1.5 rounded-[9px] px-3 py-1.5 text-[11.5px] font-semibold"
              >
                <Lock className="h-3.5 w-3.5" />
                {isEn ? "Trust Local YouTube CA" : "Kích hoạt lọc YouTube cục bộ"}
              </button>
            )}
          </div>
        </div>

        {/* Live 1-Slide Automated Pipeline Progress */}
        {pipelineSteps.length > 0 && (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {pipelineSteps.map((step) => (
              <div
                key={step.id}
                className="flex items-start gap-2.5 rounded-[12px] bg-[var(--bg-elevated)]/75 px-3 py-2.5"
              >
                <span
                  className={cn(
                    "mt-0.5 inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[10px] font-bold",
                    step.status === "ok"
                      ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                      : step.status === "warn"
                        ? "bg-[var(--warn-soft)] text-[var(--warn)]"
                        : step.status === "error"
                          ? "bg-[var(--danger-soft)] text-[var(--danger)]"
                          : "bg-[var(--fill-tertiary)] text-[var(--text-muted)]"
                  )}
                >
                  {step.status === "ok" ? <Check className="h-3 w-3" /> : "•"}
                </span>
                <div className="min-w-0">
                  <p className="text-[12px] font-semibold text-[var(--text-primary)]">
                    {step.label}
                  </p>
                  <p className="text-[11px] leading-snug text-[var(--text-secondary)]">
                    {step.detail}
                  </p>
                </div>
              </div>
            ))}
          </div>
        )}

        {/* Live Self-Test Verdict Banner */}
        {status?.proxy_self_test && (
          <div
            className={cn(
              "flex flex-wrap items-center justify-between gap-2 rounded-[11px] px-3.5 py-2 text-[11.5px]",
              status.proxy_self_test.passed
                ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                : "bg-[var(--warn-soft)] text-[var(--warn)]"
            )}
          >
            <span className="font-medium">{status.proxy_self_test.detail}</span>
            <span className="font-mono text-[10.5px] opacity-85">
              {status.proxy_self_test.ad_connect_status}
            </span>
          </div>
        )}

        {/* Detected Chromium Browsers & Zero-DevMode Store Sync */}
        <div className="flex flex-col gap-2.5 border-t border-[var(--border-subtle)]/65 pt-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="mr-1 text-[11.5px] font-medium text-[var(--text-muted)]">
              {isEn ? "Detected browsers:" : "Trình duyệt trên máy:"}
            </span>
            {browsersDetected.filter((b) => b.installed).length > 0 ? (
              browsersDetected
                .filter((b) => b.installed)
                .map((b) => (
                  <span
                    key={b.id}
                    className={cn(
                      "inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium",
                      proxyActive || b.extension_installed
                        ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                        : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)]"
                    )}
                  >
                    <Globe className="h-3 w-3" />
                    {b.display_name}
                    {b.extension_installed
                      ? " · Ext"
                      : proxyActive
                        ? " · Proxy"
                        : ""}
                  </span>
                ))
            ) : (
              <span className="text-[11.5px] text-[var(--text-secondary)]">
                {isEn ? "All WinINET Chromium browsers" : "Tự động áp dụng toàn bộ trình duyệt Windows"}
              </span>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              disabled={updatingLists}
              onClick={() => void updateListsNow()}
              title={
                listsMeta
                  ? `SHA-256: ${listsMeta.sha256.slice(0, 12)} · ${listsMeta.valid_rules.toLocaleString()} rules · ${listsMeta.updated_at.slice(0, 10)}`
                  : undefined
              }
              className="btn-ios-secondary inline-flex cursor-pointer items-center gap-1.5 rounded-[8px] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              {updatingLists ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />
              ) : (
                <Download className="h-3.5 w-3.5 text-[var(--ok)]" />
              )}
              {updatingLists
                ? isEn
                  ? "Updating lists..."
                  : "Đang cập nhật..."
                : isEn
                  ? `Update Filters${listsMeta ? ` (${listsMeta.updated_at.slice(5, 10)})` : ""}`
                  : `Cập nhật bộ lọc${listsMeta ? ` (${listsMeta.updated_at.slice(5, 10)})` : ""}`}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void emergencyRescue()}
              className="btn-ios-secondary inline-flex cursor-pointer items-center gap-1.5 rounded-[8px] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              <LifeBuoy className="h-3.5 w-3.5 text-[var(--accent)]" />
              {isEn ? "Emergency Network Rescue" : "Khôi phục mạng khẩn cấp"}
            </button>
          </div>
        </div>
      </motion.section>

      {/* =================================================================== */}
      {/* KHỐI 4: 4 PROTECTION PILLARS (AIRY LIQUID-GLASS INSPIRED BENTO)     */}
      {/* =================================================================== */}
      <section ref={layersRef} className="space-y-3">
        <div className="flex items-center justify-between px-0.5">
          <div className="flex items-center gap-2">
            <span
              aria-hidden
              className="h-[14px] w-[3px] shrink-0 rounded-full bg-[var(--accent)]"
            />
            <h2 className="font-display text-[15px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]">
              {isEn ? "4 Protection Layers" : "Chi tiết 4 lớp bảo vệ"}
            </h2>
            <span className="rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 font-mono text-[11px] font-semibold text-[var(--text-secondary)]">
              {activeLayersCount}/4
            </span>
          </div>
          <span className="font-mono text-[11.5px] text-[var(--text-muted)] tabular-nums">
            {(tier1EnforceableRules || inventory?.layer_b_unique_domains || 97401).toLocaleString()}{" "}
            {isEn ? "enforceable Tier 1 rules" : "quy tắc thực thi Tier 1"}
          </span>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {/* Card A — Core Engine */}
          <motion.div
            initial={reducedMotion ? false : { opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={
              reducedMotion ? { duration: 0 } : { ...SPRING_FLUID, delay: 0.02 }
            }
            className="surface-card flex flex-col justify-between gap-3.5 rounded-[16px] p-4.5 transition-transform duration-150 hover:-translate-y-[1px]"
          >
            <div className="flex items-start justify-between gap-2.5">
              <div className="flex items-center gap-2.5">
                <IosGlassIcon active={layerA === "ON"}>
                  <Cpu className="h-4 w-4" />
                </IosGlassIcon>
                <div>
                  <h3 className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    {isEn ? "Layer A · Rust Proxy Core" : "Lớp A · Lõi lọc Proxy (Rust)"}
                  </h3>
                  <p className="text-[11.5px] text-[var(--text-muted)]">
                    adblock-rust · {status?.proxy_addr ?? "127.0.0.1:49217"}
                  </p>
                </div>
              </div>
              <StatePill state={proxyActive ? "ON" : layerA} isEn={isEn} compact />
            </div>

            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <div className="flex items-baseline gap-2">
                <span className="font-display text-[23px] font-bold tracking-[-0.03em] text-[var(--text-primary)] tabular-nums">
                  {(tier1EnforceableRules || 97401).toLocaleString()}
                </span>
                <span className="text-[12.5px] text-[var(--text-secondary)]">
                  {isEn ? "active Tier 1 rules" : "quy tắc lọc thực thi"}
                </span>
              </div>
              {proxyActive && (
                <span className="rounded-full bg-[var(--ok-soft)] px-2 py-0.5 font-mono text-[11px] font-semibold text-[var(--ok)] tabular-nums">
                  {isEn
                    ? `${(proxyStats?.blocked_total ?? 0).toLocaleString()} blocked`
                    : `Đã chặn ${(proxyStats?.blocked_total ?? 0).toLocaleString()}`}
                </span>
              )}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)]/65 pt-2.5 text-[11.5px] text-[var(--text-muted)]">
              <span>
                {inventory?.layer_a_stats
                  ? `${inventory.layer_a_stats.from_cache ? (isEn ? "Binary cache" : "Cache nhị phân") : isEn ? "Fresh compile" : "Biên dịch mới"} · ${inventory.layer_a_stats.compile_ms} ms${inventory.layer_a_stats.cache_bytes ? ` · ${formatBytes(inventory.layer_a_stats.cache_bytes)}` : ""}`
                  : layerA === "ON"
                    ? isEn
                      ? "Active in memory"
                      : "Đang chạy trên RAM"
                    : isEn
                      ? "Standby · Zero background CPU"
                      : "Chờ kích hoạt · 0% CPU nền"}
              </span>
              <span className="text-[var(--text-secondary)]">
                {isEn ? "100% offline" : "100% cục bộ"}
              </span>
            </div>
          </motion.div>

          {/* Card B — Independent Network Watchdog & Safety */}
          <motion.div
            initial={reducedMotion ? false : { opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={
              reducedMotion ? { duration: 0 } : { ...SPRING_FLUID, delay: 0.05 }
            }
            className="surface-card flex flex-col justify-between gap-3.5 rounded-[16px] p-4.5 transition-transform duration-150 hover:-translate-y-[1px]"
          >
            <div className="flex items-start justify-between gap-2.5">
              <div className="flex items-center gap-2.5">
                <IosGlassIcon active={effectiveNetSafetyState === "ON"}>
                  <Network className="h-4 w-4" />
                </IosGlassIcon>
                <div>
                  <h3 className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    {isEn ? "Watchdog · Anti-Disconnect" : "Watchdog · Chống mất mạng"}
                  </h3>
                  <p className="text-[11.5px] text-[var(--text-muted)]">
                    {watchdogActive && watchdogPid
                      ? `driveshift-watchdog.exe · PID ${watchdogPid}`
                      : isEn
                        ? "Independent daemon + fsync WAL + rescue.bat"
                        : "Tiến trình độc lập + WAL + rescue.bat"}
                  </p>
                </div>
              </div>
              <StatePill state={effectiveNetSafetyState} isEn={isEn} compact />
            </div>

            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <div className="flex items-baseline gap-2">
                <span className="font-display text-[21px] font-bold tracking-[-0.025em] text-[var(--text-primary)]">
                  {watchdogActive
                    ? isEn
                      ? "Guarding Live"
                      : "Đang canh mạng"
                    : isEn
                      ? "Auto-Starts"
                      : "Tự kích hoạt"}
                </span>
                <span className="text-[12px] text-[var(--text-secondary)]">
                  {isEn ? "≤ 2s crash recovery" : "tự trả mạng ≤ 2s"}
                </span>
              </div>
              <span
                className={cn(
                  "inline-flex items-center gap-1 text-[11.5px] font-medium",
                  status?.warp_detected
                    ? "text-[var(--warn)]"
                    : "text-[var(--text-muted)]"
                )}
              >
                <Wifi className="h-3 w-3" />
                {status?.warp_detected
                  ? isEn
                    ? "WARP compatible"
                    : "Tương thích WARP"
                  : getDnsOwnerShort(status?.dns_owner ?? "System", isEn)}
              </span>
            </div>

            <div className="space-y-2 border-t border-[var(--border-subtle)]/65 pt-2.5 text-[11.5px]">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[var(--text-muted)]">
                <span>
                  {isEn
                    ? "Auto-restores Windows proxy on crash, hang, or reboot"
                    : "Tự khôi phục mạng khi app tắt đột ngột, treo hoặc khởi động lại"}
                </span>
                {(status?.skipped_adapters?.length ?? 0) > 0 && (
                  <button
                    type="button"
                    onClick={() => setShowSkipped((v) => !v)}
                    className="inline-flex cursor-pointer items-center gap-1 font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  >
                    {isEn
                      ? `${status?.skipped_adapters.length} adapters`
                      : `${status?.skipped_adapters.length} card mạng`}
                    <ChevronDown
                      className={cn(
                        "h-3.5 w-3.5 transition-transform",
                        showSkipped && "rotate-180"
                      )}
                    />
                  </button>
                )}
              </div>

              <AnimatePresence initial={false}>
                {showSkipped &&
                  status?.skipped_adapters &&
                  status.skipped_adapters.length > 0 && (
                    <motion.div
                      initial={reducedMotion ? false : { opacity: 0, height: 0 }}
                      animate={{ opacity: 1, height: "auto" }}
                      exit={reducedMotion ? undefined : { opacity: 0, height: 0 }}
                      className="overflow-hidden"
                    >
                      <div className="space-y-1 rounded-[10px] bg-[var(--bg-elevated)]/80 px-2.5 py-2 text-[11px]">
                        {status.skipped_adapters.map((ad) => (
                          <div
                            key={`${ad.adapter_name}-${ad.reason_code}`}
                            className="flex items-center justify-between gap-2"
                          >
                            <span className="truncate font-medium text-[var(--text-primary)]">
                              {ad.adapter_name}
                            </span>
                            <span className="shrink-0 text-[var(--text-muted)]">
                              {getSkippedReasonLabel(ad.reason_code, isEn)}
                            </span>
                          </div>
                        ))}
                      </div>
                    </motion.div>
                  )}
              </AnimatePresence>
            </div>
          </motion.div>

          {/* Card C — Browser Web Ad Filtering (Rust Local Proxy / Extension) */}
          <motion.div
            initial={reducedMotion ? false : { opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={
              reducedMotion ? { duration: 0 } : { ...SPRING_FLUID, delay: 0.08 }
            }
            className="surface-card flex flex-col justify-between gap-3.5 rounded-[16px] p-4.5 transition-transform duration-150 hover:-translate-y-[1px]"
          >
            <div className="flex items-start justify-between gap-2.5">
              <div className="flex items-center gap-2.5">
                <IosGlassIcon active={effectiveBrowserState === "ON"}>
                  <Globe className="h-4 w-4" />
                </IosGlassIcon>
                <div>
                  <h3 className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    {isEn ? "Browser Web Filtering" : "Chặn QC web trình duyệt"}
                  </h3>
                  <p className="text-[11.5px] text-[var(--text-muted)]">
                    Chrome · Edge · Brave · Cốc Cốc
                  </p>
                </div>
              </div>
              <StatePill state={effectiveBrowserState} isEn={isEn} compact />
            </div>

            {proxyActive ? (
              <>
                <div className="flex items-baseline gap-2">
                  <span className="font-display text-[23px] font-bold tracking-[-0.03em] text-[var(--text-primary)] tabular-nums">
                    {(tier1EnforceableRules || inventory?.layer_b_unique_domains || 97401).toLocaleString()}
                  </span>
                  <span className="text-[12.5px] text-[var(--text-secondary)]">
                    {isEn ? "active Tier 1 rules" : "quy tắc chặn thực thi"}
                  </span>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)]/65 pt-2.5 text-[11.5px] text-[var(--text-muted)] tabular-nums">
                  <span>
                    {isEn
                      ? `Blocked: ${(proxyStats?.blocked_total ?? 0).toLocaleString()} requests`
                      : `Đã chặn: ${(proxyStats?.blocked_total ?? 0).toLocaleString()} yêu cầu QC`}
                  </span>
                  <span className="text-[var(--ok)] font-medium">
                    {isEn ? "Zero Developer Mode" : "Không cần Dev Mode"}
                  </span>
                </div>
              </>
            ) : (
              <div className="flex items-center justify-between gap-2 border-t border-[var(--border-subtle)]/65 pt-3 text-[12px]">
                <span className="text-[var(--text-secondary)]">
                  {isEn
                    ? "Slide the shield ON above to automatically filter ads across your browsers."
                    : "Trượt bật khiên ở trên để tự động chặn quảng cáo trên Chrome, Edge, Brave, Cốc Cốc."}
                </span>
              </div>
            )}
          </motion.div>

          {/* Card D — YouTube Ad Filtering (Tier 2 Local Selective CA) */}
          <motion.div
            initial={reducedMotion ? false : { opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={
              reducedMotion ? { duration: 0 } : { ...SPRING_FLUID, delay: 0.11 }
            }
            className="surface-card flex flex-col justify-between gap-3.5 rounded-[16px] p-4.5 transition-transform duration-150 hover:-translate-y-[1px]"
          >
            <div className="flex items-start justify-between gap-2.5">
              <div className="flex items-center gap-2.5">
                <IosGlassIcon active={effectiveYoutubeState === "ON"}>
                  <PlayCircle className="h-4 w-4" />
                </IosGlassIcon>
                <div>
                  <h3 className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    {isEn
                      ? "YouTube · Spotify Web · SoundCloud"
                      : "YouTube · Spotify Web · SoundCloud"}
                  </h3>
                  <p className="text-[11.5px] text-[var(--text-muted)]">
                    {youtubeMitmActive
                      ? isEn
                        ? "Selective Local CA · Zero DRM/binary tampering"
                        : "CA chọn lọc · Cắt QC âm thanh & video không cần Extension"
                      : isEn
                        ? "Video, audio ad-spot & promoted feed filtering"
                        : "Cắt quảng cáo video, âm thanh & bài tài trợ"}
                  </p>
                </div>
              </div>
              <StatePill state={effectiveYoutubeState} isEn={isEn} compact />
            </div>

            {youtubeMitmActive ? (
              <>
                <div className="flex flex-wrap items-baseline gap-2">
                  <span className="font-display text-[20px] font-bold tracking-[-0.025em] text-[var(--ok)]">
                    {isEn ? "Streaming Protected" : "Đang lọc 3 nền tảng"}
                  </span>
                  {mediaAdsTotal > 0 && (
                    <span className="rounded-full bg-[var(--ok-soft)] px-2 py-0.5 font-mono text-[11px] font-semibold text-[var(--ok)] tabular-nums">
                      {`YT ${proxyStats?.youtube_ads_pruned ?? 0} · Spot ${proxyStats?.spotify_ads_blocked ?? 0} · SC ${proxyStats?.soundcloud_ads_blocked ?? 0}`}
                    </span>
                  )}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)]/65 pt-2.5 text-[11.5px] text-[var(--text-muted)]">
                  <span>
                    {isEn
                      ? "Works on YouTube, open.spotify.com & soundcloud.com. Banks & auth NEVER decrypted; Spotify Desktop safely bypassed."
                      : "Chặn QC trên YouTube, open.spotify.com & soundcloud.com. Ngân hàng & đăng nhập đi thẳng 100%; Spotify Desktop tự né TLS pinning."}
                  </span>
                </div>
              </>
            ) : (
              <div className="flex items-center justify-between gap-2 border-t border-[var(--border-subtle)]/65 pt-3 text-[12px]">
                <span className="text-[var(--text-secondary)]">
                  {proxyActive
                    ? isEn
                      ? "Trust the 1-time local CA to block YouTube pre-roll & mid-roll ads."
                      : "Bấm kích hoạt CA cục bộ 1 lần (không cần Admin) để chặn quảng cáo video YouTube."
                    : isEn
                      ? "Auto-configures on first slide (1-time local certificate confirmation)."
                      : "Tự động thiết lập ngay khi trượt bật khiên lần đầu (không cần Admin)."}
                </span>
                {proxyActive && (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void installYoutubeCa()}
                    className="shrink-0 cursor-pointer font-semibold text-[var(--accent)] hover:underline"
                  >
                    {isEn ? "Enable →" : "Bật ngay →"}
                  </button>
                )}
              </div>
            )}
          </motion.div>
        </div>
      </section>

      {/* =================================================================== */}
      {/* KHỐI 5: TECHNICAL DIAGNOSTICS (COLLAPSED BY DEFAULT — ZERO NOISE)   */}
      {/* =================================================================== */}
      <section className="surface-card overflow-hidden rounded-[15px]">
        <button
          type="button"
          onClick={handleToggleDiag}
          className="flex w-full cursor-pointer items-center justify-between gap-3 px-4 py-3 text-left transition-colors hover:bg-[var(--bg-elevated)]/60"
        >
          <div className="flex items-center gap-2.5">
            <Activity className="h-4 w-4 text-[var(--accent)]" />
            <span className="text-[13px] font-semibold text-[var(--text-primary)]">
              {isEn
                ? "Technical Diagnostics & Rule Inventory"
                : "Chi tiết Inventory & Chẩn đoán kỹ thuật"}
            </span>
            <span className="hidden text-[11.5px] text-[var(--text-muted)] sm:inline">
              {isEn
                ? "· RAM, DoH audit, WAL & JSON export"
                : "· RAM, kiểm tra DoH, WAL & xuất JSON"}
            </span>
          </div>
          <ChevronDown
            className={cn(
              "h-4 w-4 shrink-0 text-[var(--text-muted)] transition-transform duration-200",
              diagOpen && "rotate-180"
            )}
          />
        </button>

        <AnimatePresence initial={false}>
          {diagOpen && (
            <motion.div
              initial={reducedMotion ? false : { opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={reducedMotion ? undefined : { opacity: 0, height: 0 }}
              transition={reducedMotion ? { duration: 0 } : SPRING_FLUID}
              className="overflow-hidden border-t border-[var(--border-subtle)]"
            >
              <div className="space-y-3.5 p-4 text-[12px]">
                {diagLoading && !diag ? (
                  <div className="flex items-center justify-center gap-2 py-5 text-[var(--text-muted)]">
                    <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" />
                    {isEn
                      ? "Collecting live system diagnostics..."
                      : "Đang thu thập thông số chẩn đoán thực tế..."}
                  </div>
                ) : diag ? (
                  <>
                    <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                      <div className="space-y-1.5 rounded-[11px] bg-[var(--bg-elevated)]/70 p-3">
                        <div className="flex items-center justify-between">
                          <span className="font-semibold text-[var(--text-primary)]">
                            {isEn ? "Desktop Rule Audit" : "Kiểm kê quy tắc Desktop"}
                          </span>
                          <span
                            className={cn(
                              "rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                              diag.inventory.rules_match_inventory
                                ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                                : "bg-[var(--warn-soft)] text-[var(--warn)]"
                            )}
                          >
                            {diag.inventory.rules_match_inventory
                              ? isEn
                                ? "100% Match"
                                : "Khớp 100%"
                              : isEn
                                ? "Partial"
                                : "Chưa nạp đủ"}
                          </span>
                        </div>
                        <div className="flex justify-between gap-2">
                          <span className="text-[var(--text-secondary)]">
                            {isEn ? "Loaded / Planned" : "Đã nạp / Kế hoạch"}
                          </span>
                          <span className="font-mono font-semibold text-[var(--text-primary)] tabular-nums">
                            {diag.inventory.rules_loaded_total.toLocaleString()} /{" "}
                            {diag.inventory.rules_planned_total.toLocaleString()}
                          </span>
                        </div>
                        <div className="flex justify-between gap-2">
                          <span className="text-[var(--text-secondary)]">
                            {isEn ? "Formula" : "Công thức"}
                          </span>
                          <span className="truncate font-mono text-[11px] text-[var(--text-secondary)]">
                            {diag.inventory.rules_formula}
                          </span>
                        </div>
                        <div className="flex justify-between gap-2">
                          <span className="text-[var(--text-secondary)]">
                            {isEn ? "WAL Journal" : "Nhật ký WAL"}
                          </span>
                          <span className="font-mono text-[var(--text-primary)]">
                            {diag.wal_exists
                              ? isEn
                                ? "Active"
                                : "Đang bảo vệ"
                              : isEn
                                ? "Clean"
                                : "Sạch"}
                          </span>
                        </div>
                      </div>

                      <div className="space-y-1.5 rounded-[11px] bg-[var(--bg-elevated)]/70 p-3">
                        <div className="font-semibold text-[var(--text-primary)]">
                          {isEn ? "Real Process Memory (RAM)" : "Bộ nhớ thực tế (RAM)"}
                        </div>
                        <div className="flex justify-between gap-2">
                          <span className="text-[var(--text-secondary)]">
                            Working Set / Private
                          </span>
                          <span className="font-mono font-semibold text-[var(--text-primary)] tabular-nums">
                            {diag.memory.working_set_mb.toFixed(1)} MB /{" "}
                            {diag.memory.private_mb.toFixed(1)} MB
                          </span>
                        </div>
                        {diag.footprint_breakdown && (
                          <div className="flex justify-between gap-2">
                            <span className="text-[var(--text-secondary)]">
                              Layer A / Layer B ΔWS
                            </span>
                            <span className="font-mono text-[var(--text-primary)] tabular-nums">
                              +{diag.footprint_breakdown.layer_a_ws_delta_mb.toFixed(1)}{" "}
                              MB / +
                              {diag.footprint_breakdown.layer_b_ws_delta_mb.toFixed(1)}{" "}
                              MB
                            </span>
                          </div>
                        )}
                        <div className="flex justify-between gap-2">
                          <span className="text-[var(--text-secondary)]">
                            Port 53 Probe
                          </span>
                          <span className="font-mono text-[11px] text-[var(--ok)]">
                            {diag.status.port_53_probe
                              ? `${diag.status.port_53_probe.verdict} (${diag.status.port_53_probe.elapsed_ms} ms)`
                              : "—"}
                          </span>
                        </div>
                      </div>
                    </div>

                    {diag.doh_bypass?.probes?.length > 0 && (
                      <div className="rounded-[11px] bg-[var(--bg-elevated)]/70 p-3">
                        <div className="mb-1.5 font-semibold text-[var(--text-primary)]">
                          {isEn
                            ? "Browser Secure DNS (DoH) Audit"
                            : "Kiểm tra Secure DNS (DoH) của trình duyệt"}
                        </div>
                        <div className="divide-y divide-[var(--border-subtle)]/70">
                          {diag.doh_bypass.probes.map((p) => (
                            <div
                              key={p.source}
                              className="flex items-center justify-between gap-2 py-1.5"
                            >
                              <span className="font-medium text-[var(--text-primary)]">
                                {p.source}
                              </span>
                              <div className="flex items-center gap-2">
                                <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                                  {p.detected_value}
                                </span>
                                <span
                                  className={cn(
                                    "rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                                    p.bypasses_layer_b
                                      ? "bg-[var(--warn-soft)] text-[var(--warn)]"
                                      : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)]"
                                  )}
                                >
                                  {p.bypasses_layer_b ? "DoH" : "OK"}
                                </span>
                              </div>
                            </div>
                          ))}
                        </div>
                      </div>
                    )}

                    <div className="flex flex-wrap items-center justify-end gap-2">
                      <button
                        type="button"
                        disabled={diagLoading}
                        onClick={() => void loadDiag()}
                        className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12px] font-medium"
                      >
                        <RefreshCw
                          className={cn(
                            "h-3.5 w-3.5",
                            diagLoading && "animate-spin"
                          )}
                        />
                        {isEn ? "Re-run Diagnostics" : "Đo lại chẩn đoán"}
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          void handleCopy(
                            "diag-json",
                            JSON.stringify(diag, null, 2)
                          )
                        }
                        className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12px] font-semibold text-[var(--text-primary)]"
                      >
                        {copiedKey === "diag-json" ? (
                          <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                        ) : (
                          <Copy className="h-3.5 w-3.5" />
                        )}
                        {isEn
                          ? "Copy Diagnostic JSON"
                          : "Sao chép JSON chẩn đoán"}
                      </button>
                    </div>
                  </>
                ) : (
                  <p className="py-3 text-center text-[var(--text-muted)]">
                    {isEn
                      ? "No diagnostic snapshot available yet."
                      : "Chưa có dữ liệu chẩn đoán."}
                  </p>
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </section>

      {/* =================================================================== */}
      {/* KHỐI 6: WHISPER-LIGHT MANDATORY TRANSPARENCY FOOTER (ALWAYS VISIBLE)*/}
      {/* =================================================================== */}
      <footer className="px-1 pt-0.5 text-[11.5px] leading-relaxed text-[var(--text-muted)]">
        <div className="grid grid-cols-1 gap-x-5 gap-y-1 sm:grid-cols-2">
          <div className="flex items-start gap-1.5">
            <SlidersHorizontal className="mt-1 h-3 w-3 shrink-0 opacity-65" />
            <span>
              {isEn
                ? "Does not cover server-side inserted ads (SABR)."
                : "Không phủ quảng cáo chèn phía server (SABR)."}
            </span>
          </div>
          <div className="flex items-start gap-1.5">
            <SlidersHorizontal className="mt-1 h-3 w-3 shrink-0 opacity-65" />
            <span>
              {isEn
                ? "Ads on e-commerce marketplaces (Shopee, Lazada, Tiki, Sendo...) are whitelisted by design."
                : "Quảng cáo trên các sàn thương mại điện tử (Shopee, Lazada, Tiki, Sendo...) được whitelist theo thiết kế."}
            </span>
          </div>
          <div className="flex items-start gap-1.5">
            <SlidersHorizontal className="mt-1 h-3 w-3 shrink-0 opacity-65" />
            <span>
              {isEn
                ? "Blocks ads in Chrome / Edge / Brave / Cốc Cốc and Windows apps using system proxy."
                : "Chặn quảng cáo trong Chrome / Edge / Brave / Cốc Cốc và các ứng dụng dùng system proxy của Windows."}
            </span>
          </div>
          <div className="flex items-start gap-1.5">
            <SlidersHorizontal className="mt-1 h-3 w-3 shrink-0 opacity-65" />
            <span>
              {isEn
                ? "Previously opened browser tabs need a reload (F5) to apply filtering immediately."
                : "Các tab trình duyệt đã mở trước đó cần tải lại (F5) để áp dụng ngay."}
            </span>
          </div>
        </div>
      </footer>
    </div>
  );
}
