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
    <section id="audience" className="mx-auto max-w-6xl px-6 py-24 sm:py-32 space-y-12">
      <div className="mx-auto max-w-2xl text-center space-y-3">
        <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-blue-600 dark:text-blue-400">
          Dành cho mọi người dùng Windows
        </p>
        <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-5xl dark:text-white">
          Một công cụ gọn nhẹ cho mọi kiểu dữ liệu nặng.
        </h2>
      </div>

      {/* Cohesive 3D Marketing Visual + 4 Aligned Persona Columns */}
      <div className="bento-card overflow-hidden rounded-3xl">
        <div className="relative aspect-[16/8.2] w-full overflow-hidden bg-[#050608]">
          <img
            src="./marketing/audience-personas.jpg"
            alt="DriveShift dành cho Game thủ, Dựng phim Thiết kế, Văn phòng và Lập trình viên"
            className="h-full w-full object-cover object-center"
          />
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 bottom-0 h-20 bg-gradient-to-t from-[#0b0d12] to-transparent dark:from-[#0b0d12]"
          />
        </div>

        <div className="grid grid-cols-1 divide-y divide-zinc-900/[0.07] sm:grid-cols-2 sm:divide-y-0 lg:grid-cols-4 lg:divide-x dark:divide-white/[0.07]">
          {PERSONAS.map((item) => (
            <div key={item.role} className="p-6 space-y-2">
              <div className="flex items-baseline justify-between gap-2">
                <h3 className="text-[15.5px] font-bold tracking-[-0.015em] text-zinc-950 dark:text-white">
                  {item.role}
                </h3>
                <span className="font-mono text-[11.5px] font-semibold text-emerald-600 dark:text-emerald-400 tabular-nums">
                  {item.saving}
                </span>
              </div>
              <p className="text-[13.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                {item.desc}
              </p>
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
