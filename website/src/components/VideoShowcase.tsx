import { useEffect, useRef, useState } from "react";
import { Film, Pause, Play, Volume2, VolumeX } from "lucide-react";
import { MEDIA_CONFIG } from "../data/media";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

export function VideoShowcase({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [muted, setMuted] = useState(false);

  // Sync active chapter highlight with real video playback timestamp
  useEffect(() => {
    const el = videoRef.current;
    if (!el) return;

    const onTimeUpdate = () => {
      const t = el.currentTime;
      let idx = 0;
      for (let i = 0; i < MEDIA_CONFIG.chapters.length; i++) {
        if (t >= MEDIA_CONFIG.chapters[i].seconds - 0.15) {
          idx = i;
        }
      }
      setActiveIndex(idx);
    };
    const onPlay = () => setPlaying(true);
    const onPause = () => setPlaying(false);

    el.addEventListener("timeupdate", onTimeUpdate);
    el.addEventListener("play", onPlay);
    el.addEventListener("pause", onPause);
    return () => {
      el.removeEventListener("timeupdate", onTimeUpdate);
      el.removeEventListener("play", onPlay);
      el.removeEventListener("pause", onPause);
    };
  }, []);

  const selectChapter = (idx: number) => {
    setActiveIndex(idx);
    const el = videoRef.current;
    if (!el) return;
    el.currentTime = MEDIA_CONFIG.chapters[idx].seconds;
    el.muted = false;
    setMuted(false);
    void el.play();
  };

  const togglePlay = () => {
    const el = videoRef.current;
    if (!el) return;
    if (el.paused) {
      el.muted = muted;
      void el.play();
    } else {
      el.pause();
    }
  };

  const toggleMute = () => {
    const el = videoRef.current;
    if (!el) return;
    const next = !muted;
    el.muted = next;
    setMuted(next);
  };

  return (
    <section
      id="video-tour"
      className="tonal-recessed py-20 sm:py-28"
    >
      <div className="mx-auto max-w-6xl px-6 space-y-10">
        <ScrollReveal className="flex flex-wrap items-end justify-between gap-6">
          <div className="max-w-2xl space-y-3">
            <span className="inline-flex items-center gap-2 rounded-full bg-[var(--accent-soft)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--accent)]">
              <Film className="h-3.5 w-3.5" />
              <span>
                {isEn
                  ? "FULL HD PRODUCT WALKTHROUGH · VIETNAMESE VOICEOVER"
                  : "VIDEO HƯỚNG DẪN FULL HD · LỒNG TIẾNG VIỆT TỰ NHIÊN"}
              </span>
            </span>
            <h2 className="text-[clamp(1.75rem,3.1vw,2.65rem)] font-extrabold tracking-[-0.03em] leading-[1.14] text-[var(--fg)]">
              {isEn
                ? "Watch how DriveShift frees C: in 60 seconds."
                : "Xem hướng dẫn giải phóng ổ C: trong 60 giây."}
            </h2>
            <p className="text-[15.5px] leading-relaxed text-[var(--fg-muted)]">
              {isEn
                ? "Full narrated product demo with natural Vietnamese voiceover. Click any chapter on the right to jump straight to that feature."
                : "Video minh họa trực quan có giọng đọc Tiếng Việt tự nhiên. Bấm vào bất kỳ mốc thời gian nào bên cạnh để tua nhanh tới tính năng bạn quan tâm."}
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={toggleMute}
              className="btn-tonal inline-flex h-10 cursor-pointer items-center gap-2 rounded-full px-4 text-[13px]"
              aria-label={muted ? "Unmute video" : "Mute video"}
            >
              {muted ? (
                <VolumeX className="h-4 w-4 text-[var(--fg-muted)]" />
              ) : (
                <Volume2 className="h-4 w-4 text-[var(--accent)]" />
              )}
              <span>{muted ? (isEn ? "Muted" : "Tắt tiếng") : isEn ? "Sound On" : "Có tiếng"}</span>
            </button>

            <button
              type="button"
              onClick={togglePlay}
              className="btn-vermilion inline-flex h-10 cursor-pointer items-center gap-2 rounded-full px-5 text-[13px]"
            >
              {playing ? (
                <>
                  <Pause className="h-3.5 w-3.5 fill-current" />
                  <span>{isEn ? "Pause" : "Tạm dừng"}</span>
                </>
              ) : (
                <>
                  <Play className="h-3.5 w-3.5 fill-current" />
                  <span>{isEn ? "Play Video" : "Phát video"}</span>
                </>
              )}
            </button>
          </div>
        </ScrollReveal>

        <ScrollReveal delay={0.08}>
          <div className="grid grid-cols-1 items-start gap-7 lg:grid-cols-12">
            {/* Left: Borderless 16:9 Cinema Video Player */}
            <div className="tonal-card relative overflow-hidden rounded-[26px] bg-[#0e1014] lg:col-span-7">
              <video
                ref={videoRef}
                src={MEDIA_CONFIG.demoVideoUrl}
                poster={MEDIA_CONFIG.demoPosterUrl}
                controls
                playsInline
                preload="metadata"
                className="block aspect-video w-full bg-[#0e1014] object-cover"
              />
            </div>

            {/* Right: Borderless Tonal Chapter Timeline */}
            <div className="flex flex-col gap-2.5 lg:col-span-5">
              {MEDIA_CONFIG.chapters.map((ch, idx) => {
                const active = idx === activeIndex;
                return (
                  <button
                    key={ch.id}
                    type="button"
                    onClick={() => selectChapter(idx)}
                    className={`group flex w-full cursor-pointer items-start gap-3.5 rounded-2xl p-4 text-left transition-all duration-200 ${
                      active
                        ? "tonal-card bg-[var(--surface-2)]"
                        : "bg-transparent hover:bg-[var(--surface-2)]/60"
                    }`}
                  >
                    <span
                      className={`mt-0.5 shrink-0 rounded-full px-2.5 py-0.5 font-mono text-[11px] font-bold tabular-nums transition ${
                        active
                          ? "bg-[var(--accent)] text-white"
                          : "bg-[var(--surface-3)] text-[var(--fg-muted)] group-hover:text-[var(--fg)]"
                      }`}
                    >
                      {ch.timestamp}
                    </span>
                    <div className="min-w-0 space-y-1">
                      <h3 className="text-[14px] font-bold text-[var(--fg)]">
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
