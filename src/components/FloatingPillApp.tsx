import { useEffect, useState } from "react";
import { Cpu, Loader2, MemoryStick, ShieldCheck, Snowflake, Sparkles, X } from "lucide-react";
import { api } from "../lib/tauri";
import type { LiveSystemSnapshot } from "../types";

/**
 * Compact, frameless, always-on-top Liquid Glass Performance Pill (`floating-pill` window).
 * Displays live CPU %, RAM %, Anti-Ads shield state, and a 1-click Smart RAM Trim trigger.
 */
export function FloatingPillApp() {
  const [snap, setSnap] = useState<LiveSystemSnapshot | null>(null);
  const [shieldOn, setShieldOn] = useState(false);
  const [frozenCount, setFrozenCount] = useState(0);
  const [trimming, setTrimming] = useState(false);
  const [reclaimedBadge, setReclaimedBadge] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    document.body.style.overflow = "hidden";

    let alive = true;
    const poll = async () => {
      try {
        const [sys, ads, fr] = await Promise.all([
          api.sampleLiveSystemMetrics(),
          api.antiadsStatus().catch(() => null),
          api.inspectDeepFreezeSnapshot().catch(() => null),
        ]);
        if (!alive) return;
        setSnap(sys);
        if (ads) setShieldOn(ads.master === "ON");
        if (fr) setFrozenCount(fr.frozenGroupCount);
      } catch {
        // Ignore transient poll errors
      }
    };
    void poll();
    const id = window.setInterval(() => void poll(), 2200);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, []);

  const handleTrimRam = async () => {
    if (trimming) return;
    setTrimming(true);
    try {
      const rep = await api.trimRamSmart();
      const mb = Math.round(rep.reclaimedBytes / (1024 * 1024));
      setReclaimedBadge(mb > 0 ? `-${mb} MB` : "OK");
      const fresh = await api.sampleLiveSystemMetrics().catch(() => null);
      if (fresh) setSnap(fresh);
      window.setTimeout(() => setReclaimedBadge(null), 2600);
    } catch {
      setReclaimedBadge("Err");
      window.setTimeout(() => setReclaimedBadge(null), 1800);
    } finally {
      setTrimming(false);
    }
  };

  const cpu = Math.round(snap?.cpuPercent ?? 0);
  const ram = Math.round(snap?.ramPercent ?? 0);

  return (
    <div
      data-tauri-drag-region
      className="flex h-screen w-screen select-none items-center justify-center p-1"
    >
      <div
        data-tauri-drag-region
        className="flex h-[44px] w-full items-center justify-between gap-2 rounded-full border border-white/25 bg-[#14171f]/88 px-3 text-white shadow-[0_8px_24px_rgba(0,0,0,0.35)] backdrop-blur-xl"
      >
        {/* Left: Shield status dot + click to focus main app */}
        <button
          type="button"
          title="Mở DriveShift"
          onClick={() => void api.focusMainWindow()}
          className="inline-flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full bg-white/10 transition hover:bg-white/20"
        >
          <ShieldCheck
            className={`h-3.5 w-3.5 ${shieldOn ? "text-emerald-400" : "text-orange-400"}`}
          />
        </button>

        {/* Center: Live CPU & RAM gauges */}
        <div
          data-tauri-drag-region
          className="flex items-center gap-2.5 font-mono text-[11.5px] font-semibold tabular-nums"
        >
          <span className="inline-flex items-center gap-1 text-slate-200">
            <Cpu className="h-3 w-3 text-sky-400" />
            {cpu}%
          </span>
          <span className="text-white/20">·</span>
          <span
            className={`inline-flex items-center gap-1 ${
              ram >= 85 ? "text-amber-300" : "text-slate-100"
            }`}
          >
            <MemoryStick className="h-3 w-3 text-orange-400" />
            {ram}%
          </span>
        </div>

        {/* Right: Frozen Thaw chip (if any) + 1-Click Smart RAM Trim + Hide button */}
        <div className="flex items-center gap-1">
          {frozenCount > 0 && (
            <button
              type="button"
              title="Bấm để rã đông tất cả ứng dụng đang đóng băng"
              onClick={() =>
                void api
                  .thawAllFrozenApps()
                  .then((s) => setFrozenCount(s.frozenGroupCount))
              }
              className="inline-flex h-[26px] cursor-pointer items-center gap-1 rounded-full bg-sky-500/85 px-2 text-[11px] font-semibold text-white transition hover:bg-sky-400"
            >
              <Snowflake className="h-3 w-3" />
              <span>{frozenCount}</span>
            </button>
          )}
          <button
            type="button"
            disabled={trimming}
            title="Xả RAM thông minh (an toàn cho game & hệ thống)"
            onClick={() => void handleTrimRam()}
            className="inline-flex h-[26px] cursor-pointer items-center gap-1 rounded-full bg-[#e64a19] px-2.5 text-[11px] font-semibold text-white shadow-sm transition hover:bg-[#ff5a26] active:scale-95 disabled:opacity-60"
          >
            {trimming ? (
              <Loader2 className="h-3 w-3 animate-spin" />
            ) : (
              <Sparkles className="h-3 w-3" />
            )}
            <span>{reclaimedBadge ?? "RAM"}</span>
          </button>

          <button
            type="button"
            title="Ẩn viên thuốc"
            onClick={() => void api.setFloatingPillVisible(false)}
            className="inline-flex h-5 w-5 cursor-pointer items-center justify-center rounded-full text-slate-400 transition hover:bg-white/15 hover:text-white"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      </div>
    </div>
  );
}
