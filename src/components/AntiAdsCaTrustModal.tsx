import { AnimatePresence, motion } from "motion/react";
import { Lock, ShieldCheck, Sparkles, X } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { SPRING_SNAPPY } from "../lib/motionPresets";

interface AntiAdsCaTrustModalProps {
  open: boolean;
  busy: boolean;
  onConfirmFull: () => void;
  onWebOnly: () => void;
  onClose: () => void;
}

/**
 * Friendly 1-time transparency dialog shown BEFORE Windows pops its yellow
 * CurrentUser\Root certificate prompt so first-time users immediately understand
 * what DriveShift filters and what it NEVER touches.
 */
export function AntiAdsCaTrustModal({
  open,
  busy,
  onConfirmFull,
  onWebOnly,
  onClose,
}: AntiAdsCaTrustModalProps) {
  const isEn = useLanguage() === "en";

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          key="antiads-ca-trust-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-[4px]"
          onClick={() => {
            if (!busy) onClose();
          }}
        >
          <motion.div
            key="antiads-ca-trust-card"
            initial={{ opacity: 0, scale: 0.96, y: 10 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={SPRING_SNAPPY}
            onClick={(e) => e.stopPropagation()}
            className="surface-card relative w-full max-w-[460px] overflow-hidden rounded-[22px] p-6 shadow-2xl"
          >
            <button
              type="button"
              disabled={busy}
              onClick={onClose}
              aria-label={isEn ? "Close" : "Đóng"}
              className="absolute right-4 top-4 inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-[var(--text-muted)] transition hover:bg-[var(--fill-tertiary)] hover:text-[var(--text-primary)]"
            >
              <X className="h-4 w-4" />
            </button>

            <div className="flex items-start gap-3.5">
              <div className="inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-[14px] bg-[var(--accent-soft)] text-[var(--accent)]">
                <ShieldCheck className="h-5.5 w-5.5" />
              </div>
              <div className="space-y-1 pr-6">
                <span className="inline-flex items-center gap-1 rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)]">
                  <Sparkles className="h-3 w-3" />
                  {isEn ? "1-Time Setup · Zero Admin" : "Thiết lập 1 lần · Không cần Admin"}
                </span>
                <h3 className="font-display text-[17px] font-bold tracking-[-0.02em] text-[var(--text-primary)]">
                  {isEn
                    ? "Enable Ad-Free YouTube, Spotify & SoundCloud"
                    : "Bật lọc quảng cáo YouTube, Spotify & SoundCloud"}
                </h3>
              </div>
            </div>

            <p className="mt-3 text-[13px] leading-relaxed text-[var(--text-secondary)]">
              {isEn
                ? "Windows will ask once to trust DriveShift's machine-local certificate. Here is our strict privacy guarantee:"
                : "Windows sẽ hỏi xác nhận 1 lần để tin cậy chứng chỉ cục bộ tạo riêng trên máy bạn. DriveShift cam kết minh bạch tuyệt đối:"}
            </p>

            <ul className="mt-3.5 space-y-2.5 rounded-[14px] bg-[var(--bg-elevated)]/85 p-3.5 text-[12.5px] leading-snug text-[var(--text-primary)]">
              <li className="flex items-start gap-2.5">
                <span className="mt-0.5 h-2 w-2 shrink-0 rounded-full bg-[var(--ok)]" />
                <span>
                  {isEn ? (
                    <>
                      <strong>Strictly streaming ad endpoints only:</strong> YouTube, Spotify Web (
                      <code>open.spotify.com</code>) and SoundCloud.
                    </>
                  ) : (
                    <>
                      <strong>Chỉ lọc đúng nền tảng giải trí:</strong> YouTube, Spotify Web (
                      <code>open.spotify.com</code>) và SoundCloud.
                    </>
                  )}
                </span>
              </li>
              <li className="flex items-start gap-2.5">
                <span className="mt-0.5 h-2 w-2 shrink-0 rounded-full bg-[var(--ok)]" />
                <span>
                  {isEn ? (
                    <>
                      <strong>100% banks, wallets, logins &amp; games bypass untouched:</strong>{" "}
                      Never decrypted, never logged, private key locked by Windows DPAPI.
                    </>
                  ) : (
                    <>
                      <strong>100% ngân hàng, ví điện tử, đăng nhập &amp; game đi thẳng:</strong>{" "}
                      Tuyệt đối không giải mã, khóa riêng mã hóa bằng Windows DPAPI trên máy bạn.
                    </>
                  )}
                </span>
              </li>
              <li className="flex items-start gap-2.5">
                <span className="mt-0.5 h-2 w-2 shrink-0 rounded-full bg-[var(--ok)]" />
                <span>
                  {isEn ? (
                    <>
                      <strong>1-click removal anytime:</strong> Auto-removed cleanly if you
                      uninstall DriveShift.
                    </>
                  ) : (
                    <>
                      <strong>Gỡ sạch 1 chạm bất cứ lúc nào:</strong> Tự động xóa sạch khỏi Windows
                      khi bạn gỡ ứng dụng.
                    </>
                  )}
                </span>
              </li>
            </ul>

            <div className="mt-5 flex flex-col gap-2 sm:flex-row-reverse">
              <button
                type="button"
                disabled={busy}
                onClick={onConfirmFull}
                className="btn-ios-primary inline-flex flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-[11px] px-4 py-2.5 text-[13px] font-semibold"
              >
                <Lock className="h-3.5 w-3.5" />
                {isEn ? "Continue & Activate Full Shield" : "Tiếp tục kích hoạt toàn diện"}
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={onWebOnly}
                className="btn-ios-secondary inline-flex cursor-pointer items-center justify-center rounded-[11px] px-3.5 py-2.5 text-[12.5px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                {isEn ? "Web Ads Only" : "Chỉ chặn QC web thường"}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
