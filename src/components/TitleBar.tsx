import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Activity, Minus, Search, X } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { isTauriRuntime } from "../lib/previewFallback";
import { api } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import { BrandMark } from "./BrandMark";

export function TitleBar() {
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const lang = useLanguage();
  const isEn = lang === "en";
  const inTauri = isTauriRuntime();
  const [pillVisible, setPillVisible] = useState(false);

  useEffect(() => {
    if (!inTauri) return;
    let alive = true;
    void api
      .getFloatingPillVisible()
      .then((v) => {
        if (alive) setPillVisible(v);
      })
      .catch(() => {});
    const unlistenPromise = listen<boolean>("pill:visibility", (ev) => {
      if (alive) setPillVisible(Boolean(ev.payload));
    });
    return () => {
      alive = false;
      void unlistenPromise.then((u) => u());
    };
  }, [inTauri]);

  const handleTogglePill = async () => {
    const next = !pillVisible;
    const actual = await api.setFloatingPillVisible(next).catch(() => next);
    setPillVisible(actual);
  };

  const handleMinimize = () => {
    if (inTauri) void getCurrentWindow().minimize();
  };

  const handleClose = () => {
    if (inTauri) void getCurrentWindow().close();
  };

  return (
    <header
      data-tauri-drag-region
      onDoubleClick={(e) => e.preventDefault()}
      className="hairline-b flex h-[46px] shrink-0 items-center justify-between bg-[var(--bg-chrome)] pl-4 backdrop-blur-xl select-none"
    >
      {/* Left: Calm Brand Mark */}
      <div
        data-tauri-drag-region
        className="flex w-[160px] shrink-0 items-center gap-2.5"
      >
        <BrandMark size={21} />
        <span
          data-tauri-drag-region
          className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]"
        >
          DriveShift
        </span>
        <span
          data-tauri-drag-region
          className="text-[11px] font-medium text-[var(--text-muted)]"
        >
          v4.1.0
        </span>
      </div>

      {/* Center: Crisp Unbordered Desktop Search Trigger (rounded-lg, no ring) */}
      <div
        data-tauri-drag-region
        className="flex flex-1 justify-center pl-4 pr-4"
      >
        <button
          type="button"
          onClick={() => setCommandPaletteOpen(true)}
          className="group flex h-[30px] w-full max-w-[360px] items-center justify-between gap-2 rounded-[8px] bg-[var(--fill-tertiary)] px-3 text-left transition hover:bg-[var(--fill-secondary)]/75 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50"
        >
          <span className="flex min-w-0 items-center gap-2 text-[12px] text-[var(--text-muted)] group-hover:text-[var(--text-secondary)]">
            <Search className="h-3.5 w-3.5 shrink-0 opacity-75" />
            <span className="truncate">
              {isEn ? "Search or type a task..." : "Tìm kiếm hoặc nhập yêu cầu..."}
            </span>
          </span>
          <span className="shrink-0 font-mono text-[10.5px] font-medium text-[var(--text-muted)]">
            Ctrl K
          </span>
        </button>
      </div>

      {/* Right: Clean Native Utility Window Controls (Golden-Ratio Frame: Minimize + Close only) */}
      <div className="flex h-full w-[160px] shrink-0 items-center justify-end">
        {inTauri && (
          <div className="flex h-full items-center">
            <button
              type="button"
              onClick={() => void handleTogglePill()}
              title={
                isEn
                  ? "Toggle Floating Performance Pill (CPU/RAM)"
                  : "Bật/Tắt Viên thuốc hiệu năng nổi (CPU/RAM)"
              }
              className={`flex h-full w-[40px] cursor-pointer items-center justify-center transition focus:outline-none ${
                pillVisible
                  ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--fill-tertiary)] hover:text-[var(--text-primary)]"
              }`}
              aria-label="Floating Pill"
            >
              <Activity className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={handleMinimize}
              className="flex h-full w-[44px] items-center justify-center text-[var(--text-secondary)] hover:bg-[var(--fill-tertiary)] hover:text-[var(--text-primary)] focus:outline-none focus-visible:bg-[var(--fill-tertiary)] transition"
              aria-label="Minimize"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={handleClose}
              className="flex h-full w-[46px] items-center justify-center text-[var(--text-secondary)] hover:bg-[#ff3b30] hover:text-white focus:outline-none focus-visible:bg-[#ff3b30] focus-visible:text-white transition"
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
