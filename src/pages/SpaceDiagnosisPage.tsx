import { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  CheckCircle2,
  Code2,
  FolderOpen,
  HardDrive,
  ShieldCheck,
  Square,
  Trash2,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import {
  IosAppIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { AnimatedBytesText, SPRING_SNAPPY } from "../lib/motionPresets";
import { api } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { DevProjectKind } from "../types";

type SpaceTab = "causes" | "dev" | "recycle";

const PROJECT_KIND_LABEL: Record<DevProjectKind, { vi: string; en: string }> = {
  RUST_DEBUG: { vi: "Rust Debug", en: "Rust Debug" },
  RUST_RELEASE: { vi: "Rust Release", en: "Rust Release" },
  NODE_MODULES: { vi: "Node.js", en: "Node.js" },
  WEB_BUILD_CACHE: { vi: "Web Cache", en: "Web Cache" },
  PYTHON_CACHE: { vi: "Python", en: "Python" },
  GRADLE_BUILD: { vi: "Gradle", en: "Gradle" },
  DOT_NET_BUILD: { vi: ".NET Build", en: ".NET Build" },
  UNREAL_INTERMEDIATE: { vi: "Unreal", en: "Unreal" },
};

export function SpaceDiagnosisPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const spaceDiagnosis = useAppStore((s) => s.spaceDiagnosis);
  const spaceDiagnosisBusy = useAppStore((s) => s.spaceDiagnosisBusy);
  const runSpaceDiagnosis = useAppStore((s) => s.runSpaceDiagnosis);
  const cancelSpaceDiagnosis = useAppStore((s) => s.cancelSpaceDiagnosis);

  const devReport = useAppStore((s) => s.devArtifactReport);
  const devToken = useAppStore((s) => s.devArtifactToken);
  const devBusy = useAppStore((s) => s.devArtifactBusy);
  const devPurging = useAppStore((s) => s.devArtifactPurging);
  const devLastResult = useAppStore((s) => s.devArtifactLastResult);
  const scanDevArtifacts = useAppStore((s) => s.scanDevArtifacts);
  const cancelDevArtifactsScan = useAppStore((s) => s.cancelDevArtifactsScan);
  const purgeSelectedDevArtifacts = useAppStore(
    (s) => s.purgeSelectedDevArtifacts
  );

  const recycleSummary = useAppStore((s) => s.recycleBinSummary);
  const recycleToken = useAppStore((s) => s.recycleBinToken);
  const recycleBusy = useAppStore((s) => s.recycleBinBusy);
  const loadRecycleBins = useAppStore((s) => s.loadRecycleBins);
  const emptyRecycleBin = useAppStore((s) => s.emptyRecycleBin);

  const [tab, setTab] = useState<SpaceTab>("causes");
  const [selectedDriveLetter, setSelectedDriveLetter] = useState<string>("");
  const [selectedDevPaths, setSelectedDevPaths] = useState<string[]>([]);
  const [confirmDevModal, setConfirmDevModal] = useState(false);
  const [confirmRecycleScope, setConfirmRecycleScope] = useState<{
    root: string | null;
    label: string;
    bytes: number;
    items: number;
  } | null>(null);

  useEffect(() => {
    if (!spaceDiagnosis && !spaceDiagnosisBusy) {
      void runSpaceDiagnosis();
    }
  }, [spaceDiagnosis, spaceDiagnosisBusy, runSpaceDiagnosis]);

  useEffect(() => {
    if (tab === "dev" && !devReport && !devBusy) {
      void scanDevArtifacts();
    }
    if (tab === "recycle" && !recycleSummary && !recycleBusy) {
      void loadRecycleBins();
    }
  }, [
    tab,
    devReport,
    devBusy,
    scanDevArtifacts,
    recycleSummary,
    recycleBusy,
    loadRecycleBins,
  ]);

  useEffect(() => {
    const drives = spaceDiagnosis?.drives ?? [];
    if (drives.length === 0) return;
    if (
      !selectedDriveLetter ||
      !drives.some((d) => d.driveLetter === selectedDriveLetter)
    ) {
      const low = drives.find((d) => d.isLowSpace);
      setSelectedDriveLetter((low ?? drives[0]).driveLetter);
    }
  }, [spaceDiagnosis, selectedDriveLetter]);

  useEffect(() => {
    if (!devReport) return;
    setSelectedDevPaths(
      devReport.candidates
        .filter((c) => c.recommendedDefault)
        .map((c) => c.artifactPath)
    );
  }, [devReport]);

  const activeDrive = useMemo(() => {
    const drives = spaceDiagnosis?.drives ?? [];
    return (
      drives.find((d) => d.driveLetter === selectedDriveLetter) ??
      drives[0] ??
      null
    );
  }, [spaceDiagnosis, selectedDriveLetter]);

  const selectedDevSet = useMemo(
    () => new Set(selectedDevPaths),
    [selectedDevPaths]
  );

  const selectedDevBytes = useMemo(() => {
    const list = devReport?.candidates ?? [];
    return list
      .filter((c) => selectedDevSet.has(c.artifactPath))
      .reduce((acc, c) => acc + c.sizeBytes, 0);
  }, [devReport, selectedDevSet]);

  const toggleDevPath = (path: string) => {
    setSelectedDevPaths((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path]
    );
  };

  const handleConfirmPurgeDev = async () => {
    setConfirmDevModal(false);
    if (selectedDevPaths.length === 0) return;
    await purgeSelectedDevArtifacts(selectedDevPaths);
  };

  const handleConfirmEmptyRecycle = async () => {
    const target = confirmRecycleScope;
    setConfirmRecycleScope(null);
    if (!target) return;
    await emptyRecycleBin(target.root);
  };

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="xray"
        state={
          spaceDiagnosisBusy || devBusy || devPurging || recycleBusy
            ? "scanning"
            : "idle"
        }
        eyebrow={
          isEn
            ? "Multi-Drive Audit · Dev Artifacts · Native Recycle Bin"
            : "Chẩn đoán đa ổ · Rác biên dịch Dev · Thùng rác Win32"
        }
        title={
          isEn
            ? "Drive Diagnosis & Dev Cleanup"
            : "Chẩn đoán đa ổ & Rác biên dịch"
        }
        subtitle={
          isEn
            ? "Find out exactly why any drive is filling up, purge heavy target/debug & node_modules builds, and manage per-drive Recycle Bins."
            : "Tìm chính xác nguyên nhân ổ đĩa đầy đỏ, dọn siêu tốc rác biên dịch target/debug, node_modules và dọn Thùng rác từng ổ."
        }
        actions={
          <>
            {tab === "causes" &&
              (spaceDiagnosisBusy ? (
                <button
                  type="button"
                  onClick={() => void cancelSpaceDiagnosis()}
                  className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger-soft)] px-3.5 py-2 text-[12.5px] font-semibold text-[var(--danger)]"
                >
                  <Square className="h-3.5 w-3.5" />
                  <span>{isEn ? "Stop" : "Dừng"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void runSpaceDiagnosis()}
                  className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
                >
                  {isEn ? "Rescan" : "Quét lại"}
                </button>
              ))}

            {tab === "dev" &&
              (devBusy ? (
                <button
                  type="button"
                  onClick={() => void cancelDevArtifactsScan()}
                  className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger-soft)] px-3.5 py-2 text-[12.5px] font-semibold text-[var(--danger)]"
                >
                  <Square className="h-3.5 w-3.5" />
                  <span>{isEn ? "Stop" : "Dừng"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void scanDevArtifacts()}
                  className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
                >
                  {isEn ? "Rescan" : "Quét lại"}
                </button>
              ))}

            {tab === "recycle" && (
              <button
                type="button"
                disabled={recycleBusy}
                onClick={() => void loadRecycleBins()}
                className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
              >
                {isEn ? "Refresh" : "Làm mới"}
              </button>
            )}
          </>
        }
      >
        <IosSegmentedControl<SpaceTab>
          value={tab}
          onChange={setTab}
          options={[
            { id: "causes", label: isEn ? "Top Usage" : "Nguyên nhân đầy" },
            { id: "dev", label: isEn ? "Dev Artifacts" : "Rác biên dịch" },
            { id: "recycle", label: isEn ? "Recycle Bin" : "Thùng rác" },
          ]}
        />
      </PageMascotHero>

      {/* TAB 1: MULTI-DRIVE CAUSES */}
      {tab === "causes" && (
        <div className="space-y-5">
          {/* Drive Selector Pills */}
          {(spaceDiagnosis?.drives ?? []).length > 0 && (
            <div className="flex flex-wrap items-center gap-2">
              {(spaceDiagnosis?.drives ?? []).map((d) => {
                const active = activeDrive?.driveLetter === d.driveLetter;
                return (
                  <button
                    key={d.driveLetter}
                    type="button"
                    onClick={() => setSelectedDriveLetter(d.driveLetter)}
                    className={cn(
                      "inline-flex items-center gap-2 rounded-full px-4 py-2 text-[13px] font-semibold transition",
                      active
                        ? "bg-[var(--accent)] text-white shadow-[0_4px_12px_rgba(234,78,23,0.28)]"
                        : "surface-card text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
                    )}
                  >
                    <HardDrive className="h-3.5 w-3.5" />
                    <span>
                      {d.driveLetter} {d.label ? `(${d.label})` : ""}
                    </span>
                    <span
                      className={cn(
                        "rounded-full px-2 py-0.5 text-[11px] tabular-nums",
                        active
                          ? "bg-white/20 text-white"
                          : d.isLowSpace
                            ? "bg-[var(--danger-soft)] text-[var(--danger)]"
                            : "bg-[var(--fill-tertiary)] text-[var(--text-secondary)]"
                      )}
                    >
                      {formatBytes(d.freeBytes)} {isEn ? "free" : "trống"}
                    </span>
                  </button>
                );
              })}
            </div>
          )}

          {activeDrive ? (
            <>
              {/* Active Drive Quick Summary Card */}
              <section className="surface-hero-glass rounded-2xl p-5 space-y-3.5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <div className="flex items-center gap-2">
                      <h2 className="text-[18px] font-bold text-[var(--text-primary)]">
                        {isEn ? "Drive" : "Ổ đĩa"} {activeDrive.driveLetter}{" "}
                        {activeDrive.label ? `· ${activeDrive.label}` : ""}
                      </h2>
                      {activeDrive.isLowSpace && (
                        <span className="rounded-full bg-[var(--danger-soft)] px-2.5 py-0.5 text-[11.5px] font-semibold text-[var(--danger)]">
                          {isEn ? "Low Space" : "Sắp đầy"}
                        </span>
                      )}
                    </div>
                    <p className="mt-0.5 text-[13px] text-[var(--text-secondary)] tabular-nums">
                      {formatBytes(activeDrive.usedBytes)}{" "}
                      {isEn ? "used of" : "đã dùng /"}{" "}
                      {formatBytes(activeDrive.totalBytes)} ·{" "}
                      <strong
                        className={cn(
                          "font-semibold",
                          activeDrive.isLowSpace
                            ? "text-[var(--danger)]"
                            : "text-[var(--text-primary)]"
                        )}
                      >
                        {formatBytes(activeDrive.freeBytes)}{" "}
                        {isEn ? "available" : "còn trống"}
                      </strong>
                    </p>
                  </div>

                  <button
                    type="button"
                    onClick={() => void api.openPathInExplorer(activeDrive.rootPath)}
                    className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    <span>{isEn ? "Open Drive" : "Mở ổ đĩa"}</span>
                  </button>
                </div>

                {/* Quick Chips for Swap & Recycle Bin */}
                <div className="flex flex-wrap gap-2 pt-1 text-[12px]">
                  {activeDrive.systemSwapBytes > 0 && (
                    <span className="rounded-full bg-[var(--bg-elevated)] px-3 py-1 text-[var(--text-secondary)] tabular-nums">
                      {isEn ? "Windows System Swap/Hiberfil:" : "Tệp hệ thống (pagefile/hiberfil):"}{" "}
                      <strong className="text-[var(--text-primary)]">
                        {formatBytes(activeDrive.systemSwapBytes)}
                      </strong>
                    </span>
                  )}
                  {activeDrive.recycleBinBytes > 0 && (
                    <button
                      type="button"
                      onClick={() => setTab("recycle")}
                      className="rounded-full bg-[var(--accent-soft)] px-3 py-1 font-medium text-[var(--accent)] tabular-nums hover:opacity-85 transition"
                    >
                      {isEn ? "Recycle Bin:" : "Thùng rác ổ này:"}{" "}
                      {formatBytes(activeDrive.recycleBinBytes)} (
                      {activeDrive.recycleBinItems})
                    </button>
                  )}
                </div>
              </section>

              {/* Top Heavy Folders Breakdown */}
              <IosSection
                title={
                  isEn
                    ? `Top Space Consumers on ${activeDrive.driveLetter}`
                    : `Top thư mục & tệp chiếm dung lượng trên ổ ${activeDrive.driveLetter}`
                }
                footer={
                  isEn
                    ? "NTFS Junctions are automatically skipped so relocated folders are never double-counted. Tap any item to inspect in File Explorer."
                    : "Các liên kết NTFS Junction được tự động bỏ qua để tránh đếm trùng dung lượng. Chạm bất kỳ mục nào để mở nhanh trong File Explorer."
                }
              >
                {activeDrive.topEntries.length === 0 ? (
                  <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                    {isEn
                      ? "No heavy folders found on this drive."
                      : "Không tìm thấy thư mục lớn bất thường trên ổ này."}
                  </div>
                ) : (
                  activeDrive.topEntries.map((entry) => {
                    const pct = Math.min(100, Math.max(2, entry.percentOfUsed));
                    const isSys = entry.kind === "SYSTEM_FILE";
                    const isBin = entry.kind === "RECYCLE_BIN";
                    return (
                      <IosListRow
                        key={entry.path}
                        icon={
                          <IosAppIcon
                            color={
                              isBin ? "red" : isSys ? "gray" : "orange"
                            }
                          >
                            {isBin ? (
                              <Trash2 className="h-4 w-4" />
                            ) : (
                              <FolderOpen className="h-4 w-4" />
                            )}
                          </IosAppIcon>
                        }
                        title={
                          <div className="flex items-center gap-2">
                            <span className="truncate">{entry.name}</span>
                            {isSys && (
                              <span className="shrink-0 rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--text-secondary)]">
                                {isEn ? "Windows Core" : "Hệ thống"}
                              </span>
                            )}
                          </div>
                        }
                        subtitle={
                          <div className="mt-1.5 space-y-1">
                            <div className="h-1.5 w-full max-w-[260px] overflow-hidden rounded-full bg-[var(--fill-tertiary)]">
                              <div
                                className="h-full rounded-full"
                                style={{
                                  width: `${pct}%`,
                                  backgroundColor: isSys
                                    ? "var(--storage-used)"
                                    : "var(--accent)",
                                }}
                              />
                            </div>
                            <p className="truncate text-[11.5px] text-[var(--text-muted)]">
                              {isSys
                                ? isEn
                                  ? "Managed by Windows virtual memory & hibernation — keep intact."
                                  : "Tệp RAM ảo / ngủ đông của Windows — không xóa thủ công."
                                : `${entry.path} · ${entry.percentOfUsed.toFixed(1)}%`}
                            </p>
                          </div>
                        }
                        value={formatBytes(entry.sizeBytes)}
                        chevron={!isSys}
                        onClick={
                          isBin
                            ? () => setTab("recycle")
                            : !isSys
                              ? () => void api.openPathInExplorer(entry.path)
                              : undefined
                        }
                      />
                    );
                  })
                )}
              </IosSection>
            </>
          ) : (
            <div className="surface-card rounded-2xl py-10 text-center text-[14px] text-[var(--text-secondary)]">
              {spaceDiagnosisBusy
                ? isEn
                  ? "Analyzing all drives in parallel..."
                  : "Đang quét nhanh dung lượng toàn bộ các ổ đĩa..."
                : isEn
                  ? "Click Rescan to diagnose drive usage."
                  : "Nhấn Quét lại để phân tích nguyên nhân đầy ổ."}
            </div>
          )}
        </div>
      )}

      {/* TAB 2: DEV BUILD ARTIFACT HUNTER */}
      {tab === "dev" && (
        <div className="space-y-5">
          <section className="surface-hero-glass rounded-2xl p-5 flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-1">
              <p className="text-[12.5px] font-medium text-[var(--text-muted)]">
                {isEn
                  ? "Selected build caches to purge fast"
                  : "Rác biên dịch đã chọn để dọn siêu tốc"}
              </p>
              <p className="text-[30px] font-bold leading-none tracking-tight text-[var(--text-primary)]">
                <AnimatedBytesText bytes={selectedDevBytes} />
              </p>
              <p className="text-[12px] text-[var(--text-secondary)]">
                {isEn
                  ? "Multi-threaded native Win32 purge — skips target\\release by default."
                  : "Xóa song song Win32 đa luồng — mặc định bảo vệ bản phát hành target\\release."}
              </p>
            </div>

            <button
              type="button"
              disabled={
                devBusy ||
                devPurging ||
                !devToken ||
                selectedDevPaths.length === 0
              }
              onClick={() => setConfirmDevModal(true)}
              className="btn-ios-primary inline-flex items-center gap-2 px-5 py-3 text-[14px]"
            >
              <Code2 className="h-4 w-4" />
              <span>
                {devPurging
                  ? isEn
                    ? "Purging..."
                    : "Đang dọn..."
                  : isEn
                    ? "Fast Purge Selected"
                    : "Dọn siêu tốc ngay"}
              </span>
            </button>
          </section>

          {devLastResult && (
            <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
              <IosAppIcon color="green">
                <CheckCircle2 className="h-4 w-4" />
              </IosAppIcon>
              <div className="min-w-0 flex-1">
                <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `Freed ${formatBytes(devLastResult.freedBytes)} (${devLastResult.deletedFiles.toLocaleString()} files)`
                    : `Đã giải phóng ${formatBytes(devLastResult.freedBytes)} (${devLastResult.deletedFiles.toLocaleString()} tệp)`}
                </p>
                <p className="text-[12.5px] text-[var(--text-secondary)]">
                  {isEn
                    ? `Completed in ${devLastResult.durationMs} ms`
                    : `Hoàn tất trong ${devLastResult.durationMs} ms`}
                </p>
              </div>
            </div>
          )}

          <IosSection
            title={
              isEn
                ? "Verified Developer Build Caches"
                : "Thư mục rác biên dịch đã xác minh nguồn dự án"
            }
            footer={
              isEn
                ? "Every folder is cross-verified against a real project marker (Cargo.toml, package.json, build.gradle) and never crosses NTFS junctions."
                : "Mọi thư mục chỉ hiển thị khi có tệp cấu hình dự án gốc (Cargo.toml, package.json...) đi kèm và luôn chặn liên kết ẩn NTFS."
            }
          >
            {!devReport || devReport.candidates.length === 0 ? (
              <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                {devBusy
                  ? isEn
                    ? "Scanning projects across local drives..."
                    : "Đang tìm target\\debug, node_modules, .next trên các ổ đĩa..."
                  : isEn
                    ? "No heavy build artifacts found."
                    : "Tuyệt vời — chưa phát hiện rác biên dịch nặng trên máy."}
              </div>
            ) : (
              devReport.candidates.map((cand) => {
                const checked = selectedDevSet.has(cand.artifactPath);
                const isRelease = cand.projectKind === "RUST_RELEASE";
                const kindLabel = PROJECT_KIND_LABEL[cand.projectKind];
                return (
                  <IosListRow
                    key={cand.id}
                    icon={
                      <IosAppIcon color={isRelease ? "gray" : "orange"}>
                        <Code2 className="h-4 w-4" />
                      </IosAppIcon>
                    }
                    title={
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate font-semibold">
                          {cand.projectName}
                        </span>
                        <span className="shrink-0 rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 text-[11px] font-medium text-[var(--text-secondary)]">
                          {isEn ? kindLabel.en : kindLabel.vi}
                        </span>
                        {isRelease && (
                          <span className="shrink-0 rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--ok)]">
                            {isEn ? "Protected default" : "Mặc định giữ"}
                          </span>
                        )}
                      </div>
                    }
                    subtitle={
                      <span className="block truncate">
                        {cand.artifactPath} ·{" "}
                        {isEn ? cand.noteEn : cand.noteVi}
                      </span>
                    }
                    value={formatBytes(cand.sizeBytes)}
                    onClick={() => toggleDevPath(cand.artifactPath)}
                    trailing={
                      <IosSwitch
                        checked={checked}
                        onChange={() => toggleDevPath(cand.artifactPath)}
                        ariaLabel={cand.artifactPath}
                      />
                    }
                  />
                );
              })
            )}
          </IosSection>
        </div>
      )}

      {/* TAB 3: PER-DRIVE RECYCLE BIN MANAGER */}
      {tab === "recycle" && (
        <div className="space-y-5">
          <section className="surface-hero-glass rounded-2xl p-5 flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-1">
              <p className="text-[12.5px] font-medium text-[var(--text-muted)]">
                {isEn
                  ? "Total Windows Recycle Bin across all drives"
                  : "Tổng dung lượng Thùng rác trên mọi ổ đĩa"}
              </p>
              <p className="text-[30px] font-bold leading-none tracking-tight text-[var(--text-primary)]">
                <AnimatedBytesText
                  bytes={recycleSummary?.totalBytes ?? 0}
                  prefix=""
                />
              </p>
              <p className="text-[12.5px] text-[var(--text-secondary)] tabular-nums">
                {(recycleSummary?.totalItems ?? 0).toLocaleString()}{" "}
                {isEn ? "items waiting in Recycle Bin" : "mục đang nằm trong Thùng rác"}
              </p>
            </div>

            <button
              type="button"
              disabled={
                recycleBusy ||
                !recycleToken ||
                (recycleSummary?.totalBytes ?? 0) === 0
              }
              onClick={() =>
                setConfirmRecycleScope({
                  root: null,
                  label: isEn ? "all drives" : "toàn bộ các ổ đĩa",
                  bytes: recycleSummary?.totalBytes ?? 0,
                  items: recycleSummary?.totalItems ?? 0,
                })
              }
              className="btn-ios-primary inline-flex items-center gap-2 px-5 py-3 text-[14px]"
            >
              <Trash2 className="h-4 w-4" />
              <span>{isEn ? "Empty All Bins" : "Dọn sạch toàn bộ"}</span>
            </button>
          </section>

          <IosSection
            title={isEn ? "Recycle Bin by Drive" : "Thùng rác theo từng ổ đĩa"}
          >
            {(recycleSummary?.drives ?? []).length === 0 ? (
              <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                {recycleBusy
                  ? isEn
                    ? "Querying Recycle Bin..."
                    : "Đang kiểm tra Thùng rác..."
                  : isEn
                    ? "All Recycle Bins are empty."
                    : "Thùng rác trên các ổ đĩa hiện đang trống."}
              </div>
            ) : (
              (recycleSummary?.drives ?? []).map((bin) => (
                <IosListRow
                  key={bin.rootPath}
                  icon={
                    <IosAppIcon color={bin.sizeBytes > 0 ? "orange" : "gray"}>
                      <Trash2 className="h-4 w-4" />
                    </IosAppIcon>
                  }
                  title={`${isEn ? "Drive" : "Ổ"} ${bin.driveLetter}${bin.label ? ` · ${bin.label}` : ""}`}
                  subtitle={
                    bin.itemCount > 0
                      ? `${bin.itemCount.toLocaleString()} ${isEn ? "deleted items" : "tệp đã xóa tạm"}`
                      : isEn
                        ? "Clean — 0 items"
                        : "Đã trống — 0 mục"
                  }
                  value={formatBytes(bin.sizeBytes)}
                  trailing={
                    bin.sizeBytes > 0 ? (
                      <button
                        type="button"
                        disabled={recycleBusy || !recycleToken}
                        onClick={(e) => {
                          e.stopPropagation();
                          setConfirmRecycleScope({
                            root: bin.rootPath,
                            label: `${isEn ? "Drive" : "ổ"} ${bin.driveLetter}`,
                            bytes: bin.sizeBytes,
                            items: bin.itemCount,
                          });
                        }}
                        className="btn-ios-secondary px-3.5 py-1.5 text-[12.5px]"
                      >
                        {isEn ? "Empty" : "Dọn ổ này"}
                      </button>
                    ) : (
                      <span className="inline-flex items-center gap-1 text-[12px] font-medium text-[var(--ok)]">
                        <ShieldCheck className="h-3.5 w-3.5" />
                        <span>{isEn ? "Clean" : "Sạch"}</span>
                      </span>
                    )
                  }
                />
              ))
            )}
          </IosSection>
        </div>
      )}

      {/* iOS Confirmation Modal for Fast Dev Artifact Purge */}
      <AnimatePresence>
        {confirmDevModal && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-sm"
            onClick={() => setConfirmDevModal(false)}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.94 }}
              transition={SPRING_SNAPPY}
              onClick={(e) => e.stopPropagation()}
              className="surface-card w-full max-w-md rounded-2xl p-6 space-y-4"
            >
              <div className="flex items-start gap-3">
                <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-[var(--warn-soft)] text-[var(--warn)]">
                  <AlertTriangle className="h-5 w-5" />
                </span>
                <div>
                  <h3 className="text-[16.5px] font-bold text-[var(--text-primary)]">
                    {isEn
                      ? "Confirm Fast Build Purge"
                      : "Xác nhận dọn siêu tốc rác biên dịch"}
                  </h3>
                  <p className="mt-1 text-[13px] leading-relaxed text-[var(--text-secondary)]">
                    {isEn
                      ? `Permanently delete ${selectedDevPaths.length} verified build folder(s) (${formatBytes(selectedDevBytes)}) directly without passing through Recycle Bin. Source code is untouched.`
                      : `Xóa thẳng ${selectedDevPaths.length} thư mục biên dịch đã xác minh (${formatBytes(selectedDevBytes)}) để giải phóng ổ đĩa tức thì. Mã nguồn của bạn hoàn toàn không bị đụng tới.`}
                  </p>
                </div>
              </div>
              <div className="flex items-center justify-end gap-2.5 pt-2">
                <button
                  type="button"
                  onClick={() => setConfirmDevModal(false)}
                  className="btn-ios-secondary px-4 py-2 text-[13.5px]"
                >
                  {isEn ? "Cancel" : "Hủy"}
                </button>
                <button
                  type="button"
                  onClick={() => void handleConfirmPurgeDev()}
                  className="rounded-full bg-[var(--danger)] px-5 py-2 text-[13.5px] font-semibold text-white hover:opacity-90 transition"
                >
                  {isEn ? "Delete Permanently" : "Xóa ngay (+Giải phóng)"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* iOS Confirmation Modal for Recycle Bin Empty */}
      <AnimatePresence>
        {confirmRecycleScope && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-sm"
            onClick={() => setConfirmRecycleScope(null)}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.94 }}
              transition={SPRING_SNAPPY}
              onClick={(e) => e.stopPropagation()}
              className="surface-card w-full max-w-md rounded-2xl p-6 space-y-4"
            >
              <div className="flex items-start gap-3">
                <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-[var(--danger-soft)] text-[var(--danger)]">
                  <Trash2 className="h-5 w-5" />
                </span>
                <div>
                  <h3 className="text-[16.5px] font-bold text-[var(--text-primary)]">
                    {isEn ? "Empty Recycle Bin?" : "Dọn sạch Thùng rác vĩnh viễn?"}
                  </h3>
                  <p className="mt-1 text-[13px] leading-relaxed text-[var(--text-secondary)]">
                    {isEn
                      ? `Permanently remove ${confirmRecycleScope.items.toLocaleString()} item(s) (${formatBytes(confirmRecycleScope.bytes)}) from ${confirmRecycleScope.label}. This cannot be undone.`
                      : `Xóa vĩnh viễn ${confirmRecycleScope.items.toLocaleString()} mục (${formatBytes(confirmRecycleScope.bytes)}) trong Thùng rác của ${confirmRecycleScope.label}. Hành động này không thể hoàn tác.`}
                  </p>
                </div>
              </div>
              <div className="flex items-center justify-end gap-2.5 pt-2">
                <button
                  type="button"
                  onClick={() => setConfirmRecycleScope(null)}
                  className="btn-ios-secondary px-4 py-2 text-[13.5px]"
                >
                  {isEn ? "Cancel" : "Hủy"}
                </button>
                <button
                  type="button"
                  onClick={() => void handleConfirmEmptyRecycle()}
                  className="rounded-full bg-[var(--danger)] px-5 py-2 text-[13.5px] font-semibold text-white hover:opacity-90 transition"
                >
                  {isEn ? "Empty Permanently" : "Dọn sạch vĩnh viễn"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
