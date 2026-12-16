import type { SiteLang } from "./Navbar";

export function HeroVisualStage({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";

  return (
    <div className="relative mx-auto max-w-5xl">
      {/* Seamless floating 3D hero artwork — ZERO box, ZERO frame, ZERO borders */}
      <img
        src="./illustrations/hero-fun.jpg"
        alt={
          isEn
            ? "Playful 3D illustration of a relieved C: SSD sliding games, AI models, video tools, and folders smoothly across a vermilion bridge into a roomy emerald D: vault"
            : "Minh họa 3D sống động: ổ C: nhẹ nhõm trượt game, model AI, ứng dụng dựng phim và thư mục qua cầu nối sang ổ D: rộng rãi dưới khiên bảo vệ"
        }
        className="illust-seamless mx-auto block aspect-[16/9] w-full max-w-4xl object-contain transition-transform duration-700 ease-out hover:scale-[1.015]"
      />
    </div>
  );
}
