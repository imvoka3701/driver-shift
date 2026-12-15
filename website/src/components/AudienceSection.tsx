import { ScrollReveal, handleSpotlightMove } from "./ScrollReveal";

const PERSONAS = [
  {
    role: "Game thủ",
    saving: "+50 – 120 GB",
    desc: "Chuyển thư viện Steam, Epic, Riot sang ổ phụ mà không phải tải lại hay cài lại game.",
  },
  {
    role: "Dựng phim & Thiết kế",
    saving: "+30 – 80 GB",
    desc: "Đưa bộ nhớ đệm, footage và file dự án nặng sang ổ SSD thứ hai mà không gãy đường dẫn.",
  },
  {
    role: "Học tập & Văn phòng",
    saving: "+15 – 40 GB",
    desc: "Dời Downloads, Documents, Videos khỏi ổ C: đúng chuẩn Windows, mọi lối tắt giữ nguyên.",
  },
  {
    role: "Lập trình viên",
    saving: "+20 – 60 GB",
    desc: "Chuyển SDK, bộ đệm biên dịch và kho dự án sang ổ D:/E: sạch sẽ, giữ nguyên hiệu năng.",
  },
];

export function AudienceSection() {
  return (
    <section
      id="audience"
      className="scroll-mt-24 mx-auto max-w-6xl px-6 py-24 sm:py-32 space-y-12"
    >
      <ScrollReveal className="mx-auto max-w-2xl text-center space-y-3">
        <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
          Dành cho mọi người dùng Windows
        </p>
        <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-5xl dark:text-white">
          Một công cụ gọn nhẹ cho mọi kiểu dữ liệu nặng.
        </h2>
      </ScrollReveal>

      {/* Cohesive 3D Marketing Visual + 4 Aligned Persona Columns */}
      <ScrollReveal delay={0.05}>
        <div
          onMouseMove={handleSpotlightMove}
          className="bento-card bento-spotlight group overflow-hidden rounded-3xl"
        >
          <div className="relative aspect-[16/8.2] w-full overflow-hidden bg-[#050608] border-b border-zinc-900/[0.08] dark:border-white/[0.06]">
            <img
              src="./marketing/audience-personas.jpg"
              alt="DriveShift dành cho Game thủ, Dựng phim Thiết kế, Văn phòng và Lập trình viên"
              className="h-full w-full object-cover object-center transition duration-700 ease-out group-hover:scale-[1.03]"
            />
            {/* Dark-mode only blend into dark card surface; Light mode stays clean crisp edge */}
            <div
              aria-hidden="true"
              className="pointer-events-none hidden dark:block absolute inset-x-0 bottom-0 h-20 bg-gradient-to-t from-[#0b0d12] to-transparent"
            />
          </div>

          <div className="grid grid-cols-1 divide-y divide-zinc-900/[0.07] sm:grid-cols-2 sm:divide-y-0 lg:grid-cols-4 lg:divide-x dark:divide-white/[0.07]">
            {PERSONAS.map((item) => (
              <div
                key={item.role}
                className="p-6 space-y-2.5 transition duration-200 hover:bg-zinc-900/[0.025] dark:hover:bg-white/[0.03]"
              >
                <div className="space-y-1">
                  <span className="inline-block font-mono text-[11.5px] font-semibold text-emerald-600 dark:text-emerald-400 tabular-nums whitespace-nowrap">
                    {item.saving}
                  </span>
                  <h3 className="text-[15.5px] font-bold tracking-[-0.015em] text-zinc-950 dark:text-white">
                    {item.role}
                  </h3>
                </div>
                <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                  {item.desc}
                </p>
              </div>
            ))}
          </div>
        </div>
      </ScrollReveal>
    </section>
  );
}
