import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Plus } from "lucide-react";

const FAQS = [
  {
    q: "Chuyển Zalo, CapCut hay .gradle sang ổ D: xong có bị lỗi hay bắt cài lại không?",
    a: "Không. DriveShift dùng liên kết ảo nguyên bản của hệ thống tệp NTFS (Directory Junction). Dữ liệu thật nằm gọn trên ổ D:, còn đường dẫn cũ trên ổ C: trỏ thẳng tới đó ở tầng hệ điều hành nên phần mềm hoạt động hoàn toàn bình thường.",
  },
  {
    q: "Đang di chuyển 50 GB mà mất điện hoặc máy treo thì dữ liệu có bị hỏng không?",
    a: "Tuyệt đối không. Bản gốc trên ổ C: không bao giờ bị xóa cho tới khi toàn bộ bản sao trên ổ đích được đọc lại từ đĩa và khớp 100% mã băm BLAKE3. Khi mở lại ứng dụng, nhật ký SQLite WAL (synchronous = FULL) sẽ cho bạn chọn tiếp tục từ checkpoint hoặc hoàn tác sạch sẽ.",
  },
  {
    q: "Tại sao DriveShift không yêu cầu quyền Administrator (UAC)?",
    a: "Windows dùng cơ chế bảo mật UIPI để chặn kéo-thả tệp từ Explorer vào các ứng dụng chạy quyền Admin. DriveShift chạy hoàn toàn ở quyền User thường (asInvoker) nhưng vẫn hỗ trợ đủ NTFS Junction, Known Folder API, Restart Manager và nhận diện SSD/HDD.",
  },
  {
    q: "Máy có 3 ổ (C:, D:, E:) hoặc ổ cứng rời USB thì sử dụng thế nào?",
    a: "Ứng dụng tự liệt kê tất cả ổ đĩa, chọn ổ NTFS trống nhiều nhất làm đích mặc định và cho phép chọn đích riêng cho từng thư mục trong 1 chạm. Nếu ổ cứng rời bị rút hoặc đổi ký tự, tab Kho liên kết tự cảnh báo và cung cấp nút Relink tức thì.",
  },
  {
    q: "Tôi có thể chuyển ngược dữ liệu về lại ổ C: như ban đầu không?",
    a: "Có. Trong tab Kho liên kết (Vault), bấm 'Hoàn tác về ổ cũ'. DriveShift sẽ kiểm tra dung lượng trống trên C:, sao chép ngược về vùng đệm, đối chiếu BLAKE3 khớp 100% rồi mới thay thế Junction và dọn bản sao trên ổ phụ.",
  },
];

export function FaqSection() {
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  return (
    <section
      id="faq"
      className="border-t border-zinc-900/[0.07] py-24 sm:py-32 dark:border-white/[0.07]"
    >
      <div className="mx-auto grid max-w-6xl grid-cols-1 gap-12 px-6 lg:grid-cols-12">
        <div className="space-y-3 lg:col-span-4 lg:sticky lg:top-24 lg:self-start">
          <p className="font-mono text-[12px] font-medium uppercase tracking-[0.14em] text-zinc-500">
            Hỏi đáp
          </p>
          <h2 className="text-3xl font-bold tracking-[-0.035em] leading-[1.15] text-zinc-950 dark:text-white">
            Câu hỏi thường gặp
          </h2>
          <p className="text-[14.5px] leading-relaxed text-zinc-600 dark:text-zinc-400">
            Những thắc mắc quan trọng nhất về an toàn dữ liệu, NTFS Junction và khả năng tương thích Windows.
          </p>
        </div>

        <div className="lg:col-span-8">
          <div className="divide-y divide-zinc-900/[0.08] border-y border-zinc-900/[0.08] dark:divide-white/[0.08] dark:border-white/[0.08]">
            {FAQS.map((item, idx) => {
              const isOpen = openIdx === idx;
              return (
                <div key={item.q}>
                  <button
                    type="button"
                    onClick={() => setOpenIdx(isOpen ? null : idx)}
                    className="flex w-full items-center justify-between gap-6 py-5 text-left group"
                  >
                    <span className="text-[15.5px] font-semibold tracking-[-0.015em] text-zinc-950 transition group-hover:text-blue-600 dark:text-zinc-100 dark:group-hover:text-blue-400">
                      {item.q}
                    </span>
                    <Plus
                      className={`h-4 w-4 shrink-0 text-zinc-400 transition-transform duration-200 ${
                        isOpen ? "rotate-45 text-zinc-950 dark:text-white" : ""
                      }`}
                    />
                  </button>
                  <AnimatePresence initial={false}>
                    {isOpen && (
                      <motion.div
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: "auto", opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        transition={{ duration: 0.22, ease: [0.16, 1, 0.3, 1] }}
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
        </div>
      </div>
    </section>
  );
}
