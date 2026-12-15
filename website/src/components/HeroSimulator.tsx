import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowRight,
  Check,
  Clock,
  FolderSync,
  HardDrive,
  Link2,
  Play,
  Radar,
  RotateCcw,
  ShieldCheck,
  Zap,
} from "lucide-react";

interface DemoItem {
  id: string;
  name: string;
  filesLabel: string;
  sourcePath: string;
  sizeGb: number;
  hashPreview: string;
}

const DEMO_ITEMS: DemoItem[] = [
  {
    id: "zalo",
    name: "Zalo",
    filesLabel: "4,812 tệp",
    sourcePath: "C:\\Users\\duc\\AppData\\Local\\Programs\\Zalo",
    sizeGb: 1.8,
    hashPreview: "9b4f1a...c82e",
  },
  {
    id: "capcut",
    name: "CapCut",
    filesLabel: "36,279 tệp • 8 sparse",
    sourcePath: "C:\\Users\\duc\\AppData\\Local\\CapCut",
    sizeGb: 1.5,
    hashPreview: "4e02d7...a19b",
  },
  {
    id: "gradle",
    name: ".gradle",
    filesLabel: "53,181 tệp",
    sourcePath: "C:\\Users\\duc\\.gradle",
    sizeGb: 3.0,
    hashPreview: "f18c63...77d0",
  },
  {
    id: "avd",
    name: "Android AVD",
    filesLabel: "19 ảnh máy ảo",
    sourcePath: "C:\\Users\\duc\\.android\\avd",
    sizeGb: 5.3,
    hashPreview: "3a79e5...04fc",
  },
];

const PIPELINE_STAGES = [
  { key: "copy", label: "Sao chép", detail: "SQLite WAL" },
  { key: "verify", label: "BLAKE3 2.24 GB/s", detail: "Đọc lại đĩa" },
  { key: "junction", label: "NTFS Junction", detail: "100ns delta" },
  { key: "done", label: "Hoàn tất", detail: "0 byte lỗi" },
];

type SimMode = "idle" | "running" | "crashed" | "done";

export function HeroSimulator() {
  const [driveCount, setDriveCount] = useState<2 | 3>(3);
  const [selected, setSelected] = useState<Record<string, boolean>>({
    zalo: true,
    capcut: true,
    gradle: true,
    avd: true,
  });
  const [targets, setTargets] = useState<Record<string, "D" | "E">>({
    zalo: "D",
    capcut: "D",
    gradle: "D",
    avd: "E",
  });
  const [mode, setMode] = useState<SimMode>("idle");
  const [stageIdx, setStageIdx] = useState<number>(-1);
  const timersRef = useRef<number[]>([]);

  const clearTimers = () => {
    for (const id of timersRef.current) {
      window.clearTimeout(id);
    }
    timersRef.current = [];
  };

  useEffect(() => clearTimers, []);

  const activeItems = DEMO_ITEMS.filter((i) => selected[i.id]);
  const freedC = activeItems.reduce((sum, i) => sum + i.sizeGb, 0);
  const addedD = activeItems
    .filter((i) => (driveCount === 2 ? "D" : targets[i.id]) === "D")
    .reduce((sum, i) => sum + i.sizeGb, 0);
  const addedE = activeItems
    .filter((i) => driveCount === 3 && targets[i.id] === "E")
    .reduce((sum, i) => sum + i.sizeGb, 0);

  const drives = [
    {
      letter: "C",
      label: "Windows (NVMe)",
      total: 256,
      used: 224,
      freed: freedC,
      added: 0,
    },
    {
      letter: "D",
      label: "Apps & Dev (NVMe)",
      total: 512,
      used: 240,
      freed: 0,
      added: addedD,
    },
    ...(driveCount === 3
      ? [
          {
            letter: "E",
            label: "Archive (HDD)",
            total: 1000,
            used: 310,
            freed: 0,
            added: addedE,
          },
        ]
      : []),
  ];

  const reset = () => {
    clearTimers();
    setMode("idle");
    setStageIdx(-1);
  };

  const runMove = (fromCheckpoint = false) => {
    if (activeItems.length === 0) return;
    clearTimers();
    setMode("running");
    if (fromCheckpoint) {
      setStageIdx(1);
      timersRef.current = [
        window.setTimeout(() => setStageIdx(2), 650),
        window.setTimeout(() => {
          setStageIdx(3);
          setMode("done");
        }, 1250),
      ];
      return;
    }
    setStageIdx(0);
    timersRef.current = [
      window.setTimeout(() => setStageIdx(1), 650),
      window.setTimeout(() => setStageIdx(2), 1350),
      window.setTimeout(() => {
        setStageIdx(3);
        setMode("done");
      }, 1950),
    ];
  };

  const triggerPowerLoss = () => {
    if (activeItems.length === 0) return;
    clearTimers();
    setStageIdx(0);
    setMode("crashed");
  };

  return (
    <div className="relative mx-auto max-w-5xl">
      {/* Subtle ambient glow behind the Windows 11 frame */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute -inset-x-10 -top-6 h-48 rounded-full bg-blue-500/15 blur-3xl dark:bg-blue-500/18"
      />

      <div className="app-stage-shell overflow-hidden rounded-2xl text-zinc-100">
        {/* Specular top 1px highlight */}
        <div className="specular-edge h-px w-full" />

        {/* Authentic Windows 11 Title Bar */}
        <div className="flex h-10 items-center justify-between border-b border-white/[0.07] bg-[#090b10] px-3.5 select-none">
          <div className="flex items-center gap-2.5 min-w-0">
            <div className="flex h-5 w-5 shrink-0 items-center justify-center rounded-[5px] bg-blue-500/20 text-blue-400">
              <svg viewBox="0 0 24 24" fill="none" className="h-3.5 w-3.5">
                <path
                  d="M4.5 9.5h11m0 0L12 6m3.5 3.5L12 13"
                  stroke="currentColor"
                  strokeWidth="2.4"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
                <rect x="4.5" y="16" width="15" height="2.6" rx="1.3" fill="currentColor" />
              </svg>
            </div>
            <span className="truncate text-[12px] font-medium text-zinc-300">
              DriveShift
            </span>
            <span className="hidden rounded border border-white/[0.08] bg-white/[0.03] px-1.5 py-0.5 font-mono text-[10px] text-zinc-400 sm:inline">
              asInvoker • Windows 11 NTFS
            </span>
          </div>

          {/* Interactive scenario toggle + Native Windows 11 Caption Controls */}
          <div className="flex items-center gap-3">
            <div className="flex items-center rounded-md border border-white/[0.08] bg-white/[0.03] p-0.5 text-[11px]">
              <button
                type="button"
                onClick={() => {
                  setDriveCount(2);
                  reset();
                }}
                className={`rounded px-2 py-0.5 font-medium transition ${
                  driveCount === 2
                    ? "bg-white text-zinc-950"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                2 ổ (C:, D:)
              </button>
              <button
                type="button"
                onClick={() => {
                  setDriveCount(3);
                  reset();
                }}
                className={`rounded px-2 py-0.5 font-medium transition ${
                  driveCount === 3
                    ? "bg-white text-zinc-950"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                3 ổ (C:, D:, E:)
              </button>
            </div>

            {/* Authentic Windows 11 ─ ☐ ✕ */}
            <div className="hidden items-center gap-1 text-zinc-500 sm:flex" aria-hidden="true">
              <span className="flex h-6 w-7 items-center justify-center rounded text-[11px] hover:bg-white/[0.06]">
                &#8212;
              </span>
              <span className="flex h-6 w-7 items-center justify-center rounded text-[10px] hover:bg-white/[0.06]">
                &#9744;
              </span>
              <span className="flex h-6 w-7 items-center justify-center rounded text-[11px] hover:bg-rose-500/80 hover:text-white">
                &#10005;
              </span>
            </div>
          </div>
        </div>

        {/* Authentic Fluent 2 Desktop Layout: Left Sidebar + Main Workspace */}
        <div className="grid grid-cols-1 md:grid-cols-[196px_1fr]">
          {/* Left Mica Sidebar */}
          <aside className="hidden flex-col justify-between border-r border-white/[0.06] bg-[#0a0c12] p-3 md:flex">
            <div className="space-y-1">
              <div className="flex items-center gap-2.5 rounded-lg bg-white/[0.08] px-2.5 py-2 text-[12.5px] font-medium text-white">
                <FolderSync className="h-3.5 w-3.5 text-blue-400" />
                <span>Di chuyển</span>
                <span className="ml-auto rounded bg-blue-500/20 px-1.5 py-0.5 font-mono text-[10px] text-blue-300">
                  {activeItems.length}
                </span>
              </div>
              <div className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-[12.5px] text-zinc-500">
                <Radar className="h-3.5 w-3.5" />
                <span>Quét dung lượng</span>
              </div>
              <div className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-[12.5px] text-zinc-500">
                <Link2 className="h-3.5 w-3.5" />
                <span>Kho liên kết</span>
                <span className="ml-auto font-mono text-[10px] text-emerald-400">
                  {mode === "done" ? activeItems.length : 3}
                </span>
              </div>
              <div className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-[12.5px] text-zinc-500">
                <Clock className="h-3.5 w-3.5" />
                <span>Lịch sử WAL</span>
              </div>
            </div>

            <div className="space-y-2 rounded-xl border border-white/[0.06] bg-white/[0.02] p-2.5">
              <div className="flex items-center gap-1.5 text-[11px] font-medium text-emerald-400">
                <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                <span>SQLite WAL • FULL</span>
              </div>
              <p className="font-mono text-[10px] leading-relaxed text-zinc-500">
                state.db sẵn sàng khôi phục tức thì nếu mất điện.
              </p>
            </div>
          </aside>

          {/* Main Workspace */}
          <div className="flex flex-col justify-between p-4 sm:p-5 space-y-4 bg-[#0d1017]">
            {/* Adaptive Multi-Drive Capacity Bar */}
            <div
              className={`grid grid-cols-1 gap-2.5 ${
                driveCount === 3 ? "sm:grid-cols-3" : "sm:grid-cols-2"
              }`}
            >
              {drives.map((d) => {
                const isDone = mode === "done";
                const freeNow = d.total - d.used;
                const freeAfter = freeNow + d.freed - d.added;
                const basePct = ((d.used - d.freed) / d.total) * 100;
                const freedPct = isDone ? 0 : (d.freed / d.total) * 100;
                const addedPct = (d.added / d.total) * 100;

                return (
                  <div
                    key={d.letter}
                    className="rounded-xl border border-white/[0.07] bg-white/[0.025] p-3 text-left"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <span
                          className={`flex h-6 w-6 items-center justify-center rounded-md font-mono text-[11px] font-bold ${
                            d.letter === "C"
                              ? "bg-amber-500/15 text-amber-300"
                              : "bg-blue-500/15 text-blue-300"
                          }`}
                        >
                          {d.letter}:
                        </span>
                        <div>
                          <div className="text-[12px] font-semibold text-zinc-100 leading-tight">
                            {d.label}
                          </div>
                          <div className="flex items-center gap-1 font-mono text-[10px] text-zinc-500">
                            <HardDrive className="h-2.5 w-2.5" />
                            <span>{d.total} GB NTFS</span>
                          </div>
                        </div>
                      </div>
                      {d.freed > 0 && (
                        <span className="font-mono text-[11px] font-semibold text-emerald-400">
                          +{d.freed.toFixed(1)}G
                        </span>
                      )}
                      {d.added > 0 && (
                        <span className="font-mono text-[11px] font-semibold text-blue-400">
                          -{d.added.toFixed(1)}G
                        </span>
                      )}
                    </div>

                    {/* Multi-segment bar */}
                    <div className="mt-2.5 flex h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
                      <div
                        className={`h-full transition-all duration-500 ${
                          d.letter === "C" && !isDone
                            ? "bg-amber-400/90"
                            : "bg-zinc-400"
                        }`}
                        style={{ width: `${Math.max(0, basePct)}%` }}
                      />
                      {freedPct > 0 && (
                        <div
                          className="h-full bg-emerald-400 transition-all duration-500"
                          style={{ width: `${freedPct}%` }}
                        />
                      )}
                      {addedPct > 0 && (
                        <div
                          className={`h-full transition-all duration-500 ${
                            isDone ? "bg-zinc-400" : "bg-blue-400"
                          }`}
                          style={{ width: `${addedPct}%` }}
                        />
                      )}
                    </div>

                    <div className="mt-2 flex items-center justify-between font-mono text-[10.5px] text-zinc-400 tabular-nums">
                      <span>
                        Trống:{" "}
                        <strong className="text-zinc-100">
                          {isDone ? freeAfter.toFixed(1) : freeNow.toFixed(1)} GB
                        </strong>
                      </span>
                      {!isDone && (d.freed > 0 || d.added > 0) && (
                        <span
                          className={
                            d.freed > 0 ? "text-emerald-400" : "text-blue-400"
                          }
                        >
                          → {freeAfter.toFixed(1)} GB
                        </span>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>

            {/* Interactive Queue Table OR Live Crash Recovery Overlay */}
            <AnimatePresence mode="wait">
              {mode === "crashed" ? (
                <motion.div
                  key="crash-panel"
                  initial={{ opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -6 }}
                  transition={{ duration: 0.22 }}
                  className="rounded-xl border border-amber-500/35 bg-amber-500/[0.07] p-4 text-left space-y-3"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2 text-amber-300">
                      <Zap className="h-4 w-4" />
                      <span className="font-mono text-[12px] font-bold uppercase tracking-wider">
                        Phát hiện ngắt nguồn đột ngột (SIGKILL / Crash)
                      </span>
                    </div>
                    <span className="rounded bg-emerald-500/15 px-2 py-0.5 font-mono text-[10.5px] font-semibold text-emerald-300">
                      0 BYTE MẤT MÁT
                    </span>
                  </div>

                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 font-mono text-[11px]">
                    <div className="rounded-lg border border-white/[0.07] bg-black/35 px-3 py-2 text-zinc-300">
                      <div className="text-[10px] text-zinc-500">TRẠNG THÁI BẢN GỐC (C:)</div>
                      <div className="mt-0.5 text-emerald-400 font-semibold">
                        Còn nguyên vẹn 100% — chưa xóa bất kỳ tệp nào
                      </div>
                    </div>
                    <div className="rounded-lg border border-white/[0.07] bg-black/35 px-3 py-2 text-zinc-300">
                      <div className="text-[10px] text-zinc-500">CHECKPOINT SQLITE WAL</div>
                      <div className="mt-0.5 text-blue-300 font-semibold">
                        Đã ghi nhận 28,410 tệp — sẵn sàng chạy tiếp
                      </div>
                    </div>
                  </div>

                  <div className="flex flex-wrap items-center gap-2 pt-1">
                    <button
                      type="button"
                      onClick={() => runMove(true)}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-white px-3.5 py-1.5 text-[12px] font-semibold text-zinc-950 transition hover:bg-zinc-200"
                    >
                      <Play className="h-3 w-3 fill-current" />
                      Tiếp tục từ checkpoint (1.05s)
                    </button>
                    <button
                      type="button"
                      onClick={reset}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/[0.04] px-3 py-1.5 text-[12px] font-medium text-zinc-200 transition hover:bg-white/[0.08]"
                    >
                      <RotateCcw className="h-3 w-3" />
                      Hoàn tác sạch về ổ gốc
                    </button>
                  </div>
                </motion.div>
              ) : (
                <motion.div
                  key="queue-list"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  className="overflow-hidden rounded-xl border border-white/[0.07] divide-y divide-white/[0.05] bg-white/[0.015]"
                >
                  {DEMO_ITEMS.map((item) => {
                    const checked = !!selected[item.id];
                    const dst = driveCount === 2 ? "D" : targets[item.id];
                    const verified = mode === "done" && checked;

                    return (
                      <div
                        key={item.id}
                        className={`flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5 text-left transition ${
                          checked ? "opacity-100" : "opacity-40"
                        }`}
                      >
                        <label className="flex cursor-pointer items-center gap-2.5 min-w-0">
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => {
                              reset();
                              setSelected((s) => ({ ...s, [item.id]: !s[item.id] }));
                            }}
                            className="h-3.5 w-3.5 rounded accent-blue-500"
                          />
                          <div>
                            <div className="flex items-center gap-2">
                              <span className="text-[12.5px] font-semibold text-zinc-100">
                                {item.name}
                              </span>
                              <span className="font-mono text-[10.5px] text-zinc-400 tabular-nums">
                                {item.sizeGb.toFixed(1)} GB
                              </span>
                              <span className="hidden text-[10.5px] text-zinc-500 lg:inline">
                                • {item.filesLabel}
                              </span>
                            </div>
                          </div>
                        </label>

                        <div className="flex items-center gap-2 font-mono text-[11px]">
                          {verified ? (
                            <span className="inline-flex items-center gap-1 rounded bg-emerald-500/15 px-2 py-0.5 text-[10.5px] text-emerald-300">
                              <Check className="h-3 w-3 stroke-[2.5]" />
                              blake3:{item.hashPreview} → {dst}:\Vault
                            </span>
                          ) : (
                            <>
                              <span className="hidden text-zinc-500 sm:inline">
                                C:\...\{item.name}
                              </span>
                              <ArrowRight className="h-3 w-3 text-zinc-600" />
                              <span className="text-blue-300">
                                {dst}:\DriveShift_Vault\{item.name}
                              </span>
                            </>
                          )}

                          {driveCount === 3 && !verified && (
                            <div className="ml-1 inline-flex rounded border border-white/[0.08] bg-black/40 p-0.5">
                              {(["D", "E"] as const).map((drv) => (
                                <button
                                  key={drv}
                                  type="button"
                                  onClick={() => {
                                    reset();
                                    setTargets((t) => ({ ...t, [item.id]: drv }));
                                  }}
                                  className={`rounded px-1.5 py-0.5 text-[10px] font-bold transition ${
                                    dst === drv
                                      ? "bg-blue-500 text-white"
                                      : "text-zinc-500 hover:text-zinc-200"
                                  }`}
                                >
                                  {drv}:
                                </button>
                              ))}
                            </div>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </motion.div>
              )}
            </AnimatePresence>

            {/* Bottom Interactive Action / Telemetry Strip */}
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-white/[0.07] bg-black/35 px-3.5 py-2.5">
              {mode === "running" || mode === "done" ? (
                <div className="flex flex-1 flex-wrap items-center gap-1.5">
                  {PIPELINE_STAGES.map((st, idx) => {
                    const isDone = idx < stageIdx || mode === "done";
                    const isCurrent = idx === stageIdx && mode === "running";
                    return (
                      <span
                        key={st.key}
                        className={`inline-flex items-center gap-1.5 rounded-md px-2 py-1 font-mono text-[10.5px] transition ${
                          isDone
                            ? "bg-emerald-500/15 text-emerald-300"
                            : isCurrent
                              ? "bg-blue-500/20 text-blue-300"
                              : "text-zinc-600"
                        }`}
                      >
                        {isDone ? (
                          <Check className="h-3 w-3 stroke-[2.5]" />
                        ) : (
                          <span
                            className={`h-1.5 w-1.5 rounded-full ${
                              isCurrent ? "bg-blue-400 animate-pulse" : "bg-zinc-600"
                            }`}
                          />
                        )}
                        <span>{st.label}</span>
                      </span>
                    );
                  })}
                </div>
              ) : (
                <div className="flex items-center gap-2 text-[12px] text-zinc-400">
                  <ShieldCheck className="h-4 w-4 shrink-0 text-emerald-400" />
                  <span>
                    Bấm thử quy trình di chuyển thật hoặc giả lập ngắt nguồn đột ngột
                  </span>
                </div>
              )}

              <div className="flex items-center gap-2">
                {mode !== "crashed" && (
                  <button
                    type="button"
                    disabled={activeItems.length === 0}
                    onClick={triggerPowerLoss}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-amber-500/30 bg-amber-500/10 px-3 py-1.5 text-[11.5px] font-medium text-amber-300 transition hover:bg-amber-500/20 disabled:opacity-40"
                  >
                    <Zap className="h-3 w-3" />
                    <span>Giả lập mất điện</span>
                  </button>
                )}

                {mode === "done" ? (
                  <button
                    type="button"
                    onClick={reset}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/[0.06] px-3 py-1.5 text-[12px] font-medium text-zinc-100 transition hover:bg-white/[0.12]"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    <span>Chạy lại</span>
                  </button>
                ) : mode !== "crashed" ? (
                  <button
                    type="button"
                    disabled={activeItems.length === 0 || mode === "running"}
                    onClick={() => runMove(false)}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-white px-3.5 py-1.5 text-[12px] font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                  >
                    <Play className="h-3 w-3 fill-current" />
                    <span>
                      {mode === "running"
                        ? "Đang xác minh..."
                        : `Di chuyển (+${freedC.toFixed(1)} GB)`}
                    </span>
                  </button>
                ) : null}
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
