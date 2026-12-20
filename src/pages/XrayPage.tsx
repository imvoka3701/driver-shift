import { useMemo, useState } from "react";
import {
  Archive,
  ArrowRightLeft,
  Eye,
  FileCode2,
  FileText,
  Film,
  FolderOpen,
  FolderX,
  HardDrive,
  Image as ImageIcon,
  Layers,
  Lock,
  Music,
  Package,
  ScanSearch,
  ShieldAlert,
  ShieldCheck,
  Square,
  Trash2,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import { cn, formatBytes, formatDateTimeVi } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { XrayCategory, XrayFileItem } from "../types";

type XrayFilterTab =
  | "all"
  | "images"
  | "videos"
  | "installers"
  | "hidden"
  | "ads"
  | "empty";

const CATEGORY_META: Record<
  XrayCategory,
  {
    vi: string;
    en: string;
    color: string;
    icon: typeof ImageIcon;
  }
> = {
  VIDEOS: { vi: "Video", en: "Videos", color: "#ff5a1f", icon: Film },
  IMAGES: { vi: "Hình ảnh", en: "Images", color: "#10b981", icon: ImageIcon },
  INSTALLERS: {
    vi: "Bộ cài đặt",
    en: "Installers",
    color: "#f59e0b",
    icon: Package,
  },
  ARCHIVES: { vi: "Tệp nén", en: "Archives", color: "#8b5cf6", icon: Archive },
  DISK_IMAGES: {
    vi: "Ảnh đĩa ảo",
    en: "Disk Images",
    color: "#ec4899",
    icon: HardDrive,
  },
  DOCUMENTS: {
    vi: "Tài liệu",
    en: "Documents",
    color: "#3b82f6",
    icon: FileText,
  },
  AUDIO: { vi: "Âm thanh", en: "Audio", color: "#14b8a6", icon: Music },
  LOGS_TEMP: {
    vi: "Log & Tạm",
    en: "Logs & Temp",
    color: "#94a3b8",
    icon: FileCode2,
  },
  OTHER: { vi: "Khác", en: "Other", color: "#64748b", icon: Layers },
};

export function XrayPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const bootstrap = useAppStore((s) => s.bootstrap);
  const drives = useAppStore((s) => s.drives);
  const report = useAppStore((s) => s.xrayReport);
  const scanning = useAppStore((s) => s.xrayScanning);
  const cleaning = useAppStore((s) => s.xrayCleaning);
  const runXrayScan = useAppStore((s) => s.runXrayScan);
  const cancelXrayScan = useAppStore((s) => s.cancelActiveXrayScan);
  const recycleSelectedXrayItems = useAppStore(
    (s) => s.recycleSelectedXrayItems
  );
  const addDroppedPaths = useAppStore((s) => s.addDroppedPaths);
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);

  const defaultRoot = bootstrap?.userProfilePath ?? "C:\\";
  const [rootInput, setRootInput] = useState(defaultRoot);
  const [includeAds, setIncludeAds] = useState(true);
  const [filterTab, setFilterTab] = useState<XrayFilterTab>("all");
  const [selectedCategory, setSelectedCategory] = useState<XrayCategory | null>(
    null
  );
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [hideZoneIdentifier, setHideZoneIdentifier] = useState(false);

  const handleStartScan = async (overrideRoot?: string) => {
    const target = (overrideRoot ?? rootInput).trim() || defaultRoot;
    setRootInput(target);
    setSelectedPaths([]);
    setSelectedCategory(null);
    await runXrayScan(target, includeAds);
  };

  const handleBrowseRoot = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select Drive or Folder to X-Ray" : "Chọn ổ đĩa hoặc thư mục cần quét X-Ray"
    );
    if (picked) {
      void handleStartScan(picked);
    }
  };

  const toggleSelectPath = (p: string) => {
    setSelectedPaths((prev) =>
      prev.includes(p) ? prev.filter((x) => x !== p) : [...prev, p]
    );
  };

  const displayedFiles: XrayFileItem[] = useMemo(() => {
    if (!report) return [];
    if (selectedCategory) {
      const cat = report.categories.find((c) => c.category === selectedCategory);
      return cat?.topFiles ?? [];
    }
    switch (filterTab) {
      case "all":
        return report.topFiles;
      case "images":
        return (
          report.categories.find((c) => c.category === "IMAGES")?.topFiles ?? []
        );
      case "videos":
        return (
          report.categories.find((c) => c.category === "VIDEOS")?.topFiles ?? []
        );
      case "installers":
        return (
          report.categories.find((c) => c.category === "INSTALLERS")?.topFiles ??
          []
        );
      case "hidden":
        return report.hiddenItems;
      case "empty":
        return [...report.emptyDirs, ...report.zeroByteFiles];
      case "ads":
        return [];
    }
  }, [report, filterTab, selectedCategory]);

  const displayedAds = useMemo(() => {
    if (!report) return [];
    return hideZoneIdentifier
      ? report.adsStreams.filter((s) => !s.isZoneIdentifier)
      : report.adsStreams;
  }, [report, hideZoneIdentifier]);

  const selectedBytes = useMemo(() => {
    if (!report || selectedPaths.length === 0) return 0;
    const map = new Map<string, number>();
    for (const f of [
      ...report.topFiles,
      ...report.hiddenItems,
      ...report.emptyDirs,
      ...report.zeroByteFiles,
      ...report.categories.flatMap((c) => c.topFiles),
    ]) {
      map.set(f.path, f.sizeBytes);
    }
    return selectedPaths.reduce((acc, p) => acc + (map.get(p) ?? 0), 0);
  }, [report, selectedPaths]);

  const handleRecycleSelected = async () => {
    if (selectedPaths.length === 0) return;
    const res = await recycleSelectedXrayItems(selectedPaths);
    if (res && res.recycledCount > 0) {
      setSelectedPaths([]);
    }
  };

  const handleSendToRelocateQueue = async () => {
    if (selectedPaths.length === 0) return;
    await addDroppedPaths(selectedPaths);
    setSelectedPaths([]);
    setCockpitSubTab("manual");
  };

  const quickRoots = useMemo(() => {
    const list: { label: string; path: string }[] = [];
    if (bootstrap?.userProfilePath) {
      list.push({
        label: isEn ? "User Profile" : "Thư mục cá nhân",
        path: bootstrap.userProfilePath,
      });
      list.push({
        label: "Downloads",
        path: `${bootstrap.userProfilePath}\\Downloads`,
      });
    }
    for (const d of drives) {
      list.push({ label: `${d.letter}:\\`, path: `${d.letter}:\\` });
    }
    return list;
  }, [bootstrap?.userProfilePath, drives, isEn]);

  const filterTabs: { id: XrayFilterTab; label: string; count?: number }[] = [
    {
      id: "all",
      label: isEn ? "Largest Files" : "Tệp lớn nhất",
      count: report?.topFiles.length,
    },
    {
      id: "images",
      label: isEn ? "Heavy Images" : "Ảnh nặng",
      count: report?.categories.find((c) => c.category === "IMAGES")?.fileCount,
    },
    {
      id: "videos",
      label: isEn ? "Heavy Videos" : "Video nặng",
      count: report?.categories.find((c) => c.category === "VIDEOS")?.fileCount,
    },
    {
      id: "installers",
      label: isEn ? "Installers (.exe/.iso)" : "Bộ cài cũ (.exe/.iso)",
      count: report?.categories.find((c) => c.category === "INSTALLERS")
        ?.fileCount,
    },
    {
      id: "hidden",
      label: isEn ? "Hidden & System" : "Tệp ẩn & Hệ thống",
      count: report?.hiddenFileCount,
    },
    {
      id: "ads",
      label: isEn ? "NTFS Hidden ADS" : "Luồng ẩn NTFS ADS",
      count: report?.adsStreamCount,
    },
    {
      id: "empty",
      label: isEn ? "Empty & 0-Byte" : "Rỗng & 0-Byte",
      count:
        (report?.emptyDirCount ?? 0) + (report?.zeroByteFileCount ?? 0),
    },
  ];

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="xray"
        state={scanning ? "scanning" : report ? "done" : "idle"}
        eyebrow={
          isEn
            ? "Pure-Rust Disk X-Ray · Hidden Files · NTFS ADS"
            : "X-Ray toàn ổ thuần Rust · Tệp ẩn · Luồng ẩn NTFS ADS"
        }
        title={
          isEn
            ? "Disk X-Ray & Hidden File Inspector"
            : "Quét X-Ray, File ẩn & Luồng ẩn NTFS ADS"
        }
        subtitle={
          isEn
            ? "Zero-OOM parallel Win32 engine. System, Anti-Cheat, and .git/.ssh files stay Read-Only; all removals go safely to Recycle Bin."
            : "Động cơ Win32 song song siêu nhẹ RAM. Tệp hệ thống, Anti-Cheat và .git/.ssh luôn khóa chỉ đọc; mọi mục dọn đều đưa vào Thùng rác."
        }
        actions={
          scanning ? (
            <button
              type="button"
              onClick={() => void cancelXrayScan()}
              className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger-soft)] px-4 py-2 text-[13px] font-semibold text-[var(--danger)] transition"
            >
              <Square className="h-3.5 w-3.5 fill-current" />
              <span>{isEn ? "Stop Scan" : "Hủy quét"}</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void handleStartScan()}
              className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-4 py-2 text-[13px] font-semibold"
            >
              <ScanSearch className="h-4 w-4" />
              <span>{isEn ? "Run X-Ray Scan" : "Quét X-Ray ngay"}</span>
            </button>
          )
        }
      >
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={rootInput}
              onChange={(e) => setRootInput(e.target.value)}
              placeholder={defaultRoot}
              className="min-w-[240px] flex-1 rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[12.5px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            />
            <button
              type="button"
              disabled={scanning}
              onClick={() => void handleBrowseRoot()}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              <span>{isEn ? "Browse..." : "Chọn thư mục..."}</span>
            </button>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {quickRoots.map((q) => (
                <button
                  key={q.path}
                  type="button"
                  disabled={scanning}
                  onClick={() => void handleStartScan(q.path)}
                  className={cn(
                    "rounded-[7px] px-2.5 py-1 font-mono text-[11.5px] font-semibold transition",
                    rootInput.toLowerCase() === q.path.toLowerCase()
                      ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {q.label}
                </button>
              ))}
            </div>

            <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--text-secondary)]">
              <input
                type="checkbox"
                checked={includeAds}
                onChange={(e) => setIncludeAds(e.target.checked)}
                className="h-3.5 w-3.5 accent-[var(--accent)]"
              />
              <span>
                {isEn
                  ? "Inspect NTFS Alternate Data Streams (ADS)"
                  : "Quét cả luồng ẩn NTFS ADS"}
              </span>
            </label>
          </div>
        </div>
      </PageMascotHero>

      {!scanning && !report && (
        <MascotEmptyState
          variant="xray"
          title={
            isEn
              ? "Ready to X-Ray your drive in seconds"
              : "Sẵn sàng quét X-Ray xuyên ổ đĩa trong vài giây"
          }
          description={
            isEn
              ? "Classify every file into 9 categories, expose heavy hidden (+H) folders, detect NTFS Alternate Data Streams, and locate empty/0-byte clutter."
              : "Phân loại toàn bộ tệp thành 9 nhóm dung lượng, soi rõ các thư mục ẩn (+H), phát hiện luồng ẩn NTFS ADS và thư mục rỗng."
          }
          highlights={
            isEn
              ? ["Win32 parallel scanner", "System files read-only locked", "Recycle Bin safe"]
              : ["Quét đa luồng Win32 siêu tốc", "Khóa chỉ đọc tệp hệ thống", "Xóa an toàn qua Thùng rác"]
          }
        />
      )}

      {scanning && (
        <MascotEmptyState
          variant="xray"
          state="scanning"
          title={
            isEn
              ? "Scanning files, hidden folders & NTFS ADS..."
              : "ShiftBot đang quét X-Ray & luồng ẩn NTFS..."
          }
          description={
            isEn
              ? "Streaming Win32 metadata in parallel with low RAM usage. You can cancel anytime."
              : "Đang quét song song bằng lõi Win32 tiết kiệm RAM — bạn có thể bấm Hủy quét bất kỳ lúc nào."
          }
        />
      )}

      {!scanning && report && (
        <>
          {/* Summary Strip & 9-Category Breakdown Bar */}
          <section className="surface-card rounded-xl p-4 space-y-4">
            <div className="grid grid-cols-2 gap-4 sm:grid-cols-5">
              <div>
                <p className="text-[12px] font-medium text-[var(--text-secondary)]">
                  {isEn ? "Total Scanned" : "Tổng dung lượng"}
                </p>
                <p className="mt-0.5 font-mono text-[18px] font-bold tabular-nums text-[var(--text-primary)]">
                  {formatBytes(report.totalBytes)}
                </p>
                <p className="font-mono text-[11.5px] text-[var(--text-muted)]">
                  {report.totalFiles.toLocaleString()} {isEn ? "files" : "tệp"} ·{" "}
                  {report.durationMs} ms
                </p>
              </div>
              <div>
                <p className="text-[12px] font-medium text-[var(--text-secondary)]">
                  {isEn ? "Hidden Files" : "Tệp ẩn (+H)"}
                </p>
                <p className="mt-0.5 font-mono text-[18px] font-bold tabular-nums text-[var(--warn)]">
                  {formatBytes(report.hiddenTotalBytes)}
                </p>
                <p className="font-mono text-[11.5px] text-[var(--text-muted)]">
                  {report.hiddenFileCount.toLocaleString()}{" "}
                  {isEn ? "hidden items" : "mục ẩn"}
                </p>
              </div>
              <div>
                <p className="text-[12px] font-medium text-[var(--text-secondary)]">
                  {isEn ? "NTFS Hidden ADS" : "Luồng ẩn ADS"}
                </p>
                <p className="mt-0.5 font-mono text-[18px] font-bold tabular-nums text-[var(--accent)]">
                  {formatBytes(report.adsTotalBytes)}
                </p>
                <p className="font-mono text-[11.5px] text-[var(--text-muted)]">
                  {report.adsStreamCount.toLocaleString()}{" "}
                  {isEn ? "streams" : "luồng"}
                </p>
              </div>
              <div>
                <p className="text-[12px] font-medium text-[var(--text-secondary)]">
                  {isEn ? "Empty & 0-Byte" : "Rỗng & 0-Byte"}
                </p>
                <p className="mt-0.5 font-mono text-[18px] font-bold tabular-nums text-[var(--text-primary)]">
                  {(
                    report.emptyDirCount + report.zeroByteFileCount
                  ).toLocaleString()}
                </p>
                <p className="font-mono text-[11.5px] text-[var(--text-muted)]">
                  {report.emptyDirCount} {isEn ? "dirs" : "thư mục"} ·{" "}
                  {report.zeroByteFileCount} 0B
                </p>
              </div>
              <div>
                <p className="text-[12px] font-medium text-[var(--text-secondary)]">
                  {isEn ? "System Protected" : "Khóa Hệ thống"}
                </p>
                <p className="mt-0.5 font-mono text-[18px] font-bold tabular-nums text-[var(--ok)]">
                  {report.systemFileCount.toLocaleString()}
                </p>
                <p className="text-[11.5px] text-[var(--text-muted)]">
                  {isEn ? "Read-only locked" : "Chỉ đọc an toàn"}
                </p>
              </div>
            </div>

            {/* 9-Category Proportional Segmented Bar */}
            {report.totalBytes > 0 && (
              <div className="space-y-2.5">
                <div className="flex h-3 w-full overflow-hidden rounded-sm bg-[var(--bg-elevated)] border border-[var(--border-subtle)]">
                  {report.categories
                    .filter((c) => c.totalBytes > 0)
                    .map((c) => {
                      const pct = (c.totalBytes / report.totalBytes) * 100;
                      const meta = CATEGORY_META[c.category];
                      return (
                        <button
                          key={c.category}
                          type="button"
                          title={`${isEn ? meta.en : meta.vi}: ${formatBytes(c.totalBytes)} (${pct.toFixed(1)}%)`}
                          onClick={() => {
                            setSelectedCategory(
                              selectedCategory === c.category ? null : c.category
                            );
                            setFilterTab("all");
                          }}
                          style={{
                            width: `${Math.max(pct, 0.8)}%`,
                            backgroundColor: meta.color,
                          }}
                          className="h-full transition-opacity hover:opacity-85"
                        />
                      );
                    })}
                </div>

                <div className="flex flex-wrap gap-1.5">
                  {report.categories
                    .filter((c) => c.fileCount > 0)
                    .map((c) => {
                      const meta = CATEGORY_META[c.category];
                      const Icon = meta.icon;
                      const active = selectedCategory === c.category;
                      return (
                        <button
                          key={c.category}
                          type="button"
                          onClick={() => {
                            setSelectedCategory(active ? null : c.category);
                            setFilterTab("all");
                          }}
                          className={cn(
                            "inline-flex items-center gap-1.5 rounded-[7px] px-2.5 py-1 text-[11.5px] font-medium transition",
                            active
                              ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                              : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                          )}
                        >
                          <span
                            className="h-2 w-2 rounded-full"
                            style={{ backgroundColor: meta.color }}
                          />
                          <Icon className="h-3 w-3" />
                          <span>{isEn ? meta.en : meta.vi}</span>
                          <span className="font-mono text-[10.5px] font-bold text-[var(--text-primary)] tabular-nums">
                            {formatBytes(c.totalBytes)}
                          </span>
                          <span className="font-mono text-[10px] text-[var(--text-muted)]">
                            ({c.fileCount.toLocaleString()})
                          </span>
                        </button>
                      );
                    })}
                </div>
              </div>
            )}
          </section>

          {/* 1-Click Quick Filter Tabs & Results Table */}
          <section className="surface-card overflow-hidden rounded-xl">
            <div className="hairline-b flex flex-wrap items-center justify-between gap-2 bg-[var(--bg-elevated)] px-4 py-2.5">
              <div className="flex flex-wrap items-center gap-1">
                {filterTabs.map((t) => {
                  const active = !selectedCategory && filterTab === t.id;
                  return (
                    <button
                      key={t.id}
                      type="button"
                      onClick={() => {
                        setSelectedCategory(null);
                        setFilterTab(t.id);
                      }}
                      className={cn(
                        "inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[12px] font-semibold transition",
                        active
                          ? "bg-[var(--accent)] text-white"
                          : "text-[var(--text-secondary)] hover:bg-[var(--bg-card)] hover:text-[var(--text-primary)]"
                      )}
                    >
                      <span>{t.label}</span>
                      {typeof t.count === "number" && (
                        <span
                          className={cn(
                            "rounded px-1 font-mono text-[10px] tabular-nums",
                            active
                              ? "bg-black/20 text-white"
                              : "bg-[var(--bg-card)] text-[var(--text-muted)]"
                          )}
                        >
                          {t.count.toLocaleString()}
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>

              {filterTab === "ads" && !selectedCategory && (
                <label className="flex cursor-pointer items-center gap-1.5 text-[11.5px] text-[var(--text-secondary)]">
                  <input
                    type="checkbox"
                    checked={hideZoneIdentifier}
                    onChange={(e) => setHideZoneIdentifier(e.target.checked)}
                    className="h-3.5 w-3.5 accent-[var(--accent)]"
                  />
                  <span>
                    {isEn
                      ? "Hide benign Zone.Identifier"
                      : "Ẩn Zone.Identifier mặc định"}
                  </span>
                </label>
              )}
            </div>

            {/* ADS Table View */}
            {filterTab === "ads" && !selectedCategory ? (
              displayedAds.length === 0 ? (
                <div className="py-12 text-center">
                  <ShieldCheck className="mx-auto h-7 w-7 text-[var(--ok)]" />
                  <p className="mt-2 text-[13px] font-semibold text-[var(--text-primary)]">
                    {isEn
                      ? "No NTFS Alternate Data Streams found in this filter."
                      : "Không phát hiện luồng ẩn NTFS ADS nào trong bộ lọc này."}
                  </p>
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)] max-h-[420px] overflow-y-auto">
                  {displayedAds.map((s) => (
                    <div
                      key={`${s.filePath}:${s.streamName}`}
                      className="flex items-center justify-between gap-3 px-4 py-2.5 hover:bg-[var(--bg-elevated)]/60"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="font-mono text-[12.5px] font-bold text-[var(--accent)]">
                            :{s.streamName}
                          </span>
                          <span
                            className={cn(
                              "rounded border px-1.5 py-0.5 font-mono text-[10px] font-semibold",
                              s.isZoneIdentifier
                                ? "border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-muted)]"
                                : "border-[var(--warn)]/40 bg-[var(--warn-soft)] text-[var(--warn)]"
                            )}
                          >
                            {s.isZoneIdentifier
                              ? "BROWSER TAG"
                              : isEn
                                ? "CUSTOM HIDDEN ADS"
                                : "LUỒNG ẨN BẤT THƯỜNG"}
                          </span>
                          {s.isProtectedReadonly && (
                            <span className="inline-flex items-center gap-1 rounded border border-[var(--border-strong)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-muted)]">
                              <Lock className="h-2.5 w-2.5" />
                              READ-ONLY
                            </span>
                          )}
                        </div>
                        <p className="mt-0.5 truncate font-mono text-[11px] text-[var(--text-muted)]">
                          {s.filePath}
                        </p>
                      </div>
                      <div className="flex shrink-0 items-center gap-2">
                        <span className="font-mono text-[12.5px] font-bold tabular-nums text-[var(--text-primary)]">
                          {formatBytes(s.sizeBytes)}
                        </span>
                        <button
                          type="button"
                          onClick={() => void api.openPathInExplorer(s.filePath)}
                          title={isEn ? "Reveal in Explorer" : "Mở trong Explorer"}
                          className="rounded border border-[var(--border-subtle)] p-1.5 text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )
            ) : displayedFiles.length === 0 ? (
              <div className="py-12 text-center">
                <FolderX className="mx-auto h-7 w-7 text-[var(--text-muted)]" />
                <p className="mt-2 text-[13px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? "No items matched this filter."
                    : "Không có mục nào trong bộ lọc này."}
                </p>
              </div>
            ) : (
              <div className="divide-y divide-[var(--border-subtle)] max-h-[440px] overflow-y-auto">
                {displayedFiles.map((item) => {
                  const checked = selectedPaths.includes(item.path);
                  const catMeta = CATEGORY_META[item.category];
                  return (
                    <div
                      key={item.path}
                      className={cn(
                        "flex items-center justify-between gap-3 px-4 py-2.5 transition",
                        checked
                          ? "bg-[var(--accent-soft)]/50"
                          : "hover:bg-[var(--bg-elevated)]/60"
                      )}
                    >
                      <div className="flex min-w-0 flex-1 items-start gap-3">
                        <input
                          type="checkbox"
                          disabled={item.isProtectedReadonly || cleaning}
                          checked={checked}
                          onChange={() => toggleSelectPath(item.path)}
                          className="mt-1 h-4 w-4 shrink-0 accent-[var(--accent)] disabled:opacity-35"
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                            <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                              {item.name}
                            </span>
                            <span className="text-[11px] font-medium text-[var(--text-muted)]">
                              {item.isDir
                                ? isEn
                                  ? "Empty Dir"
                                  : "Thư mục rỗng"
                                : isEn
                                  ? catMeta.en
                                  : catMeta.vi}
                            </span>
                            {item.isHidden && (
                              <span className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--warn)]">
                                <Eye className="h-3 w-3" />
                                {isEn ? "Hidden" : "Ẩn (+H)"}
                              </span>
                            )}
                            {item.isSystem && (
                              <span className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--danger)]">
                                <ShieldAlert className="h-3 w-3" />
                                {isEn ? "System" : "Hệ thống"}
                              </span>
                            )}
                            {item.isProtectedReadonly && (
                              <span
                                title={item.protectionReason ?? undefined}
                                className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]"
                              >
                                <Lock className="h-3 w-3" />
                                {isEn ? "Protected" : "Khóa an toàn"}
                              </span>
                            )}
                          </div>
                          <p className="mt-0.5 truncate font-mono text-[11px] text-[var(--text-muted)]">
                            {item.path}
                          </p>
                          {item.protectionReason && (
                            <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                              {item.protectionReason}
                            </p>
                          )}
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-3">
                        <div className="text-right">
                          <p className="font-mono text-[13px] font-bold tabular-nums text-[var(--text-primary)]">
                            {formatBytes(item.sizeBytes)}
                          </p>
                          {item.modifiedEpochSecs > 0 && (
                            <p className="font-mono text-[10px] text-[var(--text-muted)]">
                              {formatDateTimeVi(
                                new Date(
                                  item.modifiedEpochSecs * 1000
                                ).toISOString(),
                                lang
                              )}
                            </p>
                          )}
                        </div>
                        <button
                          type="button"
                          onClick={() => void api.openPathInExplorer(item.path)}
                          title={isEn ? "Reveal in Explorer" : "Mở trong Explorer"}
                          className="rounded border border-[var(--border-subtle)] p-1.5 text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}

            {/* Safe Signed Action Footer Bar */}
            {selectedPaths.length > 0 && (
              <div className="hairline-t flex flex-wrap items-center justify-between gap-3 bg-[var(--bg-elevated)] px-4 py-3">
                <p className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `${selectedPaths.length} item(s) selected · ${formatBytes(selectedBytes)}`
                    : `Đã chọn ${selectedPaths.length} mục · ${formatBytes(selectedBytes)}`}
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={cleaning}
                    onClick={() => void handleSendToRelocateQueue()}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-card)] px-3.5 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
                  >
                    <ArrowRightLeft className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>
                      {isEn ? "Move to Secondary Drive" : "Chuyển sang ổ phụ"}
                    </span>
                  </button>
                  <button
                    type="button"
                    disabled={cleaning}
                    onClick={() => void handleRecycleSelected()}
                    className="btn-vermilion inline-flex items-center gap-1.5 rounded-lg px-3.5 py-2 text-[12px]"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    <span>
                      {cleaning
                        ? isEn
                          ? "Moving to Recycle Bin..."
                          : "Đang đưa vào Thùng rác..."
                        : isEn
                          ? "Move to Recycle Bin (Reversible)"
                          : "Đưa vào Thùng rác (Khôi phục được)"}
                    </span>
                  </button>
                </div>
              </div>
            )}
          </section>
        </>
      )}
    </div>
  );
}
