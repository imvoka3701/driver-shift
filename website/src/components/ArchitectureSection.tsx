const STAGES = [
  {
    num: "01",
    tag: "PRE-FLIGHT & LOCK CHECK",
    title: "Kiểm duyệt vùng cấm & ứng dụng đang giữ tệp",
    desc: "Từ chối tuyệt đối thư mục lõi Windows, 16 mã OneDrive Files On-Demand và các liên kết lồng nhau. Gọi Windows Restart Manager liệt kê chính xác tiến trình đang khóa tệp trước khi chạm vào đĩa.",
  },
  {
    num: "02",
    tag: "MULTI-THREAD COPY + SQLITE WAL",
    title: "Sao chép thông minh, bảo toàn NTFS Sparse",
    desc: "Tự điều chỉnh luồng theo loại ổ SSD/HDD, giữ nguyên thuộc tính NTFS Sparse (không làm phình kích thước ảnh máy ảo AVD hay tệp dự án CapCut) và ghi checkpoint bền vững theo lô vào SQLite WAL (synchronous = FULL).",
  },
  {
    num: "03",
    tag: "TRUE DISK RE-READ • BLAKE3",
    title: "Đọc lại từ đĩa đích và khớp 100% mã băm",
    desc: "Mỗi tệp sau khi ghi xong đều được đọc lại trực tiếp từ phân vùng đích để tính mã băm BLAKE3 SIMD (2.24 GB/s). Bất kỳ sai lệch nào đều lập tức dừng tiến trình và giữ nguyên toàn bộ bản gốc.",
  },
  {
    num: "04",
    tag: "ZERO-TOCTOU SWAP • 100ns DELTA",
    title: "Đóng băng nguồn, đồng bộ chênh lệch và tạo Junction",
    desc: "Đổi tên thư mục nguồn sang bản tạm, quét lại biến động tệp ở độ chính xác 100 nano-giây của NTFS, tạo Directory Junction và kiểm tra mở đọc thành công trước khi dọn bản tạm hoặc giữ dự phòng 24 giờ.",
  },
];

const SPECS = [
  { k: "Lõi thực thi", v: "Rust 1.100 (Native x64)" },
  { k: "Xác minh toàn vẹn", v: "BLAKE3 SIMD • 2.24 GB/s" },
  { k: "Nhật ký giao dịch", v: "SQLite WAL • PRAGMA FULL" },
  { k: "Đường dẫn hỗ trợ", v: "32,767 ký tự (tiền tố \\\\?\\)" },
  { k: "Bộ test đối kháng", v: "31 / 31 vượt qua (gồm SIGKILL)" },
  { k: "Mạng & Telemetry", v: "0 kết nối • 100% Offline" },
];

export function ArchitectureSection() {
  return (
    <section
      id="architecture"
      className="border-y border-zinc-900/[0.07] bg-zinc-100/60 py-24 sm:py-32 dark:border-white/[0.07] dark:bg-[#080a0f]"
    >
      <div className="mx-auto grid max-w-6xl grid-cols-1 gap-14 px-6 lg:grid-cols-12">
        {/* Sticky Left Editorial Column */}
        <div className="space-y-8 lg:col-span-5 lg:sticky lg:top-24 lg:self-start">
          <div className="space-y-4">
            <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-emerald-600 dark:text-emerald-400">
              Kiến trúc Zero-Data-Loss
            </p>
            <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.12] text-zinc-950 sm:text-4xl dark:text-white">
              Không bao giờ xóa 1 byte gốc trước khi xác minh xong.
            </h2>
            <p className="text-[15px] leading-relaxed text-zinc-600 dark:text-zinc-400">
              Mọi lệnh di chuyển được quản lý như một giao dịch cơ sở dữ liệu nguyên tử. Dù mất điện, treo máy hay ứng dụng ghi chèn tệp đúng tích tắc cuối, dữ liệu của bạn vẫn luôn có lối thoát an toàn.
            </p>
          </div>

          {/* Crisp Monochrome Spec Ledger */}
          <div className="overflow-hidden rounded-xl border border-zinc-900/[0.08] bg-white divide-y divide-zinc-900/[0.06] dark:border-white/[0.08] dark:bg-[#0c0f16] dark:divide-white/[0.06]">
            {SPECS.map((row) => (
              <div
                key={row.k}
                className="flex items-center justify-between gap-4 px-4 py-2.5 text-[12.5px]"
              >
                <span className="text-zinc-500 dark:text-zinc-400">{row.k}</span>
                <span className="font-mono font-medium text-zinc-900 dark:text-zinc-100 text-right">
                  {row.v}
                </span>
              </div>
            ))}
          </div>
        </div>

        {/* Right Architectural Timeline */}
        <div className="lg:col-span-7">
          <div className="divide-y divide-zinc-900/[0.08] border-y border-zinc-900/[0.08] dark:divide-white/[0.08] dark:border-white/[0.08]">
            {STAGES.map((stage) => (
              <div
                key={stage.num}
                className="grid grid-cols-1 gap-4 py-8 sm:grid-cols-[72px_1fr] first:pt-2 last:pb-2"
              >
                <div className="font-mono text-2xl font-bold tracking-tight text-zinc-300 dark:text-zinc-700">
                  {stage.num}
                </div>
                <div className="space-y-2">
                  <div className="font-mono text-[11px] font-semibold tracking-[0.1em] text-blue-600 dark:text-blue-400">
                    {stage.tag}
                  </div>
                  <h3 className="text-lg font-bold tracking-[-0.02em] text-zinc-950 dark:text-white">
                    {stage.title}
                  </h3>
                  <p className="text-[14.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                    {stage.desc}
                  </p>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
