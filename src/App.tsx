import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertOctagon,
  Cpu,
  LayoutGrid,
  ShieldCheck,
  SlidersHorizontal,
  Vault,
  X,
} from "lucide-react";
import { CommandPalette } from "./components/CommandPalette";
import { CrashRecoveryModal } from "./components/CrashRecoveryModal";
import { LockResolveModal } from "./components/LockResolveModal";
import { ProgressDrawer } from "./components/ProgressDrawer";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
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

  // Apply Dark/Light theme class to <html> (default industrial dark)
  const themePref = bootstrap?.settings.theme ?? "dark";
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

  // Bootstrap + subscribe native Tauri v2 drag-drop & Rust engine + Tray Guardian events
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
    hint: string;
    icon: typeof Cpu;
    badge?: number;
  }[] = [
    {
      id: "autopilot",
      label: "Autopilot",
      hint: isEn ? "Goal Solver" : "Giải phóng mục tiêu",
      icon: Cpu,
    },
    {
      id: "cockpit",
      label: isEn ? "Cockpit" : "Công cụ ổ đĩa",
      hint: isEn ? "Move · Presets · Dedup" : "Chuyển · Gợi ý · Trùng",
      icon: LayoutGrid,
      badge: draftCount,
    },
    {
      id: "vault",
      label: isEn ? "Link Vault" : "Kho liên kết",
      hint: isEn ? "Watchdog · Survival" : "Watchdog · Cứu hộ",
      icon: Vault,
      badge: volumeRelinks > 0 ? volumeRelinks : relocatedItems.length,
    },
    {
      id: "guardian",
      label: isEn ? "Guardian" : "Luật & Cài đặt",
      hint: isEn ? "Rules · Tray · HKCU" : "Luật · Tray · Hệ thống",
      icon: SlidersHorizontal,
      badge: guardianAlerts,
    },
  ];

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)]">
      {/* Custom Industrial Frameless TitleBar with Ctrl+K Omnibar */}
      <TitleBar />

      {/* Center Workspace Row */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        {/* Slim Industrial Rail Sidebar (4 Focused Workspaces) */}
        <aside className="hairline-r flex w-[208px] shrink-0 flex-col bg-[var(--bg-sidebar)] p-3">
          {interruptedCount > 0 && (
            <button
              type="button"
              onClick={() => setShowCrashModal(true)}
              className="mb-3 flex items-center gap-2 rounded-lg border border-[var(--warn)]/50 bg-[var(--warn-soft)] px-2.5 py-2 text-[11.5px] font-semibold text-[var(--warn)] hover:opacity-90 transition"
            >
              <AlertOctagon className="h-3.5 w-3.5 shrink-0" />
              <span>
                {interruptedCount}{" "}
                {isEn ? "interrupted job(s)" : "tác vụ dở dang"}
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
                    "relative flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors",
                    active
                      ? "bg-[var(--bg-card)] text-[var(--text-primary)] border border-[var(--border-strong)]"
                      : "border border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {active && (
                    <span className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r bg-[var(--accent)]" />
                  )}

                  <span className="flex min-w-0 items-center gap-2.5">
                    <Icon
                      className={cn(
                        "h-4 w-4 shrink-0",
                        active ? "text-[var(--accent)]" : "text-[var(--text-muted)]"
                      )}
                    />
                    <span className="min-w-0">
                      <span className="block truncate text-[12.5px] font-semibold leading-tight">
                        {tab.label}
                      </span>
                      <span className="block truncate text-[10px] text-[var(--text-muted)]">
                        {tab.hint}
                      </span>
                    </span>
                  </span>

                  {typeof tab.badge === "number" && tab.badge > 0 && (
                    <span
                      className={cn(
                        "shrink-0 rounded px-1.5 py-0.5 font-mono text-[10px] font-bold tabular-nums",
                        active
                          ? "bg-[var(--accent)] text-white"
                          : "bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                      )}
                    >
                      {tab.badge}
                    </span>
                  )}
                </button>
              );
            })}
          </nav>

          {/* Compact Reclaimed Telemetry Footer */}
          <button
            type="button"
            onClick={() => setActiveTab("vault")}
            className="surface-card mt-3 w-full rounded-lg p-3 text-left hover:border-[var(--ok)]/50 transition"
          >
            <div className="flex items-center justify-between font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              <span>{isEn ? "Protected Freed" : "Đã giải phóng"}</span>
              <ShieldCheck className="h-3.5 w-3.5 text-[var(--ok)]" />
            </div>
            <p className="mt-1 font-mono text-[16px] font-bold tabular-nums text-[var(--ok)]">
              {formatBytes(totalReclaimedBytes)}
            </p>
            <p className="font-mono text-[10px] text-[var(--text-muted)]">
              {relocatedItems.length}{" "}
              {isEn ? "active vault links" : "liên kết đang bảo vệ"}
            </p>
          </button>
        </aside>

        {/* Main Scrollable Viewport */}
        <main className="ambient-canvas relative flex-1 overflow-y-auto">
          <div
            className={cn(
              "mx-auto max-w-5xl px-6 py-5",
              drawerVisible && "pb-48"
            )}
          >
            <AnimatePresence mode="wait">
              <motion.div
                key={activeTab}
                initial={{ opacity: 0, y: 4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -3 }}
                transition={{ duration: 0.12 }}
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

      {/* Bottom Live Hardware Status Bar */}
      <StatusBar />

      {/* Elevated Toast Notifications */}
      <div className="pointer-events-none fixed right-4 top-14 z-50 flex w-84 flex-col gap-2">
        <AnimatePresence>
          {toasts.map((toast) => (
            <motion.div
              key={toast.id}
              initial={{ opacity: 0, x: 20 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: 20 }}
              transition={{ duration: 0.14 }}
              className={cn(
                "pointer-events-auto flex items-start justify-between gap-2.5 rounded-lg border bg-[var(--bg-card)] px-3.5 py-2.5 text-[12px] font-semibold shadow-xl",
                toast.tone === "success" &&
                  "border-[var(--ok)]/50 text-[var(--ok)]",
                toast.tone === "error" &&
                  "border-[var(--danger)]/50 text-[var(--danger)]",
                toast.tone === "warning" &&
                  "border-[var(--warn)]/50 text-[var(--warn)]",
                toast.tone === "info" &&
                  "border-[var(--accent)]/50 text-[var(--text-primary)]"
              )}
            >
              <span className="leading-relaxed">{toast.text}</span>
              <button
                type="button"
                onClick={() => dismissToast(toast.id)}
                className="shrink-0 opacity-60 hover:opacity-100"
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
