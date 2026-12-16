import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  FolderOpen,
  Gamepad2,
  HardDrive,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Square,
} from "lucide-react";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { DetectedGame, GamePlatform } from "../types";

const PLATFORM_LABEL: Record<GamePlatform, string> = {
  RIOT_GAMES: "Riot Games",
  STEAM: "Steam",
  EPIC_GAMES: "Epic Games",
  HOYOVERSE: "HoYoverse",
};

export function GameRelocatorPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const drives = useAppStore((s) => s.drives);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const gameReport = useAppStore((s) => s.gameReport);
  const gameToken = useAppStore((s) => s.gameToken);
  const gameBusy = useAppStore((s) => s.gameBusy);
  const gameLastResult = useAppStore((s) => s.gameLastResult);
  const gameFilterQuery = useAppStore((s) => s.gameFilterQuery);
  const setGameFilterQuery = useAppStore((s) => s.setGameFilterQuery);
  const discoverGames = useAppStore((s) => s.discoverGames);
  const cancelActiveGameOp = useAppStore((s) => s.cancelActiveGameOp);
  const relocateGame = useAppStore((s) => s.relocateGame);
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);
  const inspectCompactorFolder = useAppStore((s) => s.inspectCompactorFolder);

  const defaultGameDest = useMemo(() => {
    const secondary = drives.find(
      (d) => !d.isSystemDrive && d.fileSystem.toUpperCase() === "NTFS"
    );
    if (secondary) return `${secondary.letter}:\\Games`;
    return targetRoot ? `${targetRoot}\\Games` : "";
  }, [drives, targetRoot]);

  const [destRoot, setDestRoot] = useState(defaultGameDest);
  const [keepBackup, setKeepBackup] = useState(true);
  const [platformFilter, setPlatformFilter] = useState<GamePlatform | "ALL">(
    "ALL"
  );

  useEffect(() => {
    if (!destRoot && defaultGameDest) {
      setDestRoot(defaultGameDest);
    }
  }, [defaultGameDest, destRoot]);

  useEffect(() => {
    if (!gameReport && !gameBusy) {
      void discoverGames();
    }
  }, [gameReport, gameBusy, discoverGames]);

  const filteredGames = useMemo(() => {
    const all = gameReport?.games ?? [];
    const q = gameFilterQuery.trim().toLowerCase();
    return all.filter((g) => {
      if (platformFilter !== "ALL" && g.platform !== platformFilter) {
        return false;
      }
      if (q) {
        const hay = `${g.title} ${g.installPath} ${g.platform}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }, [gameReport, platformFilter, gameFilterQuery]);

  const handlePickDest = async () => {
    const picked = await pickSingleFolder(
      isEn
        ? "Select target NTFS folder for games (e.g. D:\\Games)"
        : "Chọn thư mục đích trên ổ NTFS cho Game (VD: D:\\Games)"
    );
    if (picked) setDestRoot(picked);
  };

  const handleMoveGame = async (g: DetectedGame) => {
    if (!destRoot.trim()) return;
    await relocateGame({
      gameId: g.id,
      platform: g.platform,
      installPath: g.installPath,
      manifestPath: g.manifestPath,
      appId: g.appId,
      targetRoot: destRoot.trim(),
      keepSourceBackup: keepBackup,
    });
  };

  const handleCompressGameInPlace = async (g: DetectedGame) => {
    setCockpitSubTab("optimize");
    await inspectCompactorFolder(g.installPath);
  };

  return (
    <div className="space-y-5">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--accent)]">
            <Gamepad2 className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? "NATIVE LAUNCHER MANIFEST SYNC · ANTI-CHEAT SHIELD"
                : "ĐỒNG BỘ MANIFEST LAUNCHER GỐC · LÁ CHẮN ANTI-CHEAT"}
            </span>
          </div>
          <h2 className="mt-1 text-[20px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn
              ? "Game-Aware Native Relocator (Riot · Steam · Epic · HoYo)"
              : "Chuyển Game An Toàn (Riot · Steam · Epic · HoYoverse)"}
          </h2>
          <p className="mt-0.5 text-[12.5px] text-[var(--text-secondary)]">
            {isEn
              ? "Moves heavy game files across NTFS drives with 100% BLAKE3 verification and native launcher manifest updates — keeping Riot Vanguard & Riot Client locked safely on C:."
              : "Di chuyển bộ cài game nặng sang ổ khác với xác minh BLAKE3 100% và tự cập nhật file cấu hình launcher gốc — luôn khóa nguyên Riot Vanguard & Riot Client trên ổ C: để không lỗi VAN9001."}
          </p>
        </div>

        <div className="flex items-center gap-2">
          {gameBusy ? (
            <button
              type="button"
              onClick={() => void cancelActiveGameOp()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--danger)]/40 bg-[var(--danger-soft)] px-3.5 py-2 text-[12px] font-semibold text-[var(--danger)]"
            >
              <Square className="h-3.5 w-3.5" />
              <span>{isEn ? "Cancel" : "Hủy"}</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void discoverGames()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-card)] px-3.5 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              <span>{isEn ? "Rescan Games" : "Quét lại game"}</span>
            </button>
          )}
        </div>
      </div>

      {/* Destination & Filter Bar */}
      <section className="surface-card rounded-xl p-4 space-y-3.5">
        <div className="grid gap-3 md:grid-cols-2">
          <div className="space-y-1">
            <label className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              {isEn
                ? "Target NTFS Games Root (e.g. D:\\Games or D:\\SteamLibrary)"
                : "Thư mục đích trên ổ NTFS (VD: D:\\Games hoặc D:\\SteamLibrary)"}
            </label>
            <div className="flex gap-2">
              <input
                type="text"
                value={destRoot}
                onChange={(e) => setDestRoot(e.target.value)}
                placeholder="D:\Games"
                className="flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[12px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                onClick={() => void handlePickDest()}
                className="shrink-0 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-card)] px-3 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
              >
                {isEn ? "Browse..." : "Chọn ổ..."}
              </button>
            </div>
          </div>

          <div className="space-y-1">
            <label className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              {isEn ? "Filter Installed Games" : "Lọc nhanh theo tên / nền tảng"}
            </label>
            <input
              type="text"
              value={gameFilterQuery}
              onChange={(e) => setGameFilterQuery(e.target.value)}
              placeholder={
                isEn
                  ? "Search VALORANT, League, Genshin, Steam..."
                  : "Gõ VALORANT, Liên Minh, Genshin, Steam..."
              }
              className="w-full rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 hairline-t pt-3">
          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                "ALL",
                "RIOT_GAMES",
                "STEAM",
                "EPIC_GAMES",
                "HOYOVERSE",
              ] as const
            ).map((p) => (
              <button
                key={p}
                type="button"
                onClick={() => setPlatformFilter(p)}
                className={cn(
                  "rounded-md px-2.5 py-1 text-[11.5px] font-semibold transition",
                  platformFilter === p
                    ? "bg-[var(--accent)] text-white"
                    : "bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {p === "ALL" ? (isEn ? "All" : "Tất cả") : PLATFORM_LABEL[p]}
              </button>
            ))}
          </div>

          <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--text-secondary)]">
            <input
              type="checkbox"
              checked={keepBackup}
              onChange={(e) => setKeepBackup(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent)]"
            />
            <span>
              {isEn
                ? "Keep temporary source backup (._driveshift_game_bak) until verified"
                : "Giữ bản gốc tạm (._driveshift_game_bak) cho tới khi vào game test xong"}
            </span>
          </label>
        </div>
      </section>

      {/* Post-Move Verification Banner */}
      {gameLastResult && (
        <section className="rounded-xl border border-[var(--ok)]/40 bg-[var(--ok-soft)] p-4 text-[12.5px] space-y-1">
          <div className="flex flex-wrap items-center justify-between gap-2 font-semibold text-[var(--ok)]">
            <span className="inline-flex items-center gap-2">
              <CheckCircle2 className="h-4 w-4" />
              {isEn
                ? `Moved ${formatBytes(gameLastResult.bytesMoved)} (${gameLastResult.filesVerifiedBlake3} files BLAKE3 verified)`
                : `Đã chuyển xong ${formatBytes(gameLastResult.bytesMoved)} (${gameLastResult.filesVerifiedBlake3} tệp khớp BLAKE3 100%)`}
            </span>
            <span className="font-mono text-[11px] text-[var(--text-secondary)]">
              {gameLastResult.durationMs} ms
            </span>
          </div>
          <p className="font-mono text-[11.5px] text-[var(--text-primary)]">
            {gameLastResult.oldPath} → {gameLastResult.newPath}
          </p>
          {gameLastResult.manifestUpdatedPath && (
            <p className="text-[11.5px] text-[var(--text-secondary)]">
              {isEn ? "Launcher manifest synced:" : "Đã đồng bộ manifest gốc:"}{" "}
              <span className="font-mono">
                {gameLastResult.manifestUpdatedPath}
              </span>
            </p>
          )}
        </section>
      )}

      {/* Discovered Games List */}
      <section className="space-y-3">
        {filteredGames.length === 0 ? (
          <div className="surface-card rounded-xl py-10 text-center text-[13px] text-[var(--text-secondary)]">
            {gameBusy
              ? isEn
                ? "Scanning Riot, Steam, Epic & HoYoverse libraries..."
                : "Đang quét thư viện Riot Games, Steam, Epic Games & HoYoverse..."
              : isEn
                ? "No supported games matched this filter on your PC."
                : "Chưa phát hiện game thuộc hệ sinh thái Riot / Steam / Epic / HoYoverse khớp bộ lọc."}
          </div>
        ) : (
          filteredGames.map((g) => {
            const blocked = g.recommendedStrategy === "BLOCKED_ANTICHEAT";
            return (
              <div
                key={g.id}
                className="surface-card rounded-xl p-4 space-y-3"
              >
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="rounded bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[10.5px] font-bold text-[var(--accent)]">
                        {PLATFORM_LABEL[g.platform]}
                      </span>
                      <h3 className="text-[14.5px] font-bold text-[var(--text-primary)]">
                        {g.title}
                      </h3>
                      <span className="inline-flex items-center gap-1 rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
                        <HardDrive className="h-3 w-3" />
                        {g.driveLetter}
                      </span>
                      {g.anticheatName && (
                        <span className="inline-flex items-center gap-1 rounded bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)]">
                          <ShieldCheck className="h-3 w-3" />
                          {g.anticheatName}
                        </span>
                      )}
                    </div>
                    <p className="mt-1 truncate font-mono text-[11.5px] text-[var(--text-muted)]">
                      {g.installPath}
                    </p>
                  </div>

                  <div className="text-right font-mono">
                    <p className="text-[15px] font-bold tabular-nums text-[var(--text-primary)]">
                      {formatBytes(g.sizeBytes)}
                    </p>
                    <p className="text-[10.5px] text-[var(--text-muted)] tabular-nums">
                      {g.fileCount.toLocaleString()} {isEn ? "files" : "tệp"}
                    </p>
                  </div>
                </div>

                {/* Compatibility & Anti-Cheat Advisories */}
                {g.advisories.length > 0 && (
                  <div className="space-y-1.5">
                    {g.advisories.map((adv, idx) => (
                      <div
                        key={`${g.id}-${adv.code}-${idx}`}
                        className={cn(
                          "flex items-start gap-2 rounded-lg px-3 py-1.5 text-[11.5px]",
                          adv.severity === "BLOCKED"
                            ? "bg-[var(--danger-soft)] text-[var(--danger)]"
                            : adv.severity === "WARNING"
                              ? "bg-[var(--warn-soft)] text-[var(--warn)]"
                              : "bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                        )}
                      >
                        {adv.severity === "BLOCKED" ? (
                          <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                        ) : adv.severity === "WARNING" ? (
                          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                        ) : (
                          <ShieldCheck className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ok)]" />
                        )}
                        <span>{isEn ? adv.messageEn : adv.messageVi}</span>
                      </div>
                    ))}
                  </div>
                )}

                <div className="flex flex-wrap items-center gap-2 pt-0.5">
                  <button
                    type="button"
                    disabled={
                      blocked || gameBusy || !destRoot.trim() || !gameToken
                    }
                    onClick={() => void handleMoveGame(g)}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-2 text-[12px] font-semibold text-white hover:opacity-90 disabled:opacity-45 transition"
                  >
                    <Gamepad2 className="h-3.5 w-3.5" />
                    <span>
                      {isEn
                        ? "Move Game Natively (BLAKE3)"
                        : "Chuyển Game Gốc (BLAKE3)"}
                    </span>
                  </button>

                  <button
                    type="button"
                    disabled={blocked || gameBusy}
                    onClick={() => void handleCompressGameInPlace(g)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] disabled:opacity-45 transition"
                  >
                    <Archive className="h-3.5 w-3.5" />
                    <span>
                      {isEn
                        ? "Compress In-Place (WOF LZX)"
                        : "Nén tại chỗ trên C: (WOF)"}
                    </span>
                  </button>

                  <button
                    type="button"
                    onClick={() => void api.openPathInExplorer(g.installPath)}
                    className="inline-flex items-center gap-1 rounded-lg px-2.5 py-2 text-[11.5px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    <span>Explorer</span>
                  </button>
                </div>
              </div>
            );
          })
        )}
      </section>
    </div>
  );
}
