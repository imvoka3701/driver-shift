import { useMemo, useState } from "react";
import {
  Camera,
  CheckCircle2,
  FolderOpen,
  Image as ImageIcon,
  Images,
  Layers,
  MonitorSmartphone,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Square,
  Star,
  Trash2,
} from "lucide-react";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type {
  PhotoDuplicateGroup,
  PhotoItem,
  PhotoSimilarityLevel,
} from "../types";

type PhotoViewTab = "groups" | "blurry" | "screenshots";

export function PhotoDedupPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const bootstrap = useAppStore((s) => s.bootstrap);
  const report = useAppStore((s) => s.photoReport);
  const scanning = useAppStore((s) => s.photoScanning);
  const resolving = useAppStore((s) => s.photoResolving);
  const similarityLevel = useAppStore((s) => s.photoSimilarityLevel);
  const setSimilarityLevel = useAppStore((s) => s.setPhotoSimilarityLevel);
  const runPhotoScan = useAppStore((s) => s.runPhotoScan);
  const cancelPhotoScan = useAppStore((s) => s.cancelActivePhotoScan);
  const resolveSelectedPhotos = useAppStore((s) => s.resolveSelectedPhotos);

  const defaultRoot = bootstrap?.userProfilePath
    ? `${bootstrap.userProfilePath}\\Pictures`
    : "C:\\";
  const [rootInput, setRootInput] = useState(defaultRoot);
  const [viewTab, setViewTab] = useState<PhotoViewTab>("groups");
  const [customKeepers, setCustomKeepers] = useState<Record<string, string>>(
    {}
  );
  const [selectedStandalone, setSelectedStandalone] = useState<string[]>([]);

  const handleStartScan = async (
    overrideRoot?: string,
    overrideLevel?: PhotoSimilarityLevel
  ) => {
    const target = (overrideRoot ?? rootInput).trim() || defaultRoot;
    setRootInput(target);
    setCustomKeepers({});
    setSelectedStandalone([]);
    await runPhotoScan(target, overrideLevel ?? similarityLevel);
  };

  const handleBrowse = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select Photo Folder to Scan" : "Chọn thư mục ảnh cần quét trùng"
    );
    if (picked) {
      void handleStartScan(picked);
    }
  };

  const quickRoots = useMemo(() => {
    const u = bootstrap?.userProfilePath;
    if (!u) return [{ label: "C:\\", path: "C:\\" }];
    return [
      { label: isEn ? "Pictures" : "Ảnh (Pictures)", path: `${u}\\Pictures` },
      { label: "Downloads", path: `${u}\\Downloads` },
      { label: "Desktop", path: `${u}\\Desktop` },
      { label: isEn ? "User Profile" : "Toàn bộ User", path: u },
    ];
  }, [bootstrap?.userProfilePath, isEn]);

  const levels: {
    id: PhotoSimilarityLevel;
    vi: string;
    en: string;
    hintVi: string;
    hintEn: string;
  }[] = [
    {
      id: "EXACT_AND_RECOMPRESSED",
      vi: "Rất giống / Nén lại",
      en: "Exact & Recompressed",
      hintVi: "Trùng byte hoặc nén lại từ Zalo/JPG↔PNG",
      hintEn: "Exact bytes or Zalo/JPG↔PNG re-saves",
    },
    {
      id: "NEAR_DUPLICATE",
      vi: "Gần giống (Khuyên dùng)",
      en: "Near Duplicate (Recommended)",
      hintVi: "Resize, chỉnh sáng nhẹ, đổi định dạng",
      hintEn: "Resized, light edits, format swaps",
    },
    {
      id: "BURST_SHOTS",
      vi: "Chụp liên tiếp / Mờ",
      en: "Burst & Blurry",
      hintVi: "Ảnh chụp liên thanh, hơi lệch khung/nhòe",
      hintEn: "Burst sequences & slightly blurred shots",
    },
  ];

  const getKeeperPath = (g: PhotoDuplicateGroup) =>
    customKeepers[g.id] ??
    g.items.find((i) => i.recommendedKeep)?.path ??
    g.items[0]?.path ??
    "";

  const handleResolveGroup = async (
    g: PhotoDuplicateGroup,
    action: "RECYCLE_BIN" | "HARDLINK"
  ) => {
    const keeper = getKeeperPath(g);
    const dups = g.items
      .filter((i) => i.path !== keeper && !i.isProtectedReadonly)
      .map((i) => i.path);
    if (dups.length === 0) return;
    await resolveSelectedPhotos(keeper, dups, action);
  };

  const handleCleanAllGroupsToRecycle = async () => {
    if (!report || report.groups.length === 0) return;
    const allDups: string[] = [];
    for (const g of report.groups) {
      const keeper = getKeeperPath(g);
      for (const item of g.items) {
        if (item.path !== keeper && !item.isProtectedReadonly) {
          allDups.push(item.path);
        }
      }
    }
    if (allDups.length === 0) return;
    await resolveSelectedPhotos("", allDups, "RECYCLE_BIN");
  };

  const handleRecycleStandalone = async () => {
    if (selectedStandalone.length === 0) return;
    const res = await resolveSelectedPhotos("", selectedStandalone, "RECYCLE_BIN");
    if (res && res.processedCount > 0) {
      setSelectedStandalone([]);
    }
  };

  const toggleStandalone = (path: string) => {
    setSelectedStandalone((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path]
    );
  };

  const standaloneItems: PhotoItem[] = useMemo(() => {
    if (!report) return [];
    return viewTab === "blurry" ? report.blurryPhotos : report.screenshots;
  }, [report, viewTab]);

  return (
    <div className="space-y-4">
      {/* Header & Controls */}
      <section className="surface-card rounded-xl p-4 space-y-3.5">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--accent)]">
            <Images className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? "PERCEPTUAL PHOTO DEDUPLICATOR · dHash + 2D DCT pHash + EXIF"
                : "LỌC ẢNH TRÙNG & GẦN GIỐNG THUẦN RUST · dHash + pHash + EXIF"}
            </span>
          </div>
          <h2 className="mt-1 text-[18px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn
              ? "Find Duplicate, Resized, Recompressed & Blurry Photos Offline"
              : "Tìm ảnh trùng, ảnh nén Zalo/Facebook, ảnh resize & ảnh mờ"}
          </h2>
          <p className="mt-0.5 text-[12.5px] text-[var(--text-secondary)]">
            {isEn
              ? "Automatically ranks resolution, EXIF metadata & Laplacian sharpness to keep your crispiest original. Protected by Decompression Bomb Guards; all removals go to Recycle Bin."
              : "Tự động chấm điểm độ phân giải, EXIF gốc và độ nét Laplacian để gợi ý giữ ảnh đẹp nhất. Có khiên chống ảnh bom RAM; mọi ảnh dọn đều đưa vào Thùng rác."}
          </p>
        </div>

        {/* Root Picker */}
        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={rootInput}
            onChange={(e) => setRootInput(e.target.value)}
            placeholder={defaultRoot}
            className="min-w-[260px] flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
          <button
            type="button"
            disabled={scanning}
            onClick={() => void handleBrowse()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 text-[12.5px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span>{isEn ? "Browse..." : "Chọn thư mục..."}</span>
          </button>

          {scanning ? (
            <button
              type="button"
              onClick={() => void cancelPhotoScan()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--danger)]/50 bg-[var(--danger-soft)] px-4 py-2 text-[12.5px] font-semibold text-[var(--danger)] transition"
            >
              <Square className="h-3 w-3 fill-current" />
              <span>{isEn ? "Stop Scan" : "Hủy quét"}</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void handleStartScan()}
              className="btn-vermilion inline-flex items-center gap-2 rounded-lg px-4 py-2 text-[12.5px]"
            >
              <Sparkles className="h-3.5 w-3.5" />
              <span>{isEn ? "Scan Photos Now" : "Quét ảnh trùng ngay"}</span>
            </button>
          )}
        </div>

        {/* Quick Roots + Sensitivity Selector */}
        <div className="flex flex-wrap items-center justify-between gap-3 pt-0.5">
          <div className="flex flex-wrap items-center gap-1.5">
            {quickRoots.map((q) => (
              <button
                key={q.path}
                type="button"
                disabled={scanning}
                onClick={() => void handleStartScan(q.path)}
                className={cn(
                  "rounded-md border px-2.5 py-1 font-mono text-[11px] font-semibold transition",
                  rootInput.toLowerCase() === q.path.toLowerCase()
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {q.label}
              </button>
            ))}
          </div>

          <div className="inline-flex flex-wrap items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-1">
            {levels.map((lv) => {
              const active = similarityLevel === lv.id;
              return (
                <button
                  key={lv.id}
                  type="button"
                  disabled={scanning}
                  title={isEn ? lv.hintEn : lv.hintVi}
                  onClick={() => {
                    setSimilarityLevel(lv.id);
                    if (report) {
                      void handleStartScan(report.rootPath, lv.id);
                    }
                  }}
                  className={cn(
                    "rounded-md px-2.5 py-1 text-[11.5px] font-semibold transition",
                    active
                      ? "bg-[var(--bg-card)] text-[var(--text-primary)] border border-[var(--border-strong)]"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {isEn ? lv.en : lv.vi}
                </button>
              );
            })}
          </div>
        </div>
      </section>

      {scanning && (
        <div className="surface-card flex items-center justify-center gap-3 rounded-xl py-14 text-[13px] text-[var(--text-secondary)]">
          <RefreshCw className="h-4 w-4 animate-spin text-[var(--accent)]" />
          <span>
            {isEn
              ? "Computing 64-bit dHash/pHash, EXIF & Laplacian sharpness in parallel..."
              : "Đang tính dấu vân tay ảnh dHash/pHash, đọc EXIF và chấm độ nét đa luồng..."}
          </span>
        </div>
      )}

      {!scanning && report && (
        <>
          {/* Summary Stats + Global Smart Cleanup */}
          <section className="surface-card flex flex-wrap items-center justify-between gap-4 rounded-xl p-4">
            <div className="grid grid-cols-2 gap-5 sm:grid-cols-4">
              <div>
                <p className="font-mono text-[10.5px] uppercase text-[var(--text-muted)]">
                  {isEn ? "Scanned Photos" : "Ảnh đã quét"}
                </p>
                <p className="mt-0.5 font-mono text-[17px] font-bold tabular-nums text-[var(--text-primary)]">
                  {report.scannedImages.toLocaleString()}
                </p>
                <p className="font-mono text-[10.5px] text-[var(--text-muted)]">
                  {formatBytes(report.totalScannedBytes)} · {report.durationMs} ms
                </p>
              </div>
              <div>
                <p className="font-mono text-[10.5px] uppercase text-[var(--text-muted)]">
                  {isEn ? "Duplicate Groups" : "Cụm ảnh trùng"}
                </p>
                <p className="mt-0.5 font-mono text-[17px] font-bold tabular-nums text-[var(--accent)]">
                  {report.groups.length}
                </p>
                <p className="font-mono text-[10.5px] text-[var(--text-muted)]">
                  +{formatBytes(report.totalReclaimableBytes)}{" "}
                  {isEn ? "reclaimable" : "thu hồi được"}
                </p>
              </div>
              <div>
                <p className="font-mono text-[10.5px] uppercase text-[var(--text-muted)]">
                  {isEn ? "Blurry / Shots" : "Ảnh mờ / Chụp MH"}
                </p>
                <p className="mt-0.5 font-mono text-[17px] font-bold tabular-nums text-[var(--text-primary)]">
                  {report.blurryPhotos.length} / {report.screenshots.length}
                </p>
                <p className="font-mono text-[10.5px] text-[var(--text-muted)]">
                  {isEn ? "Reviewable" : "Sẵn sàng duyệt"}
                </p>
              </div>
              <div>
                <p className="font-mono text-[10.5px] uppercase text-[var(--text-muted)]">
                  {isEn ? "Bomb/Corrupt Skipped" : "Ảnh lỗi bỏ qua"}
                </p>
                <p className="mt-0.5 font-mono text-[17px] font-bold tabular-nums text-[var(--ok)]">
                  {report.skippedCorruptOrBomb}
                </p>
                <p className="font-mono text-[10.5px] text-[var(--text-muted)]">
                  {isEn ? "Isolated safely" : "Cô lập an toàn"}
                </p>
              </div>
            </div>

            {report.groups.length > 0 && (
              <button
                type="button"
                disabled={resolving}
                onClick={() => void handleCleanAllGroupsToRecycle()}
                className="btn-vermilion inline-flex items-center gap-2 rounded-lg px-4 py-2.5 text-[12.5px]"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>
                  {resolving
                    ? isEn
                      ? "Recycling duplicates..."
                      : "Đang đưa vào Thùng rác..."
                    : isEn
                      ? `Smart Recycle All Duplicates (+${formatBytes(report.totalReclaimableBytes)})`
                      : `Dọn nhanh toàn bộ bản trùng (+${formatBytes(report.totalReclaimableBytes)})`}
                </span>
              </button>
            )}
          </section>

          {/* View Tabs */}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] p-1">
              {[
                {
                  id: "groups" as const,
                  label: isEn ? "Duplicate Groups" : "Cụm ảnh trùng & gần giống",
                  count: report.groups.length,
                  icon: Images,
                },
                {
                  id: "blurry" as const,
                  label: isEn ? "Blurry Shots" : "Ảnh mờ / mất nét",
                  count: report.blurryPhotos.length,
                  icon: ImageIcon,
                },
                {
                  id: "screenshots" as const,
                  label: isEn ? "Screenshots" : "Ảnh chụp màn hình",
                  count: report.screenshots.length,
                  icon: MonitorSmartphone,
                },
              ].map((tab) => {
                const Icon = tab.icon;
                const active = viewTab === tab.id;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => {
                      setViewTab(tab.id);
                      setSelectedStandalone([]);
                    }}
                    className={cn(
                      "inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-[12px] font-semibold transition",
                      active
                        ? "bg-[var(--accent)] text-white"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    <Icon className="h-3.5 w-3.5" />
                    <span>{tab.label}</span>
                    <span
                      className={cn(
                        "rounded px-1.5 py-0.5 font-mono text-[10px] tabular-nums",
                        active
                          ? "bg-black/20 text-white"
                          : "bg-[var(--bg-elevated)] text-[var(--text-muted)]"
                      )}
                    >
                      {tab.count}
                    </span>
                  </button>
                );
              })}
            </div>

            {viewTab !== "groups" && selectedStandalone.length > 0 && (
              <button
                type="button"
                disabled={resolving}
                onClick={() => void handleRecycleStandalone()}
                className="btn-vermilion inline-flex items-center gap-1.5 rounded-lg px-3.5 py-2 text-[12px]"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>
                  {isEn
                    ? `Recycle ${selectedStandalone.length} Selected`
                    : `Đưa ${selectedStandalone.length} ảnh vào Thùng rác`}
                </span>
              </button>
            )}
          </div>

          {/* Groups View — Side-by-side visual comparison */}
          {viewTab === "groups" ? (
            report.groups.length === 0 ? (
              <div className="surface-card rounded-xl py-12 text-center">
                <ShieldCheck className="mx-auto h-7 w-7 text-[var(--ok)]" />
                <p className="mt-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? "No duplicate or visually similar photos found!"
                    : "Không tìm thấy cụm ảnh trùng hoặc gần giống nào!"}
                </p>
              </div>
            ) : (
              <div className="space-y-4">
                {report.groups.map((group) => {
                  const keeperPath = getKeeperPath(group);
                  return (
                    <section
                      key={group.id}
                      className="surface-card overflow-hidden rounded-xl"
                    >
                      <div className="hairline-b flex flex-wrap items-center justify-between gap-2 bg-[var(--bg-elevated)] px-4 py-2.5">
                        <div className="flex flex-wrap items-center gap-2">
                          <span
                            className={cn(
                              "rounded border px-2 py-0.5 font-mono text-[10.5px] font-bold",
                              group.matchKind === "EXACT_BYTE"
                                ? "border-[var(--ok)]/40 bg-[var(--ok-soft)] text-[var(--ok)]"
                                : "border-[var(--accent)]/40 bg-[var(--accent-soft)] text-[var(--accent)]"
                            )}
                          >
                            {group.matchKind === "EXACT_BYTE"
                              ? isEn
                                ? "100% EXACT BYTE"
                                : "KHỚP 100% BYTE"
                              : isEn
                                ? "VISUALLY SIMILAR"
                                : "ẢNH GẦN GIỐNG"}
                          </span>
                          <span className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                            {group.items.length}{" "}
                            {isEn ? "photos" : "ảnh"} ·{" "}
                            <span className="font-mono text-[var(--ok)]">
                              +{formatBytes(group.reclaimableBytes)}
                            </span>
                          </span>
                        </div>

                        <div className="flex flex-wrap items-center gap-2">
                          {group.canHardlinkAll && (
                            <button
                              type="button"
                              disabled={resolving}
                              onClick={() =>
                                void handleResolveGroup(group, "HARDLINK")
                              }
                              className="inline-flex items-center gap-1.5 rounded-md border border-[var(--ok)]/40 bg-[var(--ok-soft)] px-3 py-1 text-[11.5px] font-semibold text-[var(--ok)] hover:opacity-90 transition"
                            >
                              <Layers className="h-3.5 w-3.5" />
                              <span>
                                {isEn ? "Merge Hardlink" : "Gộp Hardlink"}
                              </span>
                            </button>
                          )}
                          <button
                            type="button"
                            disabled={resolving}
                            onClick={() =>
                              void handleResolveGroup(group, "RECYCLE_BIN")
                            }
                            className="inline-flex items-center gap-1.5 rounded-md border border-[var(--accent)]/50 bg-[var(--accent-soft)] px-3 py-1 text-[11.5px] font-semibold text-[var(--accent)] hover:opacity-90 transition"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                            <span>
                              {isEn
                                ? "Recycle Duplicates"
                                : "Đưa bản trùng vào Thùng rác"}
                            </span>
                          </button>
                        </div>
                      </div>

                      <div className="grid grid-cols-1 gap-3 p-4 sm:grid-cols-2 lg:grid-cols-3">
                        {group.items.map((item) => {
                          const isKeeper = item.path === keeperPath;
                          return (
                            <div
                              key={item.path}
                              className={cn(
                                "flex flex-col justify-between gap-2.5 rounded-lg border p-3 transition",
                                isKeeper
                                  ? "border-[var(--ok)]/60 bg-[var(--ok-soft)]/40"
                                  : "border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60"
                              )}
                            >
                              <div className="space-y-2">
                                <div className="relative flex h-36 items-center justify-center overflow-hidden rounded-md bg-black/40">
                                  {item.thumbnailDataUri ? (
                                    <img
                                      src={item.thumbnailDataUri}
                                      alt={item.name}
                                      className="max-h-full max-w-full object-contain"
                                    />
                                  ) : (
                                    <ImageIcon className="h-8 w-8 text-[var(--text-muted)]" />
                                  )}
                                  <span
                                    className={cn(
                                      "absolute top-2 left-2 inline-flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[10px] font-bold",
                                      isKeeper
                                        ? "bg-[var(--ok)] text-white"
                                        : "bg-black/70 text-white"
                                    )}
                                  >
                                    {isKeeper ? (
                                      <>
                                        <Star className="h-2.5 w-2.5 fill-current" />
                                        <span>
                                          {isEn ? "KEEP" : "GIỮ LẠI"}
                                        </span>
                                      </>
                                    ) : (
                                      <span>{item.similarityPct}%</span>
                                    )}
                                  </span>
                                  <span className="absolute top-2 right-2 rounded bg-black/70 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-white">
                                    {item.format} · {formatBytes(item.sizeBytes)}
                                  </span>
                                </div>

                                <div className="min-w-0 space-y-1">
                                  <p
                                    className="truncate text-[12.5px] font-semibold text-[var(--text-primary)]"
                                    title={item.path}
                                  >
                                    {item.name}
                                  </p>
                                  <p className="truncate font-mono text-[10.5px] text-[var(--text-muted)]">
                                    {item.path}
                                  </p>
                                  <div className="flex flex-wrap items-center gap-2 font-mono text-[10.5px] text-[var(--text-secondary)]">
                                    <span>
                                      {item.width}×{item.height} (
                                      {item.megapixels} MP)
                                    </span>
                                    <span>·</span>
                                    <span>
                                      {isEn ? "Sharp" : "Nét"}{" "}
                                      {item.sharpnessScore}
                                    </span>
                                  </div>
                                  {(item.cameraModel || item.dateTaken) && (
                                    <p className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--ok)]">
                                      <Camera className="h-3 w-3 shrink-0" />
                                      <span className="truncate">
                                        {[item.cameraModel, item.dateTaken]
                                          .filter(Boolean)
                                          .join(" · ")}
                                      </span>
                                    </p>
                                  )}
                                  {isKeeper &&
                                    (isEn
                                      ? item.keepReasonEn
                                      : item.keepReasonVi) && (
                                      <p className="text-[11px] font-medium text-[var(--ok)]">
                                        {isEn
                                          ? item.keepReasonEn
                                          : item.keepReasonVi}
                                      </p>
                                    )}
                                </div>
                              </div>

                              <div className="flex items-center justify-between gap-2 pt-1">
                                {!isKeeper ? (
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setCustomKeepers((prev) => ({
                                        ...prev,
                                        [group.id]: item.path,
                                      }))
                                    }
                                    className="text-[11px] font-semibold text-[var(--accent)] hover:underline"
                                  >
                                    {isEn
                                      ? "Keep this instead"
                                      : "Đổi sang giữ ảnh này"}
                                  </button>
                                ) : (
                                  <span className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--ok)]">
                                    <CheckCircle2 className="h-3.5 w-3.5" />
                                    <span>
                                      {isEn ? "Protected Keeper" : "Ảnh được giữ"}
                                    </span>
                                  </span>
                                )}
                                <button
                                  type="button"
                                  onClick={() =>
                                    void api.openPathInExplorer(item.path)
                                  }
                                  title={
                                    isEn
                                      ? "Reveal in Explorer"
                                      : "Mở trong Explorer"
                                  }
                                  className="rounded border border-[var(--border-subtle)] p-1 text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
                                >
                                  <FolderOpen className="h-3.5 w-3.5" />
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    </section>
                  );
                })}
              </div>
            )
          ) : standaloneItems.length === 0 ? (
            <div className="surface-card rounded-xl py-12 text-center">
              <ShieldCheck className="mx-auto h-7 w-7 text-[var(--ok)]" />
              <p className="mt-2 text-[13px] font-semibold text-[var(--text-primary)]">
                {isEn
                  ? "No photos found in this category."
                  : "Không có ảnh nào trong mục này."}
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
              {standaloneItems.map((item) => {
                const checked = selectedStandalone.includes(item.path);
                return (
                  <label
                    key={item.path}
                    className={cn(
                      "surface-card flex cursor-pointer flex-col gap-2 rounded-xl border p-3 transition",
                      checked
                        ? "border-[var(--accent)] bg-[var(--accent-soft)]/40"
                        : "border-[var(--border-subtle)]"
                    )}
                  >
                    <div className="relative flex h-32 items-center justify-center overflow-hidden rounded-md bg-black/40">
                      {item.thumbnailDataUri ? (
                        <img
                          src={item.thumbnailDataUri}
                          alt={item.name}
                          className="max-h-full max-w-full object-contain"
                        />
                      ) : (
                        <ImageIcon className="h-7 w-7 text-[var(--text-muted)]" />
                      )}
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleStandalone(item.path)}
                        className="absolute top-2 left-2 h-4 w-4 accent-[var(--accent)]"
                      />
                      <span className="absolute right-2 bottom-2 rounded bg-black/70 px-1.5 py-0.5 font-mono text-[10px] text-white">
                        {formatBytes(item.sizeBytes)}
                      </span>
                    </div>
                    <p
                      className="truncate text-[12px] font-semibold text-[var(--text-primary)]"
                      title={item.path}
                    >
                      {item.name}
                    </p>
                    <p className="font-mono text-[10.5px] text-[var(--text-muted)]">
                      {item.width}×{item.height} ·{" "}
                      {isEn ? "Sharp" : "Nét"} {item.sharpnessScore}
                    </p>
                  </label>
                );
              })}
            </div>
          )}
        </>
      )}
    </div>
  );
}
