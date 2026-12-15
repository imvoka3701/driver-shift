import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertOctagon,
  ArrowRightLeft,
  CopyCheck,
  Globe,
  History,
  Moon,
  Radar,
  Settings,
  ShieldCheck,
  Sparkles,
  Sun,
  Vault,
  X,
} from "lucide-react";
import { CrashRecoveryModal } from "./components/CrashRecoveryModal";
import { LockResolveModal } from "./components/LockResolveModal";
import { ProgressDrawer } from "./components/ProgressDrawer";
import { cn, formatBytes } from "./lib/format";
import { useLanguage, useT } from "./lib/i18n";
import { onNativeDragDrop, subscribeCoreEvents } from "./lib/tauri";
import { DedupPage } from "./pages/DedupPage";
import { HistoryPage } from "./pages/HistoryPage";
import { MovePage } from "./pages/MovePage";
import { PresetsPage } from "./pages/PresetsPage";
import { ScannerPage } from "./pages/ScannerPage";
import { SettingsPage } from "./pages/SettingsPage";
import { VaultPage } from "./pages/VaultPage";
import { useAppStore } from "./stores/useAppStore";
import type { ActiveTab } from "./types";

function BrandMark() {
  return (
    <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-blue-600 via-sky-500 to-cyan-400 shadow-md shadow-blue-600/25">
      <svg
        viewBox="0 0 24 24"
        fill="none"
        className="h-5 w-5 text-white"
        aria-hidden="true"
      >
        <path
          d="M4 10h11m0 0-3.5-3.5M15 10l-3.5 3.5"
          stroke="currentColor"
          strokeWidth="2.4"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <rect
          x="4"
          y="16.5"
          width="16"
          height="3"
          rx="1.5"
          fill="currentColor"
          opacity="0.92"
        />
      </svg>
    </div>
  );
}

export default function App() {
  const activeTab = useAppStore((s) => s.activeTab);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const bootstrap = useAppStore((s) => s.bootstrap);
  const draftCount = useAppStore((s) => s.draftQueue.length);
  const relocatedItems = useAppStore((s) => s.relocatedItems);
  const jobsCount = useAppStore((s) => s.jobs.length);
  const interruptedCount = useAppStore((s) => s.interruptedJobs.length);
  const setShowCrashModal = useAppStore((s) => s.setShowCrashModal);
  const toasts = useAppStore((s) => s.toasts);
  const dismissToast = useAppStore((s) => s.dismissToast);
  const saveSettings = useAppStore((s) => s.saveSettings);
  const drawerVisible = useAppStore((s) => s.drawerVisible);
  const presetsActionableCount = useAppStore((s) => {
    const sysDrive = s.drives.find((d) => d.isSystemDrive);
    const sysLetter = sysDrive ? `${sysDrive.letter.toUpperCase()}:` : "C:";
    const targetLetter = s.targetRoot.trim().charAt(0)
      ? `${s.targetRoot.trim().charAt(0).toUpperCase()}:`
      : "D:";
    return s.presets.filter(
      (p) =>
        !p.alreadyRelocated &&
        p.driveLetter.toUpperCase() === sysLetter &&
        p.driveLetter.toUpperCase() !== targetLetter
    ).length;
  });
  const dedupGroupsCount = useAppStore((s) => s.dedupReport?.groups.length ?? 0);
  const lang = useLanguage();
  const t = useT();

  const [isDragOver, setIsDragOver] = useState(false);

  const totalReclaimedBytes = relocatedItems.reduce(
    (sum, item) => sum + item.sizeBytes,
    0
  );

  // Apply Dark/Light theme class to <html>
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
      onCompleted: (e) => useAppStore.getState().handleTransferCompleted(e.job),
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
    }).then((fn) => {
      unlistenEvents = fn;
    });

    void onNativeDragDrop({
      onEnter: () => setIsDragOver(true),
      onLeave: () => setIsDragOver(false),
      onDrop: (paths) => {
        const st = useAppStore.getState();
        st.setActiveTab("move");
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

  const toggleQuickTheme = () => {
    const isDark = document.documentElement.classList.contains("dark");
    if (!bootstrap) return;
    void saveSettings(
      {
        ...bootstrap.settings,
        theme: isDark ? "light" : "dark",
      },
      { silent: true }
    );
  };

  const toggleQuickLanguage = () => {
    if (!bootstrap) return;
    void saveSettings(
      {
        ...bootstrap.settings,
        language: lang === "vi" ? "en" : "vi",
      },
      { silent: true }
    );
  };

  const navItems: {
    id: ActiveTab;
    label: string;
    icon: typeof ArrowRightLeft;
    badge?: number;
  }[] = [
    { id: "move", label: t.nav.move, icon: ArrowRightLeft, badge: draftCount },
    {
      id: "presets",
      label: t.nav.presets,
      icon: Sparkles,
      badge: presetsActionableCount,
    },
    { id: "scanner", label: t.nav.scanner, icon: Radar },
    {
      id: "dedup",
      label: t.nav.dedup,
      icon: CopyCheck,
      badge: dedupGroupsCount,
    },
    {
      id: "vault",
      label: t.nav.vault,
      icon: Vault,
      badge: relocatedItems.length,
    },
    { id: "history", label: t.nav.history, icon: History, badge: jobsCount },
    { id: "settings", label: t.nav.settings, icon: Settings },
  ];

  return (
    <div className="flex h-screen w-screen overflow-hidden">
      {/* Left Windows 11 Fluent 2 Navigation Sidebar */}
      <aside className="flex w-[232px] shrink-0 flex-col border-r border-slate-200/80 bg-[var(--bg-sidebar)] px-3.5 py-4 backdrop-blur-xl dark:border-slate-800/80">
        {/* Brand Header */}
        <div className="flex items-center gap-3 px-1.5 pb-5">
          <BrandMark />
          <div className="min-w-0">
            <h1 className="text-[15px] font-bold leading-tight tracking-tight text-slate-900 dark:text-white">
              DriveShift
            </h1>
            <p className="text-[10px] font-semibold uppercase tracking-wider text-blue-600 dark:text-blue-400">
              Zero-Data-Loss
            </p>
          </div>
        </div>

        {/* Crash recovery alert pill if interrupted jobs exist */}
        {interruptedCount > 0 && (
          <button
            type="button"
            onClick={() => setShowCrashModal(true)}
            className="mb-3 flex items-center gap-2 rounded-xl border border-amber-300/80 bg-amber-500/12 px-3 py-2 text-xs font-semibold text-amber-800 hover:bg-amber-500/20 dark:border-amber-700/70 dark:text-amber-300 transition"
          >
            <AlertOctagon className="h-4 w-4 shrink-0" />
            <span>
              {interruptedCount} {t.sidebar.interruptedJobs}
            </span>
          </button>
        )}

        {/* Primary Navigation Links */}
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
                  "relative flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-2.5 text-[13px] font-semibold transition-colors",
                  active
                    ? "text-blue-700 dark:text-blue-300"
                    : "text-slate-600 hover:bg-slate-200/55 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800/60 dark:hover:text-slate-100"
                )}
              >
                {active && (
                  <motion.span
                    layoutId="activeNavSurface"
                    transition={{ type: "spring", stiffness: 420, damping: 32 }}
                    className="absolute inset-0 rounded-xl bg-blue-500/10 dark:bg-blue-400/12"
                  />
                )}
                {active && (
                  <motion.span
                    layoutId="activeNavBar"
                    transition={{ type: "spring", stiffness: 420, damping: 32 }}
                    className="absolute left-0 top-2 bottom-2 w-[3px] rounded-full bg-blue-600 dark:bg-blue-400"
                  />
                )}

                <span className="relative flex items-center gap-2.5">
                  <Icon className="h-4 w-4" />
                  <span>{tab.label}</span>
                </span>

                {typeof tab.badge === "number" && tab.badge > 0 && (
                  <span
                    className={cn(
                      "relative rounded-full px-2 py-0.5 text-[10px] font-bold tabular-nums",
                      active
                        ? "bg-blue-600 text-white dark:bg-blue-500"
                        : "bg-slate-200/90 text-slate-600 dark:bg-slate-800 dark:text-slate-300"
                    )}
                  >
                    {tab.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        {/* Anchored Bottom Reclaimed Summary & Theme Switch */}
        <div className="mt-4 space-y-2.5 pt-3 border-t border-slate-200/75 dark:border-slate-800/80">
          <button
            type="button"
            onClick={() => setActiveTab("vault")}
            className="surface-card w-full rounded-xl p-3 text-left transition hover:border-emerald-400/60"
          >
            <div className="flex items-center justify-between text-[10px] font-semibold uppercase tracking-wider text-slate-400">
              <span>{t.sidebar.reclaimed}</span>
              <ShieldCheck className="h-3.5 w-3.5 text-emerald-500" />
            </div>
            <p className="mt-1 text-lg font-bold tabular-nums text-emerald-600 dark:text-emerald-400">
              {formatBytes(totalReclaimedBytes)}
            </p>
            <p className="text-[10px] text-slate-500 dark:text-slate-400">
              {relocatedItems.length} {t.sidebar.protectedLinks}
            </p>
          </button>

          <div className="flex items-center justify-between px-1">
            <span className="text-[11px] font-medium text-slate-400">
              v{bootstrap?.appVersion ?? "2.0.0"}
            </span>
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={toggleQuickLanguage}
                className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-bold text-slate-600 hover:bg-slate-200/70 dark:text-slate-300 dark:hover:bg-slate-800 transition"
                title="Switch Language (VI / EN)"
              >
                <Globe className="h-3 w-3 text-blue-500" />
                <span>{lang.toUpperCase()}</span>
              </button>
              <button
                type="button"
                onClick={toggleQuickTheme}
                className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-semibold text-slate-600 hover:bg-slate-200/70 dark:text-slate-300 dark:hover:bg-slate-800 transition"
                title={lang === "en" ? "Toggle Light / Dark theme" : "Chuyển nhanh Sáng / Tối"}
              >
                <Sun className="h-3.5 w-3.5 hidden dark:block text-amber-400" />
                <Moon className="h-3.5 w-3.5 block dark:hidden text-indigo-600" />
              </button>
            </div>
          </div>
        </div>
      </aside>

      {/* Main Scrollable Content Viewport */}
      <main className="ambient-canvas relative flex-1 overflow-y-auto">
        <div
          className={cn(
            "mx-auto max-w-5xl px-6 py-6",
            drawerVisible && "pb-48"
          )}
        >
          <AnimatePresence mode="wait">
            <motion.div
              key={activeTab}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.14 }}
            >
              {activeTab === "move" && <MovePage isDragOver={isDragOver} />}
              {activeTab === "presets" && <PresetsPage />}
              {activeTab === "scanner" && <ScannerPage />}
              {activeTab === "dedup" && <DedupPage />}
              {activeTab === "vault" && <VaultPage />}
              {activeTab === "history" && <HistoryPage />}
              {activeTab === "settings" && <SettingsPage />}
            </motion.div>
          </AnimatePresence>
        </div>
      </main>

      {/* Elevated Toast Notifications */}
      <div className="pointer-events-none fixed right-5 top-5 z-50 flex w-84 flex-col gap-2">
        <AnimatePresence>
          {toasts.map((t) => (
            <motion.div
              key={t.id}
              initial={{ opacity: 0, x: 24, scale: 0.96 }}
              animate={{ opacity: 1, x: 0, scale: 1 }}
              exit={{ opacity: 0, x: 24, scale: 0.96 }}
              transition={{ duration: 0.16 }}
              className={cn(
                "pointer-events-auto flex items-start justify-between gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs font-semibold shadow-xl backdrop-blur-xl",
                t.tone === "success" &&
                  "border-emerald-300/90 bg-emerald-50/95 text-emerald-900 dark:border-emerald-800 dark:bg-emerald-950/95 dark:text-emerald-200",
                t.tone === "error" &&
                  "border-rose-300/90 bg-rose-50/95 text-rose-900 dark:border-rose-800 dark:bg-rose-950/95 dark:text-rose-200",
                t.tone === "warning" &&
                  "border-amber-300/90 bg-amber-50/95 text-amber-900 dark:border-amber-800 dark:bg-amber-950/95 dark:text-amber-200",
                t.tone === "info" &&
                  "border-blue-300/90 bg-blue-50/95 text-blue-900 dark:border-blue-800 dark:bg-blue-950/95 dark:text-blue-200"
              )}
            >
              <span className="leading-relaxed">{t.text}</span>
              <button
                type="button"
                onClick={() => dismissToast(t.id)}
                className="shrink-0 opacity-60 hover:opacity-100"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </motion.div>
          ))}
        </AnimatePresence>
      </div>

      {/* Overlays & Modals */}
      <ProgressDrawer />
      <LockResolveModal />
      <CrashRecoveryModal />
    </div>
  );
}
