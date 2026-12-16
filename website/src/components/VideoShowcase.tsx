import { MEDIA_CONFIG } from "../data/media";
import type { SiteLang } from "./Navbar";
import { ScrollReveal } from "./ScrollReveal";

export function VideoShowcase({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";

  return (
    <section id="video-tour" className="section-wash-warm py-20 sm:py-28">
      <div className="mx-auto max-w-5xl px-6 space-y-8">
        <ScrollReveal className="mx-auto max-w-2xl text-center space-y-3">
          <p className="text-[12.5px] font-bold uppercase tracking-[0.14em] text-[var(--accent)]">
            {isEn
              ? "LIVE APP WALKTHROUGH · VIETNAMESE VOICEOVER"
              : "VIDEO THỰC THI TRỰC TIẾP TRÊN WINDOWS"}
          </p>
          <h2 className="text-[clamp(1.75rem,3.2vw,2.65rem)] font-extrabold tracking-[-0.03em] leading-[1.14] text-[var(--fg)]">
            {isEn
              ? "See DriveShift v3.0 running live on Windows."
              : "Xem DriveShift v3.0 chạy thực tế trên máy."}
          </h2>
        </ScrollReveal>

        {/* ONLY the single clean real-app video inside crisp media border */}
        <ScrollReveal delay={0.08}>
          <div className="media-frame !bg-[#111317]">
            <video
              poster={MEDIA_CONFIG.demoPosterUrl}
              controls
              playsInline
              preload="metadata"
              className="block aspect-video w-full bg-[#111317] object-cover"
            >
              <source src={MEDIA_CONFIG.demoVideoWebmUrl} type="video/webm" />
              <source src={MEDIA_CONFIG.demoVideoUrl} type="video/mp4" />
            </video>
          </div>
        </ScrollReveal>
      </div>
    </section>
  );
}
