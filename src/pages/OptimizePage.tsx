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
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import {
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
    <div className="space-y-5">
      <PageMascotHero
        variant="optimize"
        state={
          compactorBusy || leftoverScanning || leftoverCleaning
            ? "scanning"
            : lastCompress
              ? "done"
              : "idle"
        }
        eyebrow={
          isEn
            ? "NTFS WOF Compression · Orphan App Cleaner"
            : "Nén trong suốt NTFS WOF · Dọn tàn dư app đã gỡ"
        }
        title={
          isEn
            ? "Compress & Clean Leftovers"
            : "Nén gọn tại chỗ & Dọn tàn dư"
        }
        subtitle={
          isEn
            ? "Shrink heavy folders directly on C: without changing paths, and clean leftover folders left behind by uninstalled apps."
            : "Tiết kiệm 25–45% dung lượng ngay trên ổ C: mà không đổi đường dẫn, đồng thời dọn rác tàn dư từ ứng dụng đã gỡ."
        }
        actions={
          <IosSegmentedControl<OptimizeSection>
            value={section}
            onChange={setSection}
            options={[
              { id: "compactor", label: isEn ? "Compress" : "Nén tại chỗ" },
              { id: "leftovers", label: isEn ? "App Leftovers" : "Tàn dư app" },
            ]}
          />
        }
      />

      {/* SECTION A: IN-PLACE COMPRESSION */}
      {section === "compactor" && (
        <div className="space-y-5">
          {!inspection ? (
            <MascotEmptyState
              variant="optimize"
              state={compactorBusy ? "scanning" : "idle"}
              title={
                isEn
                  ? "Choose any heavy folder to shrink on C:"
                  : "Chọn thư mục nặng muốn nén gọn tại chỗ"
              }
              description={
                isEn
                  ? "Uses native Windows NTFS WOF (XPRESS8K / XPRESS16K / LZX) transparent compression — apps and games keep launching identically and decompress seamlessly on read."
                  : "Dùng công nghệ nén trong suốt NTFS WOF của Windows (XPRESS8K / XPRESS16K / LZX) — ứng dụng và game vẫn mở bình thường, hoàn tác giải nén 1 chạm bất cứ lúc nào."
              }
              highlights={
                isEn
                  ? ["No second drive needed", "BLAKE3 integrity verified", "1-tap full decompress"]
                  : ["Không cần ổ đĩa thứ 2", "Xác minh nguyên vẹn BLAKE3", "Giải nén lại 1 chạm"]
              }
              action={
                compactorBusy ? (
                  <button
                    type="button"
                    onClick={() => void cancelCompactor()}
                    className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger-soft)] px-4 py-2 text-[13px] font-semibold text-[var(--danger)]"
                  >
                    <Square className="h-3.5 w-3.5" />
                    <span>{isEn ? "Stop" : "Dừng"}</span>
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={() => void handlePickCompactorFolder()}
                    className="btn-ios-primary inline-flex items-center gap-2 rounded-[9px] px-5 py-2.5 text-[13.5px] font-semibold"
                  >
                    <FolderOpen className="h-4 w-4" />
                    <span>{isEn ? "Choose Folder to Compress" : "Chọn thư mục để nén"}</span>
                  </button>
                )
              }
            />
          ) : (
          <div className="surface-card rounded-[12px] p-5 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div className="min-w-0 flex-1">
                <p className="truncate font-mono text-[14px] font-semibold text-[var(--text-primary)]">
                  {inspection.folderPath}
                </p>
                <p className="mt-0.5 text-[12.5px] text-[var(--text-secondary)]">
                  {isEn
                    ? `${formatBytes(inspection.onDiskBytes)} on disk (${savedPct}% saved) · Est. ~${formatBytes(inspection.estimatedAdditionalSavingsBytes)} extra`
                    : `Đang chiếm ${formatBytes(inspection.onDiskBytes)} (đã giảm ${savedPct}%) · Ước tiết kiệm thêm ~${formatBytes(inspection.estimatedAdditionalSavingsBytes)}`}
                </p>
              </div>

              {compactorBusy ? (
                <button
                  type="button"
                  onClick={() => void cancelCompactor()}
                  className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger-soft)] px-4 py-2 text-[13px] font-semibold text-[var(--danger)]"
                >
                  <Square className="h-3 w-3" />
                  <span>{isEn ? "Stop" : "Dừng"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void handlePickCompactorFolder()}
                  className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px]"
                >
                  {isEn ? "Change Folder" : "Đổi thư mục"}
                </button>
              )}
            </div>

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
                    className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3.5 py-2 text-[12.5px]"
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
                  className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-4 py-2 text-[13px] font-semibold"
                >
                  <Archive className="h-4 w-4" />
                  <span>{isEn ? "Compress Now" : "Nén ngay"}</span>
                </button>
              </div>
            </div>
          </div>
          )}

          {lastCompress && (
            <div className="surface-card flex items-center gap-3 rounded-[12px] px-4 py-3.5">
              <CheckCircle2 className="h-5 w-5 shrink-0 text-[var(--ok)]" />
              <div>
                <p className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `Saved ${formatBytes(lastCompress.bytesSaved)} on disk`
                    : `Đã tiết kiệm thêm ${formatBytes(lastCompress.bytesSaved)}`}
                </p>
                <p className="text-[12px] text-[var(--text-secondary)]">
                  {formatBytes(lastCompress.onDiskBytesBefore)} →{" "}
                  {formatBytes(lastCompress.onDiskBytesAfter)} ·{" "}
                  {lastCompress.compressedFiles}{" "}
                  {isEn ? "files verified" : "tệp đã xác minh nguyên vẹn"}
                </p>
              </div>
            </div>
          )}

          {lastDecompress && (
            <div className="surface-card flex items-center gap-3 rounded-[12px] px-4 py-3.5">
              <RotateCcw className="h-5 w-5 shrink-0 text-[var(--accent)]" />
              <p className="text-[13.5px] font-medium text-[var(--text-primary)]">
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
                  icon={<Archive className="h-[17px] w-[17px] text-[var(--accent)]" />}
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
                        <FolderX
                          className={
                            cand.confidence === "HIGH"
                              ? "h-[17px] w-[17px] text-[var(--danger)]"
                              : "h-[17px] w-[17px] text-[var(--warn)]"
                          }
                        />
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
