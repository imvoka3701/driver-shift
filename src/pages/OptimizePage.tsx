import { useMemo, useState } from "react";
import {
  Archive,
  CheckCircle2,
  FolderOpen,
  FolderX,
  RotateCcw,
  Square,
  Trash2,
} from "lucide-react";
import {
  IosAppIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { CompressionAlgorithm } from "../types";

type OptimizeSection = "compactor" | "leftovers";

export function OptimizePage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const [section, setSection] = useState<OptimizeSection>("compactor");
  const [selectedLeftovers, setSelectedLeftovers] = useState<string[]>([]);

  const presets = useAppStore((s) => s.presets);

  // Compactor
  const inspection = useAppStore((s) => s.compactorInspection);
  const compactorToken = useAppStore((s) => s.compactorToken);
  const algorithm = useAppStore((s) => s.compactorAlgorithm);
  const setAlgorithm = useAppStore((s) => s.setCompactorAlgorithm);
  const compactorBusy = useAppStore((s) => s.compactorBusy);
  const lastCompress = useAppStore((s) => s.compactorLastResult);
  const lastDecompress = useAppStore((s) => s.compactorLastDecompress);
  const inspectFolder = useAppStore((s) => s.inspectCompactorFolder);
  const runCompress = useAppStore((s) => s.runCompressFolder);
  const runDecompress = useAppStore((s) => s.runDecompressFolder);
  const cancelCompactor = useAppStore((s) => s.cancelActiveCompactor);

  // Leftovers
  const leftoverReport = useAppStore((s) => s.leftoverReport);
  const leftoverScanning = useAppStore((s) => s.leftoverScanning);
  const leftoverCleaning = useAppStore((s) => s.leftoverCleaning);
  const runLeftoverScan = useAppStore((s) => s.runLeftoverScan);
  const cancelLeftoverScan = useAppStore((s) => s.cancelActiveLeftoverScan);
  const recycleLeftovers = useAppStore((s) => s.recycleSelectedLeftovers);

  const quickPresets = useMemo(
    () =>
      presets
        .filter((p) => !p.alreadyRelocated && p.sizeBytes >= 50 * 1024 * 1024)
        .slice(0, 4),
    [presets]
  );

  const selectedLeftoverSet = useMemo(
    () => new Set(selectedLeftovers),
    [selectedLeftovers]
  );

  const selectedLeftoverBytes = useMemo(() => {
    if (!leftoverReport) return 0;
    return leftoverReport.candidates
      .filter((c) => selectedLeftoverSet.has(c.path))
      .reduce((acc, c) => acc + c.sizeBytes, 0);
  }, [leftoverReport, selectedLeftoverSet]);

  const handlePickCompactorFolder = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Choose folder to compress in place" : "Chọn thư mục muốn nén gọn"
    );
    if (picked) {
      await inspectFolder(picked);
    }
  };

  const handleToggleLeftover = (path: string) => {
    setSelectedLeftovers((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path]
    );
  };

  const handleRecycleSelected = async () => {
    if (selectedLeftovers.length === 0) return;
    const res = await recycleLeftovers(selectedLeftovers);
    if (res && res.recycledCount > 0) {
      setSelectedLeftovers([]);
    }
  };

  const savedPct =
    inspection && inspection.logicalBytes > 0
      ? Math.round(
          (inspection.alreadySavedBytes / inspection.logicalBytes) * 100
        )
      : 0;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-[26px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn
              ? "Compress & Clean Leftovers"
              : "Nén gọn tại chỗ & Dọn tàn dư"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Free space right on C: without moving folders, and remove old uninstalled app data."
              : "Tiết kiệm dung lượng ngay trên ổ C: không đổi đường dẫn, và dọn rác app đã gỡ."}
          </p>
        </div>

        <IosSegmentedControl<OptimizeSection>
          value={section}
          onChange={setSection}
          options={[
            { id: "compactor", label: isEn ? "Compress" : "Nén tại chỗ" },
            { id: "leftovers", label: isEn ? "App Leftovers" : "Tàn dư app" },
          ]}
        />
      </div>

      {/* SECTION A: IN-PLACE COMPRESSION */}
      {section === "compactor" && (
        <div className="space-y-5">
          <div className="surface-card rounded-2xl p-6 space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div className="min-w-0 flex-1">
                <p className="text-[15px] font-semibold text-[var(--text-primary)]">
                  {inspection
                    ? inspection.folderPath
                    : isEn
                      ? "Choose any heavy folder to shrink"
                      : "Chọn thư mục nặng muốn nén gọn"}
                </p>
                <p className="mt-0.5 text-[13px] text-[var(--text-secondary)]">
                  {inspection
                    ? isEn
                      ? `${formatBytes(inspection.onDiskBytes)} on disk (${savedPct}% saved) · Est. ~${formatBytes(inspection.estimatedAdditionalSavingsBytes)} extra`
                      : `Đang chiếm ${formatBytes(inspection.onDiskBytes)} (đã giảm ${savedPct}%) · Ước tiết kiệm thêm ~${formatBytes(inspection.estimatedAdditionalSavingsBytes)}`
                    : isEn
                      ? "Apps and games keep working normally — 100% reversible in 1 tap."
                      : "Ứng dụng và game vẫn chạy bình thường, có thể giải nén lại bất cứ lúc nào."}
                </p>
              </div>

              {compactorBusy ? (
                <button
                  type="button"
                  onClick={() => void cancelCompactor()}
                  className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger-soft)] px-4 py-2 text-[13px] font-semibold text-[var(--danger)]"
                >
                  <Square className="h-3 w-3" />
                  <span>{isEn ? "Stop" : "Dừng"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void handlePickCompactorFolder()}
                  className={
                    inspection
                      ? "btn-ios-secondary px-4 py-2 text-[13px]"
                      : "btn-ios-primary px-5 py-2.5 text-[14px]"
                  }
                >
                  {inspection
                    ? isEn
                      ? "Change Folder"
                      : "Đổi thư mục"
                    : isEn
                      ? "Choose Folder"
                      : "Chọn thư mục"}
                </button>
              )}
            </div>

            {inspection && (
              <div className="flex flex-wrap items-center justify-between gap-3 hairline-t pt-4">
                <IosSegmentedControl<CompressionAlgorithm>
                  value={algorithm}
                  onChange={setAlgorithm}
                  options={[
                    { id: "XPRESS8K", label: isEn ? "Balanced" : "Cân bằng" },
                    { id: "XPRESS16K", label: isEn ? "Games" : "Tối ưu Game" },
                    { id: "LZX", label: isEn ? "Maximum" : "Nén tối đa" },
                  ]}
                />

                <div className="flex items-center gap-2">
                  {inspection.alreadySavedBytes > 0 && (
                    <button
                      type="button"
                      disabled={compactorBusy}
                      onClick={() => void runDecompress(inspection.folderPath)}
                      className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                      <span>{isEn ? "Restore Original" : "Giải nén lại"}</span>
                    </button>
                  )}

                  <button
                    type="button"
                    disabled={
                      compactorBusy ||
                      !inspection.supportsWofNtfs ||
                      !compactorToken
                    }
                    onClick={() => void runCompress(inspection.folderPath)}
                    className="btn-ios-primary inline-flex items-center gap-1.5 px-5 py-2.5 text-[14px]"
                  >
                    <Archive className="h-4 w-4" />
                    <span>{isEn ? "Compress Now" : "Nén ngay"}</span>
                  </button>
                </div>
              </div>
            )}
          </div>

          {lastCompress && (
            <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
              <IosAppIcon color="green">
                <CheckCircle2 className="h-4 w-4" />
              </IosAppIcon>
              <div>
                <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `Saved ${formatBytes(lastCompress.bytesSaved)} on disk`
                    : `Đã tiết kiệm thêm ${formatBytes(lastCompress.bytesSaved)}`}
                </p>
                <p className="text-[12.5px] text-[var(--text-secondary)]">
                  {formatBytes(lastCompress.onDiskBytesBefore)} →{" "}
                  {formatBytes(lastCompress.onDiskBytesAfter)} ·{" "}
                  {lastCompress.compressedFiles}{" "}
                  {isEn ? "files verified" : "tệp đã xác minh nguyên vẹn"}
                </p>
              </div>
            </div>
          )}

          {lastDecompress && (
            <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
              <IosAppIcon color="blue">
                <RotateCcw className="h-4 w-4" />
              </IosAppIcon>
              <p className="text-[14px] font-medium text-[var(--text-primary)]">
                {isEn
                  ? `Restored ${lastDecompress.decompressedFiles} file(s) to original size.`
                  : `Đã giải nén ${lastDecompress.decompressedFiles} tệp về dung lượng ban đầu.`}
              </p>
            </div>
          )}

          {quickPresets.length > 0 && (
            <IosSection
              title={
                isEn ? "Quick Picks on This PC" : "Chọn nhanh thư mục nặng trên máy"
              }
            >
              {quickPresets.map((p) => (
                <IosListRow
                  key={p.id}
                  icon={
                    <IosAppIcon color="teal">
                      <Archive className="h-4 w-4" />
                    </IosAppIcon>
                  }
                  title={p.name}
                  subtitle={p.path}
                  value={formatBytes(p.sizeBytes)}
                  chevron
                  onClick={() => void inspectFolder(p.path)}
                />
              ))}
            </IosSection>
          )}
        </div>
      )}

      {/* SECTION B: ORPHANED APP LEFTOVERS */}
      {section === "leftovers" && (
        <div className="space-y-5">
          <div className="surface-card flex flex-wrap items-center justify-between gap-4 rounded-2xl p-6">
            <div>
              <p className="text-[15.5px] font-semibold text-[var(--text-primary)]">
                {leftoverReport
                  ? isEn
                    ? `${leftoverReport.candidates.length} leftover folder(s) (${formatBytes(leftoverReport.totalReclaimableBytes)})`
                    : `Tìm thấy ${leftoverReport.candidates.length} thư mục tàn dư (${formatBytes(leftoverReport.totalReclaimableBytes)})`
                  : isEn
                    ? "Find data left behind by uninstalled apps"
                    : "Tìm thư mục rác của ứng dụng đã gỡ bỏ"}
              </p>
              <p className="mt-0.5 text-[13px] text-[var(--text-secondary)]">
                {isEn
                  ? "Always moved to Windows Recycle Bin so you can restore anytime."
                  : "Luôn chuyển vào Thùng rác Windows và tự tránh toàn bộ ứng dụng đang cài."}
              </p>
            </div>

            {leftoverScanning ? (
              <button
                type="button"
                onClick={() => void cancelLeftoverScan()}
                className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger-soft)] px-4 py-2 text-[13px] font-semibold text-[var(--danger)]"
              >
                <Square className="h-3 w-3" />
                <span>{isEn ? "Stop" : "Dừng"}</span>
              </button>
            ) : selectedLeftovers.length > 0 ? (
              <button
                type="button"
                disabled={leftoverCleaning}
                onClick={() => void handleRecycleSelected()}
                className="btn-ios-primary inline-flex items-center gap-2 px-5 py-2.5 text-[14px]"
              >
                <Trash2 className="h-4 w-4" />
                <span>
                  {isEn
                    ? `Clean ${formatBytes(selectedLeftoverBytes)}`
                    : `Dọn ${formatBytes(selectedLeftoverBytes)}`}
                </span>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => {
                  setSelectedLeftovers([]);
                  void runLeftoverScan(5, 14);
                }}
                className="btn-ios-primary px-5 py-2.5 text-[14px]"
              >
                {leftoverReport
                  ? isEn
                    ? "Scan Again"
                    : "Quét lại"
                  : isEn
                    ? "Scan Now"
                    : "Quét ngay"}
              </button>
            )}
          </div>

          {leftoverReport && (
            <IosSection
              title={isEn ? "Uninstalled App Folders" : "Thư mục tàn dư tìm thấy"}
            >
              {leftoverReport.candidates.length === 0 ? (
                <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                  {isEn
                    ? "All clean! No leftover folders found."
                    : "Sạch sẽ! Không phát hiện thư mục tàn dư nào."}
                </div>
              ) : (
                leftoverReport.candidates.map((cand) => {
                  const checked = selectedLeftoverSet.has(cand.path);
                  return (
                    <IosListRow
                      key={cand.id}
                      icon={
                        <IosAppIcon
                          color={cand.confidence === "HIGH" ? "red" : "orange"}
                        >
                          <FolderX className="h-4 w-4" />
                        </IosAppIcon>
                      }
                      title={cand.name}
                      subtitle={`${cand.parentLabel} · ${cand.staleDays} ${
                        isEn ? "days untouched" : "ngày chưa dùng"
                      }`}
                      value={formatBytes(cand.sizeBytes)}
                      onClick={() => handleToggleLeftover(cand.path)}
                      trailing={
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              void api.openPathInExplorer(cand.path);
                            }}
                            className="rounded-full p-1.5 text-[var(--text-muted)] hover:bg-[var(--fill-tertiary)]"
                            title="Explorer"
                          >
                            <FolderOpen className="h-4 w-4" />
                          </button>
                          <IosSwitch
                            checked={checked}
                            onChange={() => handleToggleLeftover(cand.path)}
                            ariaLabel={cand.name}
                          />
                        </div>
                      }
                    />
                  );
                })
              )}
            </IosSection>
          )}
        </div>
      )}
    </div>
  );
}
