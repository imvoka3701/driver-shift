import { useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  CheckCircle2,
  FileSearch,
  FolderOpen,
  Lock,
  LockOpen,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import safeVaultImg from "../assets/visuals/safe-vault.jpg";
import {
  IosAppIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
} from "../components/ios/IosPrimitives";
import { cn } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { SPRING_SNAPPY } from "../lib/motionPresets";
import { pickFiles, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { UnlockActionMode, UnlockFollowup } from "../types";

type FollowupChoice = "UNLOCK_ONLY" | "UNLOCK_AND_RECYCLE" | "UNLOCK_AND_RENAME";

export function UnlockerPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const lockReport = useAppStore((s) => s.lockReport);
  const lockToken = useAppStore((s) => s.lockToken);
  const lockInspecting = useAppStore((s) => s.lockInspecting);
  const lockExecuting = useAppStore((s) => s.lockExecuting);
  const lockLastResult = useAppStore((s) => s.lockLastResult);
  const inspectFileLocks = useAppStore((s) => s.inspectFileLocks);
  const runFileUnlock = useAppStore((s) => s.runFileUnlock);

  const [pathInput, setPathInput] = useState("");
  const [followupChoice, setFollowupChoice] =
    useState<FollowupChoice>("UNLOCK_ONLY");
  const [renameValue, setRenameValue] = useState("");
  const [confirmForceModal, setConfirmForceModal] = useState(false);

  const handlePickFile = async () => {
    const picked = await pickFiles(
      isEn ? "Select locked file to inspect" : "Chọn tệp đang bị khóa"
    );
    if (picked[0]) {
      setPathInput(picked[0]);
      await inspectFileLocks(picked[0]);
    }
  };

  const handlePickFolder = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select locked folder to inspect" : "Chọn thư mục đang bị khóa"
    );
    if (picked) {
      setPathInput(picked);
      await inspectFileLocks(picked);
    }
  };

  const handleInspectManual = async () => {
    const clean = pathInput.trim();
    if (!clean) return;
    await inspectFileLocks(clean);
  };

  const terminablePids = useMemo(() => {
    return (lockReport?.lockingProcesses ?? [])
      .filter((p) => p.canTerminate && !p.isCriticalSystem && !p.isExplorer)
      .map((p) => p.pid);
  }, [lockReport]);

  const buildFollowup = (): UnlockFollowup => {
    if (followupChoice === "UNLOCK_AND_RECYCLE") {
      return { type: "UNLOCK_AND_RECYCLE" };
    }
    if (followupChoice === "UNLOCK_AND_RENAME" && renameValue.trim()) {
      return { type: "UNLOCK_AND_RENAME", newName: renameValue.trim() };
    }
    return { type: "UNLOCK_ONLY" };
  };

  const executeMode = async (mode: UnlockActionMode) => {
    if (!lockReport) return;
    const pids =
      mode === "RESTART_EXPLORER"
        ? (lockReport.lockingProcesses ?? [])
            .filter((p) => p.isExplorer)
            .map((p) => p.pid)
        : terminablePids;
    await runFileUnlock({
      targetPath: lockReport.targetPath,
      pids,
      mode,
      followup: buildFollowup(),
    });
  };

  const renameMissing =
    followupChoice === "UNLOCK_AND_RENAME" && renameValue.trim().length === 0;

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-[26px] font-bold tracking-tight text-[var(--text-primary)]">
          {isEn ? "File Unlocker" : "Mở khóa tệp đang bị chiếm giữ"}
        </h1>
        <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
          {isEn
            ? "Identify which app is holding a file or folder and release it safely without crashing Windows."
            : "Tìm đúng ứng dụng đang giữ tệp/thư mục không cho xóa hay đổi tên, và giải phóng an toàn."}
        </p>
      </div>

      {/* Studio 3D Safe Vault & Unlocker Visual Banner + Target Picker */}
      <section className="surface-hero-glass rounded-2xl overflow-hidden">
        <div className="relative h-[132px] w-full overflow-hidden bg-[#12151D]">
          <img
            src={safeVaultImg}
            alt=""
            draggable={false}
            className="h-full w-full object-cover object-center opacity-85"
          />
          <div className="absolute inset-0 bg-gradient-to-r from-[#0C0E13]/92 via-[#0C0E13]/68 to-transparent" />
          <div className="absolute inset-0 flex items-center justify-between gap-4 px-6">
            <div className="max-w-md space-y-1">
              <span className="inline-flex items-center gap-1.5 rounded-full bg-white/12 px-2.5 py-0.5 text-[11px] font-semibold text-white backdrop-blur-md">
                <ShieldCheck className="h-3.5 w-3.5 text-[#FF5A1F]" />
                <span>
                  {isEn
                    ? "Critical OS & Anti-Cheat Shield Active"
                    : "Khiên bảo vệ tiến trình lõi Windows & Anti-Cheat"}
                </span>
              </span>
              <p className="text-[16px] font-bold text-white leading-snug">
                {isEn
                  ? "Can't delete or rename a locked file?"
                  : "Windows báo tệp đang mở ở nơi khác?"}
              </p>
              <p className="text-[12.5px] text-white/75">
                {isEn
                  ? "Pick the file or folder below to inspect active Windows locks."
                  : "Chọn tệp hoặc thư mục bị kẹt để quét nhanh các tiến trình đang giữ khóa."}
              </p>
            </div>
          </div>
        </div>

        <div className="p-5 space-y-3.5">
          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              disabled={lockInspecting || lockExecuting}
              onClick={() => void handlePickFile()}
              className="btn-ios-primary inline-flex items-center gap-2 px-5 py-2.5 text-[13.5px]"
            >
              <FileSearch className="h-4 w-4" />
              <span>{isEn ? "Pick Locked File" : "Chọn tệp bị khóa"}</span>
            </button>
            <button
              type="button"
              disabled={lockInspecting || lockExecuting}
              onClick={() => void handlePickFolder()}
              className="btn-ios-secondary inline-flex items-center gap-2 px-4 py-2.5 text-[13.5px]"
            >
              <FolderOpen className="h-4 w-4" />
              <span>{isEn ? "Pick Folder" : "Chọn thư mục"}</span>
            </button>
          </div>

          <div className="flex items-center gap-2">
            <input
              type="text"
              value={pathInput}
              onChange={(e) => setPathInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleInspectManual();
              }}
              placeholder={
                isEn
                  ? "Or paste full path (e.g. D:\\Projects\\video.mp4) and press Enter..."
                  : "Hoặc dán đường dẫn tệp/thư mục rồi nhấn Kiểm tra..."
              }
              className="min-w-0 flex-1 rounded-xl bg-[var(--fill-tertiary)] px-3.5 py-2.5 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]/40"
            />
            <button
              type="button"
              disabled={lockInspecting || !pathInput.trim()}
              onClick={() => void handleInspectManual()}
              className="btn-ios-secondary shrink-0 px-4 py-2.5 text-[13px]"
            >
              {lockInspecting
                ? isEn
                  ? "Scanning..."
                  : "Đang quét..."
                : isEn
                  ? "Inspect"
                  : "Kiểm tra"}
            </button>
          </div>
        </div>
      </section>

      {/* Last Execution Feedback */}
      {lockLastResult && (
        <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
          <IosAppIcon color={lockLastResult.remainingLocks === 0 ? "green" : "orange"}>
            <CheckCircle2 className="h-4 w-4" />
          </IosAppIcon>
          <div className="min-w-0 flex-1">
            <p className="text-[14px] font-semibold text-[var(--text-primary)]">
              {isEn
                ? lockLastResult.followupMessageEn
                : lockLastResult.followupMessageVi}
            </p>
            <p className="text-[12.5px] text-[var(--text-secondary)]">
              {lockLastResult.remainingLocks > 0
                ? isEn
                  ? `${lockLastResult.remainingLocks} lock(s) still active — you may use Force Close if safe.`
                  : `Vẫn còn ${lockLastResult.remainingLocks} tiến trình giữ khóa — cân nhắc Đóng cưỡng bức nếu không còn dữ liệu chưa lưu.`
                : isEn
                  ? "Path is completely free now."
                  : "Đường dẫn đã hoàn toàn tự do."}
            </p>
          </div>
        </div>
      )}

      {/* Inspection Result */}
      {lockReport && (
        <div className="space-y-5">
          {lockReport.isProtectedPath && (
            <div className="surface-card flex items-start gap-3 rounded-2xl bg-[var(--danger-soft)] px-4 py-3.5 text-[var(--danger)]">
              <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0" />
              <div className="text-[13px]">
                <p className="font-semibold">
                  {isEn ? "Protected System Path" : "Đường dẫn hệ thống được bảo vệ"}
                </p>
                <p className="mt-0.5 opacity-90">
                  {lockReport.protectionReason ||
                    (isEn
                      ? "DriveShift blocks destructive actions on critical OS locations."
                      : "DriveShift khóa cứng thao tác xóa/đổi tên trên đường dẫn lõi hệ thống.")}
                </p>
              </div>
            </div>
          )}

          <IosSection
            title={
              isEn
                ? `Lock Analysis (${lockReport.lockingProcesses.length} process${lockReport.lockingProcesses.length === 1 ? "" : "es"})`
                : `Tiến trình đang giữ khóa (${lockReport.lockingProcesses.length})`
            }
            footer={lockReport.targetPath}
          >
            {lockReport.lockingProcesses.length === 0 ? (
              <div className="flex items-center gap-3 px-5 py-6">
                <IosAppIcon color="green">
                  <LockOpen className="h-4 w-4" />
                </IosAppIcon>
                <div>
                  <p className="text-[14.5px] font-semibold text-[var(--text-primary)]">
                    {isEn
                      ? "No active process is locking this target"
                      : "Không có ứng dụng nào đang khóa mục này"}
                  </p>
                  <p className="text-[12.5px] text-[var(--text-secondary)]">
                    {isEn
                      ? "You can still recycle or rename it directly below."
                      : "Bạn có thể đưa vào Thùng rác hoặc đổi tên trực tiếp ngay bên dưới."}
                  </p>
                </div>
              </div>
            ) : (
              lockReport.lockingProcesses.map((proc) => (
                <IosListRow
                  key={`${proc.pid}-${proc.name}`}
                  icon={
                    <IosAppIcon
                      color={
                        proc.isCriticalSystem
                          ? "red"
                          : proc.isExplorer
                            ? "orange"
                            : "indigo"
                      }
                    >
                      {proc.isCriticalSystem ? (
                        <ShieldAlert className="h-4 w-4" />
                      ) : (
                        <Lock className="h-4 w-4" />
                      )}
                    </IosAppIcon>
                  }
                  title={
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate font-semibold">{proc.name}</span>
                      <span className="rounded-full bg-[var(--fill-tertiary)] px-2 py-0.5 text-[11px] tabular-nums text-[var(--text-secondary)]">
                        PID {proc.pid}
                      </span>
                      {proc.isCriticalSystem && (
                        <span className="rounded-full bg-[var(--danger-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--danger)]">
                          {isEn ? "Protected OS Core" : "Lõi hệ thống · Cấm đóng"}
                        </span>
                      )}
                      {proc.isExplorer && (
                        <span className="rounded-full bg-[var(--warn-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--warn)]">
                          File Explorer
                        </span>
                      )}
                    </div>
                  }
                  subtitle={
                    <span className="block truncate">
                      {proc.executablePath ||
                        proc.lockedFile ||
                        (isEn ? "Holding active file handle" : "Đang giữ luồng tệp")}
                    </span>
                  }
                />
              ))
            )}
          </IosSection>

          {/* Follow-up Action & Safe Unlock Controls */}
          <section className="surface-card rounded-2xl p-5 space-y-4">
            <div className="space-y-2">
              <p className="text-[13px] font-semibold text-[var(--text-primary)]">
                {isEn ? "After unlocking:" : "Thao tác tiếp theo sau khi mở khóa:"}
              </p>
              <IosSegmentedControl<FollowupChoice>
                value={followupChoice}
                onChange={setFollowupChoice}
                className="w-full"
                options={[
                  { id: "UNLOCK_ONLY", label: isEn ? "Unlock Only" : "Chỉ mở khóa" },
                  {
                    id: "UNLOCK_AND_RECYCLE",
                    label: isEn ? "To Recycle Bin" : "Vào Thùng rác",
                  },
                  { id: "UNLOCK_AND_RENAME", label: isEn ? "Rename" : "Đổi tên" },
                ]}
              />

              {followupChoice === "UNLOCK_AND_RENAME" && (
                <input
                  type="text"
                  value={renameValue}
                  onChange={(e) => setRenameValue(e.target.value)}
                  placeholder={
                    isEn
                      ? "Enter new file/folder name (without path separators)..."
                      : "Nhập tên mới (không chứa dấu \\ hoặc /)..."
                  }
                  className="mt-2 w-full rounded-xl bg-[var(--fill-tertiary)] px-3.5 py-2.5 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]/40"
                />
              )}
            </div>

            <div className="flex flex-wrap items-center gap-2.5 hairline-t pt-4">
              <button
                type="button"
                disabled={
                  lockExecuting ||
                  !lockToken ||
                  renameMissing ||
                  (lockReport.isProtectedPath && followupChoice !== "UNLOCK_ONLY")
                }
                onClick={() => void executeMode("GRACEFUL_CLOSE")}
                className="btn-ios-primary inline-flex items-center gap-2 px-5 py-2.5 text-[13.5px]"
              >
                <LockOpen className="h-4 w-4" />
                <span>
                  {lockExecuting
                    ? isEn
                      ? "Unlocking..."
                      : "Đang mở khóa..."
                    : isEn
                      ? "Graceful Unlock"
                      : "Đóng êm & Mở khóa"}
                </span>
              </button>

              {lockReport.hasExplorerLock && (
                <button
                  type="button"
                  disabled={lockExecuting || !lockToken || renameMissing}
                  onClick={() => void executeMode("RESTART_EXPLORER")}
                  className="btn-ios-secondary inline-flex items-center gap-1.5 px-4 py-2.5 text-[13px]"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  <span>
                    {isEn
                      ? "Restart Explorer Safely"
                      : "Khởi động lại File Explorer"}
                  </span>
                </button>
              )}

              {terminablePids.length > 0 && (
                <button
                  type="button"
                  disabled={lockExecuting || !lockToken || renameMissing}
                  onClick={() => setConfirmForceModal(true)}
                  className={cn(
                    "ml-auto inline-flex items-center gap-1.5 rounded-full bg-[var(--danger-soft)] px-4 py-2.5 text-[13px] font-semibold text-[var(--danger)] hover:opacity-90 disabled:opacity-40 transition"
                  )}
                >
                  <AlertTriangle className="h-3.5 w-3.5" />
                  <span>{isEn ? "Force Close..." : "Đóng cưỡng bức..."}</span>
                </button>
              )}
            </div>
          </section>
        </div>
      )}

      {/* 2-Step iOS Confirmation Modal for Force Terminate */}
      <AnimatePresence>
        {confirmForceModal && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-sm"
            onClick={() => setConfirmForceModal(false)}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.94 }}
              transition={SPRING_SNAPPY}
              onClick={(e) => e.stopPropagation()}
              className="surface-card w-full max-w-md rounded-2xl p-6 space-y-4"
            >
              <div className="flex items-start gap-3">
                <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-[var(--danger-soft)] text-[var(--danger)]">
                  <AlertTriangle className="h-5 w-5" />
                </span>
                <div>
                  <h3 className="text-[16.5px] font-bold text-[var(--text-primary)]">
                    {isEn
                      ? "Force Terminate Locking Apps?"
                      : "Xác nhận đóng cưỡng bức tiến trình?"}
                  </h3>
                  <p className="mt-1 text-[13px] leading-relaxed text-[var(--text-secondary)]">
                    {isEn
                      ? `This will immediately terminate ${terminablePids.length} non-system process(es). Any unsaved work inside those apps will be lost. Critical Windows processes remain protected.`
                      : `Hành động này sẽ buộc dừng ngay ${terminablePids.length} ứng dụng người dùng đang giữ tệp. Dữ liệu chưa lưu trong ứng dụng đó có thể bị mất. Tiến trình lõi Windows luôn được bảo vệ.`}
                  </p>
                </div>
              </div>
              <div className="flex items-center justify-end gap-2.5 pt-2">
                <button
                  type="button"
                  onClick={() => setConfirmForceModal(false)}
                  className="btn-ios-secondary px-4 py-2 text-[13.5px]"
                >
                  {isEn ? "Cancel" : "Hủy"}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setConfirmForceModal(false);
                    void executeMode("FORCE_TERMINATE");
                  }}
                  className="rounded-full bg-[var(--danger)] px-5 py-2 text-[13.5px] font-semibold text-white hover:opacity-90 transition"
                >
                  {isEn ? "Force Terminate Now" : "Đóng cưỡng bức ngay"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
