import { useCallback, useMemo, useState } from "react";
import {
  Archive,
  Bot,
  CheckCircle2,
  Cpu,
  FolderKanban,
  FolderOpen,
  Lock,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
  Zap,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSegmentedControl,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api } from "../lib/tauri";
import type {
  AiCleanExecutionReport,
  AiCleanMode,
  AiEcosystem,
  AiFootprintItem,
  SignedAiFootprintReport,
} from "../types";

type ViewMode = "ecosystem" | "project";
type TierFilter = "all" | "green" | "amber";

const ECOSYSTEM_META: Record<
  AiEcosystem,
  { vi: string; en: string; order: number }
> = {
  ANTIGRAVITY_GEMINI: {
    vi: "Antigravity & Gemini AI Agent",
    en: "Antigravity & Gemini AI Agent",
    order: 1,
  },
  CURSOR_IDE: { vi: "Cursor AI IDE", en: "Cursor AI IDE", order: 2 },
  WINDSURF_IDE: { vi: "Windsurf AI IDE", en: "Windsurf AI IDE", order: 3 },
  VS_CODE_AI: {
    vi: "VS Code (Copilot / Cline / Roo)",
    en: "VS Code (Copilot / Cline / Roo)",
    order: 4,
  },
  CLAUDE_CODE: { vi: "Claude Code CLI", en: "Claude Code CLI", order: 5 },
  PLAYWRIGHT_MCP: {
    vi: "Playwright & MCP Runners",
    en: "Playwright & MCP Runners",
    order: 6,
  },
  PACKAGE_CACHE: {
    vi: "Bộ đệm gói Cargo / Python uv",
    en: "Cargo / Python uv Package Caches",
    order: 7,
  },
  PROJECT_BUILD: {
    vi: "Dự án Code (target / node_modules / .venv)",
    en: "Project Builds (target / node_modules / .venv)",
    order: 8,
  },
};

export function AiCleanerPage() {
  const isEn = useLanguage() === "en";

  const [signed, setSigned] = useState<SignedAiFootprintReport | null>(null);
  const [scanning, setScanning] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [viewMode, setViewMode] = useState<ViewMode>("ecosystem");
  const [tierFilter, setTierFilter] = useState<TierFilter>("all");
  const [staleDays, setStaleDays] = useState<number>(14);
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [lastResult, setLastResult] = useState<AiCleanExecutionReport | null>(
    null
  );
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const runScan = useCallback(
    async (days = staleDays) => {
      setScanning(true);
      setErrorMsg(null);
      try {
        const res = await api.scanAiCodingFootprint(null, days);
        setSigned(res);
        // Pre-select ONLY verified GreenSafe + unlocked items
        const defaults = res.report.items
          .filter((i) => i.recommendedDefault && !i.isActiveLocked)
          .map((i) => i.path);
        setSelectedPaths(defaults);
      } catch (err) {
        setErrorMsg(err instanceof Error ? err.message : String(err));
      } finally {
        setScanning(false);
      }
    },
    [staleDays]
  );

  const report = signed?.report ?? null;

  const filteredItems = useMemo(() => {
    if (!report) return [];
    return report.items.filter((item) => {
      if (tierFilter === "green") return item.tier === "GREEN_SAFE";
      if (tierFilter === "amber") return item.tier === "AMBER_REVIEW";
      return true;
    });
  }, [report, tierFilter]);

  const groupedSections = useMemo(() => {
    const map = new Map<
      string,
      { key: string; title: string; subtitle?: string; order: number; items: AiFootprintItem[]; totalBytes: number }
    >();

    for (const item of filteredItems) {
      if (viewMode === "ecosystem") {
        const meta = ECOSYSTEM_META[item.ecosystem];
        const key = item.ecosystem;
        const existing = map.get(key);
        if (existing) {
          existing.items.push(item);
          existing.totalBytes += item.sizeBytes;
        } else {
          map.set(key, {
            key,
            title: isEn ? meta.en : meta.vi,
            order: meta.order,
            items: [item],
            totalBytes: item.sizeBytes,
          });
        }
      } else {
        const projKey = item.projectName || (isEn ? "Global AI & Tool Caches" : "Bộ đệm AI & Công cụ toàn máy");
        const existing = map.get(projKey);
        if (existing) {
          existing.items.push(item);
          existing.totalBytes += item.sizeBytes;
        } else {
          map.set(projKey, {
            key: projKey,
            title: projKey,
            subtitle: item.projectRoot ?? undefined,
            order: item.projectName ? 1 : 2,
            items: [item],
            totalBytes: item.sizeBytes,
          });
        }
      }
    }

    const list = Array.from(map.values());
    if (viewMode === "ecosystem") {
      list.sort((a, b) => b.totalBytes - a.totalBytes || a.order - b.order);
    } else {
      list.sort((a, b) => b.totalBytes - a.totalBytes);
    }
    return list;
  }, [filteredItems, viewMode, isEn]);

  const selectedItems = useMemo(() => {
    if (!report) return [];
    const set = new Set(selectedPaths);
    return report.items.filter((i) => set.has(i.path));
  }, [report, selectedPaths]);

  const selectedBytes = useMemo(
    () => selectedItems.reduce((acc, i) => acc + i.sizeBytes, 0),
    [selectedItems]
  );

  const canCompressSelected = useMemo(
    () =>
      selectedItems.length > 0 && selectedItems.every((i) => i.canCompressWof),
    [selectedItems]
  );

  const canFastPurgeSelected = useMemo(
    () =>
      selectedItems.length > 0 && selectedItems.every((i) => i.allowFastPurge),
    [selectedItems]
  );

  const togglePath = (path: string, locked: boolean) => {
    if (locked) return;
    setSelectedPaths((prev) =>
      prev.includes(path) ? prev.filter((x) => x !== path) : [...prev, path]
    );
  };

  const selectAllGreen = () => {
    if (!report) return;
    setSelectedPaths(
      report.items
        .filter((i) => i.tier === "GREEN_SAFE" && !i.isActiveLocked)
        .map((i) => i.path)
    );
  };

  const handleClean = async (mode: AiCleanMode) => {
    if (!signed || selectedPaths.length === 0 || cleaning) return;
    setCleaning(true);
    setErrorMsg(null);
    setLastResult(null);
    try {
      const res = await api.cleanAiCodingItems(
        selectedPaths,
        mode,
        signed.actionToken
      );
      setLastResult(res);
      await runScan(staleDays);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setCleaning(false);
    }
  };

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="xray"
        state={scanning || cleaning ? "scanning" : "idle"}
        eyebrow={
          isEn
            ? "Exclusive Pure-Rust AI Cleaner · 3-Tier Red-Block AI Guard"
            : "Độc quyền thuần Rust · Lá chắn Đỏ bảo vệ Bí mật & Phiên AI"
        }
        title={
          isEn
            ? "AI Vibe-Coding & Project Deep Cleaner"
            : "Dọn Rác AI Coding & Dự án Code"
        }
        subtitle={
          isEn
            ? "Deep-audits Antigravity/Gemini, Cursor, Windsurf, VS Code, Claude Code, Playwright & Rust/Node/Python builds — hard-blocking .env, API keys, MCP configs & active <24h chats."
            : "Quét sâu Antigravity/Gemini, Cursor, Windsurf, VS Code, Claude Code, Playwright và thư mục build dự án — khóa cứng bảo vệ .env, API key, MCP config & phiên AI đang chạy (<24h)."
        }
        actions={
          <div className="flex flex-wrap items-center gap-2">
            {scanning ? (
              <button
                type="button"
                onClick={() => void api.cancelAiCodingScan()}
                className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[9px] px-3.5 py-2 text-[12.5px] font-semibold"
              >
                {isEn ? "Stop Scan" : "Dừng quét"}
              </button>
            ) : (
              <button
                type="button"
                disabled={cleaning}
                onClick={() => void runScan(staleDays)}
                className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-4 py-2 text-[12.5px] font-semibold disabled:opacity-45"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                {report
                  ? isEn
                    ? "Rescan AI Footprint"
                    : "Quét lại toàn hệ thống"
                  : isEn
                    ? "Scan AI & Projects Now"
                    : "Quét rác AI & Dự án ngay"}
              </button>
            )}
          </div>
        }
      />

      {errorMsg && (
        <div className="surface-card rounded-[12px] bg-[var(--warn-soft)] px-4 py-3 text-[12.5px] font-medium text-[var(--warn)]">
          ● {errorMsg}
        </div>
      )}

      {lastResult && (
        <div className="surface-card flex items-center justify-between gap-3 rounded-[12px] bg-[var(--ok-soft)] px-4 py-3 text-[12.5px] font-medium text-[var(--ok)]">
          <div className="flex items-center gap-2">
            <CheckCircle2 className="h-4 w-4 shrink-0" />
            <span>{isEn ? lastResult.messageEn : lastResult.messageVi}</span>
          </div>
          <span className="font-mono text-[11.5px] tabular-nums">
            {lastResult.durationMs} ms
          </span>
        </div>
      )}

      {!report && !scanning && (
        <MascotEmptyState
          variant="xray"
          title={
            isEn
              ? "Find 15–120 GB hidden inside AI IDEs & idle code projects"
              : "Khám phá hàng chục GB rác ẩn trong IDE AI & dự án cũ"
          }
          description={
            isEn
              ? "Separates rebuildable caches & old Playwright/AI dumps (Green) from active projects (Amber) while strictly shielding .env, credentials, .git, and active <24h AI sessions (Red-Block)."
              : "Tự tách rõ rác tái tạo an toàn (Tầng Xanh) khỏi dự án đang dùng (Tầng Vàng), đồng thời khóa cứng tuyệt đối .env, API key, cấu hình MCP, .git và phiên chat AI <24h (Tầng Đỏ)."
          }
          highlights={
            isEn
              ? [
                  "Antigravity · Cursor · Claude · Playwright",
                  "True project idle age (src/.git mtime)",
                  "Recycle Bin or In-Place NTFS WOF Compression",
                ]
              : [
                  "Antigravity · Cursor · Claude · Playwright",
                  "Tính ngày nhàn rỗi thực từ mã nguồn & .git",
                  "Đưa vào Thùng rác hoặc Nén WOF không xóa file",
                ]
          }
        />
      )}

      {report && (
        <>
          {/* Summary KPI Strip + Red-Block Proof */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div className="surface-card rounded-[13px] p-4">
              <p className="text-[12px] font-medium text-[var(--text-secondary)]">
                {isEn ? "Total Reclaimable" : "Tổng dung lượng phát hiện"}
              </p>
              <p className="mt-1 font-mono text-[22px] font-bold tracking-tight text-[var(--text-primary)] tabular-nums">
                {formatBytes(report.totalReclaimableBytes)}
              </p>
              <p className="mt-1 text-[11.5px] text-[var(--text-muted)]">
                {report.items.length} {isEn ? "items" : "mục"} ·{" "}
                {report.durationMs} ms
              </p>
            </div>

            <div className="surface-card rounded-[13px] p-4">
              <p className="text-[12px] font-medium text-[var(--ok)]">
                ● {isEn ? "Green Safe (100% Rebuildable)" : "Tầng Xanh (An toàn 100%)"}
              </p>
              <p className="mt-1 font-mono text-[22px] font-bold tracking-tight text-[var(--ok)] tabular-nums">
                {formatBytes(report.greenSafeBytes)}
              </p>
              <p className="mt-1 text-[11.5px] text-[var(--text-muted)]">
                {isEn
                  ? "Orphan workspaces, old Playwright, incremental & AI dumps"
                  : "Workspace mồ côi, Playwright cũ, incremental & tệp tạm AI"}
              </p>
            </div>

            <div className="surface-card rounded-[13px] p-4">
              <p className="text-[12px] font-medium text-[var(--accent)]">
                ● {isEn ? "Red-Block AI Guard Active" : "Lá chắn Đỏ đã bảo vệ"}
              </p>
              <p className="mt-1 font-mono text-[22px] font-bold tracking-tight text-[var(--text-primary)] tabular-nums">
                {report.protectedSummary.protectedItemsSkipped}{" "}
                <span className="text-[13px] font-medium text-[var(--text-secondary)]">
                  {isEn ? "shielded" : "mục khóa cứng"}
                </span>
              </p>
              <p className="mt-1 truncate text-[11.5px] text-[var(--text-muted)]">
                {report.protectedSummary.activeSessionsProtected > 0
                  ? isEn
                    ? `${report.protectedSummary.activeSessionsProtected} active <24h AI session(s) untouched`
                    : `Giữ nguyên ${report.protectedSummary.activeSessionsProtected} phiên AI đang chạy (<24h)`
                  : isEn
                    ? ".env, API keys, MCP & .git strictly locked"
                    : "Khóa cứng .env, API key, MCP & .git"}
              </p>
            </div>
          </div>

          {/* Red-Block Examples Proof Strip */}
          {report.protectedSummary.redBlockExamples.length > 0 && (
            <div className="surface-card flex flex-wrap items-center gap-2 rounded-[12px] px-4 py-2.5 text-[11.5px] text-[var(--text-secondary)]">
              <ShieldCheck className="h-4 w-4 shrink-0 text-[var(--ok)]" />
              <span className="font-semibold text-[var(--text-primary)]">
                {isEn ? "Shielded untouched:" : "Đã tự động bỏ qua an toàn:"}
              </span>
              {report.protectedSummary.redBlockExamples.map((ex) => (
                <span
                  key={ex}
                  className="rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]"
                >
                  {ex}
                </span>
              ))}
            </div>
          )}

          {/* Controls Bar: View Mode + Tier Filter + Stale Days + Actions */}
          <div className="surface-card flex flex-col gap-3 rounded-[13px] p-3.5">
            <div className="flex flex-wrap items-center justify-between gap-2.5">
              <div className="flex flex-wrap items-center gap-2">
                <IosSegmentedControl<ViewMode>
                  value={viewMode}
                  onChange={setViewMode}
                  options={[
                    {
                      id: "ecosystem",
                      label: isEn ? "By AI Tool" : "Theo Công cụ AI",
                    },
                    {
                      id: "project",
                      label: isEn ? "By Project" : "Theo Dự án",
                    },
                  ]}
                />

                <IosSegmentedControl<TierFilter>
                  value={tierFilter}
                  onChange={setTierFilter}
                  options={[
                    { id: "all", label: isEn ? "All" : "Tất cả" },
                    { id: "green", label: isEn ? "Green Safe" : "Tầng Xanh" },
                    { id: "amber", label: isEn ? "Amber Review" : "Tầng Vàng" },
                  ]}
                />
              </div>

              <div className="flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
                <span>{isEn ? "Idle threshold:" : "Ngưỡng dự án cũ:"}</span>
                <select
                  value={staleDays}
                  onChange={(e) => {
                    const next = Number(e.target.value);
                    setStaleDays(next);
                    void runScan(next);
                  }}
                  className="rounded-[7px] bg-[var(--fill-tertiary)] px-2 py-1 text-[12px] font-semibold text-[var(--text-primary)] focus:outline-none"
                >
                  <option value={7}>7 {isEn ? "days" : "ngày"}</option>
                  <option value={14}>14 {isEn ? "days" : "ngày"}</option>
                  <option value={30}>30 {isEn ? "days" : "ngày"}</option>
                </select>
                <button
                  type="button"
                  onClick={selectAllGreen}
                  className="btn-ios-secondary rounded-[7px] px-2.5 py-1 text-[11.5px] font-semibold"
                >
                  {isEn ? "Select Green" : "Chọn Tầng Xanh"}
                </button>
                <button
                  type="button"
                  onClick={() => setSelectedPaths([])}
                  className="btn-ios-secondary rounded-[7px] px-2.5 py-1 text-[11.5px]"
                >
                  {isEn ? "Clear" : "Bỏ chọn"}
                </button>
              </div>
            </div>

            {/* Action Execution Footer */}
            <div className="flex flex-wrap items-center justify-between gap-2.5 border-t border-[var(--border-subtle)] pt-3">
              <div className="text-[12.5px] text-[var(--text-secondary)]">
                {isEn ? "Selected:" : "Đang chọn:"}{" "}
                <strong className="font-mono text-[var(--text-primary)] tabular-nums">
                  {selectedItems.length} {isEn ? "item(s)" : "mục"} ·{" "}
                  {formatBytes(selectedBytes)}
                </strong>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                {canCompressSelected && (
                  <button
                    type="button"
                    disabled={cleaning}
                    onClick={() => void handleClean("COMPRESS_WOF")}
                    className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[9px] px-3 py-1.5 text-[12px] font-semibold text-[var(--accent)] disabled:opacity-45"
                    title={
                      isEn
                        ? "Compress in place with NTFS WOF XPRESS8K — keeps project working while saving 35–55% disk"
                        : "Nén trong suốt NTFS WOF ngay tại chỗ — giữ nguyên 100% dự án đang chạy, tiết kiệm 35–55% dung lượng"
                    }
                  >
                    <Archive className="h-3.5 w-3.5" />
                    {isEn ? "Compress WOF (Keep)" : "Nén WOF tại chỗ"}
                  </button>
                )}

                {canFastPurgeSelected && (
                  <button
                    type="button"
                    disabled={cleaning}
                    onClick={() => void handleClean("PURGE_BUILD")}
                    className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[9px] px-3 py-1.5 text-[12px] font-semibold disabled:opacity-45"
                    title={
                      isEn
                        ? "Fast parallel Win32 delete for giant build folders (bypasses Recycle Bin)"
                        : "Xóa nhanh song song bằng lõi Rust cho thư mục build hàng chục nghìn file"
                    }
                  >
                    <Zap className="h-3.5 w-3.5 text-[var(--warn)]" />
                    {isEn ? "Fast Build Purge" : "Xóa nhanh Build"}
                  </button>
                )}

                <button
                  type="button"
                  disabled={cleaning || selectedPaths.length === 0}
                  onClick={() => void handleClean("RECYCLE")}
                  className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-3.5 py-1.5 text-[12.5px] font-semibold disabled:opacity-45"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {cleaning
                    ? isEn
                      ? "Cleaning..."
                      : "Đang xử lý..."
                    : isEn
                      ? `Move to Recycle Bin (${formatBytes(selectedBytes)})`
                      : `Đưa vào Thùng rác (${formatBytes(selectedBytes)})`}
                </button>
              </div>
            </div>
          </div>

          {/* Grouped Item Sections */}
          {groupedSections.length === 0 ? (
            <div className="surface-card flex items-center gap-2.5 rounded-[12px] px-4 py-6 text-[13px] text-[var(--text-secondary)]">
              <Sparkles className="h-4.5 w-4.5 text-[var(--ok)]" />
              <span>
                {isEn
                  ? "No items match the current filter — your AI workspace is super clean!"
                  : "Không có mục nào khớp bộ lọc — không gian AI Coding của bạn rất gọn gàng!"}
              </span>
            </div>
          ) : (
            groupedSections.map((group) => (
              <IosSection
                key={group.key}
                title={`${group.title} · ${formatBytes(group.totalBytes)}`}
                footer={group.subtitle}
              >
                {group.items.map((item) => {
                  const checked = selectedPaths.includes(item.path);
                  const isGreen = item.tier === "GREEN_SAFE";
                  return (
                    <IosListRow
                      key={item.id}
                      icon={
                        item.isActiveLocked ? (
                          <Lock className="h-[16px] w-[16px] text-[var(--warn)]" />
                        ) : item.ecosystem === "PROJECT_BUILD" ? (
                          <FolderKanban
                            className={cn(
                              "h-[16px] w-[16px]",
                              isGreen ? "text-[var(--ok)]" : "text-[var(--warn)]"
                            )}
                          />
                        ) : item.ecosystem === "ANTIGRAVITY_GEMINI" ||
                          item.ecosystem === "CLAUDE_CODE" ? (
                          <Bot
                            className={cn(
                              "h-[16px] w-[16px]",
                              isGreen ? "text-[var(--ok)]" : "text-[var(--warn)]"
                            )}
                          />
                        ) : (
                          <Cpu
                            className={cn(
                              "h-[16px] w-[16px]",
                              isGreen ? "text-[var(--ok)]" : "text-[var(--warn)]"
                            )}
                          />
                        )
                      }
                      title={
                        <span className="flex flex-wrap items-center gap-2">
                          <span>{item.title}</span>
                          <span
                            className={cn(
                              "rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                              item.isActiveLocked
                                ? "bg-[var(--warn-soft)] text-[var(--warn)]"
                                : isGreen
                                  ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                                  : "bg-[var(--warn-soft)] text-[var(--warn)]"
                            )}
                          >
                            {item.isActiveLocked
                              ? isEn
                                ? "In Use"
                                : "Đang mở"
                              : isGreen
                                ? isEn
                                  ? "Green Safe"
                                  : "Tầng Xanh"
                                : isEn
                                  ? "Review"
                                  : "Tầng Vàng"}
                          </span>
                          {item.canCompressWof && (
                            <span className="rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--text-secondary)]">
                              WOF
                            </span>
                          )}
                        </span>
                      }
                      subtitle={
                        <span className="block space-y-0.5">
                          <span className="block text-[12px] text-[var(--text-secondary)]">
                            {isEn ? item.reasonEn : item.reasonVi}
                          </span>
                          <span className="block truncate font-mono text-[11px] text-[var(--text-muted)]">
                            {item.path} · {item.fileCount.toLocaleString()}{" "}
                            {isEn ? "files" : "tệp"} ·{" "}
                            {item.lastActiveDays === 0
                              ? isEn
                                ? "today"
                                : "hôm nay"
                              : isEn
                                ? `${item.lastActiveDays}d ago`
                                : `${item.lastActiveDays} ngày trước`}
                          </span>
                        </span>
                      }
                      onClick={() => togglePath(item.path, item.isActiveLocked)}
                      trailing={
                        <div className="flex shrink-0 items-center gap-2.5">
                          <span className="font-mono text-[12.5px] font-semibold text-[var(--text-primary)] tabular-nums">
                            {formatBytes(item.sizeBytes)}
                          </span>
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              void api.openPathInExplorer(item.path);
                            }}
                            className="btn-ios-secondary rounded-[7px] p-1 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                            title={isEn ? "Open in Explorer" : "Mở trong Explorer"}
                          >
                            <FolderOpen className="h-3.5 w-3.5" />
                          </button>
                          {item.isActiveLocked ? (
                            <ShieldAlert className="h-4 w-4 text-[var(--warn)]" />
                          ) : (
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() =>
                                togglePath(item.path, item.isActiveLocked)
                              }
                              onClick={(e) => e.stopPropagation()}
                              className="h-4 w-4 cursor-pointer accent-[var(--accent)]"
                              aria-label={item.title}
                            />
                          )}
                        </div>
                      }
                    />
                  );
                })}
              </IosSection>
            ))
          )}
        </>
      )}
    </div>
  );
}
