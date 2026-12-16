import { useState } from "react";
import {
  ArrowDownToLine,
  Check,
  Copy,
  FileCheck2,
  ShieldCheck,
  Terminal,
} from "lucide-react";
import { RELEASE_INFO } from "../data/release";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

export function DownloadCenter({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const copyText = (id: string, value: string) => {
    void navigator.clipboard?.writeText(value);
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 1800);
  };

  return (
    <section id="download" className="tonal-recessed py-20 sm:py-28">
      <div className="mx-auto max-w-6xl px-6 space-y-10">
        <ScrollReveal className="flex flex-wrap items-end justify-between gap-4">
          <div className="max-w-2xl space-y-3">
            <span className="inline-flex items-center gap-2 rounded-full bg-[var(--accent-soft)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--accent)]">
              <FileCheck2 className="h-3.5 w-3.5" />
              <span>
                {isEn
                  ? `Release v${RELEASE_INFO.version} · ${RELEASE_INFO.requirements}`
                  : `Phiên bản v${RELEASE_INFO.version} · ${RELEASE_INFO.requirements}`}
              </span>
            </span>
            <h2 className="text-[clamp(1.75rem,3.1vw,2.65rem)] font-extrabold tracking-[-0.03em] leading-[1.14] text-[var(--fg)]">
              {isEn
                ? "Download clean Pure-Rust installers."
                : "Tải miễn phí & đối chiếu SHA-256."}
            </h2>
            <p className="text-[15.5px] text-[var(--fg-muted)]">
              {isEn
                ? "Zero telemetry, zero ads, zero external DLL dependencies. Open-source MIT forever."
                : "Không quảng cáo, không theo dõi, 0 phụ thuộc DLL ngoài. Mã nguồn mở MIT miễn phí trọn đời."}
            </p>
          </div>

          <a
            href={RELEASE_INFO.sha256SumsUrl}
            download="SHA256SUMS.txt"
            className="tonal-card inline-flex items-center gap-2 rounded-full px-4 py-2.5 font-mono text-[12px] font-semibold text-[var(--fg)] hover:text-[var(--accent)] transition"
          >
            <ShieldCheck className="h-4 w-4 text-[var(--ok)]" />
            <span>SHA256SUMS.txt</span>
          </a>
        </ScrollReveal>

        {/* Borderless Tonal Cards Grid */}
        <div className="grid grid-cols-1 gap-5 md:grid-cols-2">
          {RELEASE_INFO.artifacts.map((art, idx) => (
            <ScrollReveal key={art.id} delay={idx * 0.05}>
              <div className="tonal-card tonal-card-lift flex h-full flex-col justify-between gap-5 rounded-[24px] p-6">
                <div className="space-y-3">
                  <div className="flex items-start justify-between gap-3">
                    <div className="space-y-1.5">
                      <span
                        className={`inline-block rounded-full px-3 py-0.5 text-[11px] font-bold ${
                          art.recommended
                            ? "bg-[var(--accent)] text-white"
                            : "bg-[var(--surface-1)] text-[var(--fg-muted)]"
                        }`}
                      >
                        {isEn ? art.badgeEn : art.badgeVi}
                      </span>
                      <h3 className="text-[17px] font-bold text-[var(--fg)]">
                        {isEn ? art.titleEn : art.titleVi}
                      </h3>
                    </div>
                    <span className="shrink-0 rounded-full bg-[var(--surface-1)] px-3 py-1 font-mono text-[12px] font-bold text-[var(--fg-muted)] tabular-nums">
                      {art.sizeLabel}
                    </span>
                  </div>

                  <p className="text-[13.5px] leading-relaxed text-[var(--fg-muted)]">
                    {isEn ? art.descriptionEn : art.descriptionVi}
                  </p>
                </div>

                <div className="space-y-3 pt-1">
                  <div className="flex items-center justify-between gap-2 rounded-xl bg-[var(--surface-1)] px-3.5 py-2.5 font-mono text-[11px]">
                    <span
                      className="truncate text-[var(--fg-muted)]"
                      title={art.sha256}
                    >
                      SHA-256: {art.sha256}
                    </span>
                    <button
                      type="button"
                      onClick={() => copyText(art.id, art.sha256)}
                      className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full bg-[var(--surface-2)] px-2.5 py-1 text-[10.5px] font-semibold text-[var(--fg)] hover:text-[var(--accent)] transition"
                    >
                      {copiedId === art.id ? (
                        <>
                          <Check className="h-3 w-3 text-[var(--ok)]" />
                          <span>OK</span>
                        </>
                      ) : (
                        <>
                          <Copy className="h-3 w-3" />
                          <span>Copy</span>
                        </>
                      )}
                    </button>
                  </div>

                  <a
                    href={art.downloadUrl}
                    download={art.filename}
                    className={`inline-flex h-11 w-full items-center justify-center gap-2 rounded-full text-[13.5px] font-semibold transition ${
                      art.recommended ? "btn-vermilion" : "btn-tonal"
                    }`}
                  >
                    <ArrowDownToLine className="h-4 w-4" />
                    <span>
                      {isEn ? "Download" : "Tải"} {art.filename}
                    </span>
                  </a>
                </div>
              </div>
            </ScrollReveal>
          ))}
        </div>

        {/* Borderless Integrity Verification Pill */}
        <ScrollReveal delay={0.12}>
          <div className="tonal-card flex flex-wrap items-center justify-between gap-3 rounded-2xl px-5 py-3.5 font-mono text-[12px]">
            <div className="flex min-w-0 items-center gap-2.5 overflow-x-auto">
              <Terminal className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <code className="whitespace-nowrap text-[var(--fg)]">
                certutil -hashfile {RELEASE_INFO.artifacts[0].filename} SHA256
              </code>
            </div>
            <button
              type="button"
              onClick={() =>
                copyText(
                  "certutil",
                  `certutil -hashfile ${RELEASE_INFO.artifacts[0].filename} SHA256`
                )
              }
              className="btn-tonal inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3.5 py-1.5 text-[11.5px]"
            >
              {copiedId === "certutil" ? (
                <>
                  <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                  <span>{isEn ? "Copied" : "Đã chép"}</span>
                </>
              ) : (
                <>
                  <Copy className="h-3.5 w-3.5" />
                  <span>{isEn ? "Copy Check Command" : "Chép lệnh kiểm tra"}</span>
                </>
              )}
            </button>
          </div>
        </ScrollReveal>
      </div>
    </section>
  );
}
