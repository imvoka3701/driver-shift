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
    <section id="download" className="mx-auto max-w-6xl px-6 py-24 sm:py-32 space-y-12">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-6">
        <div className="max-w-xl space-y-3">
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

        <a
          href={RELEASE_INFO.sha256SumsUrl}
          download="SHA256SUMS.txt"
          className="inline-flex items-center gap-2 rounded-lg border border-zinc-900/12 bg-white px-3.5 py-2 font-mono text-[12px] font-medium text-zinc-700 transition hover:border-zinc-900/25 hover:text-zinc-950 dark:border-white/12 dark:bg-white/[0.03] dark:text-zinc-300 dark:hover:border-white/25 dark:hover:text-white"
        >
          <FileText className="h-3.5 w-3.5 text-blue-500" />
          <span>Tải SHA256SUMS.txt</span>
        </a>
      </div>

      {/* Asymmetric Flagship Download Layout (7 + 5 cols) */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Primary Recommended MSI Card */}
        <div className="bento-card flex flex-col justify-between rounded-2xl p-7 sm:p-8 lg:col-span-7 space-y-8 border-zinc-900/15 dark:border-white/15">
          <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 rounded-full bg-blue-500/12 px-3 py-1 font-mono text-[11px] font-semibold text-blue-700 dark:text-blue-300">
                KHUYẾN NGHỊ CHO ĐA SỐ NGƯỜI DÙNG
              </span>
              <span className="font-mono text-[13px] font-bold text-zinc-950 dark:text-white tabular-nums">
                {primary.sizeLabel}
              </span>
            </div>

            <div>
              <h3 className="text-2xl font-bold tracking-[-0.025em] text-zinc-950 dark:text-white">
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
                "Siêu gọn chỉ 4.90 MB thuần Rust",
              ].map((pt) => (
                <div key={pt} className="flex items-center gap-2">
                  <Check className="h-3.5 w-3.5 shrink-0 text-emerald-500 stroke-[2.5]" />
                  <span>{pt}</span>
                </div>
              ))}
            </div>
          </div>

          <div className="space-y-3">
            <a
              href={primary.downloadUrl}
              download={primary.filename}
              className="flex w-full items-center justify-center gap-2.5 rounded-xl bg-zinc-950 px-5 py-3.5 text-[14.5px] font-semibold text-white transition hover:bg-zinc-800 active:scale-[0.995] dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-200"
            >
              <ArrowDownToLine className="h-4 w-4" />
              <span>Tải xuống {primary.filename}</span>
              <span className="font-mono text-[12px] opacity-65">({primary.sizeLabel})</span>
            </a>

            <div className="flex items-center justify-between gap-3 rounded-lg border border-zinc-900/[0.07] bg-zinc-50 px-3 py-2 font-mono text-[11px] dark:border-white/[0.07] dark:bg-[#07090d]">
              <code className="truncate text-zinc-500 dark:text-zinc-400">
                SHA-256: {primary.sha256}
              </code>
              <button
                type="button"
                onClick={() => void copyText(primary.id, primary.sha256)}
                className="inline-flex shrink-0 items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium text-zinc-700 hover:bg-zinc-200/70 dark:text-zinc-300 dark:hover:bg-white/10"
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

        {/* Right Stack: Portable ZIP + Standalone EXE */}
        <div className="flex flex-col gap-4 lg:col-span-5">
          {alternatives.map((art) => {
            const Icon = art.id === "portable" ? FileArchive : FileCode2;
            return (
              <div
                key={art.id}
                className="bento-card flex flex-1 flex-col justify-between rounded-2xl p-6 space-y-5"
              >
                <div className="space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2 text-zinc-900 dark:text-white">
                      <Icon className="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
                      <h3 className="text-[16px] font-bold tracking-[-0.015em]">
                        {art.title}
                      </h3>
                    </div>
                    <span className="font-mono text-[12px] font-semibold text-zinc-500 dark:text-zinc-400 tabular-nums">
                      {art.sizeLabel}
                    </span>
                  </div>
                  <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                    {art.description}
                  </p>
                </div>

                <div className="space-y-2">
                  <div className="flex items-center gap-2">
                    <a
                      href={art.downloadUrl}
                      download={art.filename}
                      className="flex flex-1 items-center justify-center gap-2 rounded-lg border border-zinc-900/12 bg-zinc-900/[0.03] px-3.5 py-2 text-[13px] font-semibold text-zinc-900 transition hover:bg-zinc-900/[0.07] dark:border-white/12 dark:bg-white/[0.04] dark:text-zinc-100 dark:hover:bg-white/[0.09]"
                    >
                      <ArrowDownToLine className="h-3.5 w-3.5" />
                      <span className="truncate">{art.filename}</span>
                    </a>
                    <button
                      type="button"
                      onClick={() => void copyText(art.id, art.sha256)}
                      className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-zinc-900/10 px-3 font-mono text-[11px] font-medium text-zinc-600 transition hover:text-zinc-950 dark:border-white/10 dark:text-zinc-400 dark:hover:text-white"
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
                  <div className="truncate font-mono text-[10.5px] text-zinc-400 dark:text-zinc-500">
                    {art.sha256}
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Minimalist Terminal Verification & Honest SmartScreen Strip */}
      <div className="bento-card rounded-2xl p-6 space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="space-y-1 max-w-2xl">
            <div className="flex items-center gap-2 text-[14px] font-semibold text-zinc-950 dark:text-white">
              <ShieldCheck className="h-4 w-4 text-emerald-500" />
              <span>Tự xác minh SHA-256 &amp; lưu ý minh bạch về Windows SmartScreen</span>
            </div>
            <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              DriveShift v1.0 là công cụ miễn phí mới phát hành chưa mua chứng chỉ EV Code Signing, nên lần mở đầu Windows có thể hiện thông báo SmartScreen. Hãy đối chiếu mã băm bằng PowerShell trước khi chọn{" "}
              <strong className="font-medium text-zinc-900 dark:text-zinc-200">
                More info → Run anyway
              </strong>
              .
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-white/[0.08] bg-[#07090d] px-4 py-3 font-mono text-[12px] text-zinc-200">
          <div className="flex items-center gap-2.5 min-w-0">
            <Terminal className="h-3.5 w-3.5 shrink-0 text-blue-400" />
            <code className="truncate">
              <span className="text-zinc-500 select-none">PS&gt; </span>
              {verifyCommand}
            </code>
          </div>
          <button
            type="button"
            onClick={() => void copyText("ps-cmd", verifyCommand)}
            className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-white/10 bg-white/[0.05] px-2.5 py-1 text-[11px] font-medium text-zinc-200 transition hover:bg-white/[0.1]"
          >
            {copiedId === "ps-cmd" ? (
              <>
                <Check className="h-3 w-3 text-emerald-400" />
                <span>Đã chép lệnh</span>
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
    </section>
  );
}
