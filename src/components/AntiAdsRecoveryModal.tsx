import { motion, useReducedMotion } from "motion/react";
import { AlertTriangle, Loader2, RotateCcw, ShieldAlert } from "lucide-react";
import { useLanguage } from "../lib/i18n";
import { SPRING_SNAPPY } from "../lib/motionPresets";
import { useAntiAdsStore } from "../stores/useAntiAdsStore";

/**
 * D6.1 Blocking DNS Recovery Modal.
 * Rendered at App root whenever `status.blocking_modal === true` or `antiads://recovered`
 * reports `blocking_modal === true` (e.g. abrupt shutdown left 127.0.0.1 WAL and UAC was declined).
 * Intentionally non-dismissible via backdrop click so users cannot miss stuck loopback DNS.
 */
export function AntiAdsRecoveryModal() {
  const isEn = useLanguage() === "en";
  const reducedMotion = useReducedMotion();
  const open = useAntiAdsStore((s) => s.recoveryModalOpen);
  const recovery = useAntiAdsStore((s) => s.recovery);
  const status = useAntiAdsStore((s) => s.status);
  const recovering = useAntiAdsStore((s) => s.recovering);
  const recoverDnsNow = useAntiAdsStore((s) => s.recoverDnsNow);

  if (!open) return null;

  const reasonCode =
    recovery?.reason_code ?? status?.reason_code ?? "RECOVERY_NEEDS_UAC";
  const detailText =
    recovery?.detail ??
    status?.detail ??
    (isEn
      ? "DriveShift detected an uncleaned DNS snapshot (127.0.0.1) from a previous unexpected shutdown. Confirm UAC below to restore your original network DNS."
      : "DriveShift phát hiện bản lưu DNS cục bộ (127.0.0.1) còn sót từ lần tắt máy đột ngột trước đó. Hãy bấm Khôi phục DNS ngay để trả lại DNS mạng gốc.");

  return (
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="antiads-recovery-title"
      className="fixed inset-0 z-[60] flex items-center justify-center bg-black/55 p-4 backdrop-blur-md"
    >
      <motion.div
        initial={reducedMotion ? false : { opacity: 0, scale: 0.96, y: 10 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={reducedMotion ? { duration: 0 } : SPRING_SNAPPY}
        className="surface-card w-full max-w-lg overflow-hidden rounded-[18px] p-6 shadow-2xl"
      >
        <div className="flex items-start gap-3.5">
          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-[13px] bg-[var(--warn-soft)] text-[var(--warn)]">
            <ShieldAlert className="h-5 w-5" />
          </div>
          <div className="min-w-0 flex-1 space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <h2
                id="antiads-recovery-title"
                className="font-display text-[17px] font-bold tracking-[-0.015em] text-[var(--text-primary)]"
              >
                {isEn
                  ? "Original Network DNS Recovery Required"
                  : "Cần khôi phục DNS mạng gốc"}
              </h2>
              <span className="rounded-md bg-[var(--warn-soft)] px-2 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--warn)]">
                {reasonCode}
              </span>
            </div>
            <p className="text-[13px] leading-relaxed text-[var(--text-secondary)]">
              {isEn
                ? "A previous session ended abruptly while Anti-Ads Layer B owned DNS (127.0.0.1), and automatic elevation was declined. Restoring original DNS prevents internet loss."
                : "Phiên chạy trước bị ngắt đột ngột khi Lớp B đang giữ DNS 127.0.0.1 và hộp thoại UAC đã bị hủy. Cần khôi phục DNS gốc để tránh mất kết nối mạng."}
            </p>
          </div>
        </div>

        <div className="mt-4 rounded-[12px] bg-[var(--bg-elevated)] p-3.5 space-y-2">
          <div className="flex items-center gap-2 text-[12px] font-semibold text-[var(--warn)]">
            <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
            <span>{isEn ? "WAL Recovery Diagnostic" : "Chi tiết nhật ký WAL"}</span>
          </div>
          <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
            {detailText}
          </p>
          {recovery?.wal_path && (
            <p className="truncate font-mono text-[11px] text-[var(--text-muted)] selectable">
              WAL: {recovery.wal_path}
              {recovery.wal_pid > 0 ? ` (PID ${recovery.wal_pid})` : ""}
            </p>
          )}
        </div>

        <div className="mt-5 flex flex-wrap items-center justify-between gap-3">
          <p className="text-[11.5px] text-[var(--text-muted)]">
            {isEn
              ? "Windows will show 1 UAC prompt to restore DHCP/original DNS."
              : "Windows sẽ hỏi xác nhận UAC 1 lần để trả lại DNS/DHCP gốc."}
          </p>
          <button
            type="button"
            disabled={recovering}
            onClick={() => void recoverDnsNow()}
            className="btn-ios-primary inline-flex items-center gap-2 rounded-[10px] px-4 py-2 text-[13px] font-semibold disabled:opacity-60"
          >
            {recovering ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <RotateCcw className="h-4 w-4" />
            )}
            {recovering
              ? isEn
                ? "Restoring DNS..."
                : "Đang khôi phục DNS..."
              : isEn
                ? "Restore DNS Now (UAC)"
                : "Khôi phục DNS ngay (UAC)"}
          </button>
        </div>
      </motion.div>
    </div>
  );
}
