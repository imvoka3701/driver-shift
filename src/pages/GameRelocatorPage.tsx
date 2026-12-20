import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Archive,
  ArrowRight,
  CheckCircle2,
  FolderOpen,
  Gamepad2,
  History,
  Loader2,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Square,
  XCircle,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import {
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

function normalizeWinPath(p: string): string {
  return p.trim().replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();
}

function drivePrefix(p: string): string {
  const m = p.trim().match(/^([a-zA-Z]):/);
  return m ? `${m[1].toUpperCase()}:` : "";
}

export function GameRelocatorPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const drives = useAppStore((s) => s.drives);
  const targetRoot = useAppStore((s) => s.targetRoot);
  const gameReport = useAppStore((s) => s.gameReport);
  const gameToken = useAppStore((s) => s.gameToken);
  const gameBusy = useAppStore((s) => s.gameBusy);
  const gameMovingId = useAppStore((s) => s.gameMovingId);
  const gameLastResult = useAppStore((s) => s.gameLastResult);
  const gameLastError = useAppStore((s) => s.gameLastError);
  const gameFilterQuery = useAppStore((s) => s.gameFilterQuery);
  const discoverGames = useAppStore((s) => s.discoverGames);
  const cancelActiveGameOp = useAppStore((s) => s.cancelActiveGameOp);
  const relocateGame = useAppStore((s) => s.relocateGame);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const setVaultSubTab = useAppStore((s) => s.setVaultSubTab);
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
    <div className="space-y-5">
      <PageMascotHero
        variant="games"
        state={gameBusy ? "scanning" : gameLastResult ? "done" : "idle"}
        eyebrow={
          isEn
            ? "Native Launcher Sync · Anti-Cheat Shielded"
            : "Đồng bộ Launcher gốc · Bảo vệ Anti-Cheat"
        }
        title={isEn ? "Move Games Safely" : "Chuyển Game sang ổ khác"}
        subtitle={
          isEn
            ? "Relocate Riot (VALORANT, LoL), Steam, Epic & HoYoverse libraries without re-downloading — Riot Vanguard always stays untouched on C:."
            : "Chuyển bộ dữ liệu game Riot, Steam, Epic & HoYoverse không cần tải lại — luôn giữ nguyên Riot Vanguard trên ổ C: và xác minh BLAKE3."
        }
        actions={
          gameBusy ? (
            <button
              type="button"
              onClick={() => void cancelActiveGameOp()}
              className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger-soft)] px-3.5 py-2 text-[12.5px] font-semibold text-[var(--danger)]"
            >
              <Square className="h-3.5 w-3.5" />
              <span>{isEn ? "Stop" : "Dừng"}</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void discoverGames()}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              <span>{isEn ? "Rescan" : "Quét lại"}</span>
            </button>
          )
        }
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <IosSegmentedControl<GamePlatform | "ALL">
            value={platformFilter}
            onChange={setPlatformFilter}
            options={[
              { id: "ALL", label: isEn ? "All" : "Tất cả" },
              { id: "RIOT_GAMES", label: "Riot" },
              { id: "STEAM", label: "Steam" },
              { id: "EPIC_GAMES", label: "Epic" },
              { id: "HOYOVERSE", label: "HoYo" },
            ]}
          />
          <span className="text-[12px] text-[var(--text-secondary)]">
            <span className="font-semibold text-[var(--ok)]">● </span>
            {isEn
              ? `${filteredGames.length} game(s) ready · Zero re-download`
              : `${filteredGames.length} tựa game sẵn sàng · Không tải lại dữ liệu`}
          </span>
        </div>
      </PageMascotHero>

      {/* Calm Destination & Safety Settings Card */}
      <IosSection>
        <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5">
          <div className="min-w-0 flex-1">
            <p className="text-[13.5px] font-medium text-[var(--text-primary)]">
              {isEn ? "Destination Folder" : "Thư mục lưu Game mới"}
            </p>
            <p className="truncate font-mono text-[12px] text-[var(--text-secondary)]">
              {destRoot ||
                (isEn
                  ? "No secondary NTFS drive — use In-Place Compress below"
                  : "Chưa có ổ NTFS phụ — dùng Nén tại chỗ trên ổ C:")}
            </p>
          </div>
          <button
            type="button"
            onClick={() => void handlePickDest()}
            className="btn-ios-secondary rounded-[8px] px-3.5 py-1.5 text-[12.5px]"
          >
            {isEn ? "Change" : "Chọn ổ"}
          </button>
        </div>

        <div className="flex items-center justify-between gap-3 px-4 py-3.5">
          <div>
            <p className="text-[13.5px] font-medium text-[var(--text-primary)]">
              {isEn ? "Keep temporary backup" : "Giữ bản gốc tạm cho đến khi vào game xong"}
            </p>
            <p className="text-[12px] text-[var(--text-secondary)]">
              {isEn
                ? "Keeps original folder renamed until you confirm the game launches"
                : "Đổi tên thư mục cũ dự phòng để bạn yên tâm tuyệt đối"}
            </p>
          </div>
          <IosSwitch checked={keepBackup} onChange={setKeepBackup} />
        </div>
      </IosSection>

      {gameLastError && (
        <div className="surface-card flex items-start gap-3 rounded-[12px] bg-[var(--danger-soft)] px-4 py-3.5 text-[var(--danger)]">
          <XCircle className="mt-0.5 h-5 w-5 shrink-0" />
          <div className="min-w-0 flex-1 space-y-0.5">
            <p className="text-[13.5px] font-semibold">
              {isEn ? "Could not move game" : "Không thể chuyển game"}
            </p>
            <p className="text-[12.5px] opacity-90">{gameLastError}</p>
          </div>
          <button
            type="button"
            onClick={() => {
              setActiveTab("vault");
              setVaultSubTab("history");
            }}
            className="shrink-0 text-[12px] font-semibold underline hover:opacity-80"
          >
            {isEn ? "View History" : "Xem Lịch sử"}
          </button>
        </div>
      )}

      {gameLastResult && (
        <div className="surface-card rounded-[12px] p-4 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex min-w-0 items-center gap-3">
              <CheckCircle2 className="h-5 w-5 shrink-0 text-[var(--ok)]" />
              <div className="min-w-0">
                <p className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `Moved ${formatBytes(gameLastResult.bytesMoved)} (${gameLastResult.filesVerifiedBlake3.toLocaleString()} files BLAKE3 verified)`
                    : `Đã chuyển xong ${formatBytes(gameLastResult.bytesMoved)} (xác minh BLAKE3 ${gameLastResult.filesVerifiedBlake3.toLocaleString()} tệp)`}
                </p>
                <p className="mt-0.5 flex flex-wrap items-center gap-1.5 font-mono text-[11.5px] text-[var(--text-secondary)]">
                  <span className="truncate">{gameLastResult.oldPath}</span>
                  <ArrowRight className="h-3 w-3 shrink-0 text-[var(--accent)]" />
                  <span className="truncate font-semibold text-[var(--ok)]">
                    {gameLastResult.newPath}
                  </span>
                </p>
              </div>
            </div>

            <div className="flex shrink-0 items-center gap-2">
              {gameLastResult.keptBackupPath && (
                <button
                  type="button"
                  onClick={() => {
                    setActiveTab("vault");
                    setVaultSubTab("links");
                  }}
                  className="btn-ios-secondary inline-flex items-center gap-1.5 px-3 py-1.5 text-[12px]"
                >
                  <span>{isEn ? "Manage Backup" : "Dọn bản dự phòng"}</span>
                </button>
              )}
              <button
                type="button"
                onClick={() => {
                  setActiveTab("vault");
                  setVaultSubTab("history");
                }}
                className="btn-ios-secondary inline-flex items-center gap-1.5 px-3 py-1.5 text-[12px] text-[var(--accent)]"
              >
                <History className="h-3.5 w-3.5" />
                <span>{isEn ? "View History" : "Xem Lịch sử"}</span>
              </button>
            </div>
          </div>

          {gameLastResult.keptBackupPath && (
            <p className="truncate rounded-lg bg-[var(--bg-elevated)] px-3 py-1.5 font-mono text-[11.5px] text-[var(--text-muted)]">
              {isEn ? "Backup kept at: " : "Bản gốc dự phòng tạm: "}
              {gameLastResult.keptBackupPath}
            </p>
          )}
        </div>
      )}

      {/* Clean Game Cards */}
      <div className="space-y-3">
        {filteredGames.length === 0 ? (
          <MascotEmptyState
            variant="games"
            state={gameBusy ? "scanning" : "idle"}
            title={
              gameBusy
                ? isEn
                  ? "Scanning installed games..."
                  : "Đang tìm game đã cài trên máy..."
                : isEn
                  ? "No games detected for this launcher"
                  : "Chưa phát hiện game thuộc nền tảng này"
            }
            description={
              isEn
                ? "ShiftBot inspects Riot, Steam, Epic, and HoYoverse manifests natively so game libraries relocate cleanly without corrupting Anti-Cheat."
                : "ShiftBot đọc trực tiếp manifest của Riot, Steam, Epic và HoYoverse để chuyển game sạch sẽ mà không làm lỗi Anti-Cheat."
            }
          />
        ) : (
          filteredGames.map((g) => {
            const blocked = g.recommendedStrategy === "BLOCKED_ANTICHEAT";
            const singleDrive =
              g.recommendedStrategy === "IN_PLACE_WOF_COMPRESS" || !destRoot;
            const normInstall = normalizeWinPath(g.installPath);
            const normDest = normalizeWinPath(destRoot);
            const alreadyInDest =
              normDest.length > 0 &&
              (normInstall === normDest ||
                normInstall.startsWith(`${normDest}\\`));
            const destDrive = drivePrefix(destRoot);
            const srcDrive = g.driveLetter.toUpperCase();
            const sameDrive =
              Boolean(destDrive) &&
              destDrive === srcDrive &&
              !alreadyInDest;
            const isThisMoving = gameMovingId === g.id;

            return (
              <div
                key={g.id}
                className="surface-card rounded-[12px] p-4 space-y-3"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="flex min-w-0 items-start gap-3">
                    <Gamepad2 className="mt-0.5 h-5 w-5 shrink-0 text-[var(--accent)]" />
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                        <h3 className="truncate text-[15px] font-semibold text-[var(--text-primary)]">
                          {g.title}
                        </h3>
                        {alreadyInDest && (
                          <span className="text-[11.5px] font-semibold text-[var(--ok)]">
                            ● {isEn ? "At destination" : "Đang ở thư mục đích"}
                          </span>
                        )}
                      </div>
                      <p className="text-[12px] text-[var(--text-secondary)]">
                        {PLATFORM_LABEL[g.platform]} ·{" "}
                        {isEn ? "Drive" : "Ổ"} {g.driveLetter}
                        {g.anticheatName ? ` · ${g.anticheatName}` : ""}
                      </p>
                      <p
                        className="mt-0.5 truncate font-mono text-[11.5px] text-[var(--text-muted)]"
                        title={g.installPath}
                      >
                        {g.installPath}
                      </p>
                    </div>
                  </div>
                  <span className="shrink-0 text-[14.5px] font-bold tabular-nums text-[var(--text-primary)]">
                    {formatBytes(g.sizeBytes)}
                  </span>
                </div>

                {isThisMoving && (
                  <div className="flex items-center gap-2.5 rounded-xl bg-[var(--accent-soft)] px-3.5 py-2.5 text-[12.5px] font-medium text-[var(--accent)]">
                    <Loader2 className="h-4 w-4 shrink-0 animate-spin" />
                    <span>
                      {isEn
                        ? `Copying ${formatBytes(g.sizeBytes)} & verifying BLAKE3 checksums to ${destRoot}...`
                        : `Đang sao chép ${formatBytes(g.sizeBytes)} & xác minh toàn vẹn BLAKE3 sang ${destRoot}...`}
                    </span>
                  </div>
                )}

                {sameDrive && !isThisMoving && (
                  <p className="text-[11.5px] text-[var(--text-muted)]">
                    {isEn
                      ? `Already on drive ${srcDrive} — moving to ${destRoot} reorganizes folders on ${srcDrive} without freeing C:.`
                      : `Game đã nằm trên ổ ${srcDrive} — chuyển sang ${destRoot} sẽ đổi thư mục lưu trên cùng ổ ${srcDrive} (chọn ổ khác ở trên nếu muốn đổi ổ).`}
                  </p>
                )}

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
                      disabled={blocked || gameBusy || !gameToken || alreadyInDest}
                      onClick={() => void handleMoveGame(g)}
                      className="btn-ios-primary inline-flex items-center gap-1.5 px-5 py-2 text-[13.5px]"
                    >
                      {isThisMoving && (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      )}
                      <span>
                        {isThisMoving
                          ? isEn
                            ? "Moving..."
                            : "Đang chuyển..."
                          : alreadyInDest
                            ? isEn
                              ? `Already in ${destRoot}`
                              : "Đã ở thư mục đích"
                            : sameDrive
                              ? isEn
                                ? `Move to ${destRoot}`
                                : `Đổi sang thư mục mới (${srcDrive})`
                              : destDrive
                                ? isEn
                                  ? `Move ${srcDrive} → ${destDrive}`
                                  : `Chuyển ${srcDrive} → ${destDrive}`
                                : isEn
                                  ? "Move to Target Drive"
                                  : "Chuyển sang ổ mới"}
                      </span>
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
                      singleDrive || alreadyInDest
                        ? "btn-ios-primary"
                        : "btn-ios-secondary",
                      "inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
                    )}
                  >
                    <Archive className="h-3.5 w-3.5" />
                    <span>
                      {isEn
                        ? `Compress on ${g.driveLetter}`
                        : `Nén tại chỗ trên ${g.driveLetter}`}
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
