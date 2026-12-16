import type { SiteLang } from "./Navbar";

export function HeroVisualStage({ lang }: { lang: SiteLang }) {
  const isEn = lang === "en";

  return (
    <div className="mx-auto max-w-4xl">
      {/* Crisp bordered gallery frame kept specifically for illustrations */}
      <div className="media-frame group">
        <img
          src="./illustrations/hero-fun.jpg"
          alt={
            isEn
              ? "Playful 3D illustration of a relieved C: SSD sliding games, AI models, video tools, and folders smoothly across a vermilion bridge into a roomy emerald D: vault"
              : "Minh họa 3D sống động: ổ C: nhẹ nhõm trượt game, model AI, ứng dụng dựng phim và thư mục qua cầu nối sang ổ D: rộng rãi dưới khiên bảo vệ"
          }
          className="block aspect-[16/9] w-full object-cover transition-transform duration-700 ease-out group-hover:scale-[1.02]"
        />
      </div>
    </div>
  );
}
