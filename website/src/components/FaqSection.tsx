import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Plus } from "lucide-react";
import { ScrollReveal } from "./ScrollReveal";

const FAQS = [
  {
    q: "Chuyển game hoặc phần mềm sang ổ D: xong có phải cài đặt lại không?",
    a: "Không. DriveShift dùng liên kết ảo chuẩn Windows ngay tại vị trí cũ, nên hệ điều hành và ứng dụng vẫn đọc/ghi bình thường mà không hề biết dữ liệu đã chuyển sang ổ khác.",
  },
  {
    q: "Đang chuyển dữ liệu nặng mà mất điện hoặc treo máy thì có mất tệp không?",
    a: "Tuyệt đối không. DriveShift không bao giờ xóa bản gốc cho tới khi bản sao trên ổ đích được kiểm tra khớp 100%. Khi mở lại ứng dụng, bạn có thể tiếp tục ngay từ điểm dừng hoặc hoàn tác sạch về ổ cũ.",
  },
  {
    q: "Máy có 3 ổ đĩa (C:, D:, E:) hoặc ổ cứng rời USB thì dùng như thế nào?",
    a: "Ứng dụng tự nhận diện tất cả ổ đĩa, chọn sẵn ổ trống nhiều nhất và cho phép bạn chọn đích riêng cho từng thư mục trong 1 chạm. Nếu ổ rời đổi ký tự ổ, bạn có thể cập nhật lại liên kết ngay trong mục Kho liên kết.",
  },
  {
    q: "Tôi có thể chuyển ngược dữ liệu về lại ổ C: như ban đầu không?",
    a: "Có, chỉ cần 1 chạm trong mục Kho liên kết (Vault). DriveShift sẽ tự kiểm tra dung lượng trống trên ổ C:, sao chép ngược lại an toàn, xác minh khớp hoàn toàn rồi mới dọn bản sao trên ổ phụ.",
  },
  {
    q: "Nếu sau này tôi cài lại Windows trên ổ C: thì dữ liệu đã chuyển sang D: có bị mất liên kết không?",
    a: "Không hề. DriveShift v2.0 tự động lưu một tệp manifest di động (.driveshift-vault.json) ngay bên trong thư mục Vault trên ổ D:. Sau khi cài mới Windows, bạn chỉ cần mở Kho liên kết → chọn Khôi phục sau cài lại Win và trỏ vào ổ D: để tự động nối lại toàn bộ Junction trong 2 giây mà không bao giờ ghi đè tệp hiện có.",
  },
  {
    q: "Gộp tệp trùng lặp bằng NTFS Hardlink khác gì với xóa tệp bình thường?",
    a: "Khi bạn có 2 hoặc nhiều bản sao giống hệt nhau trên cùng phân vùng NTFS, tính năng Gộp NTFS Hardlink hợp nhất chúng trỏ chung về 1 vùng dữ liệu vật lý duy nhất — giải phóng ngay phần dung lượng thừa mà tất cả đường dẫn cũ vẫn mở đọc bình thường. Mọi thao tác đều đối chiếu lại toàn bộ mã băm BLAKE3 ngay trước khi xử lý.",
  },
];

export function FaqSection() {
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  return (
    <section
      id="faq"
      className="scroll-mt-24 border-t border-zinc-900/[0.07] py-24 sm:py-32 dark:border-white/[0.07]"
    >
      <div className="mx-auto grid max-w-6xl grid-cols-1 gap-12 px-6 lg:grid-cols-12">
        <ScrollReveal className="space-y-3 lg:col-span-4 lg:sticky lg:top-24 lg:self-start">
          <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-zinc-500">
            Hỏi đáp
          </p>
          <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.15] text-zinc-950 dark:text-white">
            Câu hỏi thường gặp
          </h2>
          <p className="text-[14.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
            Giải đáp nhanh những câu hỏi quan trọng nhất trước khi tải về sử dụng.
          </p>
        </ScrollReveal>

        <ScrollReveal delay={0.08} className="lg:col-span-8">
          <div className="divide-y divide-zinc-900/[0.08] border-y border-zinc-900/[0.08] dark:divide-white/[0.08] dark:border-white/[0.08]">
            {FAQS.map((item, idx) => {
              const isOpen = openIdx === idx;
              return (
                <div key={item.q}>
                  <button
                    type="button"
                    aria-expanded={isOpen}
                    aria-controls={`faq-panel-${idx}`}
                    onClick={() => setOpenIdx(isOpen ? null : idx)}
                    className="group flex w-full cursor-pointer items-center justify-between gap-6 py-5 text-left"
                  >
                    <span className="text-[15.5px] font-semibold tracking-[-0.015em] text-zinc-950 transition group-hover:text-blue-600 dark:text-zinc-100 dark:group-hover:text-blue-400">
                      {item.q}
                    </span>
                    <Plus
                      className={`h-4 w-4 shrink-0 text-zinc-400 transition-transform duration-250 ${
                        isOpen ? "rotate-45 text-zinc-950 dark:text-white" : ""
                      }`}
                    />
                  </button>
                  <AnimatePresence initial={false}>
                    {isOpen && (
                      <motion.div
                        id={`faq-panel-${idx}`}
                        role="region"
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: "auto", opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        transition={{ duration: 0.24, ease: [0.22, 1, 0.36, 1] }}
                        className="overflow-hidden"
                      >
                        <p className="pb-6 pr-8 text-[14.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
                          {item.a}
                        </p>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>
              );
            })}
          </div>
        </ScrollReveal>
      </div>
    </section>
  );
}
