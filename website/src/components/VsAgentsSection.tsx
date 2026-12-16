import { Check, Minus, ShieldCheck, X } from "lucide-react";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

interface CompareRow {
  metricVi: string;
  metricEn: string;
  driveshiftVi: string;
  driveshiftEn: string;
  agentVi: string;
  agentEn: string;
  manualVi: string;
  manualEn: string;
}

const ROWS: CompareRow[] = [
  {
    metricVi: "Tốc độ lập kế hoạch",
    metricEn: "Planning Latency",
    driveshiftVi: "< 500 ms (Rust đa luồng Win32)",
    driveshiftEn: "< 500 ms (Native Win32 Rust)",
    agentVi: "30 – 90 giây chạy lệnh shell từng bước",
    agentEn: "30 – 90 s chaining shell commands",
    manualVi: "15 – 45 phút tự soi từng thư mục",
    manualEn: "15 – 45 min inspecting folders manually",
  },
  {
    metricVi: "Chi phí & Quyền riêng tư",
    metricEn: "Cost & Privacy",
    driveshiftVi: "0đ · 0 token · 100% offline",
    driveshiftEn: "$0 · 0 tokens · 100% offline",
    agentVi: "Tốn API token + gửi danh sách file lên cloud",
    agentEn: "Burns API quota + uploads file trees",
    manualVi: "Miễn phí nhưng tốn công sức",
    manualEn: "Free, high manual effort",
  },
  {
    metricVi: "Rủi ro xóa nhầm / Ảo giác",
    metricEn: "Data-Loss & Hallucination Risk",
    driveshiftVi: "0% — Dry-Run, BLAKE3 & SQLite WAL",
    driveshiftEn: "0% — Dry-Run, BLAKE3 & SQLite WAL",
    agentVi: "Dễ chạy nhầm lệnh xóa hoặc phá Junction",
    agentEn: "Can hallucinate destructive paths/links",
    manualVi: "Gãy shortcut app, phải cài lại từ đầu",
    manualEn: "Breaks app paths, forces reinstalls",
  },
  {
    metricVi: "Canh ổ đĩa 24/7 & USB Relink",
    metricEn: "24/7 Guardian & USB Relink",
    driveshiftVi: "Có sẵn trong System Tray & Volume Serial",
    driveshiftEn: "Built-in Tray Guardian & Volume Serial",
    agentVi: "Không chạy ngầm canh ổ tự động",
    agentEn: "No persistent OS background daemon",
    manualVi: "Không có — chỉ phát hiện khi ổ đầy đỏ",
    manualEn: "None — noticed only when C: turns red",
  },
  {
    metricVi: "Cứu hộ cài lại Windows & Hoàn tác",
    metricEn: "Reinstall Survival & 1-Click Undo",
    driveshiftVi: "Tự nối lại .driveshift-vault.json trong 2s",
    driveshiftEn: "Re-attaches .driveshift-vault.json in 2s",
    agentVi: "Phải prompt lại và viết script thủ công",
    agentEn: "Must re-prompt and script manually",
    manualVi: "Mất sạch liên kết sau khi cài lại Win",
    manualEn: "All links lost after OS reinstall",
  },
];

export function VsAgentsSection({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";

  return (
    <section
      id="vs-agents"
      className="border-t border-[var(--line)] py-20 sm:py-24"
    >
      <div className="mx-auto max-w-6xl px-6 space-y-10">
        <ScrollReveal className="max-w-3xl space-y-3">
          <div className="inline-flex items-center gap-2 font-mono text-[11px] font-bold uppercase tracking-[0.14em] text-[var(--accent)]">
            <ShieldCheck className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? "WHY PURE-RUST AUTOPILOT BEATS AI AGENTS"
                : "TẠI SAO KHÔNG NÊN NHỜ AI AGENT DỌN Ổ ĐĨA?"}
            </span>
          </div>
          <h2 className="text-[clamp(1.75rem,3.1vw,2.65rem)] font-bold tracking-[-0.03em] leading-[1.15] text-[var(--fg)]">
            {isEn
              ? "Fast as local hardware. Safer than any prompt."
              : "Nhanh như phần cứng nội bộ. An toàn hơn mọi câu lệnh AI."}
          </h2>
          <p className="text-[15.5px] leading-relaxed text-[var(--fg-muted)]">
            {isEn
              ? "Asking an LLM agent to move gigabytes of apps burns tokens, runs slow PowerShell loops, and risks hallucinating destructive paths. DriveShift v3.0 solves storage deterministically in pure Rust."
              : "Nhờ AI Agent dọn ổ C: vừa tốn token, vừa chờ hàng phút chạy PowerShell, lại tiềm ẩn rủi ro xóa nhầm hoặc hỏng liên kết khi mất điện. DriveShift v3.0 thay thế hoàn toàn bằng lõi Rust xác định."}
          </p>
        </ScrollReveal>

        <ScrollReveal delay={0.08}>
          <div className="panel overflow-hidden rounded-2xl">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[680px] border-collapse text-left text-[13.5px]">
                <thead>
                  <tr className="border-b border-[var(--line)] bg-[var(--bg-muted)] font-mono text-[11px] uppercase tracking-wider text-[var(--fg-muted)]">
                    <th className="px-5 py-3.5 font-semibold">
                      {isEn ? "Capability" : "Tiêu chí"}
                    </th>
                    <th className="bg-[var(--accent-soft)] px-5 py-3.5 font-bold text-[var(--accent)]">
                      DriveShift v3.0 (Rust)
                    </th>
                    <th className="px-5 py-3.5 font-semibold">
                      {isEn ? "Cloud AI Agents" : "AI Agents (LLM)"}
                    </th>
                    <th className="px-5 py-3.5 font-semibold">
                      {isEn ? "Manual / WizTree" : "Thủ công / WizTree"}
                    </th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--line)]">
                  {ROWS.map((row) => (
                    <tr
                      key={row.metricEn}
                      className="transition hover:bg-[var(--bg-muted)]/50"
                    >
                      <td className="px-5 py-4 font-semibold text-[var(--fg)]">
                        {isEn ? row.metricEn : row.metricVi}
                      </td>
                      <td className="bg-[var(--accent-soft)]/50 px-5 py-4 font-semibold text-[var(--fg)]">
                        <span className="inline-flex items-start gap-2">
                          <Check className="mt-0.5 h-4 w-4 shrink-0 text-[var(--ok)]" />
                          <span>{isEn ? row.driveshiftEn : row.driveshiftVi}</span>
                        </span>
                      </td>
                      <td className="px-5 py-4 text-[var(--fg-muted)]">
                        <span className="inline-flex items-start gap-2">
                          <X className="mt-0.5 h-4 w-4 shrink-0 text-[#ef4444]" />
                          <span>{isEn ? row.agentEn : row.agentVi}</span>
                        </span>
                      </td>
                      <td className="px-5 py-4 text-[var(--fg-subtle)]">
                        <span className="inline-flex items-start gap-2">
                          <Minus className="mt-0.5 h-4 w-4 shrink-0" />
                          <span>{isEn ? row.manualEn : row.manualVi}</span>
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </ScrollReveal>
      </div>
    </section>
  );
}
