import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Maximize2, Minimize2, Minus, Search, X } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { isTauriRuntime } from "../lib/previewFallback";
import { useAppStore } from "../stores/useAppStore";
import { BrandMark } from "./BrandMark";

export function TitleBar() {
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const lang = useLanguage();
  const isEn = lang === "en";
  const inTauri = isTauriRuntime();

  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!inTauri) return;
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
  }, [inTauri]);

  const handleMinimize = () => {
    if (inTauri) void getCurrentWindow().minimize();
  };

  const handleToggleMaximize = async () => {
    if (!inTauri) return;
    const win = getCurrentWindow();
    await win.toggleMaximize();
    setMaximized(await win.isMaximized());
  };

  const handleClose = () => {
    if (inTauri) void getCurrentWindow().close();
  };

  return (
    <header
      data-tauri-drag-region
      className="hairline-b flex h-[48px] shrink-0 items-center justify-between bg-[var(--bg-chrome)] pl-4 backdrop-blur-xl select-none"
    >
      {/* Left: Calm Brand Mark */}
      <div
        data-tauri-drag-region
        className="flex w-[196px] shrink-0 items-center gap-2.5"
      >
        <BrandMark size={22} />
        <span
          data-tauri-drag-region
          className="text-[14.5px] font-semibold tracking-tight text-[var(--text-primary)]"
        >
          DriveShift
        </span>
        <span
          data-tauri-drag-region
          className="text-[11.5px] font-medium text-[var(--text-muted)]"
        >
          v5.0
        </span>
      </div>

      {/* Center: Clean Spotlight-style Search Pill */}
      <div className="flex flex-1 justify-center px-4">
        <button
          type="button"
          onClick={() => setCommandPaletteOpen(true)}
          className="group flex h-[32px] w-full max-w-[380px] items-center justify-between gap-2 rounded-full bg-[var(--fill-tertiary)] px-3.5 text-left transition hover:bg-[var(--fill-secondary)]"
        >
          <span className="flex min-w-0 items-center gap-2 text-[12.5px] text-[var(--text-muted)] group-hover:text-[var(--text-secondary)]">
            <Search className="h-3.5 w-3.5 shrink-0" />
            <span className="truncate">
              {isEn ? "Search or type a task..." : "Tìm kiếm hoặc nhập yêu cầu..."}
            </span>
          </span>
          <kbd className="shrink-0 rounded-md bg-[var(--bg-card)]/75 px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-muted)]">
            Ctrl K
          </kbd>
        </button>
      </div>

      {/* Right: Clean Native Window Controls only (zero extra toolbar buttons) */}
      <div className="flex h-full w-[196px] shrink-0 items-center justify-end">
        {inTauri && (
          <div className="flex h-full items-center">
            <button
              type="button"
              onClick={handleMinimize}
              className="flex h-full w-[44px] items-center justify-center text-[var(--text-secondary)] hover:bg-[var(--fill-tertiary)] hover:text-[var(--text-primary)] transition"
              aria-label="Minimize"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={handleToggleMaximize}
              className="flex h-full w-[44px] items-center justify-center text-[var(--text-secondary)] hover:bg-[var(--fill-tertiary)] hover:text-[var(--text-primary)] transition"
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
              className="flex h-full w-[46px] items-center justify-center text-[var(--text-secondary)] hover:bg-[#ff3b30] hover:text-white transition"
              aria-label="Close"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        )}
      </div>
    </header>
  );
}
