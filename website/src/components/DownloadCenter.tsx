import { useState } from "react";
import {
  ArrowDownToLine,
  Check,
  Copy,
  FileArchive,
  FileCode2,
  FileText,
  ShieldCheck,
  Terminal,
} from "lucide-react";
import { RELEASE_INFO } from "../data/release";
import { ScrollReveal, handleSpotlightMove } from "./ScrollReveal";

export function DownloadCenter() {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [primary, ...alternatives] = RELEASE_INFO.artifacts;
  const verifyCommand = `Get-FileHash .\\${primary.filename} -Algorithm SHA256`;

  const copyText = async (id: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedId(id);
      setTimeout(() => setCopiedId(null), 2000);
    } catch {
      /* clipboard restricted */
    }
  };

  return (
    <section
      id="download"
      className="scroll-mt-24 mx-auto max-w-6xl px-6 py-24 sm:py-32 space-y-12 overflow-x-clip"
    >
      {/* Header */}
      <ScrollReveal className="flex flex-wrap items-end justify-between gap-6">
        <div className="max-w-xl space-y-3 min-w-0">
          <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
            Phát hành v{RELEASE_INFO.version} • {RELEASE_INFO.releaseDate}
          </p>
          <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-5xl dark:text-white">
            Tải xuống cho Windows.
          </h2>
          <p className="text-[15px] text-zinc-600 dark:text-zinc-400">
            {RELEASE_INFO.requirements}. Miễn phí trọn đời, không tài khoản, kèm mã{" "}
            <strong className="font-semibold text-zinc-900 dark:text-zinc-200">
              SHA-256
            </strong>{" "}
            công khai để tự đối chiếu tính toàn vẹn.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <a
            href={RELEASE_INFO.sha256SumsUrl}
            download="SHA256SUMS.txt"
            className="liquid-glass inline-flex shrink-0 items-center gap-2 rounded-xl px-4 py-2.5 font-mono text-[12px] font-medium text-zinc-700 hover:-translate-y-0.5 hover:text-zinc-950 dark:text-zinc-200 dark:hover:text-white"
          >
            <FileText className="h-3.5 w-3.5 text-blue-500 dark:text-sky-400" />
            <span>Tải SHA256SUMS.txt</span>
          </a>
          <a
            href={`${RELEASE_INFO.githubRepoUrl}/releases/tag/v${RELEASE_INFO.version}`}
            target="_blank"
            rel="noopener noreferrer"
            className="liquid-glass inline-flex shrink-0 items-center gap-2 rounded-xl px-4 py-2.5 font-mono text-[12px] font-medium text-zinc-700 hover:-translate-y-0.5 hover:text-zinc-950 dark:text-zinc-200 dark:hover:text-white"
          >
            <span>GitHub Release v{RELEASE_INFO.version}</span>
          </a>
        </div>
      </ScrollReveal>

      {/* Asymmetric Flagship Download Layout (7 + 5 cols) — min-w-0 on every wrapper prevents 390px overflow */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Primary Recommended MSI Card */}
        <ScrollReveal className="min-w-0 w-full lg:col-span-7 flex">
          <div
            onMouseMove={handleSpotlightMove}
            className="bento-card bento-spotlight bento-lift min-w-0 w-full flex flex-1 flex-col justify-between rounded-2xl p-6 sm:p-8 space-y-7 border-zinc-900/15 dark:border-white/15"
          >
            <div className="space-y-4 min-w-0">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="liquid-glass inline-flex items-center gap-1.5 rounded-full px-3 py-1 font-mono text-[10.5px] sm:text-[11px] font-semibold text-blue-700 dark:text-sky-300">
                  KHUYẾN NGHỊ CHO ĐA SỐ NGƯỜI DÙNG
                </span>
                <span className="font-mono text-[13px] font-bold text-zinc-950 dark:text-white tabular-nums">
                  {primary.sizeLabel}
                </span>
              </div>

              <div>
                <h3 className="text-xl sm:text-2xl font-bold tracking-[-0.025em] text-zinc-950 dark:text-white">
                  {primary.title}
                </h3>
                <p className="mt-2 text-[14.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                  {primary.description}
                </p>
              </div>

              <div className="grid grid-cols-1 gap-2 pt-1 sm:grid-cols-2 text-[13px] text-zinc-700 dark:text-zinc-300">
                {[
                  "Cài quyền User — không cần Admin",
                  "Gỡ sạch qua Windows Settings",
                  "Tự tạo shortcut Start Menu",
                  `Siêu gọn chỉ ${primary.sizeLabel} thuần Rust`,
                ].map((pt) => (
                  <div key={pt} className="flex items-center gap-2">
                    <Check className="h-3.5 w-3.5 shrink-0 text-emerald-500 stroke-[2.5]" />
                    <span>{pt}</span>
                  </div>
                ))}
              </div>
            </div>

            <div className="space-y-3 min-w-0">
              <a
                href={primary.downloadUrl}
                download={primary.filename}
                className="liquid-sheen group flex w-full items-center justify-center gap-2 rounded-xl bg-zinc-950 px-4 py-3.5 text-[13.5px] sm:text-[14.5px] font-semibold text-white transition duration-200 hover:-translate-y-0.5 hover:bg-zinc-800 active:scale-[0.99] dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-100"
              >
                <ArrowDownToLine className="h-4 w-4 shrink-0 transition-transform duration-200 group-hover:translate-y-0.5" />
                <span className="truncate">Tải {primary.filename}</span>
                <span className="shrink-0 font-mono text-[12px] opacity-65">
                  ({primary.sizeLabel})
                </span>
              </a>

              <div className="flex items-center justify-between gap-2.5 min-w-0 rounded-lg border border-zinc-900/[0.07] bg-zinc-50 px-3 py-2 font-mono text-[11px] dark:border-white/[0.07] dark:bg-[#07090d]">
                <code className="min-w-0 flex-1 truncate text-zinc-500 dark:text-zinc-400">
                  SHA-256: {primary.sha256}
                </code>
                <button
                  type="button"
                  onClick={() => void copyText(primary.id, primary.sha256)}
                  className="inline-flex w-[80px] shrink-0 cursor-pointer items-center justify-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium text-zinc-700 transition hover:bg-zinc-200/70 dark:text-zinc-300 dark:hover:bg-white/10"
                >
                  {copiedId === primary.id ? (
                    <>
                      <Check className="h-3 w-3 text-emerald-500" />
                      <span>Đã chép</span>
                    </>
                  ) : (
                    <>
                      <Copy className="h-3 w-3" />
                      <span>Chép</span>
                    </>
                  )}
                </button>
              </div>
            </div>
          </div>
        </ScrollReveal>

        {/* Right Stack: Portable ZIP + Standalone EXE */}
        <div className="flex min-w-0 w-full flex-col gap-4 lg:col-span-5">
          {alternatives.map((art, idx) => {
            const Icon = art.id === "portable" ? FileArchive : FileCode2;
            return (
              <ScrollReveal
                key={art.id}
                delay={0.06 + idx * 0.06}
                className="flex min-w-0 w-full flex-1"
              >
                <div
                  onMouseMove={handleSpotlightMove}
                  className="bento-card bento-spotlight bento-lift min-w-0 w-full flex flex-1 flex-col justify-between rounded-2xl p-5 sm:p-6 space-y-5"
                >
                  <div className="space-y-2 min-w-0">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-2 text-zinc-900 dark:text-white">
                        <Icon className="h-4 w-4 shrink-0 text-zinc-500 dark:text-zinc-400" />
                        <h3 className="truncate text-[16px] font-bold tracking-[-0.015em]">
                          {art.title}
                        </h3>
                      </div>
                      <span className="shrink-0 font-mono text-[12px] font-semibold text-zinc-500 dark:text-zinc-400 tabular-nums">
                        {art.sizeLabel}
                      </span>
                    </div>
                    <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                      {art.description}
                    </p>
                  </div>

                  <div className="space-y-2 min-w-0">
                    <div className="flex min-w-0 items-center gap-2">
                      <a
                        href={art.downloadUrl}
                        download={art.filename}
                        className="liquid-glass group flex min-w-0 flex-1 items-center justify-center gap-2 rounded-xl px-3 py-2 text-[12.5px] sm:text-[13px] font-semibold text-zinc-900 hover:-translate-y-0.5 dark:text-zinc-100"
                      >
                        <ArrowDownToLine className="h-3.5 w-3.5 shrink-0 transition-transform duration-200 group-hover:translate-y-0.5" />
                        <span className="truncate">{art.filename}</span>
                      </a>
                      <button
                        type="button"
                        onClick={() => void copyText(art.id, art.sha256)}
                        className="liquid-glass inline-flex h-9 w-[66px] shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-xl px-2 font-mono text-[11px] font-medium text-zinc-600 hover:-translate-y-0.5 hover:text-zinc-950 dark:text-zinc-300 dark:hover:text-white"
                        title="Sao chép mã SHA-256"
                      >
                        {copiedId === art.id ? (
                          <>
                            <Check className="h-3 w-3 text-emerald-500" />
                            <span>OK</span>
                          </>
                        ) : (
                          <>
                            <Copy className="h-3 w-3" />
                            <span>SHA</span>
                          </>
                        )}
                      </button>
                    </div>
                    <div className="w-full truncate font-mono text-[10.5px] text-zinc-400 dark:text-zinc-500">
                      {art.sha256}
                    </div>
                  </div>
                </div>
              </ScrollReveal>
            );
          })}
        </div>
      </div>

      {/* Minimalist Terminal Verification & Honest SmartScreen Strip */}
      <ScrollReveal delay={0.08} className="min-w-0 w-full">
        <div
          onMouseMove={handleSpotlightMove}
          className="bento-card bento-spotlight min-w-0 w-full rounded-2xl p-5 sm:p-6 space-y-4"
        >
          <div className="space-y-1 max-w-2xl">
            <div className="flex items-center gap-2 text-[14px] font-semibold text-zinc-950 dark:text-white">
              <ShieldCheck className="h-4 w-4 shrink-0 text-emerald-500" />
              <span>Tự xác minh SHA-256 &amp; lưu ý minh bạch về Windows SmartScreen</span>
            </div>
            <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              DriveShift v{RELEASE_INFO.version} là công cụ miễn phí chưa mua chứng chỉ EV Code Signing, nên lần mở đầu Windows có thể hiện thông báo SmartScreen. Hãy đối chiếu mã băm bằng PowerShell trước khi chọn{" "}
              <strong className="font-medium text-zinc-900 dark:text-zinc-200">
                More info → Run anyway
              </strong>
              .
            </p>
          </div>

          <div className="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between rounded-xl border border-white/[0.08] bg-[#07090d] px-4 py-3 font-mono text-[11.5px] sm:text-[12px] text-zinc-200 min-w-0">
            <div className="flex min-w-0 flex-1 items-start sm:items-center gap-2.5">
              <Terminal className="mt-0.5 sm:mt-0 h-3.5 w-3.5 shrink-0 text-blue-400" />
              <code className="min-w-0 flex-1 break-all sm:break-normal sm:overflow-x-auto">
                <span className="text-zinc-500 select-none">PS&gt; </span>
                {verifyCommand}
              </code>
            </div>
            <button
              type="button"
              onClick={() => void copyText("ps-cmd", verifyCommand)}
              className="inline-flex w-[114px] shrink-0 self-end sm:self-auto cursor-pointer items-center justify-center gap-1.5 rounded-md border border-white/10 bg-white/[0.06] px-2.5 py-1 text-[11px] font-medium text-zinc-200 transition hover:bg-white/[0.12]"
            >
              {copiedId === "ps-cmd" ? (
                <>
                  <Check className="h-3 w-3 text-emerald-400" />
                  <span>Đã chép</span>
                </>
              ) : (
                <>
                  <Copy className="h-3 w-3" />
                  <span>Chép lệnh</span>
                </>
              )}
            </button>
          </div>
        </div>
      </ScrollReveal>
    </section>
  );
}
