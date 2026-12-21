import { useCallback, useEffect, useState } from "react";
import {
  Activity,
  Gamepad2,
  Gauge,
  Globe,
  Power,
  Radio,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Snowflake,
  Sun,
  Wifi,
  Zap,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api } from "../lib/tauri";
import type {
  AppNetworkXrayReport,
  DeepFreezeSnapshot,
  GameServerProbeReport,
  GameTitle,
  NetBoostStatus,
  PingGrade,
} from "../types";

type GameFilter = "ALL" | GameTitle;

function gradeBadge(grade: PingGrade, isEn: boolean) {
  switch (grade) {
    case "EXCELLENT":
      return {
        label: isEn ? "Excellent" : "Rất mượt",
        cls: "bg-[var(--ok-soft)] text-[var(--ok)]",
      };
    case "GOOD":
      return {
        label: isEn ? "Stable" : "Ổn định",
        cls: "bg-[var(--ok-soft)] text-[var(--ok)]",
      };
    case "SPIKY":
      return {
        label: isEn ? "Spiky / Jitter" : "Có giật Spike",
        cls: "bg-[var(--warn-soft)] text-[var(--warn)]",
      };
    case "POOR":
      return {
        label: isEn ? "High Lag" : "Lag cao",
        cls: "bg-[var(--danger)]/15 text-[var(--danger)]",
      };
    default:
      return {
        label: isEn ? "Unreachable" : "Không phản hồi",
        cls: "bg-[var(--fill-tertiary)] text-[var(--text-muted)]",
      };
  }
}

export function GameNetBoostPage() {
  const isEn = useLanguage() === "en";

  const [status, setStatus] = useState<NetBoostStatus | null>(null);
  const [xray, setXray] = useState<AppNetworkXrayReport | null>(null);
  const [freezeSnap, setFreezeSnap] = useState<DeepFreezeSnapshot | null>(null);
  const [freezeBusyKey, setFreezeBusyKey] = useState<string | null>(null);
  const [probe, setProbe] = useState<GameServerProbeReport | null>(null);
  const [gameFilter, setGameFilter] = useState<GameFilter>("ALL");
  const [includeBrowsers, setIncludeBrowsers] = useState(false);

  const [probing, setProbing] = useState(false);
  const [boostBusy, setBoostBusy] = useState(false);
  const [qosBusy, setQosBusy] = useState(false);
  const [ecoBusyPid, setEcoBusyPid] = useState<number | null>(null);
  const [manualEcoPids, setManualEcoPids] = useState<number[]>([]);
  const [notice, setNotice] = useState<{ ok: boolean; text: string } | null>(
    null
  );

  const refreshLive = useCallback(async () => {
    try {
      const [st, xr, fr] = await Promise.all([
        api.inspectNetBoostStatus(),
        api.sampleAppNetworkXray(),
        api.inspectDeepFreezeSnapshot(),
      ]);
      setStatus(st);
      setXray(xr);
      setFreezeSnap(fr);
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    }
  }, []);

  const runServerProbe = useCallback(
    async (filter: GameFilter = gameFilter) => {
      setProbing(true);
      try {
        const rep = await api.probeGameServers(
          filter === "ALL" ? null : filter,
          5
        );
        setProbe(rep);
      } catch (err) {
        setNotice({
          ok: false,
          text: err instanceof Error ? err.message : String(err),
        });
      } finally {
        setProbing(false);
      }
    },
    [gameFilter]
  );

  useEffect(() => {
    void refreshLive();
    void runServerProbe("ALL");
    const timer = window.setInterval(() => {
      void refreshLive();
    }, 5000);
    return () => window.clearInterval(timer);
  }, [refreshLive, runServerProbe]);

  const handleToggleMasterBoost = async () => {
    if (!status || boostBusy) return;
    setBoostBusy(true);
    setNotice(null);
    try {
      const next = status.active
        ? await api.disableGameNetBoost()
        : await api.enableGameNetBoost({
            disableWifiBgScan: true,
            throttleBackgroundHogs: true,
            includeBrowsers,
          });
      setStatus(next);
      setNotice({ ok: true, text: isEn ? next.detailEn : next.detailVi });
      void refreshLive();
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBoostBusy(false);
    }
  };

  const handleToggleQos = async (enable: boolean) => {
    if (qosBusy) return;
    setQosBusy(true);
    setNotice(null);
    try {
      const res = await api.applyGameQosDscpPolicies(enable);
      setNotice({
        ok: res.requestedEnable ? res.status.allApplied : !res.status.allApplied,
        text: isEn ? res.messageEn : res.messageVi,
      });
      await refreshLive();
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setQosBusy(false);
    }
  };

  const handleManualEco = async (pid: number, enable: boolean) => {
    setEcoBusyPid(pid);
    try {
      const res = await api.throttleProcessEcoqos(pid, enable);
      setManualEcoPids((prev) =>
        res.ecoqosEnabled
          ? Array.from(new Set([...prev, pid]))
          : prev.filter((x) => x !== pid)
      );
    } catch {
      // fail silently on protected process
    } finally {
      setEcoBusyPid(null);
    }
  };

  const handleToggleFreeze = async (appKey: string, currentlyFrozen: boolean) => {
    if (freezeBusyKey) return;
    setFreezeBusyKey(appKey);
    setNotice(null);
    try {
      const res = currentlyFrozen
        ? await api.thawAppGroup(appKey)
        : await api.freezeAppGroup(appKey);
      setFreezeSnap(res.snapshot);
      setNotice({ ok: true, text: isEn ? res.messageEn : res.messageVi });
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setFreezeBusyKey(null);
    }
  };

  const handleThawAll = async () => {
    if (freezeBusyKey) return;
    setFreezeBusyKey("__ALL__");
    setNotice(null);
    try {
      const snap = await api.thawAllFrozenApps();
      setFreezeSnap(snap);
      setNotice({
        ok: true,
        text: isEn
          ? "Thawed all frozen apps instantly!"
          : "Đã rã đông tức thì toàn bộ ứng dụng đang đóng băng!",
      });
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setFreezeBusyKey(null);
    }
  };

  const primaryWifi = status?.wifiAdapters[0] ?? null;

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="network"
        state={probing || boostBusy ? "scanning" : "idle"}
        eyebrow={
          isEn
            ? "Pure-Rust Tier 1 Game Net-Boost · Valorant · LoL · CS2"
            : "Tối ưu Mạng Game thuần Rust · Valorant · LoL · CS2"
        }
        title={
          isEn
            ? "Game Net-Boost & Per-App Network X-Ray"
            : "Ổn định Ping Game & Kính X-Quang Mạng"
        }
        subtitle={
          isEn
            ? "Measures real server RTT, RFC 3550 Jitter & Packet Loss, kills Wi-Fi background roaming spikes, prioritizes game packets via DSCP 46 EF, and throttles background bandwidth hogs."
            : "Đo thực tế Ping, Jitter & Packet Loss tới cụm server Valorant/LoL/CS2, triệt tiêu khựng Wi-Fi Background Scan, ưu tiên gói tin DSCP 46 EF và hạ tải ứng dụng nền gây nhảy ping."
        }
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={boostBusy || !status}
              onClick={() => void handleToggleMasterBoost()}
              className={cn(
                "inline-flex items-center gap-1.5 rounded-[9px] px-4 py-2 text-[12.5px] font-semibold transition disabled:opacity-45",
                status?.active
                  ? "bg-[var(--ok)] text-white hover:brightness-105"
                  : "btn-ios-primary"
              )}
            >
              <Power className="h-3.5 w-3.5" />
              {boostBusy
                ? isEn
                  ? "Applying..."
                  : "Đang xử lý..."
                : status?.active
                  ? isEn
                    ? "Net-Boost ACTIVE · Turn Off"
                    : "Đang bật Net-Boost · Tắt"
                  : isEn
                    ? "Enable Game Net-Boost"
                    : "Bật Game Net-Boost (1 chạm)"}
            </button>

            <button
              type="button"
              disabled={probing}
              onClick={() => void runServerProbe(gameFilter)}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[9px] px-3.5 py-2 text-[12.5px] font-medium disabled:opacity-45"
            >
              <RefreshCw className={cn("h-3.5 w-3.5", probing && "animate-spin")} />
              {probing
                ? isEn
                  ? "Probing..."
                  : "Đang đo ping..."
                : isEn
                  ? "Measure Ping"
                  : "Đo Ping thật"}
            </button>
          </div>
        }
      />

      {notice && (
        <div
          className={cn(
            "surface-card rounded-[12px] px-4 py-3 text-[12.5px] font-medium",
            notice.ok
              ? "bg-[var(--ok-soft)] text-[var(--ok)]"
              : "bg-[var(--warn-soft)] text-[var(--warn)]"
          )}
        >
          ● {notice.text}
        </div>
      )}

      {/* Live Detected Competitive Game Banner */}
      {xray && xray.detectedGames.length > 0 && (
        <div className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-[12px] bg-[var(--ok-soft)] px-4 py-3">
          <div className="flex items-center gap-2.5 text-[13px] font-semibold text-[var(--ok)]">
            <Gamepad2 className="h-4.5 w-4.5 shrink-0" />
            <span>
              {isEn
                ? `Active Game Detected: ${xray.detectedGames.map((g) => `${g.gameLabel} (PID ${g.pid})`).join(", ")}`
                : `Phát hiện game đang chạy: ${xray.detectedGames.map((g) => `${g.gameLabel} (PID ${g.pid})`).join(", ")}`}
            </span>
          </div>
          <span className="font-mono text-[11.5px] font-semibold text-[var(--ok)]">
            {isEn ? "Protected 100%" : "Ưu tiên tuyệt đối"}
          </span>
        </div>
      )}

      {/* 3-Pillar Status Cards: Wi-Fi Anti-Spike · QoS DSCP 46 · Tier 2 Relay Honesty */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        {/* Wi-Fi Anti-Spike Card */}
        <div className="surface-card rounded-[13px] p-4 space-y-1.5">
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-secondary)]">
              <Wifi className="h-4 w-4 text-[var(--accent)]" />
              Wi-Fi Anti-Spike
            </span>
            <span
              className={cn(
                "rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                status?.wifiAntiSpikeActive
                  ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                  : status?.wifiNeedsUac
                    ? "bg-[var(--warn-soft)] text-[var(--warn)]"
                    : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)]"
              )}
            >
              {status?.wifiAntiSpikeActive
                ? isEn
                  ? "Scan OFF"
                  : "Đã chặn quét nền"
                : status?.wifiNeedsUac
                  ? isEn
                    ? "Needs Admin"
                    : "Cần Admin"
                  : primaryWifi
                    ? isEn
                      ? "Standby"
                      : "Sẵn sàng"
                    : isEn
                      ? "Ethernet / None"
                      : "Mạng dây"}
            </span>
          </div>
          <p className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
            {primaryWifi
              ? `${primaryWifi.connectedSsid ?? primaryWifi.description}${primaryWifi.signalQualityPercent != null ? ` · ${primaryWifi.signalQualityPercent}%` : ""}`
              : isEn
                ? "Wired Ethernet (No Wi-Fi scan spikes)"
                : "Không phát hiện card Wi-Fi (Mạng dây ổn định)"}
          </p>
          <p className="text-[11.5px] text-[var(--text-muted)]">
            {isEn
              ? "Disables periodic Wi-Fi roaming scans that cause 1s lag spikes; WAL auto-restores on exit."
              : "Tắt quét sóng nền gây khựng 1 giây trên Wi-Fi laptop; tự khôi phục qua WAL khi tắt."}
          </p>
        </div>

        {/* QoS DSCP 46 Card */}
        <div className="surface-card flex flex-col justify-between rounded-[13px] p-4">
          <div className="space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="inline-flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-secondary)]">
                <Zap className="h-4 w-4 text-[var(--accent)]" />
                QoS DSCP 46 (EF)
              </span>
              <span
                className={cn(
                  "rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                  status?.qosPolicy.allApplied
                    ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                    : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)]"
                )}
              >
                {status?.qosPolicy.allApplied
                  ? isEn
                    ? "3/3 Active"
                    : "Đã bật 3/3"
                  : isEn
                    ? "Not Set"
                    : "Chưa bật"}
              </span>
            </div>
            <p className="text-[11.5px] text-[var(--text-muted)]">
              {isEn
                ? "Marks Valorant, LoL & CS2 packets with Expedited Forwarding (DSCP 46) for router priority."
                : "Đánh dấu ưu tiên cao nhất (DSCP 46) cho gói tin Valorant, LoL & CS2 khi đi qua router."}
            </p>
          </div>
          <div className="mt-2.5 flex items-center gap-2">
            <button
              type="button"
              disabled={qosBusy}
              onClick={() =>
                void handleToggleQos(!(status?.qosPolicy.allApplied ?? false))
              }
              className="btn-ios-secondary w-full rounded-[8px] px-2.5 py-1.5 text-[11.5px] font-semibold disabled:opacity-45"
            >
              {qosBusy
                ? "..."
                : status?.qosPolicy.allApplied
                  ? isEn
                    ? "Remove DSCP 46 Policy (UAC)"
                    : "Gỡ QoS DSCP 46 (UAC)"
                  : isEn
                    ? "Enable DSCP 46 Policy (UAC)"
                    : "Bật QoS DSCP 46 (1 chạm UAC)"}
            </button>
          </div>
        </div>

        {/* Honest Tier 1 vs Tier 2 Relay Architecture Card */}
        <div className="surface-card rounded-[13px] p-4 space-y-1.5">
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-secondary)]">
              <Globe className="h-4 w-4 text-[var(--ok)]" />
              {isEn ? "Tier 1 Local Engine" : "Lõi Rust Cục Bộ Tầng 1"}
            </span>
            <span className="rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)]">
              Free
            </span>
          </div>
          <p className="text-[11.5px] leading-relaxed text-[var(--text-secondary)]">
            {status
              ? isEn
                ? status.relayTier2.noteEn
                : status.relayTier2.noteVi
              : "..."}
          </p>
        </div>
      </div>

      {/* Multi-Region Real Game Server Probe Section */}
      <IosSection
        title={
          isEn
            ? "Live Game Server Telemetry (Real RTT · Jitter · Packet Loss)"
            : "Đo Thực Tế Server Game (Ping · Độ giật Jitter · Mất gói Loss)"
        }
        action={
          <IosSegmentedControl<GameFilter>
            value={gameFilter}
            onChange={(next) => {
              setGameFilter(next);
              void runServerProbe(next);
            }}
            options={[
              { id: "ALL", label: isEn ? "All" : "Tất cả" },
              { id: "VALORANT", label: "Valorant" },
              { id: "LEAGUE_OF_LEGENDS", label: "LoL" },
              { id: "CS2", label: "CS2" },
            ]}
          />
        }
        footer={
          probe
            ? isEn
              ? `Measured live via native Win32 ICMP/TCP in ${probe.durationMs} ms · Zero simulated numbers.`
              : `Đo trực tiếp qua Win32 ICMP/TCP trong ${probe.durationMs} ms · 100% số liệu thật, không ước lượng.`
            : undefined
        }
      >
        <div className="grid grid-cols-1 gap-2.5 p-3.5 sm:grid-cols-3">
          {(probe?.results ?? []).map((srv) => {
            const badge = gradeBadge(srv.grade, isEn);
            const isBest = probe?.bestRegionId === srv.id;
            const gameLabel =
              srv.game === "VALORANT"
                ? "Valorant"
                : srv.game === "LEAGUE_OF_LEGENDS"
                  ? "LoL"
                  : "CS2";
            const maxBar = Math.max(
              ...srv.rttHistoryMs.map((v) => v ?? 0),
              60
            );
            return (
              <div
                key={srv.id}
                className={cn(
                  "rounded-[11px] bg-[var(--bg-elevated)] p-3.5 transition",
                  isBest && "ring-1 ring-[var(--ok)]/45"
                )}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate text-[12.5px] font-semibold text-[var(--text-primary)]">
                    {gameLabel} · {srv.regionLabel}
                  </span>
                  <span
                    className={cn(
                      "shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                      badge.cls
                    )}
                  >
                    {badge.label}
                  </span>
                </div>

                <div className="mt-2 flex items-baseline justify-between">
                  <span className="font-mono text-[22px] font-bold tracking-tight text-[var(--text-primary)] tabular-nums">
                    {srv.avgMs != null ? `${srv.avgMs.toFixed(0)} ms` : "--"}
                  </span>
                  <span className="font-mono text-[11px] text-[var(--text-muted)] tabular-nums">
                    {srv.jitterMs != null
                      ? `Jitter ${srv.jitterMs.toFixed(1)}ms`
                      : srv.protocol}{" "}
                    · Loss {srv.packetLossPercent.toFixed(0)}%
                  </span>
                </div>

                {/* Live Sample Sparkline Bars */}
                <div className="mt-2.5 flex h-6 items-end gap-1">
                  {srv.rttHistoryMs.map((val, idx) => (
                    <div
                      key={`${srv.id}-${idx}`}
                      className={cn(
                        "flex-1 rounded-t-[3px]",
                        val == null
                          ? "h-1 bg-[var(--danger)]/50"
                          : val <= 55
                            ? "bg-[var(--ok)]/75"
                            : val <= 100
                              ? "bg-[var(--warn)]/75"
                              : "bg-[var(--danger)]/75"
                      )}
                      style={{
                        height:
                          val == null
                            ? "15%"
                            : `${Math.max(18, Math.min(100, (val / maxBar) * 100))}%`,
                      }}
                      title={val != null ? `${val} ms` : "Packet Lost"}
                    />
                  ))}
                </div>

                <p className="mt-2 truncate font-mono text-[10.5px] text-[var(--text-muted)]">
                  {srv.resolvedIp ?? srv.host} · {srv.protocol}
                  {srv.minMs != null && srv.p95Ms != null
                    ? ` · Min ${srv.minMs.toFixed(0)} / P95 ${srv.p95Ms.toFixed(0)}ms`
                    : ""}
                </p>
              </div>
            );
          })}
        </div>
      </IosSection>

      {/* App Deep-Freeze ("Đóng băng app nặng không mất tab" — Watchdog Auto-Thaw Protected) */}
      <IosSection
        title={
          isEn
            ? `App Deep-Freeze — 0% CPU & Save 70% RAM Without Closing Tabs (${freezeSnap?.frozenGroupCount ?? 0} frozen)`
            : `Đóng Băng Ứng Dụng Không Mất Tab — 0% CPU · Giảm 70% RAM (${freezeSnap?.frozenGroupCount ?? 0} đang đóng băng)`
        }
        action={
          freezeSnap && freezeSnap.frozenGroupCount > 0 ? (
            <button
              type="button"
              disabled={freezeBusyKey !== null}
              onClick={() => void handleThawAll()}
              className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1 text-[12px] font-semibold disabled:opacity-45"
            >
              <Sun className="h-3.5 w-3.5" />
              {isEn
                ? `Thaw All (${freezeSnap.frozenGroupCount})`
                : `Rã đông tất cả (${freezeSnap.frozenGroupCount})`}
            </button>
          ) : undefined
        }
        footer={
          isEn
            ? "Protected by independent driveshift-watchdog.exe (--freeze-guard): if DriveShift ever crashes or exits, all frozen apps automatically resume within ≤ 2 seconds."
            : "Được bảo vệ bởi tiến trình Watchdog độc lập (driveshift-watchdog.exe): nếu DriveShift đóng hoặc gặp sự cố, mọi app đang đóng băng sẽ tự động rã đông trong ≤ 2 giây."
        }
      >
        {(freezeSnap?.groups ?? []).slice(0, 10).map((grp) => {
          const busyThis = freezeBusyKey === grp.appKey;
          return (
            <IosListRow
              key={grp.appKey}
              icon={
                grp.isFrozen ? (
                  <Snowflake className="h-[17px] w-[17px] text-sky-400" />
                ) : (
                  <Activity className="h-[17px] w-[17px] text-[var(--text-secondary)]" />
                )
              }
              title={
                <span className="flex flex-wrap items-center gap-2">
                  <span>{grp.displayName}</span>
                  <span className="font-mono text-[11px] text-[var(--text-muted)]">
                    {grp.processCount} {isEn ? "proc" : "tiến trình"}
                  </span>
                  {grp.isFrozen && (
                    <span className="rounded-full bg-sky-500/15 px-2 py-0.5 text-[10.5px] font-semibold text-sky-400">
                      ❄ {isEn ? "Frozen · 0% CPU" : "Đang đóng băng · 0% CPU"}
                    </span>
                  )}
                </span>
              }
              subtitle={
                grp.isFrozen
                  ? isEn
                    ? `Reclaimed ${formatBytes(grp.reclaimedBytesWhenFrozen)} RAM — click Thaw to resume all tabs in < 50 ms.`
                    : `Đã xả ${formatBytes(grp.reclaimedBytesWhenFrozen)} RAM — bấm Rã đông để dùng tiếp 100% tab trong < 50 ms.`
                  : grp.isProtected
                    ? isEn
                      ? `Protected (${grp.protectionReason}) — never frozen.`
                      : `Được khóa bảo vệ (${grp.protectionReason}) — không đóng băng.`
                    : isEn
                      ? "Freeze before gaming to free RAM & CPU while keeping every tab and window open."
                      : "Đóng băng trước khi vào trận để xả RAM & CPU mà không cần tắt cửa sổ hay mất tab."
              }
              trailing={
                <div className="flex shrink-0 items-center gap-2.5">
                  <span className="font-mono text-[12px] font-semibold text-[var(--text-primary)] tabular-nums">
                    {formatBytes(grp.totalWorkingSetBytes)}
                  </span>
                  {grp.isProtected && !grp.isFrozen ? (
                    <span className="rounded-full bg-[var(--fill-tertiary)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)]">
                      {isEn ? "Protected" : "Bảo vệ"}
                    </span>
                  ) : (
                    <button
                      type="button"
                      disabled={freezeBusyKey !== null}
                      onClick={() =>
                        void handleToggleFreeze(grp.appKey, grp.isFrozen)
                      }
                      className={cn(
                        "inline-flex items-center gap-1 rounded-[8px] px-3 py-1 text-[12px] font-semibold transition disabled:opacity-45",
                        grp.isFrozen
                          ? "bg-sky-500 text-white hover:brightness-110"
                          : "btn-ios-secondary"
                      )}
                    >
                      {grp.isFrozen ? (
                        <>
                          <Sun className="h-3.5 w-3.5" />
                          {busyThis
                            ? "..."
                            : isEn
                              ? "Thaw"
                              : "Rã đông"}
                        </>
                      ) : (
                        <>
                          <Snowflake className="h-3.5 w-3.5 text-sky-400" />
                          {busyThis
                            ? "..."
                            : isEn
                              ? "Freeze"
                              : "Đóng băng"}
                        </>
                      )}
                    </button>
                  )}
                </div>
              }
            />
          );
        })}
      </IosSection>

      {/* Per-App Network X-Ray Section */}
      <IosSection
        title={
          isEn
            ? `Per-App Network X-Ray (${xray?.totalTcpEstablished ?? 0} TCP · ${xray?.totalUdpSockets ?? 0} UDP · ${xray?.backgroundHogCount ?? 0} Lag Risk)`
            : `Kính X-Quang Mạng Theo Ứng Dụng (${xray?.totalTcpEstablished ?? 0} TCP · ${xray?.totalUdpSockets ?? 0} UDP · ${xray?.backgroundHogCount ?? 0} dễ gây lag)`
        }
        action={
          <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--text-secondary)]">
            <input
              type="checkbox"
              checked={includeBrowsers}
              onChange={(e) => setIncludeBrowsers(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent)]"
            />
            <span>
              {isEn ? "Also throttle browsers" : "Hạ tải cả trình duyệt"}
            </span>
          </label>
        }
        footer={
          isEn
            ? "Games, Riot Vanguard (vgc.exe), EasyAntiCheat, Discord voice, and Windows Audio are hard-protected and never throttled."
            : "Game đang chơi, Riot Vanguard (vgc.exe), EasyAntiCheat, Discord Voice và âm thanh Windows luôn được khóa bảo vệ — không bao giờ bị hạ tải."
        }
      >
        {(xray?.apps ?? []).slice(0, 18).map((app) => {
          const isThrottled =
            (status?.throttledPids.includes(app.pid) ?? false) ||
            manualEcoPids.includes(app.pid);
          const isHog = app.category === "BACKGROUND_BANDWIDTH_HOG";
          const isGame = app.category === "ACTIVE_GAME";
          return (
            <IosListRow
              key={app.pid}
              icon={
                isGame ? (
                  <Gamepad2 className="h-[17px] w-[17px] text-[var(--ok)]" />
                ) : isHog ? (
                  <ShieldAlert className="h-[17px] w-[17px] text-[var(--warn)]" />
                ) : app.category === "ANTI_CHEAT_PROTECTED" ||
                  app.category === "SYSTEM_PROTECTED" ? (
                  <ShieldCheck className="h-[17px] w-[17px] text-[var(--ok)]" />
                ) : app.category === "VOICE_CHAT" ? (
                  <Radio className="h-[17px] w-[17px] text-[var(--accent)]" />
                ) : (
                  <Activity className="h-[17px] w-[17px] text-[var(--text-secondary)]" />
                )
              }
              title={
                <span className="flex flex-wrap items-center gap-2">
                  <span>{app.processName}</span>
                  <span className="font-mono text-[11px] text-[var(--text-muted)]">
                    PID {app.pid}
                  </span>
                  {isHog && (
                    <span className="rounded-full bg-[var(--warn-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--warn)]">
                      {isEn ? "Lag Risk" : "Dễ gây nhảy Ping"}
                    </span>
                  )}
                  {isGame && (
                    <span className="rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)]">
                      Game
                    </span>
                  )}
                </span>
              }
              subtitle={
                <span className="block space-y-0.5">
                  <span className="block text-[12px] text-[var(--text-secondary)]">
                    {isEn ? app.noteEn : app.noteVi}
                  </span>
                  <span className="block truncate font-mono text-[11px] text-[var(--text-muted)]">
                    {app.tcpEstablishedCount} TCP · {app.udpSocketCount} UDP · I/O{" "}
                    {formatBytes(app.ioTotalBytes)}
                    {app.remoteEndpoints.length > 0
                      ? ` · ${app.remoteEndpoints.slice(0, 2).join(", ")}`
                      : ""}
                  </span>
                </span>
              }
              trailing={
                <div className="flex shrink-0 items-center gap-2">
                  {app.canThrottleEcoqos ? (
                    <div className="flex items-center gap-2">
                      <span className="text-[11px] text-[var(--text-muted)]">
                        EcoQoS
                      </span>
                      <IosSwitch
                        checked={isThrottled}
                        disabled={ecoBusyPid === app.pid}
                        onChange={(next) => void handleManualEco(app.pid, next)}
                        ariaLabel={`EcoQoS ${app.processName}`}
                      />
                    </div>
                  ) : (
                    <span className="inline-flex items-center gap-1 rounded-full bg-[var(--fill-tertiary)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)]">
                      <Gauge className="h-3 w-3" />
                      {isEn ? "Protected" : "Bảo vệ"}
                    </span>
                  )}
                </div>
              }
            />
          );
        })}
      </IosSection>
    </div>
  );
}
