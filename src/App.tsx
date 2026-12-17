import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertCircle,
  Archive,
  HardDrive,
  LayoutGrid,
  Settings,
  X,
} from "lucide-react";
import { CommandPalette } from "./components/CommandPalette";
import { CrashRecoveryModal } from "./components/CrashRecoveryModal";
import { LockResolveModal } from "./components/LockResolveModal";
import { ProgressDrawer } from "./components/ProgressDrawer";
import { TitleBar } from "./components/TitleBar";
import { IosAppIcon } from "./components/ios/IosPrimitives";
import { cn, formatBytes } from "./lib/format";
import { useLanguage } from "./lib/i18n";
import { onNativeDragDrop, subscribeCoreEvents } from "./lib/tauri";
import { AutopilotPage } from "./pages/AutopilotPage";
import { CockpitPage } from "./pages/CockpitPage";
import { GuardianPage } from "./pages/GuardianPage";
import { VaultPage } from "./pages/VaultPage";
import { useAppStore } from "./stores/useAppStore";
import type { ActiveTab } from "./types";

export default function App() {
  const activeTab = useAppStore((s) => s.activeTab);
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
  const lang = useLanguage();
  const isEn = lang === "en";

  const [isDragOver, setIsDragOver] = useState(false);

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
      const dark =
        themePref === "dark" || (themePref === "system" && mq.matches);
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

  const navItems: {
    id: ActiveTab;
    label: string;
    color: "orange" | "indigo" | "teal" | "gray";
    icon: typeof HardDrive;
    badge?: number;
  }[] = [
    {
      id: "autopilot",
      label: isEn ? "Storage" : "Bộ nhớ",
      color: "orange",
      icon: HardDrive,
    },
    {
      id: "cockpit",
      label: isEn ? "Tools" : "Công cụ",
      color: "indigo",
      icon: LayoutGrid,
      badge: draftCount,
    },
    {
      id: "vault",
      label: isEn ? "Moved" : "Đã chuyển",
      color: "teal",
      icon: Archive,
      badge: volumeRelinks > 0 ? volumeRelinks : undefined,
    },
    {
      id: "guardian",
      label: isEn ? "Settings" : "Cài đặt",
      color: "gray",
      icon: Settings,
      badge: guardianAlerts,
    },
  ];

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)]">
      {/* Clean Frameless Spotlight TitleBar */}
      <TitleBar />

      {/* Main Apple System Split Layout */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        {/* Calm Translucent Sidebar — 4 Everyday Destinations */}
        <aside className="hairline-r flex w-[212px] shrink-0 flex-col bg-[var(--bg-sidebar)] px-3 py-4 backdrop-blur-xl">
          {interruptedCount > 0 && (
            <button
              type="button"
              onClick={() => setShowCrashModal(true)}
              className="mb-3 flex items-center gap-2 rounded-xl bg-[var(--warn-soft)] px-3 py-2.5 text-[12.5px] font-semibold text-[var(--warn)] hover:opacity-90 transition"
            >
              <AlertCircle className="h-4 w-4 shrink-0" />
              <span>
                {interruptedCount}{" "}
                {isEn ? "interrupted" : "phiên cần khôi phục"}
              </span>
            </button>
          )}

          <nav className="flex-1 space-y-1">
            {navItems.map((tab) => {
              const Icon = tab.icon;
              const active = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveTab(tab.id)}
                  className={cn(
                    "flex w-full items-center justify-between gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors duration-150",
                    active
                      ? "bg-[var(--accent)] text-white shadow-[0_4px_12px_rgba(234,78,23,0.28)]"
                      : "text-[var(--text-primary)] hover:bg-[var(--fill-tertiary)]"
                  )}
                >
                  <span className="flex min-w-0 items-center gap-3">
                    {active ? (
                      <span className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-[9px] bg-white/20 text-white">
                        <Icon className="h-4 w-4" />
                      </span>
                    ) : (
                      <IosAppIcon color={tab.color}>
                        <Icon className="h-4 w-4" />
                      </IosAppIcon>
                    )}
                    <span className="truncate text-[14px] font-medium">
                      {tab.label}
                    </span>
                  </span>

                  {typeof tab.badge === "number" && tab.badge > 0 && (
                    <span
                      className={cn(
                        "shrink-0 rounded-full px-2 py-0.5 text-[11px] font-semibold tabular-nums",
                        active
                          ? "bg-white/25 text-white"
                          : "bg-[var(--danger)] text-white"
                      )}
                    >
                      {tab.badge}
                    </span>
                  )}
                </button>
              );
            })}
          </nav>

          {/* Subtle Calm Summary Footer */}
          {totalReclaimedBytes > 0 && (
            <button
              type="button"
              onClick={() => setActiveTab("vault")}
              className="surface-card mt-4 w-full rounded-2xl p-3.5 text-left transition hover:opacity-90"
            >
              <p className="text-[11.5px] font-medium text-[var(--text-muted)]">
                {isEn ? "Space Saved" : "Đã giải phóng"}
              </p>
              <p className="mt-0.5 text-[18px] font-bold tracking-tight tabular-nums text-[var(--accent)]">
                {formatBytes(totalReclaimedBytes)}
              </p>
              <p className="text-[11.5px] text-[var(--text-secondary)]">
                {relocatedItems.length}{" "}
                {isEn ? "folders protected" : "thư mục an toàn"}
              </p>
            </button>
          )}
        </aside>

        {/* Calm Single-Column Centered Viewport */}
        <main className="ambient-canvas relative flex-1 overflow-y-auto">
          <div
            className={cn(
              "mx-auto max-w-[780px] px-7 py-7",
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
    </div>
  );
}
