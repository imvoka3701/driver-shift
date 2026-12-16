import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Globe,
  Maximize2,
  Minimize2,
  Minus,
  Moon,
  Search,
  Sun,
  X,
} from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";
import { BrandMark } from "./BrandMark";

export function TitleBar() {
  const bootstrap = useAppStore((s) => s.bootstrap);
  const saveSettings = useAppStore((s) => s.saveSettings);
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const lang = useLanguage();
  const isEn = lang === "en";

  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const win = getCurrentWindow();
    let mounted = true;
    void win.isMaximized().then((m) => {
      if (mounted) setMaximized(m);
    });
    const unlistenPromise = win.onResized(async () => {
      const m = await win.isMaximized();
      if (mounted) setMaximized(m);
    });
    return () => {
      mounted = false;
      void unlistenPromise.then((fn) => fn());
    };
  }, []);

  const toggleTheme = () => {
    if (!bootstrap) return;
    const isDark = document.documentElement.classList.contains("dark");
    void saveSettings(
      {
        ...bootstrap.settings,
        theme: isDark ? "light" : "dark",
      },
      { silent: true }
    );
  };

  const toggleLang = () => {
    if (!bootstrap) return;
    void saveSettings(
      {
        ...bootstrap.settings,
        language: lang === "vi" ? "en" : "vi",
      },
      { silent: true }
    );
  };

  const handleMinimize = () => {
    void getCurrentWindow().minimize();
  };

  const handleToggleMaximize = async () => {
    const win = getCurrentWindow();
    await win.toggleMaximize();
    setMaximized(await win.isMaximized());
  };

  const handleClose = () => {
    void getCurrentWindow().close();
  };

  return (
    <header
      data-tauri-drag-region
      className="hairline-b flex h-[42px] shrink-0 items-center justify-between bg-[var(--bg-chrome)] pl-3 select-none"
    >
      {/* Left: Machined Brand Identity */}
      <div
        data-tauri-drag-region
        className="flex items-center gap-2.5 pr-4"
      >
        <BrandMark size={22} />
        <span
          data-tauri-drag-region
          className="text-[12.5px] font-bold tracking-[0.06em] uppercase text-[var(--text-primary)]"
        >
          DriveShift
        </span>
        <span
          data-tauri-drag-region
          className="rounded border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--text-secondary)]"
        >
          v{bootstrap?.appVersion ?? "3.0.0"}
        </span>
      </div>

      {/* Center: Zero-LLM Ctrl+K Command Omnibar Trigger */}
      <div className="flex flex-1 justify-center px-3">
        <button
          type="button"
          onClick={() => setCommandPaletteOpen(true)}
          className="group flex h-[28px] w-full max-w-[440px] items-center justify-between gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-left transition hover:border-[var(--border-strong)]"
        >
          <span className="flex min-w-0 items-center gap-2 text-[11.5px] text-[var(--text-muted)] group-hover:text-[var(--text-secondary)]">
            <Search className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
            <span className="truncate">
              {isEn
                ? 'Type command: "free 30gb on C:", "clean cache", "reinstall"...'
                : 'Gõ lệnh nhanh: "trống 30gb ổ C", "dọn cache", "cài lại win"...'}
            </span>
          </span>
          <kbd className="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--text-secondary)]">
            Ctrl K
          </kbd>
        </button>
      </div>

      {/* Right: Quick Switches & Native Frameless Window Controls */}
      <div className="flex h-full items-center">
        <button
          type="button"
          onClick={toggleLang}
          className="mr-1 inline-flex h-[26px] items-center gap-1 rounded px-2 font-mono text-[10.5px] font-bold text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition"
          title="Switch Language (VI / EN)"
        >
          <Globe className="h-3 w-3 text-[var(--accent)]" />
          <span>{lang.toUpperCase()}</span>
        </button>

        <button
          type="button"
          onClick={toggleTheme}
          className="mr-2 inline-flex h-[26px] w-[26px] items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition"
          title={isEn ? "Toggle Theme" : "Chuyển Sáng / Tối"}
        >
          <Sun className="hidden h-3.5 w-3.5 dark:block text-[var(--accent)]" />
          <Moon className="block h-3.5 w-3.5 dark:hidden" />
        </button>

        <div className="flex h-full items-center border-l border-[var(--border-subtle)]">
          <button
            type="button"
            onClick={handleMinimize}
            className="flex h-full w-[42px] items-center justify-center text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition"
            aria-label="Minimize"
          >
            <Minus className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={handleToggleMaximize}
            className="flex h-full w-[42px] items-center justify-center text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition"
            aria-label={maximized ? "Restore" : "Maximize"}
          >
            {maximized ? (
              <Minimize2 className="h-3.5 w-3.5" />
            ) : (
              <Maximize2 className="h-3.5 w-3.5" />
            )}
          </button>
          <button
            type="button"
            onClick={handleClose}
            className="flex h-full w-[44px] items-center justify-center text-[var(--text-secondary)] hover:bg-[#dc2626] hover:text-white transition"
            aria-label="Close"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>
    </header>
  );
}
