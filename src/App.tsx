import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import {
  AlertCircle,
  Archive,
  HardDrive,
  LayoutGrid,
  Settings,
  ShieldCheck,
  X,
} from "lucide-react";
import { AntiAdsRecoveryModal } from "./components/AntiAdsRecoveryModal";
import { CommandPalette } from "./components/CommandPalette";
import { CrashRecoveryModal } from "./components/CrashRecoveryModal";
import { LockResolveModal } from "./components/LockResolveModal";
import { ProgressDrawer } from "./components/ProgressDrawer";
import { TitleBar } from "./components/TitleBar";
import { cn } from "./lib/format";
import { useLanguage } from "./lib/i18n";
import { AnimatedBytesText, SPRING_SNAPPY } from "./lib/motionPresets";
import { onNativeDragDrop, subscribeCoreEvents } from "./lib/tauri";
import { AntiAdsPage } from "./pages/AntiAdsPage";
import { AutopilotPage } from "./pages/AutopilotPage";
import { CockpitPage } from "./pages/CockpitPage";
import { GuardianPage } from "./pages/GuardianPage";
import { VaultPage } from "./pages/VaultPage";
import { useAntiAdsStore } from "./stores/useAntiAdsStore";
import { useAppStore } from "./stores/useAppStore";
import type { ActiveTab } from "./types";

export default function App() {
  const activeTab = useAppStore((s) => s.activeTab);
  const cockpitSubTab = useAppStore((s) => s.cockpitSubTab);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const bootstrap = useAppStore((s) => s.bootstrap);
  const draftCount = useAppStore((s) => s.draftQueue.length);
  const relocatedItems = useAppStore((s) => s.relocatedItems);
  const interruptedCount = useAppStore((s) => s.interruptedJobs.length);
  const guardianAlerts = useAppStore(
    (s) => s.guardianReport?.alerts.length ?? 0
  );
  const volumeRelinks = useAppStore((s) => s.volumeRelinkCandidates.length);
  const setShowCrashModal = useAppStore((s) => s.setShowCrashModal);
  const toasts = useAppStore((s) => s.toasts);
  const dismissToast = useAppStore((s) => s.dismissToast);
  const drawerVisible = useAppStore((s) => s.drawerVisible);
  const antiadsStatus = useAntiAdsStore((s) => s.status);
  const lang = useLanguage();
  const isEn = lang === "en";
  const reducedMotion = useReducedMotion();

  const [isDragOver, setIsDragOver] = useState(false);
  const mainScrollRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    mainScrollRef.current?.scrollTo({ top: 0, behavior: "instant" });
  }, [activeTab, cockpitSubTab]);

  const totalReclaimedBytes = relocatedItems.reduce(
    (sum, item) => sum + item.sizeBytes,
    0
  );

  // Follow user's Windows Light/Dark preference cleanly by default (Apple System style)
  const themePref = bootstrap?.settings.theme ?? "system";
  useEffect(() => {
    const root = document.documentElement;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const forcePreviewDark =
        typeof window !== "undefined" &&
        !("__TAURI_INTERNALS__" in window) &&
        new URLSearchParams(window.location.search).get("theme") === "dark";
      const dark =
        forcePreviewDark ||
        themePref === "dark" ||
        (themePref === "system" && mq.matches);
      root.classList.toggle("dark", dark);
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [themePref]);

  // Bootstrap + subscribe native Tauri v2 drag-drop & Rust engine events
  useEffect(() => {
    const store = useAppStore.getState();
    void store.bootstrapApp();
    // L13: strictly read-only status/inventory probe on startup — NEVER auto-enables Anti-Ads
    void useAntiAdsStore.getState().loadInitial();

    // Preview QA route helper (only active outside real Tauri runtime)
    if (typeof window !== "undefined" && !("__TAURI_INTERNALS__" in window)) {
      const params = new URLSearchParams(window.location.search);
      if (params.has("antiadsPreview")) {
        store.setActiveTab("antiads");
      } else if (params.get("tab") === "network_dns") {
        store.setActiveTab("cockpit");
        store.setCockpitSubTab("network_health");
      }
      if (params.get("theme") === "dark") {
        document.documentElement.classList.add("dark");
      }
    }

    let unlistenEvents: (() => void) | null = null;
    let unlistenDrag: (() => void) | null = null;

    void subscribeCoreEvents({
      onDropSizeUpdated: (e) =>
        useAppStore
          .getState()
          .handleDropSizeUpdated(e.sourcePath, e.sizeBytes, e.fileCount),
      onDropLocksUpdated: (e) =>
        useAppStore
          .getState()
          .handleDropLocksUpdated(e.sourcePath, e.lockingProcesses),
      onStageChanged: (e) =>
        useAppStore
          .getState()
          .handleStageChanged(e.jobId, e.toStage, e.message),
      onProgress: (p) => useAppStore.getState().handleProgress(p),
      onBlocked: (e) =>
        useAppStore
          .getState()
          .handleTransferBlocked(
            e.jobId,
            e.sourcePath,
            e.reason,
            e.lockingProcesses
          ),
      onCompleted: (e) =>
        useAppStore.getState().handleTransferCompleted(e.job),
      onFailed: (e) =>
        useAppStore.getState().handleTransferFailed(e.jobId, e.message),
      onQueueFinished: () => useAppStore.getState().handleQueueFinished(),
      onScannerCompleted: (e) =>
        useAppStore
          .getState()
          .handleScannerCompleted(e.scanId, e.scanRoot, e.candidates),
      onScannerCancelled: (id) =>
        useAppStore.getState().handleScannerCancelled(id),
      onScannerError: (e) =>
        useAppStore.getState().handleScannerError(e.scanId, e.message),
      onShiftPathsForwarded: (paths) => {
        void useAppStore.getState().handleForwardedShiftPaths(paths);
      },
      onGuardianReport: (report) => {
        useAppStore.getState().handleGuardianReportEvent(report);
      },
      onTrayQuickPlan: (targetGb) => {
        const st = useAppStore.getState();
        st.setActiveTab("autopilot");
        void st.solveAutopilotPlan({ targetGb });
      },
      onTrayOpenGuardian: () => {
        const st = useAppStore.getState();
        st.setActiveTab("guardian");
        void st.evaluateGuardianNow(false);
      },
      onTrayOpenAntiAds: () => {
        useAppStore.getState().setActiveTab("antiads");
        void useAntiAdsStore.getState().refreshStatusAndInventory();
      },
      onAntiAdsStatus: (status) => {
        useAntiAdsStore.getState().applyStatusEvent(status);
      },
      onAntiAdsRecovered: (recovery) => {
        useAntiAdsStore.getState().applyRecoveredEvent(recovery);
      },
      onAutopilotProgress: (progress) => {
        useAppStore.getState().handleAutopilotProgress(progress);
      },
      onAutopilotLocked: (e) => {
        useAppStore
          .getState()
          .handleAutopilotLocked(e.sourcePath, e.lockingProcesses);
      },
    }).then((fn) => {
      unlistenEvents = fn;
    });

    void onNativeDragDrop({
      onEnter: () => setIsDragOver(true),
      onLeave: () => setIsDragOver(false),
      onDrop: (paths) => {
        const st = useAppStore.getState();
        st.setActiveTab("cockpit");
        st.setCockpitSubTab("manual");
        void st.addDroppedPaths(paths);
      },
    }).then((fn) => {
      unlistenDrag = fn;
    });

    return () => {
      unlistenEvents?.();
      unlistenDrag?.();
    };
  }, []);

  const antiadsDotTone: "ok" | "warn" | "danger" | undefined = (() => {
    const m = antiadsStatus?.master;
    if (!m || m === "OFF" || m === "NOT_INSTALLED") return undefined;
    if (m === "ERROR") return "danger";
    if (
      m === "DEGRADED" ||
      m === "BLOCKED_UAC" ||
      m === "OVERRIDDEN" ||
      antiadsStatus?.warp_detected
    ) {
      return "warn";
    }
    if (m === "ON") {
      return antiadsStatus?.layer_c === "ON" && antiadsStatus?.layer_d === "ON"
        ? "ok"
        : "warn";
    }
    return undefined;
  })();

  const primaryNavItems: {
    id: ActiveTab;
    label: string;
    icon: typeof HardDrive;
    badge?: number;
    statusDot?: "ok" | "warn" | "danger";
  }[] = [
    {
      id: "autopilot",
      label: isEn ? "Storage" : "Bộ nhớ",
      icon: HardDrive,
    },
    {
      id: "cockpit",
      label: isEn ? "Tools" : "Công cụ",
      icon: LayoutGrid,
      badge: draftCount,
    },
    {
      id: "antiads",
      label: isEn ? "Anti-Ads" : "Chặn QC",
      icon: ShieldCheck,
      statusDot: antiadsDotTone,
    },
    {
      id: "vault",
      label: isEn ? "Moved" : "Đã chuyển",
      icon: Archive,
      badge: volumeRelinks > 0 ? volumeRelinks : undefined,
    },
  ];

  const renderRailButton = (tab: {
    id: ActiveTab;
    label: string;
    icon: typeof HardDrive;
    badge?: number;
    statusDot?: "ok" | "warn" | "danger";
  }) => {
    const Icon = tab.icon;
    const active = activeTab === tab.id;
    return (
      <button
        key={tab.id}
        type="button"
        title={tab.label}
        aria-label={tab.label}
        onClick={() => setActiveTab(tab.id)}
        className={cn(
          "group relative flex w-full flex-col items-center justify-center gap-1 rounded-[9px] px-1 py-2.5 text-center transition-colors duration-150 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50",
          active
            ? "text-[var(--text-primary)]"
            : "text-[var(--text-secondary)] hover:bg-[var(--fill-tertiary)] hover:text-[var(--text-primary)]"
        )}
      >
        {active && (
          <motion.span
            layoutId="rail-active-pill"
            transition={reducedMotion ? { duration: 0 } : SPRING_SNAPPY}
            className="pointer-events-none absolute inset-0 z-0 rounded-[9px] bg-[var(--accent-soft)]"
          >
            <span className="absolute left-0 top-1/2 h-4 w-[2.5px] -translate-y-1/2 rounded-r-full bg-[var(--accent)]" />
          </motion.span>
        )}
        <Icon
          className={cn(
            "relative z-10 h-[18px] w-[18px] shrink-0 transition-colors duration-150",
            active
              ? "text-[var(--accent)]"
              : "text-[var(--text-muted)] group-hover:text-[var(--text-primary)]"
          )}
        />
        <span
          className={cn(
            "relative z-10 w-full truncate text-[10.5px] leading-tight tracking-[-0.01em]",
            active
              ? "font-semibold text-[var(--text-primary)]"
              : "font-medium text-[var(--text-secondary)]"
          )}
        >
          {tab.label}
        </span>

        {typeof tab.badge === "number" && tab.badge > 0 && (
          <span
            className={cn(
              "absolute right-1.5 top-1.5 z-20 flex h-[15px] min-w-[15px] items-center justify-center rounded-full px-1 text-[9.5px] font-bold tabular-nums leading-none",
              active
                ? "bg-[var(--accent)] text-white"
                : "bg-[var(--danger)] text-white"
            )}
          >
            {tab.badge}
          </span>
        )}
        {tab.statusDot && !(typeof tab.badge === "number" && tab.badge > 0) && (
          <span
            aria-hidden
            className={cn(
              "absolute right-2.5 top-2 z-20 h-[7px] w-[7px] rounded-full ring-2 ring-[var(--bg-sidebar)]",
              tab.statusDot === "ok" && "bg-[var(--ok)]",
              tab.statusDot === "warn" && "bg-[var(--warn)]",
              tab.statusDot === "danger" && "bg-[var(--danger)]"
            )}
          />
        )}
      </button>
    );
  };

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)]">
      {/* Clean Frameless Spotlight TitleBar */}
      <TitleBar />

      {/* Main Workspace with Anchored Precision Icon Rail (76px, clean vertical divider) */}
      <div className="ambient-canvas flex min-h-0 flex-1 overflow-hidden">
        {/* Crisp Anchored Desktop Icon Rail — flush, unboxed, 1px hairline separator */}
        <aside className="hairline-r flex w-[82px] shrink-0 flex-col items-center bg-[var(--bg-sidebar)] px-1.5 py-3">
          {interruptedCount > 0 && (
            <button
              type="button"
              title={
                isEn
                  ? `${interruptedCount} interrupted session(s) need recovery`
                  : `${interruptedCount} phiên gián đoạn cần khôi phục`
              }
              onClick={() => setShowCrashModal(true)}
              className="relative mb-2 flex h-[38px] w-full items-center justify-center rounded-[9px] bg-[var(--warn-soft)] text-[var(--warn)] transition hover:opacity-90"
            >
              <AlertCircle className="h-[18px] w-[18px]" />
              <span className="absolute right-1.5 top-1 flex h-[15px] min-w-[15px] items-center justify-center rounded-full bg-[var(--warn)] px-1 text-[9.5px] font-bold text-white">
                {interruptedCount}
              </span>
            </button>
          )}

          {/* Top Primary Navigation */}
          <nav
            aria-label={isEn ? "Primary navigation" : "Điều hướng chính"}
            className="flex w-full flex-col gap-1"
          >
            {primaryNavItems.map(renderRailButton)}
          </nav>

          {/* Bottom Utility Anchor: Unboxed Saved Stat + Settings */}
          <div className="mt-auto flex w-full flex-col items-center gap-2.5 pt-3">
            {totalReclaimedBytes > 0 && (
              <button
                type="button"
                onClick={() => setActiveTab("vault")}
                title={
                  isEn
                    ? `${relocatedItems.length} protected folder(s) in Vault`
                    : `${relocatedItems.length} thư mục an toàn trong Kho`
                }
                className="flex w-full flex-col items-center justify-center rounded-[8px] px-1 py-1.5 text-center transition hover:bg-[var(--fill-tertiary)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50"
              >
                <span className="text-[11.5px] font-bold leading-tight tracking-tight text-[var(--text-primary)] tabular-nums">
                  <AnimatedBytesText bytes={totalReclaimedBytes} prefix="" />
                </span>
                <span className="mt-0.5 text-[9.5px] font-medium leading-none text-[var(--text-muted)]">
                  {isEn ? "Saved" : "Đã lưu"}
                </span>
              </button>
            )}

            <div className="h-[0.5px] w-8 bg-[var(--border-subtle)]" />

            {renderRailButton({
              id: "guardian",
              label: isEn ? "Settings" : "Cài đặt",
              icon: Settings,
              badge: guardianAlerts,
            })}
          </div>
        </aside>

        {/* Calm Single-Column Centered Viewport (Golden-Ratio CleanMyMac Frame: 960–1240px) */}
        <main ref={mainScrollRef} className="relative flex-1 overflow-y-auto">
          <div
            className={cn(
              "mx-auto max-w-[920px] px-7 py-6",
              drawerVisible && "pb-48"
            )}
          >
            <AnimatePresence mode="wait">
              <motion.div
                key={activeTab}
                initial={{ opacity: 0, y: 5 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -3 }}
                transition={{ duration: 0.14 }}
              >
                {activeTab === "autopilot" && <AutopilotPage />}
                {activeTab === "cockpit" && (
                  <CockpitPage isDragOver={isDragOver} />
                )}
                {activeTab === "antiads" && <AntiAdsPage />}
                {activeTab === "vault" && <VaultPage />}
                {activeTab === "guardian" && <GuardianPage />}
              </motion.div>
            </AnimatePresence>
          </div>
        </main>
      </div>

      {/* Calm Floating iOS Pill Toasts */}
      <div className="pointer-events-none fixed right-5 top-16 z-50 flex w-80 flex-col gap-2">
        <AnimatePresence>
          {toasts.map((toast) => (
            <motion.div
              key={toast.id}
              initial={{ opacity: 0, y: -8, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -8, scale: 0.96 }}
              transition={{ duration: 0.16 }}
              className={cn(
                "pointer-events-auto flex items-center justify-between gap-3 rounded-2xl bg-[var(--bg-card)]/95 px-4 py-3 text-[13px] font-medium shadow-[0_8px_28px_rgba(0,0,0,0.14)] backdrop-blur-xl",
                toast.tone === "success" && "text-[var(--ok)]",
                toast.tone === "error" && "text-[var(--danger)]",
                toast.tone === "warning" && "text-[var(--warn)]",
                toast.tone === "info" && "text-[var(--text-primary)]"
              )}
            >
              <span className="leading-snug">{toast.text}</span>
              <button
                type="button"
                onClick={() => dismissToast(toast.id)}
                className="shrink-0 rounded-full p-1 text-[var(--text-muted)] hover:bg-[var(--fill-tertiary)]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </motion.div>
          ))}
        </AnimatePresence>
      </div>

      {/* Overlays & Modals */}
      <CommandPalette />
      <ProgressDrawer />
      <LockResolveModal />
      <CrashRecoveryModal />
      <AntiAdsRecoveryModal />
    </div>
  );
}
