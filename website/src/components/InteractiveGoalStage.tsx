import { useMemo, useState } from "react";
import {
  ArrowRight,
  Check,
  CheckCircle2,
  Copy,
  Cpu,
  HardDrive,
  Layers,
  Play,
  RotateCcw,
  Search,
  ShieldCheck,
  Terminal,
  Trash2,
} from "lucide-react";
import { BrandMark } from "./BrandMark";
import type { SiteLang } from "./Navbar";

type StageMode = "autopilot" | "omnibar" | "cli";
type Strategy = "CONSERVATIVE" | "BALANCED" | "MAXIMUM";

interface DemoCandidate {
  id: string;
  kind: "CACHE" | "HARDLINK" | "JUNCTION";
  titleVi: string;
  titleEn: string;
  path: string;
  gb: number;
  safety: number;
  minStrategy: Strategy;
}

const DEMO_CANDIDATES: DemoCandidate[] = [
  {
    id: "dx-cache",
    kind: "CACHE",
    titleVi: "NVIDIA & DirectX Shader Cache",
    titleEn: "NVIDIA & DirectX Shader Cache",
    path: "C:\\Users\\Alex\\AppData\\Local\\NVIDIA\\DXCache",
    gb: 4.8,
    safety: 98,
    minStrategy: "CONSERVATIVE",
  },
  {
    id: "hardlink-media",
    kind: "HARDLINK",
    titleVi: "Gộp 14 bản sao Video / ISO (NTFS Hardlink)",
    titleEn: "Merge 14 Video / ISO duplicates (NTFS Hardlink)",
    path: "C:\\Users\\Alex\\Downloads\\Footage_Archive",
    gb: 9.2,
    safety: 94,
    minStrategy: "CONSERVATIVE",
  },
  {
    id: "ollama",
    kind: "JUNCTION",
    titleVi: "Chuyển Ollama Local LLM Models",
    titleEn: "Relocate Ollama Local LLM Models",
    path: "C:\\Users\\Alex\\.ollama\\models",
    gb: 24.6,
    safety: 88,
    minStrategy: "CONSERVATIVE",
  },
  {
    id: "android-sdk",
    kind: "JUNCTION",
    titleVi: "Chuyển Android SDK & Gradle Cache",
    titleEn: "Relocate Android SDK & Gradle Cache",
    path: "C:\\Users\\Alex\\AppData\\Local\\Android\\Sdk",
    gb: 18.4,
    safety: 86,
    minStrategy: "BALANCED",
  },
  {
    id: "adobe-media",
    kind: "JUNCTION",
    titleVi: "Chuyển Adobe Premiere Media Cache",
    titleEn: "Relocate Adobe Premiere Media Cache",
    path: "C:\\Users\\Alex\\AppData\\Roaming\\Adobe\\Common",
    gb: 14.5,
    safety: 82,
    minStrategy: "BALANCED",
  },
  {
    id: "steam-cyber",
    kind: "JUNCTION",
    titleVi: "Chuyển Steam Library (Cyberpunk / Baldur's Gate)",
    titleEn: "Relocate Steam Library (Cyberpunk / Baldur's Gate)",
    path: "C:\\Program Files (x86)\\Steam\\steamapps\\common",
    gb: 62.0,
    safety: 68,
    minStrategy: "MAXIMUM",
  },
];

function strategyRank(s: Strategy) {
  return s === "CONSERVATIVE" ? 1 : s === "BALANCED" ? 2 : 3;
}

function parseLocalIntentPreview(query: string, isEn: boolean) {
  const norm = query
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/đ/g, "d")
    .trim();

  if (!norm) return null;
  if (norm.includes("cai lai") || norm.includes("reinstall") || norm.includes("vault")) {
    return {
      tag: "INSPECT_VAULT",
      text: isEn
        ? "Open Reinstall Survival Kit (.driveshift-vault.json)"
        : "Mở Bộ cứu hộ cài lại Windows (.driveshift-vault.json)",
      goalGb: null as number | null,
    };
  }
  if (norm.includes("trung") || norm.includes("dedup") || norm.includes("hardlink")) {
    return {
      tag: "SCAN_DUPLICATES",
      text: isEn
        ? "Run 3-Stage BLAKE3 Duplicate Finder (NTFS Hardlink)"
        : "Quét tệp trùng BLAKE3 3 bước (gộp NTFS Hardlink)",
      goalGb: null as number | null,
    };
  }
  if (norm.includes("cache") || norm.includes("rac") || norm.includes("shader")) {
    return {
      tag: "CLEAN_CACHES",
      text: isEn
        ? "Clean Safe Reconstructible Caches via Recycle Bin"
        : "Dọn bộ đệm tái tạo an toàn qua Thùng rác Windows",
      goalGb: 15,
    };
  }
  const m = norm.match(/(\d+(?:[.,]\d+)?)\s*(gb|g|tb)/);
  if (m) {
    const val = parseFloat(m[1].replace(",", "."));
    const gb = m[2] === "tb" ? Math.min(120, Math.round(val * 100)) : Math.min(120, Math.round(val));
    return {
      tag: "SOLVE_GOAL",
      text: isEn
        ? `Solve deterministic Dry-Run plan to reclaim +${gb} GB on C:`
        : `Lập kế hoạch Dry-Run giải phóng +${gb} GB trên ổ C:`,
      goalGb: gb,
    };
  }
  if (norm.includes("game") || norm.includes("steam") || norm.includes("ai") || norm.includes("ollama")) {
    return {
      tag: "FILTER_PRESETS",
      text: isEn
        ? "Filter Smart App Presets & stage 1-click NTFS Junctions"
        : "Lọc gợi ý ứng dụng nặng & dựng sẵn NTFS Junction 1 chạm",
      goalGb: 45,
    };
  }
  return {
    tag: "SOLVE_GOAL",
    text: isEn
      ? "Solve balanced +30 GB storage optimization plan on C:"
      : "Lập kế hoạch cân bằng giải phóng +30 GB trên ổ C:",
    goalGb: 30,
  };
}

export function InteractiveGoalStage({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const [mode, setMode] = useState<StageMode>("autopilot");
  const [goalGb, setGoalGb] = useState<number>(40);
  const [strategy, setStrategy] = useState<Strategy>("BALANCED");
  const [simulated, setSimulated] = useState<boolean>(false);
  const [omnibarQuery, setOmnibarQuery] = useState<string>(
    isEn ? "free 50gb on C:" : "trống 50gb ổ C"
  );
  const [copiedCli, setCopiedCli] = useState<boolean>(false);

  const diskTotalGb = 512;
  const initialFreeGb = 36.4;

  const eligible = useMemo(
    () =>
      DEMO_CANDIDATES.filter(
        (c) => strategyRank(c.minStrategy) <= strategyRank(strategy)
      ),
    [strategy]
  );

  const selectedSteps = useMemo(() => {
    let acc = 0;
    const picked: string[] = [];
    for (const c of eligible) {
      if (acc < goalGb) {
        picked.push(c.id);
        acc += c.gb;
      }
    }
    return new Set(picked);
  }, [eligible, goalGb]);

  const reclaimedGb = useMemo(
    () =>
      eligible
        .filter((c) => selectedSteps.has(c.id))
        .reduce((sum, c) => sum + c.gb, 0),
    [eligible, selectedSteps]
  );

  const projectedFreeGb = Math.min(diskTotalGb - 10, initialFreeGb + reclaimedGb);
  const initialUsedPct = ((diskTotalGb - initialFreeGb) / diskTotalGb) * 100;
  const projectedUsedPct = ((diskTotalGb - projectedFreeGb) / diskTotalGb) * 100;
  const reclaimedPct = Math.max(0, initialUsedPct - projectedUsedPct);

  const parsedIntent = useMemo(
    () => parseLocalIntentPreview(omnibarQuery, isEn),
    [omnibarQuery, isEn]
  );

  const cliCommand = `driveshift-cli plan --free ${goalGb} --drive C: --vault D:\\DriveShift_Vault --strategy ${strategy.toLowerCase()}`;

  const handleCopyCli = () => {
    void navigator.clipboard?.writeText(cliCommand);
    setCopiedCli(true);
    setTimeout(() => setCopiedCli(false), 1800);
  };

  return (
    <div
      id="autopilot-demo"
      className="stage-window mx-auto max-w-5xl overflow-hidden rounded-2xl text-left text-[#f3f4f6]"
    >
      {/* Simulated Frameless Desktop TitleBar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/10 bg-[#0a0b0e] px-4 py-2.5">
        <div className="flex items-center gap-2.5">
          <BrandMark size={20} />
          <span className="font-mono text-[11.5px] font-bold tracking-[0.06em] uppercase text-white">
            DriveShift
          </span>
          <span className="rounded border border-white/15 bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10px] text-[#929aa6]">
            v3.0.0 · RUST AUTOPILOT
          </span>
        </div>

        {/* Mode Tabs inside Window Chrome */}
        <div className="flex items-center gap-1 rounded-lg border border-white/10 bg-white/[0.04] p-0.5 font-mono text-[11px]">
          <button
            type="button"
            onClick={() => setMode("autopilot")}
            className={`cursor-pointer rounded-md px-2.5 py-1 font-semibold transition ${
              mode === "autopilot"
                ? "bg-[#ff5a1f] text-white"
                : "text-[#929aa6] hover:text-white"
            }`}
          >
            {isEn ? "Goal Solver" : "Autopilot"}
          </button>
          <button
            type="button"
            onClick={() => setMode("omnibar")}
            className={`cursor-pointer rounded-md px-2.5 py-1 font-semibold transition ${
              mode === "omnibar"
                ? "bg-[#ff5a1f] text-white"
                : "text-[#929aa6] hover:text-white"
            }`}
          >
            Ctrl+K Omnibar
          </button>
          <button
            type="button"
            onClick={() => setMode("cli")}
            className={`cursor-pointer rounded-md px-2.5 py-1 font-semibold transition ${
              mode === "cli"
                ? "bg-[#ff5a1f] text-white"
                : "text-[#929aa6] hover:text-white"
            }`}
          >
            CLI (.exe)
          </button>
        </div>

        <span className="hidden items-center gap-1.5 font-mono text-[10.5px] text-[#10b981] sm:inline-flex">
          <span className="h-1.5 w-1.5 rounded-full bg-[#10b981]" />
          {isEn ? "INTERACTIVE DEMO" : "TRẢI NGHIỆM TRỰC TIẾP"}
        </span>
      </div>

      {/* Mode 1: Interactive Goal-Based Storage Solver */}
      {mode === "autopilot" && (
        <div className="p-4 sm:p-6 space-y-5">
          {/* Interactive Controls Row */}
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
            <div className="lg:col-span-7 space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="font-mono text-[11px] font-semibold uppercase tracking-wider text-[#929aa6]">
                  {isEn
                    ? "Drag how much space you want back on C:"
                    : "Kéo thử số GB bạn muốn giải phóng trên ổ C:"}
                </span>
                <span className="font-mono text-[16px] font-bold tabular-nums text-[#ff5a1f]">
                  +{goalGb} GB
                </span>
              </div>

              <input
                type="range"
                min={10}
                max={120}
                step={5}
                value={goalGb}
                aria-label={isEn ? "Target free space in GB" : "Mục tiêu dung lượng giải phóng GB"}
                onChange={(e) => {
                  setGoalGb(Number(e.target.value));
                  setSimulated(false);
                }}
                className="hero-slider w-full"
              />

              <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                {[15, 40, 60, 100].map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    onClick={() => {
                      setGoalGb(preset);
                      if (preset >= 70) setStrategy("MAXIMUM");
                      setSimulated(false);
                    }}
                    className={`cursor-pointer rounded border px-2 py-0.5 font-mono text-[11px] font-semibold tabular-nums transition ${
                      goalGb === preset
                        ? "border-[#ff5a1f] bg-[#ff5a1f]/15 text-[#ff5a1f]"
                        : "border-white/10 bg-white/[0.03] text-[#929aa6] hover:border-white/25 hover:text-white"
                    }`}
                  >
                    +{preset} GB
                  </button>
                ))}
              </div>
            </div>

            <div className="lg:col-span-5 space-y-2 lg:border-l lg:border-white/10 lg:pl-4">
              <span className="block font-mono text-[11px] font-semibold uppercase tracking-wider text-[#929aa6]">
                {isEn ? "Safety Strategy" : "Mức chiến lược"}
              </span>
              <div className="grid grid-cols-3 gap-1 rounded-lg border border-white/10 bg-white/[0.03] p-1 text-[11.5px]">
                {(
                  [
                    { id: "CONSERVATIVE", vi: "Bảo thủ", en: "Safe" },
                    { id: "BALANCED", vi: "Cân bằng", en: "Balanced" },
                    { id: "MAXIMUM", vi: "Tối đa", en: "Maximum" },
                  ] as const
                ).map((s) => (
                  <button
                    key={s.id}
                    type="button"
                    onClick={() => {
                      setStrategy(s.id);
                      setSimulated(false);
                    }}
                    className={`cursor-pointer rounded py-1.5 font-semibold transition ${
                      strategy === s.id
                        ? "bg-white text-[#0a0b0d]"
                        : "text-[#929aa6] hover:text-white"
                    }`}
                  >
                    {isEn ? s.en : s.vi}
                  </button>
                ))}
              </div>
              <p className="font-mono text-[10.5px] text-[#646c79]">
                {isEn
                  ? "Solved in 0.42 ms · 0 LLM tokens · 100% offline Rust"
                  : "Tính xong trong 0.42 ms · 0 token AI · Rust thuần offline"}
              </p>
            </div>
          </div>

          {/* Hardware C: Drive Gauge */}
          <div className="rounded-xl border border-white/10 bg-[#111317] p-3.5 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[12px]">
              <div className="flex flex-wrap items-center gap-2">
                <HardDrive className="h-3.5 w-3.5 text-[#ff5a1f]" />
                <span className="font-bold text-white">C: (512 GB NVMe)</span>
                <span className="text-[#ff5a1f] tabular-nums">
                  {initialFreeGb.toFixed(1)} GB {isEn ? "free" : "trống"}
                </span>
                <ArrowRight className="h-3.5 w-3.5 text-[#646c79]" />
                <span className="font-bold text-[#10b981] tabular-nums">
                  {projectedFreeGb.toFixed(1)} GB {isEn ? "projected" : "sau tối ưu"}
                </span>
              </div>
              <span className="rounded bg-[#10b981]/15 px-2 py-0.5 font-bold text-[#10b981] tabular-nums">
                +{reclaimedGb.toFixed(1)} GB
              </span>
            </div>

            <div className="flex h-3 w-full overflow-hidden rounded bg-white/[0.06]">
              <div
                className="h-full transition-all duration-300"
                style={{
                  width: `${simulated ? projectedUsedPct : projectedUsedPct}%`,
                  backgroundColor:
                    projectedUsedPct > 84 ? "#ff5a1f" : "#64748b",
                }}
              />
              <div
                className="h-full transition-all duration-300"
                style={{
                  width: `${simulated ? 0 : reclaimedPct}%`,
                  backgroundColor: "#10b981",
                }}
              />
            </div>
          </div>

          {/* Dry-Run Candidate Rows */}
          <div className="overflow-hidden rounded-xl border border-white/10 bg-[#111317]">
            <div className="divide-y divide-white/[0.07]">
              {eligible.map((item) => {
                const picked = selectedSteps.has(item.id);
                return (
                  <div
                    key={item.id}
                    className={`flex items-center justify-between gap-3 px-3.5 py-2.5 text-[12.5px] transition ${
                      picked ? "bg-[#ff5a1f]/[0.07]" : "opacity-45"
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <span
                        className={`flex h-4 w-4 shrink-0 items-center justify-center rounded border font-mono text-[10px] ${
                          picked
                            ? simulated
                              ? "border-[#10b981] bg-[#10b981] text-[#0a0b0d]"
                              : "border-[#ff5a1f] bg-[#ff5a1f] text-white"
                            : "border-white/20"
                        }`}
                      >
                        {picked && <Check className="h-3 w-3 stroke-[3]" />}
                      </span>
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate font-semibold text-white">
                            {isEn ? item.titleEn : item.titleVi}
                          </span>
                          <span
                            className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[9.5px] font-bold ${
                              item.kind === "CACHE"
                                ? "bg-[#10b981]/15 text-[#10b981]"
                                : item.kind === "HARDLINK"
                                  ? "bg-[#10b981]/15 text-[#10b981]"
                                  : "bg-white/10 text-[#cbd5e1]"
                            }`}
                          >
                            {item.kind === "CACHE" && <Trash2 className="h-2.5 w-2.5" />}
                            {item.kind === "HARDLINK" && <Layers className="h-2.5 w-2.5" />}
                            {item.kind}
                          </span>
                          <span className="hidden font-mono text-[10px] text-[#646c79] sm:inline">
                            {item.safety}/100
                          </span>
                        </div>
                        <p className="truncate font-mono text-[10.5px] text-[#646c79]">
                          {item.path}
                        </p>
                      </div>
                    </div>

                    <span className="shrink-0 font-mono text-[12.5px] font-bold tabular-nums text-white">
                      +{item.gb.toFixed(1)} GB
                    </span>
                  </div>
                );
              })}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-white/10 bg-[#0a0b0e] px-4 py-3">
              <div className="flex items-center gap-2 font-mono text-[11px] text-[#929aa6]">
                <ShieldCheck className="h-3.5 w-3.5 text-[#10b981]" />
                <span>
                  {simulated
                    ? isEn
                      ? `Simulated: +${reclaimedGb.toFixed(1)} GB freed · BLAKE3 100% verified · Undo ready`
                      : `Mô phỏng hoàn tất: +${reclaimedGb.toFixed(1)} GB trống thêm · BLAKE3 khớp 100%`
                    : isEn
                      ? `${selectedSteps.size} steps staged · Zero data loss · Reversible`
                      : `Đã chọn ${selectedSteps.size} bước an toàn · Hoàn tác được 100%`}
                </span>
              </div>

              <button
                type="button"
                onClick={() => setSimulated((s) => !s)}
                className={`inline-flex cursor-pointer items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-[12px] font-semibold transition ${
                  simulated
                    ? "border border-[#10b981]/40 bg-[#10b981]/15 text-[#10b981]"
                    : "btn-vermilion"
                }`}
              >
                {simulated ? (
                  <>
                    <RotateCcw className="h-3.5 w-3.5" />
                    <span>{isEn ? "Reset Preview" : "Chạy thử lại"}</span>
                  </>
                ) : (
                  <>
                    <Play className="h-3.5 w-3.5 fill-current" />
                    <span>{isEn ? "Simulate Execution" : "Chạy mô phỏng"}</span>
                  </>
                )}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Mode 2: Live Zero-LLM Ctrl+K Command Omnibar Sandbox */}
      {mode === "omnibar" && (
        <div className="p-5 sm:p-6 space-y-4">
          <div className="flex items-center gap-3 rounded-xl border border-[#ff5a1f]/50 bg-[#111317] px-4 py-3">
            <Search className="h-4 w-4 shrink-0 text-[#ff5a1f]" />
            <input
              value={omnibarQuery}
              onChange={(e) => setOmnibarQuery(e.target.value)}
              aria-label={isEn ? "Test Ctrl+K offline command" : "Thử nhập lệnh Ctrl+K offline"}
              placeholder={
                isEn
                  ? 'Try: "free 50gb on C:", "clean cache", "find duplicates"...'
                  : 'Thử gõ: "trống 50gb ổ C", "dọn cache", "tìm file trùng"...'
              }
              className="w-full bg-transparent font-mono text-[13.5px] text-white placeholder:text-[#646c79] focus:outline-none"
            />
            <span className="shrink-0 rounded bg-[#10b981]/15 px-2 py-0.5 font-mono text-[10px] font-bold text-[#10b981]">
              0.08 ms · 0 TOKENS
            </span>
          </div>

          <div className="flex flex-wrap gap-1.5">
            {(isEn
              ? [
                  "free 50gb on C:",
                  "clean shader cache",
                  "move ai models",
                  "find duplicates",
                  "reinstall windows vault",
                ]
              : [
                  "trống 50gb ổ C",
                  "dọn cache gpu",
                  "chuyển model ai",
                  "tìm file trùng lặp",
                  "khôi phục sau cài lại win",
                ]
            ).map((chip) => (
              <button
                key={chip}
                type="button"
                onClick={() => setOmnibarQuery(chip)}
                className="cursor-pointer rounded-md border border-white/10 bg-white/[0.04] px-2.5 py-1 font-mono text-[11px] text-[#cbd5e1] hover:border-[#ff5a1f]/60 hover:text-white transition"
              >
                {chip}
              </button>
            ))}
          </div>

          {parsedIntent && (
            <div className="rounded-xl border border-white/10 bg-[#111317] p-4 space-y-2.5">
              <div className="flex items-center justify-between font-mono text-[11px]">
                <span className="inline-flex items-center gap-1.5 text-[#ff5a1f] font-bold">
                  <Cpu className="h-3.5 w-3.5" />
                  {parsedIntent.tag}
                </span>
                <span className="text-[#10b981]">
                  {isEn ? "Deterministic · No LLM required" : "Xác định 100% · Không cần AI"}
                </span>
              </div>
              <p className="text-[14px] font-semibold text-white">
                {parsedIntent.text}
              </p>
              {parsedIntent.goalGb && (
                <button
                  type="button"
                  onClick={() => {
                    setGoalGb(parsedIntent.goalGb ?? 40);
                    setMode("autopilot");
                  }}
                  className="inline-flex cursor-pointer items-center gap-1.5 font-mono text-[11.5px] font-semibold text-[#ff5a1f] hover:underline"
                >
                  <span>
                    {isEn
                      ? `Apply +${parsedIntent.goalGb} GB to Goal Solver →`
                      : `Áp dụng +${parsedIntent.goalGb} GB vào Goal Solver →`}
                  </span>
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {/* Mode 3: Real Headless Pure-Rust CLI Preview */}
      {mode === "cli" && (
        <div className="p-5 sm:p-6 space-y-3 font-mono text-[12px]">
          <div className="flex items-center justify-between gap-2 rounded-lg border border-white/10 bg-[#111317] px-3.5 py-2.5">
            <div className="flex min-w-0 items-center gap-2 overflow-x-auto">
              <Terminal className="h-3.5 w-3.5 shrink-0 text-[#ff5a1f]" />
              <code className="whitespace-nowrap text-[#f3f4f6]">
                $ {cliCommand}
              </code>
            </div>
            <button
              type="button"
              onClick={handleCopyCli}
              className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded border border-white/15 bg-white/[0.06] px-2 py-1 text-[10.5px] text-white hover:border-[#ff5a1f]"
            >
              {copiedCli ? (
                <>
                  <CheckCircle2 className="h-3 w-3 text-[#10b981]" />
                  <span>Copied</span>
                </>
              ) : (
                <>
                  <Copy className="h-3 w-3" />
                  <span>Copy</span>
                </>
              )}
            </button>
          </div>

          <pre className="overflow-x-auto rounded-xl border border-white/10 bg-[#08090c] p-4 text-[11.5px] leading-relaxed text-[#cbd5e1]">
{`DriveShift Autopilot Dry-Run Plan (420 ms)
  Source: C:  |  Target Vault: D:\\DriveShift_Vault  |  Strategy: ${strategy}
  Goal: +${goalGb}.0 GB  |  Selected: +${reclaimedGb.toFixed(1)} GB (GOAL MET)  |  Projected Free: 36.4 GB -> ${projectedFreeGb.toFixed(1)} GB

SEL  SAFE      RECLAIM  STEP                                 PATH
${eligible
  .map(
    (c) =>
      `${selectedSteps.has(c.id) ? "[x]" : "[ ]"}  ${c.safety}/100   ${c.gb.toFixed(1).padStart(5)} GB  ${c.titleEn.slice(0, 34).padEnd(36)} ${c.path}`
  )
  .join("\n")}`}
          </pre>
        </div>
      )}
    </div>
  );
}
