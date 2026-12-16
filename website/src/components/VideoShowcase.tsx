import { useEffect, useRef, useState } from "react";
import {
  Activity,
  CheckCircle2,
  Cpu,
  Film,
  FolderSync,
  Layers,
  Pause,
  Play,
  Search,
  ShieldCheck,
  Usb,
} from "lucide-react";
import { MEDIA_CONFIG, type VideoChapter } from "../data/media";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

function AnimatedChapterCanvas({
  chapter,
  isEn,
}: {
  chapter: VideoChapter;
  isEn: boolean;
}) {
  if (chapter.id === "solver") {
    return (
      <div className="flex h-full w-full flex-col justify-between p-6 sm:p-8 text-left">
        <div className="flex items-center justify-between font-mono text-[11px] text-[#929aa6]">
          <span className="inline-flex items-center gap-1.5 text-[#ff5a1f] font-bold">
            <Cpu className="h-3.5 w-3.5" />
            01 / GOAL-BASED STORAGE SOLVER
          </span>
          <span className="text-[#10b981]">420 ms · 0 TOKENS</span>
        </div>

        <div className="my-auto space-y-3 py-4">
          <div className="flex items-center justify-between rounded-lg border border-white/10 bg-[#14171d] px-4 py-3 font-mono text-[12px]">
            <span className="text-[#cbd5e1]">
              {isEn ? "Target Goal:" : "Mục tiêu:"}{" "}
              <strong className="text-[#ff5a1f]">+50.0 GB on C:</strong>
            </span>
            <span className="text-[#10b981] font-bold">
              {isEn ? "GOAL MET (+57.0 GB)" : "ĐẠT MỤC TIÊU (+57.0 GB)"}
            </span>
          </div>
          {[
            {
              tag: "98/100 CACHE",
              name: "NVIDIA & DirectX Shader Cache",
              size: "+4.8 GB",
            },
            {
              tag: "94/100 HARDLINK",
              name: "14 Duplicate Footage / ISO Files",
              size: "+9.2 GB",
            },
            {
              tag: "88/100 JUNCTION",
              name: "Ollama Local Models + Android SDK",
              size: "+43.0 GB",
            },
          ].map((row) => (
            <div
              key={row.name}
              className="flex items-center justify-between gap-3 rounded-lg border border-white/[0.08] bg-[#111317] px-4 py-2.5 text-[12.5px]"
            >
              <div className="flex min-w-0 items-center gap-2.5">
                <CheckCircle2 className="h-4 w-4 shrink-0 text-[#10b981]" />
                <span className="hidden rounded bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10px] font-bold text-[#929aa6] sm:inline">
                  {row.tag}
                </span>
                <span className="truncate font-semibold text-white">
                  {row.name}
                </span>
              </div>
              <span className="shrink-0 font-mono font-bold text-[#10b981] tabular-nums">
                {row.size}
              </span>
            </div>
          ))}
        </div>

        <div className="flex items-center justify-between font-mono text-[11px] text-[#646c79]">
          <span>C:\ → D:\DriveShift_Vault</span>
          <span>SQLite WAL · BLAKE3 100%</span>
        </div>
      </div>
    );
  }

  if (chapter.id === "omnibar") {
    return (
      <div className="flex h-full w-full flex-col justify-between p-6 sm:p-8 text-left">
        <div className="flex items-center justify-between font-mono text-[11px] text-[#929aa6]">
          <span className="inline-flex items-center gap-1.5 text-[#ff5a1f] font-bold">
            <Search className="h-3.5 w-3.5" />
            02 / ZERO-LLM CTRL+K OMNIBAR
          </span>
          <span className="text-[#10b981]">0.08 ms · OFFLINE RUST</span>
        </div>

        <div className="my-auto mx-auto w-full max-w-xl rounded-xl border border-[#ff5a1f]/45 bg-[#111317] p-4 shadow-2xl space-y-3">
          <div className="flex items-center justify-between border-b border-white/10 pb-3 font-mono text-[14px] text-white">
            <span className="flex items-center gap-2.5">
              <Search className="h-4 w-4 text-[#ff5a1f]" />
              <span>
                {isEn ? "free 30gb on C: balanced" : "trống 30gb ổ C cân bằng"}
              </span>
            </span>
            <kbd className="shrink-0 whitespace-nowrap rounded border border-white/15 bg-white/[0.06] px-1.5 py-0.5 text-[10px] text-[#929aa6]">
              Ctrl K
            </kbd>
          </div>
          <div className="flex items-center justify-between rounded-lg border border-[#ff5a1f]/35 bg-[#ff5a1f]/10 px-3.5 py-2.5">
            <div>
              <span className="rounded bg-[#ff5a1f] px-1.5 py-0.5 font-mono text-[10px] font-bold text-white">
                SOLVE_GOAL
              </span>
              <p className="mt-1 text-[13px] font-semibold text-white">
                {isEn
                  ? "Solve deterministic Dry-Run plan for +30.0 GB on C:"
                  : "Lập kế hoạch Dry-Run giải phóng +30.0 GB trên ổ C:"}
              </p>
            </div>
            <span className="shrink-0 whitespace-nowrap font-mono text-[11px] text-[#10b981]">
              Enter ↵
            </span>
          </div>
        </div>

        <div className="flex items-center justify-between font-mono text-[11px] text-[#646c79]">
          <span>Vietnamese + ASCII + English</span>
          <span>0 Cloud Calls · 0 API Cost</span>
        </div>
      </div>
    );
  }

  if (chapter.id === "dedup-watchdog") {
    return (
      <div className="flex h-full w-full flex-col justify-between p-6 sm:p-8 text-left">
        <div className="flex items-center justify-between font-mono text-[11px] text-[#929aa6]">
          <span className="inline-flex items-center gap-1.5 text-[#ff5a1f] font-bold">
            <Activity className="h-3.5 w-3.5" />
            03 / BLAKE3 HARDLINK &amp; 15s CRASH WATCHDOG
          </span>
          <span className="text-[#10b981]">2.24 GB/s SIMD</span>
        </div>

        <div className="my-auto grid grid-cols-1 gap-3 sm:grid-cols-2 py-4">
          <div className="rounded-xl border border-white/10 bg-[#111317] p-4 space-y-2">
            <div className="flex items-center gap-2 font-mono text-[11px] font-bold text-[#10b981]">
              <Layers className="h-3.5 w-3.5" />
              <span>ATOMIC NTFS HARDLINK</span>
            </div>
            <p className="text-[13px] font-semibold text-white">
              {isEn
                ? "Same bytes, 1 physical disk block"
                : "Trùng 100% byte → gộp còn 1 bản trên đĩa"}
            </p>
            <p className="font-mono text-[11px] text-[#929aa6]">
              Project_A\video.mp4 ═══ Project_B\video.mp4
            </p>
            <p className="font-mono text-[11px] text-[#10b981]">
              ✓ {isEn ? "Every shortcut & path stays valid" : "Giữ nguyên mọi đường dẫn gốc"}
            </p>
          </div>

          <div className="rounded-xl border border-white/10 bg-[#111317] p-4 space-y-2">
            <div className="flex items-center gap-2 font-mono text-[11px] font-bold text-[#ff5a1f]">
              <ShieldCheck className="h-3.5 w-3.5" />
              <span>POST-MOVE 15s WATCHDOG</span>
            </div>
            <p className="text-[13px] font-semibold text-white">
              {isEn
                ? "Monitors exit code + Event ID 1000/1001"
                : "Giám sát mã thoát & Windows Event 1000/1001"}
            </p>
            <p className="font-mono text-[11px] text-[#929aa6]">
              CapCut.exe → watched 8.0s → exit 0
            </p>
            <p className="font-mono text-[11px] text-[#10b981]">
              ✓ HEALTHY · {isEn ? "Instant Rollback if crash" : "Tự nhắc hoàn tác nếu lỗi"}
            </p>
          </div>
        </div>

        <div className="flex items-center justify-between font-mono text-[11px] text-[#646c79]">
          <span>NTFS FileIndex Dedup Protection</span>
          <span>Windows Event Log Live Watch</span>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full w-full flex-col justify-between p-6 sm:p-8 text-left">
      <div className="flex items-center justify-between font-mono text-[11px] text-[#929aa6]">
        <span className="inline-flex items-center gap-1.5 text-[#ff5a1f] font-bold">
          <FolderSync className="h-3.5 w-3.5" />
          04 / REINSTALL SURVIVAL KIT &amp; USB SERIAL RELINK
        </span>
        <span className="text-[#10b981]">RE-ATTACH IN 2 SECONDS</span>
      </div>

      <div className="my-auto space-y-3 py-4">
        <div className="rounded-xl border border-[#ff5a1f]/40 bg-[#ff5a1f]/10 p-4 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <Usb className="h-4 w-4 text-[#ff5a1f]" />
            <div className="font-mono text-[12px]">
              <p className="font-bold text-white">
                {isEn
                  ? "External SSD shifted E: → F: (Serial 63F5-3CB0)"
                  : "Ổ rời đổi ký tự E: → F: (Volume Serial 63F5-3CB0)"}
              </p>
              <p className="text-[11px] text-[#cbd5e1]">
                D:\DriveShift_Vault\.driveshift-vault.json → 6 entries matched
              </p>
            </div>
          </div>
          <span className="rounded bg-[#10b981] px-2.5 py-1 font-mono text-[11px] font-bold text-[#0a0b0d]">
            6 / 6 RE-ATTACHED
          </span>
        </div>

        <div className="grid grid-cols-3 gap-2 font-mono text-[11px]">
          {["SteamLibrary", "Ollama Models", "Android SDK"].map((app) => (
            <div
              key={app}
              className="rounded-lg border border-white/10 bg-[#111317] px-3 py-2 text-center"
            >
              <p className="font-bold text-white">{app}</p>
              <p className="mt-0.5 text-[#10b981]">● HEALTHY</p>
            </div>
          ))}
        </div>
      </div>

      <div className="flex items-center justify-between font-mono text-[11px] text-[#646c79]">
        <span>Never overwrites existing folders on C:</span>
        <span>Zero Admin · asInvoker</span>
      </div>
    </div>
  );
}

export function VideoShowcase({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [progressPct, setProgressPct] = useState(0);

  const hasVideo = Boolean(MEDIA_CONFIG.demoVideoUrl);
  const activeChapter = MEDIA_CONFIG.chapters[activeIndex];

  // Auto-advance interactive walkthrough when no MP4 is attached yet
  useEffect(() => {
    if (hasVideo || !playing) return;
    const stepMs = 100;
    const chapterDurationMs = 6000;
    let elapsed = 0;
    setProgressPct(0);

    const timer = window.setInterval(() => {
      elapsed += stepMs;
      setProgressPct(Math.min(100, (elapsed / chapterDurationMs) * 100));
      if (elapsed >= chapterDurationMs) {
        elapsed = 0;
        setActiveIndex((prev) => (prev + 1) % MEDIA_CONFIG.chapters.length);
      }
    }, stepMs);

    return () => window.clearInterval(timer);
  }, [activeIndex, playing, hasVideo]);

  const selectChapter = (idx: number) => {
    setActiveIndex(idx);
    setProgressPct(0);
    if (hasVideo && videoRef.current) {
      videoRef.current.currentTime = MEDIA_CONFIG.chapters[idx].seconds;
      void videoRef.current.play();
      setPlaying(true);
    }
  };

  const togglePlay = () => {
    if (hasVideo && videoRef.current) {
      if (videoRef.current.paused) {
        void videoRef.current.play();
        setPlaying(true);
      } else {
        videoRef.current.pause();
        setPlaying(false);
      }
    } else {
      setPlaying((p) => !p);
    }
  };

  return (
    <section
      id="video-tour"
      className="border-t border-[var(--line)] py-20 sm:py-24"
    >
      <div className="mx-auto max-w-6xl px-6 space-y-10">
        <ScrollReveal className="flex flex-wrap items-end justify-between gap-4">
          <div className="max-w-2xl space-y-3">
            <div className="inline-flex items-center gap-2 font-mono text-[11px] font-bold uppercase tracking-[0.14em] text-[var(--accent)]">
              <Film className="h-3.5 w-3.5" />
              <span>
                {hasVideo
                  ? isEn
                    ? "60-SECOND PRODUCT DEMO VIDEO"
                    : "VIDEO HƯỚNG DẪN 60 GIÂY"
                  : isEn
                    ? "INTERACTIVE WALKTHROUGH · VIDEO THEATER READY"
                    : "MINH HỌA TƯƠNG TÁC · SẴN SÀNG NHÚNG VIDEO MP4"}
              </span>
            </div>
            <h2 className="text-[clamp(1.75rem,3.1vw,2.65rem)] font-bold tracking-[-0.03em] leading-[1.15] text-[var(--fg)]">
              {isEn
                ? "See all 4 Autopilot workflows in 60 seconds."
                : "Xem trọn 4 quy trình Autopilot trong 60 giây."}
            </h2>
            <p className="text-[15px] leading-relaxed text-[var(--fg-muted)]">
              {isEn
                ? "Jump to any chapter below to inspect how DriveShift solves C: drive space, parses offline commands, watches for crashes, and survives Windows reinstalls."
                : "Bấm vào từng mốc thời gian bên cạnh để xem cách DriveShift giải phóng ổ C:, hiểu lệnh tiếng Việt không cần AI, giám sát crash 15 giây và cứu hộ sau cài lại Win."}
            </p>
          </div>

          <button
            type="button"
            onClick={togglePlay}
            className="inline-flex cursor-pointer items-center gap-2 rounded-lg border border-[var(--line-strong)] bg-[var(--bg-elevated)] px-3.5 py-2 font-mono text-[12px] font-semibold text-[var(--fg)] hover:border-[var(--accent)] transition"
          >
            {playing ? (
              <>
                <Pause className="h-3.5 w-3.5 text-[var(--accent)]" />
                <span>{isEn ? "Pause Tour" : "Tạm dừng"}</span>
              </>
            ) : (
              <>
                <Play className="h-3.5 w-3.5 text-[var(--accent)] fill-current" />
                <span>{isEn ? "Resume Tour" : "Chạy tiếp"}</span>
              </>
            )}
          </button>
        </ScrollReveal>

        <ScrollReveal delay={0.08}>
          <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
            {/* Left: 16:9 Theater Viewport */}
            <div className="stage-window relative flex min-h-[340px] flex-col overflow-hidden rounded-2xl lg:col-span-7">
              {hasVideo && MEDIA_CONFIG.demoVideoUrl ? (
                <video
                  ref={videoRef}
                  src={MEDIA_CONFIG.demoVideoUrl}
                  controls
                  playsInline
                  className="h-full w-full object-cover"
                />
              ) : (
                <>
                  <div className="flex-1">
                    <AnimatedChapterCanvas
                      chapter={activeChapter}
                      isEn={isEn}
                    />
                  </div>
                  {/* Precision timeline progress bar */}
                  <div className="h-[3px] w-full bg-white/10">
                    <div
                      className="h-full bg-[#ff5a1f] transition-all duration-100"
                      style={{ width: `${progressPct}%` }}
                    />
                  </div>
                </>
              )}
            </div>

            {/* Right: Clickable Chapter Timeline */}
            <div className="flex flex-col justify-between gap-2.5 lg:col-span-5">
              {MEDIA_CONFIG.chapters.map((ch, idx) => {
                const active = idx === activeIndex;
                return (
                  <button
                    key={ch.id}
                    type="button"
                    onClick={() => selectChapter(idx)}
                    className={`group flex w-full cursor-pointer items-start gap-3.5 rounded-xl border p-4 text-left transition ${
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                        : "border-[var(--line)] bg-[var(--bg-elevated)] hover:border-[var(--line-strong)]"
                    }`}
                  >
                    <span
                      className={`mt-0.5 shrink-0 rounded px-1.5 py-0.5 font-mono text-[11px] font-bold tabular-nums ${
                        active
                          ? "bg-[var(--accent)] text-white"
                          : "bg-[var(--bg-muted)] text-[var(--fg-muted)]"
                      }`}
                    >
                      {ch.timestamp}
                    </span>
                    <div className="min-w-0 space-y-1">
                      <h3 className="text-[13.5px] font-bold text-[var(--fg)]">
                        {isEn ? ch.titleEn : ch.titleVi}
                      </h3>
                      <p className="text-[12.5px] leading-relaxed text-[var(--fg-muted)]">
                        {isEn ? ch.captionEn : ch.captionVi}
                      </p>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        </ScrollReveal>
      </div>
    </section>
  );
}
