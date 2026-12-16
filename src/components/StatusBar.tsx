import { HardDrive, ShieldCheck, Usb, AlertTriangle } from "lucide-react";
import { formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";

export function StatusBar() {
  const drives = useAppStore((s) => s.drives);
  const guardianReport = useAppStore((s) => s.guardianReport);
  const autopilotRules = useAppStore((s) => s.autopilotRules);
  const volumeRelinkCandidates = useAppStore((s) => s.volumeRelinkCandidates);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const lang = useLanguage();
  const isEn = lang === "en";

  const enabledRules = autopilotRules.filter((r) => r.enabled).length;
  const alertCount = guardianReport?.alerts.length ?? 0;

  return (
    <footer className="hairline-t flex h-[30px] shrink-0 items-center justify-between gap-4 bg-[var(--bg-chrome)] px-3.5 font-mono text-[11px] text-[var(--text-secondary)]">
      {/* Left: Live Mounted Drive Hardware Gauges */}
      <div className="flex min-w-0 items-center gap-4 overflow-x-auto">
        {drives.slice(0, 4).map((d) => {
          const used = Math.max(0, d.totalBytes - d.freeBytes);
          const pct = d.totalBytes > 0 ? Math.min(100, (used / d.totalBytes) * 100) : 0;
          const critical = d.freeBytes < 15 * 1024 ** 3 || pct > 88;
          return (
            <div key={d.letter} className="flex shrink-0 items-center gap-2">
              <HardDrive className="h-3 w-3 text-[var(--text-muted)]" />
              <span className="font-bold text-[var(--text-primary)]">
                {d.letter}:
              </span>
              <div className="h-[5px] w-14 overflow-hidden rounded-sm bg-[var(--border-strong)]">
                <div
                  className="h-full transition-all duration-300"
                  style={{
                    width: `${pct}%`,
                    backgroundColor: critical
                      ? "var(--accent)"
                      : d.isSystemDrive
                        ? "var(--text-primary)"
                        : "var(--ok)",
                  }}
                />
              </div>
              <span
                className="tabular-nums"
                style={{ color: critical ? "var(--accent)" : undefined }}
              >
                {formatBytes(d.freeBytes)} {isEn ? "free" : "trống"}
              </span>
            </div>
          );
        })}
      </div>

      {/* Right: Engine Integrity & Live Guardian Status */}
      <div className="flex shrink-0 items-center gap-3">
        {volumeRelinkCandidates.length > 0 && (
          <button
            type="button"
            onClick={() => setActiveTab("vault")}
            className="inline-flex items-center gap-1 rounded bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-bold text-[var(--accent)] hover:opacity-90"
          >
            <Usb className="h-3 w-3" />
            <span>
              {volumeRelinkCandidates.length}{" "}
              {isEn ? "USB Relink" : "USB cần nối lại"}
            </span>
          </button>
        )}

        <button
          type="button"
          onClick={() => setActiveTab("guardian")}
          className="inline-flex items-center gap-1.5 hover:text-[var(--text-primary)] transition"
        >
          {alertCount > 0 ? (
            <AlertTriangle className="h-3 w-3 text-[var(--accent)]" />
          ) : (
            <span className="h-2 w-2 rounded-full bg-[var(--ok)]" />
          )}
          <span>
            Guardian: {enabledRules} {isEn ? "rules" : "luật"}
            {alertCount > 0
              ? ` · ${alertCount} ${isEn ? "alert" : "cảnh báo"}`
              : ""}
          </span>
        </button>

        <span className="hidden items-center gap-1 text-[var(--text-muted)] md:inline-flex">
          <ShieldCheck className="h-3 w-3 text-[var(--ok)]" />
          BLAKE3 · WAL · asInvoker
        </span>
      </div>
    </footer>
  );
}
