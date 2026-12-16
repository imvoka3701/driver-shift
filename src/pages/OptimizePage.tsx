import { useMemo, useState } from "react";
import {
  Archive,
  CheckCircle2,
  FolderOpen,
  FolderSearch,
  FolderX,
  HardDrive,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Square,
  Trash2,
} from "lucide-react";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { CompressionAlgorithm } from "../types";

type OptimizeSection = "compactor" | "leftovers";

export function OptimizePage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const [section, setSection] = useState<OptimizeSection>("compactor");
  const [folderInput, setFolderInput] = useState("");
  const [minSizeMb, setMinSizeMb] = useState(5);
  const [minStaleDays, setMinStaleDays] = useState(14);
  const [selectedLeftovers, setSelectedLeftovers] = useState<string[]>([]);

  const presets = useAppStore((s) => s.presets);

  // Compactor store
  const inspection = useAppStore((s) => s.compactorInspection);
  const compactorToken = useAppStore((s) => s.compactorToken);
  const algorithm = useAppStore((s) => s.compactorAlgorithm);
  const setAlgorithm = useAppStore((s) => s.setCompactorAlgorithm);
  const verifyBlake3 = useAppStore((s) => s.compactorVerifyBlake3);
  const setVerifyBlake3 = useAppStore((s) => s.setCompactorVerifyBlake3);
  const compactorBusy = useAppStore((s) => s.compactorBusy);
  const lastCompress = useAppStore((s) => s.compactorLastResult);
  const lastDecompress = useAppStore((s) => s.compactorLastDecompress);
  const inspectFolder = useAppStore((s) => s.inspectCompactorFolder);
  const runCompress = useAppStore((s) => s.runCompressFolder);
  const runDecompress = useAppStore((s) => s.runDecompressFolder);
  const cancelCompactor = useAppStore((s) => s.cancelActiveCompactor);

  // Leftovers store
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
      isEn
        ? "Select NTFS folder to inspect & compress"
        : "Chọn thư mục NTFS cần phân tích & nén trong suốt"
    );
    if (picked) {
      setFolderInput(picked);
      await inspectFolder(picked);
    }
  };

  const handleInspectClick = async () => {
    const target = folderInput.trim();
    if (!target) return;
    await inspectFolder(target);
  };

  const handleToggleLeftover = (path: string) => {
    setSelectedLeftovers((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path]
    );
  };

  const handleSelectHighConfidence = () => {
    if (!leftoverReport) return;
    setSelectedLeftovers(
      leftoverReport.candidates
        .filter((c) => c.confidence === "HIGH")
        .map((c) => c.path)
    );
  };

  const handleRecycleSelected = async () => {
    if (selectedLeftovers.length === 0) return;
    const res = await recycleLeftovers(selectedLeftovers);
    if (res && res.recycledCount > 0) {
      setSelectedLeftovers([]);
    }
  };

  const algorithms: {
    id: CompressionAlgorithm;
    title: string;
    descVi: string;
    descEn: string;
  }[] = [
    {
      id: "XPRESS8K",
      title: "XPRESS8K",
      descVi: "Cân bằng tốc độ đọc & tỉ lệ nén — khuyên dùng cho SDK, app làm việc",
      descEn: "Balanced read speed & ratio — best for dev SDKs and active apps",
    },
    {
      id: "XPRESS16K",
      title: "XPRESS16K",
      descVi: "Nén chặt hơn cho thư mục game & asset đồ họa lớn",
      descEn: "Tighter compression for heavy game assets & creative libraries",
    },
    {
      id: "LZX",
      title: "LZX (Max)",
      descVi: "Tiết kiệm tối đa 35–55% dung lượng cho thư mục ít ghi sửa",
      descEn: "Maximum 35–55% disk savings for cold & rarely written folders",
    },
  ];

  const activeFolderPath = inspection?.folderPath || folderInput.trim();
  const savedPct =
    inspection && inspection.logicalBytes > 0
      ? Math.round(
          (inspection.alreadySavedBytes / inspection.logicalBytes) * 100
        )
      : 0;

  return (
    <div className="space-y-5">
      {/* Header & Section Toggle */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--accent)]">
            <Archive className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? "SINGLE-DRIVE C: LIFELINE · ZERO ADMIN · 100% REVERSIBLE"
                : "CỨU TINH MÁY 1 Ổ C: · KHÔNG CẦN ADMIN · KHÔI PHỤC 100%"}
            </span>
          </div>
          <h2 className="mt-1 text-[20px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn
              ? "In-Place NTFS Compression & Orphaned Leftovers"
              : "Nén Trong Suốt NTFS LZX & Săn Tàn Dư App Đã Gỡ"}
          </h2>
          <p className="mt-0.5 text-[12.5px] text-[var(--text-secondary)]">
            {isEn
              ? "Reclaim gigabytes directly on C: without a second drive via native Win32 WOF compression, and safely recycle orphaned AppData leftovers."
              : "Tiết kiệm hàng chục GB ngay tại chỗ trên ổ C: bằng chuẩn nén nhân Windows (WOF) không đổi đường dẫn, và dọn rác tàn dư AppData qua Thùng rác."}
          </p>
        </div>

        <div className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] p-1">
          <button
            type="button"
            onClick={() => setSection("compactor")}
            className={cn(
              "inline-flex items-center gap-2 rounded-md px-3 py-1.5 text-[12px] font-semibold transition",
              section === "compactor"
                ? "bg-[var(--accent)] text-white"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            )}
          >
            <Archive className="h-3.5 w-3.5" />
            <span>{isEn ? "NTFS WOF Compactor" : "Nén NTFS LZX / XPRESS"}</span>
          </button>
          <button
            type="button"
            onClick={() => setSection("leftovers")}
            className={cn(
              "inline-flex items-center gap-2 rounded-md px-3 py-1.5 text-[12px] font-semibold transition",
              section === "leftovers"
                ? "bg-[var(--accent)] text-white"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            )}
          >
            <FolderX className="h-3.5 w-3.5" />
            <span>{isEn ? "Orphaned Leftovers" : "Tàn dư App đã gỡ"}</span>
            {leftoverReport && leftoverReport.candidates.length > 0 && (
              <span
                className={cn(
                  "rounded px-1.5 py-0.5 font-mono text-[10px] font-bold tabular-nums",
                  section === "leftovers"
                    ? "bg-black/20 text-white"
                    : "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                )}
              >
                {leftoverReport.candidates.length}
              </span>
            )}
          </button>
        </div>
      </div>

      {/* SECTION A: IN-PLACE NTFS WOF COMPACTOR */}
      {section === "compactor" && (
        <div className="space-y-4">
          <section className="surface-card rounded-xl p-4 space-y-4">
            <div className="flex flex-wrap items-center gap-2">
              <input
                type="text"
                value={folderInput}
                onChange={(e) => setFolderInput(e.target.value)}
                placeholder={
                  isEn
                    ? "Select or paste an NTFS folder path (e.g. C:\\Users\\...\\Android\\Sdk)"
                    : "Chọn hoặc dán đường dẫn thư mục NTFS (VD: C:\\Users\\...\\Android\\Sdk)"
                }
                className="min-w-[260px] flex-1 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                onClick={() => void handlePickCompactorFolder()}
                disabled={compactorBusy}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-card)] px-3 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] disabled:opacity-50 transition"
              >
                <FolderSearch className="h-3.5 w-3.5" />
                <span>{isEn ? "Browse..." : "Chọn thư mục..."}</span>
              </button>
              <button
                type="button"
                onClick={() => void handleInspectClick()}
                disabled={compactorBusy || !folderInput.trim()}
                className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-2 text-[12px] font-semibold text-white hover:opacity-90 disabled:opacity-50 transition"
              >
                <RefreshCw
                  className={cn("h-3.5 w-3.5", compactorBusy && "animate-spin")}
                />
                <span>{isEn ? "Inspect" : "Phân tích"}</span>
              </button>
              {compactorBusy && (
                <button
                  type="button"
                  onClick={() => void cancelCompactor()}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--danger)]/40 bg-[var(--danger-soft)] px-3 py-2 text-[12px] font-semibold text-[var(--danger)]"
                >
                  <Square className="h-3 w-3" />
                  <span>{isEn ? "Stop" : "Dừng"}</span>
                </button>
              )}
            </div>

            {quickPresets.length > 0 && (
              <div className="flex flex-wrap items-center gap-2 text-[11.5px]">
                <span className="text-[var(--text-muted)]">
                  {isEn ? "Quick inspect:" : "Chọn nhanh từ máy:"}
                </span>
                {quickPresets.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    disabled={compactorBusy}
                    onClick={() => {
                      setFolderInput(p.path);
                      void inspectFolder(p.path);
                    }}
                    className="inline-flex items-center gap-1.5 rounded-md bg-[var(--bg-elevated)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--accent-soft)] hover:text-[var(--accent)] transition"
                  >
                    <span>{p.name}</span>
                    <span className="font-mono text-[10.5px] text-[var(--text-muted)] tabular-nums">
                      {formatBytes(p.sizeBytes)}
                    </span>
                  </button>
                ))}
              </div>
            )}

            {/* Algorithm selector */}
            <div className="grid gap-2.5 sm:grid-cols-3">
              {algorithms.map((a) => {
                const active = algorithm === a.id;
                return (
                  <button
                    key={a.id}
                    type="button"
                    onClick={() => setAlgorithm(a.id)}
                    className={cn(
                      "rounded-lg border p-3 text-left transition",
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 hover:border-[var(--border-strong)]"
                    )}
                  >
                    <div className="flex items-center justify-between">
                      <span className="font-mono text-[12px] font-bold text-[var(--text-primary)]">
                        {a.title}
                      </span>
                      {active && (
                        <CheckCircle2 className="h-3.5 w-3.5 text-[var(--accent)]" />
                      )}
                    </div>
                    <p className="mt-1 text-[11.5px] leading-snug text-[var(--text-secondary)]">
                      {isEn ? a.descEn : a.descVi}
                    </p>
                  </button>
                );
              })}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
              <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--text-secondary)]">
                <input
                  type="checkbox"
                  checked={verifyBlake3}
                  onChange={(e) => setVerifyBlake3(e.target.checked)}
                  className="h-3.5 w-3.5 accent-[var(--accent)]"
                />
                <span>
                  {isEn
                    ? "Verify 100% BLAKE3 content hash before & after WOF compression"
                    : "Xác minh mã băm BLAKE3 trước & sau nén từng tệp (an toàn tuyệt đối)"}
                </span>
              </label>

              <span className="inline-flex items-center gap-1.5 font-mono text-[11px] text-[var(--text-muted)]">
                <ShieldCheck className="h-3.5 w-3.5 text-[var(--ok)]" />
                {isEn
                  ? "Auto-skips MP4/JPG/ZIP, active DBs & protected OS paths"
                  : "Tự bỏ qua MP4/JPG/ZIP, CSDL đang mở & thư mục hệ thống"}
              </span>
            </div>
          </section>

          {/* Inspection Telemetry Card */}
          {inspection && (
            <section className="surface-card rounded-xl p-4 space-y-4">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <HardDrive className="h-4 w-4 text-[var(--accent)]" />
                    <span className="truncate font-mono text-[12.5px] font-semibold text-[var(--text-primary)]">
                      {inspection.folderPath}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[11.5px] text-[var(--text-muted)]">
                    {isEn
                      ? `${inspection.totalFiles.toLocaleString()} total files · ${inspection.eligibleFiles.toLocaleString()} eligible for WOF compression · inspected in ${inspection.durationMs} ms`
                      : `${inspection.totalFiles.toLocaleString()} tệp · ${inspection.eligibleFiles.toLocaleString()} tệp đủ điều kiện nén WOF · quét xong trong ${inspection.durationMs} ms`}
                  </p>
                </div>

                {!inspection.supportsWofNtfs && (
                  <span className="rounded-md bg-[var(--danger-soft)] px-2.5 py-1 text-[11px] font-semibold text-[var(--danger)]">
                    {isEn ? "Requires NTFS Volume" : "Chỉ hỗ trợ phân vùng NTFS"}
                  </span>
                )}
              </div>

              <div className="grid gap-3 sm:grid-cols-4">
                <div className="rounded-lg bg-[var(--bg-elevated)] p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-[var(--text-muted)]">
                    {isEn ? "Logical Size" : "Dung lượng gốc"}
                  </span>
                  <p className="mt-1 font-mono text-[15px] font-bold tabular-nums text-[var(--text-primary)]">
                    {formatBytes(inspection.logicalBytes)}
                  </p>
                </div>
                <div className="rounded-lg bg-[var(--bg-elevated)] p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-[var(--text-muted)]">
                    {isEn ? "Actual On Disk" : "Đang chiếm trên đĩa"}
                  </span>
                  <p className="mt-1 font-mono text-[15px] font-bold tabular-nums text-[var(--text-primary)]">
                    {formatBytes(inspection.onDiskBytes)}
                  </p>
                </div>
                <div className="rounded-lg bg-[var(--bg-elevated)] p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-[var(--text-muted)]">
                    {isEn ? "Already Saved" : "Đã tiết kiệm sẵn"}
                  </span>
                  <p className="mt-1 font-mono text-[15px] font-bold tabular-nums text-[var(--ok)]">
                    {formatBytes(inspection.alreadySavedBytes)}{" "}
                    <span className="text-[11px] font-semibold">({savedPct}%)</span>
                  </p>
                </div>
                <div className="rounded-lg bg-[var(--ok-soft)] p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-[var(--ok)]">
                    {isEn ? "Est. Extra Savings" : "Ước tiết kiệm thêm"}
                  </span>
                  <p className="mt-1 font-mono text-[15px] font-bold tabular-nums text-[var(--ok)]">
                    ~{formatBytes(inspection.estimatedAdditionalSavingsBytes)}
                  </p>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2.5 pt-1">
                <button
                  type="button"
                  disabled={
                    compactorBusy ||
                    !inspection.supportsWofNtfs ||
                    !compactorToken
                  }
                  onClick={() => void runCompress(activeFolderPath)}
                  className="inline-flex items-center gap-2 rounded-lg bg-[var(--accent)] px-4 py-2 text-[12.5px] font-semibold text-white hover:opacity-90 disabled:opacity-50 transition"
                >
                  <Archive className="h-4 w-4" />
                  <span>
                    {compactorBusy
                      ? isEn
                        ? "Processing..."
                        : "Đang xử lý..."
                      : isEn
                        ? `Compress In-Place (${algorithm})`
                        : `Nén tại chỗ (${algorithm})`}
                  </span>
                </button>

                <button
                  type="button"
                  disabled={compactorBusy || !activeFolderPath}
                  onClick={() => void runDecompress(activeFolderPath)}
                  className="inline-flex items-center gap-2 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-card)] px-3.5 py-2 text-[12.5px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] disabled:opacity-50 transition"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  <span>
                    {isEn ? "Decompress to Original" : "Giải nén về nguyên bản"}
                  </span>
                </button>

                <button
                  type="button"
                  onClick={() => void api.openPathInExplorer(activeFolderPath)}
                  className="inline-flex items-center gap-1.5 rounded-lg px-3 py-2 text-[12px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition"
                >
                  <FolderOpen className="h-3.5 w-3.5" />
                  <span>Explorer</span>
                </button>
              </div>
            </section>
          )}

          {/* Last Compression / Decompression Report */}
          {lastCompress && (
            <section className="rounded-xl border border-[var(--ok)]/40 bg-[var(--ok-soft)] p-4 text-[12.5px]">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 font-semibold text-[var(--ok)]">
                  <CheckCircle2 className="h-4 w-4" />
                  <span>
                    {isEn
                      ? `Compressed ${lastCompress.compressedFiles} files with ${lastCompress.algorithm} — Saved ${formatBytes(lastCompress.bytesSaved)} on disk`
                      : `Đã nén ${lastCompress.compressedFiles} tệp (${lastCompress.algorithm}) — Tiết kiệm thật ${formatBytes(lastCompress.bytesSaved)}`}
                  </span>
                </div>
                <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                  {formatBytes(lastCompress.onDiskBytesBefore)} →{" "}
                  {formatBytes(lastCompress.onDiskBytesAfter)} ·{" "}
                  {lastCompress.durationMs} ms
                </span>
              </div>
              <p className="mt-1.5 text-[11.5px] text-[var(--text-secondary)]">
                {isEn
                  ? `BLAKE3 verified: ${lastCompress.blake3VerifiedFiles} · Skipped incompressible: ${lastCompress.skippedIncompressible} · Skipped locked: ${lastCompress.skippedLocked}`
                  : `Khớp BLAKE3: ${lastCompress.blake3VerifiedFiles} tệp · Bỏ qua không cần nén: ${lastCompress.skippedIncompressible} · Bỏ qua đang mở: ${lastCompress.skippedLocked}`}
              </p>
            </section>
          )}

          {lastDecompress && (
            <section className="rounded-xl border border-[var(--border-strong)] bg-[var(--bg-card)] p-4 text-[12.5px]">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `Restored ${lastDecompress.decompressedFiles} file(s) to raw NTFS storage`
                    : `Đã giải nén ${lastDecompress.decompressedFiles} tệp về trạng thái nguyên bản`}
                </span>
                <span className="font-mono text-[11px] text-[var(--text-muted)]">
                  {formatBytes(lastDecompress.onDiskBytesBefore)} →{" "}
                  {formatBytes(lastDecompress.onDiskBytesAfter)} ·{" "}
                  {lastDecompress.durationMs} ms
                </span>
              </div>
            </section>
          )}
        </div>
      )}

      {/* SECTION B: ORPHANED APP LEFTOVER HUNTER */}
      {section === "leftovers" && (
        <div className="space-y-4">
          <section className="surface-card rounded-xl p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex flex-wrap items-center gap-3 text-[12px]">
                <label className="flex items-center gap-2 text-[var(--text-secondary)]">
                  <span>{isEn ? "Min size:" : "Tối thiểu:"}</span>
                  <select
                    value={minSizeMb}
                    onChange={(e) => setMinSizeMb(Number(e.target.value))}
                    className="rounded-md border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2 py-1 font-mono text-[12px] text-[var(--text-primary)]"
                  >
                    <option value={5}>5 MB</option>
                    <option value={20}>20 MB</option>
                    <option value={50}>50 MB</option>
                  </select>
                </label>

                <label className="flex items-center gap-2 text-[var(--text-secondary)]">
                  <span>{isEn ? "Untouched at least:" : "Không đụng tối thiểu:"}</span>
                  <select
                    value={minStaleDays}
                    onChange={(e) => setMinStaleDays(Number(e.target.value))}
                    className="rounded-md border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2 py-1 font-mono text-[12px] text-[var(--text-primary)]"
                  >
                    <option value={14}>{isEn ? "14 days" : "14 ngày"}</option>
                    <option value={30}>{isEn ? "30 days" : "30 ngày"}</option>
                    <option value={60}>{isEn ? "60 days" : "60 ngày"}</option>
                  </select>
                </label>
              </div>

              <div className="flex items-center gap-2">
                {leftoverScanning ? (
                  <button
                    type="button"
                    onClick={() => void cancelLeftoverScan()}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--danger)]/40 bg-[var(--danger-soft)] px-3.5 py-2 text-[12px] font-semibold text-[var(--danger)]"
                  >
                    <Square className="h-3.5 w-3.5" />
                    <span>{isEn ? "Cancel Scan" : "Hủy quét"}</span>
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={() => {
                      setSelectedLeftovers([]);
                      void runLeftoverScan(minSizeMb, minStaleDays);
                    }}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-4 py-2 text-[12.5px] font-semibold text-white hover:opacity-90 transition"
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                    <span>
                      {isEn ? "Scan AppData Leftovers" : "Quét tàn dư AppData"}
                    </span>
                  </button>
                )}
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 hairline-t pt-2.5 text-[11.5px] text-[var(--text-muted)]">
              <span className="inline-flex items-center gap-1.5">
                <ShieldCheck className="h-3.5 w-3.5 text-[var(--ok)]" />
                {isEn
                  ? "Cross-checked against HKLM/HKCU Uninstall Registry, Program Files, Start Menu & running processes. Protected vendors never flagged."
                  : "Đối chiếu chéo Registry Uninstall (HKLM/HKCU), Program Files, Start Menu & tiến trình đang chạy. Danh sách hãng/hệ thống luôn được bảo vệ."}
              </span>
              {leftoverReport && (
                <span className="font-mono tabular-nums">
                  {leftoverReport.installedSignatureCount.toLocaleString()}{" "}
                  {isEn ? "installed signatures" : "chữ ký app đang cài"} ·{" "}
                  {leftoverReport.durationMs} ms
                </span>
              )}
            </div>
          </section>

          {leftoverReport && (
            <section className="surface-card rounded-xl p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex flex-wrap items-center gap-2 text-[12px]">
                  <span className="font-semibold text-[var(--text-primary)]">
                    {leftoverReport.candidates.length}{" "}
                    {isEn ? "candidate folder(s)" : "thư mục nghi tàn dư"}
                  </span>
                  <span className="font-mono text-[var(--ok)] font-bold tabular-nums">
                    ({formatBytes(leftoverReport.totalReclaimableBytes)})
                  </span>
                  {leftoverReport.candidates.length > 0 && (
                    <>
                      <button
                        type="button"
                        onClick={handleSelectHighConfidence}
                        className="rounded-md bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:text-[var(--accent)] transition"
                      >
                        {isEn ? "Select HIGH (≥30d)" : "Chọn độ tin cậy CAO"}
                      </button>
                      {selectedLeftovers.length > 0 && (
                        <button
                          type="button"
                          onClick={() => setSelectedLeftovers([])}
                          className="rounded-md px-2 py-1 text-[11px] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                        >
                          {isEn ? "Clear" : "Bỏ chọn"}
                        </button>
                      )}
                    </>
                  )}
                </div>

                {selectedLeftovers.length > 0 && (
                  <button
                    type="button"
                    disabled={leftoverCleaning}
                    onClick={() => void handleRecycleSelected()}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-2 text-[12px] font-semibold text-white hover:opacity-90 disabled:opacity-50 transition"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    <span>
                      {leftoverCleaning
                        ? isEn
                          ? "Moving to Recycle Bin..."
                          : "Đang đưa vào Thùng rác..."
                        : isEn
                          ? `Move ${selectedLeftovers.length} to Recycle Bin (${formatBytes(selectedLeftoverBytes)})`
                          : `Đưa ${selectedLeftovers.length} mục vào Thùng rác (${formatBytes(selectedLeftoverBytes)})`}
                    </span>
                  </button>
                )}
              </div>

              {leftoverReport.candidates.length === 0 ? (
                <div className="rounded-lg bg-[var(--bg-elevated)]/60 py-8 text-center text-[12.5px] text-[var(--text-secondary)]">
                  {isEn
                    ? "Clean! No orphaned AppData leftover folders matched your thresholds."
                    : "Sạch sẽ! Không phát hiện thư mục tàn dư AppData nào vượt ngưỡng đã chọn."}
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)]">
                  {leftoverReport.candidates.map((cand) => {
                    const checked = selectedLeftoverSet.has(cand.path);
                    return (
                      <div
                        key={cand.id}
                        className="flex flex-wrap items-center justify-between gap-3 py-2.5"
                      >
                        <label className="flex min-w-0 flex-1 cursor-pointer items-start gap-3">
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => handleToggleLeftover(cand.path)}
                            className="mt-1 h-4 w-4 accent-[var(--accent)]"
                          />
                          <div className="min-w-0 flex-1">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="font-semibold text-[13px] text-[var(--text-primary)]">
                                {cand.name}
                              </span>
                              <span
                                className={cn(
                                  "rounded px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase",
                                  cand.confidence === "HIGH"
                                    ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                                    : "bg-[var(--warn-soft)] text-[var(--warn)]"
                                )}
                              >
                                {cand.confidence === "HIGH"
                                  ? isEn
                                    ? "HIGH"
                                    : "TIN CẬY CAO"
                                  : isEn
                                    ? "MEDIUM"
                                    : "TRUNG BÌNH"}
                              </span>
                              <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-muted)]">
                                {cand.parentLabel} · {cand.staleDays}d
                              </span>
                            </div>
                            <p className="truncate font-mono text-[11px] text-[var(--text-muted)]">
                              {cand.path}
                            </p>
                            <p className="text-[11.5px] text-[var(--text-secondary)]">
                              {isEn ? cand.reasonEn : cand.reasonVi}
                            </p>
                          </div>
                        </label>

                        <div className="flex items-center gap-3">
                          <div className="text-right font-mono">
                            <p className="text-[12.5px] font-bold tabular-nums text-[var(--text-primary)]">
                              {formatBytes(cand.sizeBytes)}
                            </p>
                            <p className="text-[10.5px] text-[var(--text-muted)] tabular-nums">
                              {cand.fileCount.toLocaleString()}{" "}
                              {isEn ? "files" : "tệp"}
                            </p>
                          </div>
                          <button
                            type="button"
                            onClick={() => void api.openPathInExplorer(cand.path)}
                            title={isEn ? "Open in Explorer" : "Mở trong Explorer"}
                            className="rounded-md p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition"
                          >
                            <FolderOpen className="h-4 w-4" />
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </section>
          )}
        </div>
      )}
    </div>
  );
}
