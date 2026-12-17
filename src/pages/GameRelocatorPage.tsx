import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  FolderOpen,
  Gamepad2,
  ShieldAlert,
  ShieldCheck,
  Square,
} from "lucide-react";
import gameBoostImg from "../assets/visuals/game-boost.jpg";
import {
  IosAppIcon,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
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
        ? "Choose destination folder for games"
        : "Chọn thư mục đích cho Game"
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

  return (
    <div className="space-y-6">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="text-[26px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn ? "Move Games Safely" : "Chuyển Game sang ổ khác"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Moves game data cleanly and updates launcher settings while keeping Riot Vanguard on C:."
              : "Chuyển bộ dữ liệu game và tự đồng bộ launcher gốc, luôn giữ nguyên Riot Vanguard trên ổ C:."}
          </p>
        </div>

        <div className="shrink-0 pt-1.5">
          {gameBusy ? (
            <button
              type="button"
              onClick={() => void cancelActiveGameOp()}
              className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger-soft)] px-4 py-1.5 text-[13px] font-semibold text-[var(--danger)]"
            >
              <Square className="h-3 w-3" />
              <span>{isEn ? "Stop" : "Dừng"}</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void discoverGames()}
              className="text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 transition"
            >
              {isEn ? "Rescan" : "Quét lại"}
            </button>
          )}
        </div>
      </div>

      {/* Studio 3D Game Relocator Visual Banner */}
      <div className="surface-hero-glass relative h-[126px] w-full overflow-hidden rounded-2xl bg-[#13161E]">
        <img
          src={gameBoostImg}
          alt=""
          draggable={false}
          className="h-full w-full object-cover object-center opacity-90"
        />
        <div className="absolute inset-0 bg-gradient-to-r from-[#0C0E13]/88 via-[#0C0E13]/55 to-transparent" />
        <div className="absolute inset-0 flex items-center px-6">
          <div className="max-w-md space-y-1">
            <span className="inline-flex items-center gap-1.5 rounded-full bg-white/12 px-2.5 py-0.5 text-[11px] font-semibold text-white backdrop-blur-md">
              <ShieldCheck className="h-3.5 w-3.5 text-[#FF5A1F]" />
              <span>
                {isEn
                  ? "Native Manifest Sync · BLAKE3 Verified"
                  : "Đồng bộ Launcher gốc · Xác minh BLAKE3"}
              </span>
            </span>
            <p className="text-[15.5px] font-bold text-white leading-snug">
              {isEn
                ? "Zero re-download. Anti-Cheat stays untouched on C:."
                : "Không tải lại hàng chục GB. Riot Vanguard luôn an toàn trên C:."}
            </p>
          </div>
        </div>
      </div>

      {/* Calm Destination & Safety Settings Card */}
      <IosSection>
        <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5">
          <div className="min-w-0 flex-1">
            <p className="text-[14px] font-medium text-[var(--text-primary)]">
              {isEn ? "Destination Folder" : "Thư mục lưu Game mới"}
            </p>
            <p className="truncate text-[12.5px] text-[var(--text-secondary)]">
              {destRoot ||
                (isEn
                  ? "No secondary NTFS drive — use In-Place Compress below"
                  : "Chưa có ổ NTFS phụ — dùng Nén tại chỗ trên ổ C:")}
            </p>
          </div>
          <button
            type="button"
            onClick={() => void handlePickDest()}
            className="btn-ios-secondary px-4 py-1.5 text-[13px]"
          >
            {isEn ? "Change" : "Chọn ổ"}
          </button>
        </div>

        <div className="flex items-center justify-between gap-3 px-4 py-3.5">
          <div>
            <p className="text-[14px] font-medium text-[var(--text-primary)]">
              {isEn ? "Keep temporary backup" : "Giữ bản gốc tạm cho đến khi vào game xong"}
            </p>
            <p className="text-[12.5px] text-[var(--text-secondary)]">
              {isEn
                ? "Keeps original folder renamed until you confirm the game launches"
                : "Đổi tên thư mục cũ dự phòng để bạn yên tâm tuyệt đối"}
            </p>
          </div>
          <IosSwitch checked={keepBackup} onChange={setKeepBackup} />
        </div>
      </IosSection>

      {/* Clean Platform Filter */}
      <IosSegmentedControl<GamePlatform | "ALL">
        value={platformFilter}
        onChange={setPlatformFilter}
        className="w-full"
        options={[
          { id: "ALL", label: isEn ? "All" : "Tất cả" },
          { id: "RIOT_GAMES", label: "Riot" },
          { id: "STEAM", label: "Steam" },
          { id: "EPIC_GAMES", label: "Epic" },
          { id: "HOYOVERSE", label: "HoYo" },
        ]}
      />

      {gameLastResult && (
        <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
          <IosAppIcon color="green">
            <CheckCircle2 className="h-4 w-4" />
          </IosAppIcon>
          <div className="min-w-0 flex-1">
            <p className="text-[14px] font-semibold text-[var(--text-primary)]">
              {isEn
                ? `Moved ${formatBytes(gameLastResult.bytesMoved)} successfully`
                : `Đã chuyển xong ${formatBytes(gameLastResult.bytesMoved)}`}
            </p>
            <p className="truncate text-[12.5px] text-[var(--text-secondary)]">
              {gameLastResult.newPath}
            </p>
          </div>
        </div>
      )}

      {/* Clean Game Cards */}
      <div className="space-y-3">
        {filteredGames.length === 0 ? (
          <div className="surface-card rounded-2xl py-10 text-center text-[14px] text-[var(--text-secondary)]">
            {gameBusy
              ? isEn
                ? "Scanning installed games..."
                : "Đang tìm game đã cài trên máy..."
              : isEn
                ? "No games found for this launcher."
                : "Chưa phát hiện game thuộc nền tảng này."}
          </div>
        ) : (
          filteredGames.map((g) => {
            const blocked = g.recommendedStrategy === "BLOCKED_ANTICHEAT";
            const singleDrive =
              g.recommendedStrategy === "IN_PLACE_WOF_COMPRESS" || !destRoot;
            return (
              <div
                key={g.id}
                className="surface-card rounded-2xl p-5 space-y-3.5"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="flex min-w-0 items-center gap-3.5">
                    <IosAppIcon color="indigo">
                      <Gamepad2 className="h-4 w-4" />
                    </IosAppIcon>
                    <div className="min-w-0">
                      <h3 className="truncate text-[15.5px] font-semibold text-[var(--text-primary)]">
                        {g.title}
                      </h3>
                      <p className="text-[12.5px] text-[var(--text-secondary)]">
                        {PLATFORM_LABEL[g.platform]} ·{" "}
                        {isEn ? "Drive" : "Ổ"} {g.driveLetter}
                        {g.anticheatName ? ` · ${g.anticheatName}` : ""}
                      </p>
                    </div>
                  </div>
                  <span className="shrink-0 text-[15px] font-semibold tabular-nums text-[var(--text-primary)]">
                    {formatBytes(g.sizeBytes)}
                  </span>
                </div>

                {g.advisories.length > 0 && (
                  <div className="space-y-1.5">
                    {g.advisories.slice(0, 2).map((adv, idx) => (
                      <div
                        key={`${g.id}-${adv.code}-${idx}`}
                        className={cn(
                          "flex items-start gap-2 rounded-xl px-3 py-2 text-[12.5px]",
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

                <div className="flex flex-wrap items-center gap-2.5 pt-1">
                  {!singleDrive ? (
                    <button
                      type="button"
                      disabled={blocked || gameBusy || !gameToken}
                      onClick={() => void handleMoveGame(g)}
                      className="btn-ios-primary px-5 py-2 text-[13.5px]"
                    >
                      {isEn ? "Move to Target Drive" : "Chuyển sang ổ mới"}
                    </button>
                  ) : null}

                  <button
                    type="button"
                    disabled={blocked || gameBusy}
                    onClick={() => {
                      setCockpitSubTab("optimize");
                      void inspectCompactorFolder(g.installPath);
                    }}
                    className={cn(
                      singleDrive ? "btn-ios-primary" : "btn-ios-secondary",
                      "inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
                    )}
                  >
                    <Archive className="h-3.5 w-3.5" />
                    <span>
                      {isEn ? "Compress on C:" : "Nén tại chỗ trên C:"}
                    </span>
                  </button>

                  <button
                    type="button"
                    onClick={() => void api.openPathInExplorer(g.installPath)}
                    className="ml-auto inline-flex items-center gap-1 text-[12.5px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)] transition"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    <span>{isEn ? "Open" : "Mở thư mục"}</span>
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
