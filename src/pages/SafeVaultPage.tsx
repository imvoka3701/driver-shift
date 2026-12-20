import { useEffect, useState } from "react";
import {
  Check,
  Copy,
  Download,
  Eye,
  EyeOff,
  FileLock2,
  FolderLock,
  KeyRound,
  Lock,
  LockOpen,
  RefreshCw,
  Trash2,
  Unlock,
} from "lucide-react";
import {
  MascotEmptyState,
  PageMascotHero,
} from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickFiles, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { PasswordStrengthReport, SafeVaultEntry } from "../types";

type VaultTab = "quick" | "encrypt";

export function SafeVaultPage() {
  const isEn = useLanguage() === "en";
  const status = useAppStore((s) => s.safeVaultStatus);
  const loading = useAppStore((s) => s.safeVaultLoading);
  const busy = useAppStore((s) => s.safeVaultBusy);
  const loadSafeVaultStatus = useAppStore((s) => s.loadSafeVaultStatus);
  const initSafeVault = useAppStore((s) => s.initSafeVault);
  const resetSafeVaultWithRecovery = useAppStore(
    (s) => s.resetSafeVaultWithRecovery
  );
  const quickLockVaultFolder = useAppStore((s) => s.quickLockVaultFolder);
  const quickUnlockVaultFolder = useAppStore((s) => s.quickUnlockVaultFolder);
  const encryptVaultFile = useAppStore((s) => s.encryptVaultFile);
  const decryptVaultFile = useAppStore((s) => s.decryptVaultFile);
  const removeVaultEntryRecord = useAppStore((s) => s.removeVaultEntryRecord);
  const pushToast = useAppStore((s) => s.pushToast);

  const [tab, setTab] = useState<VaultTab>("quick");
  const [folderPath, setFolderPath] = useState("");
  const [filePath, setFilePath] = useState("");
  const [actionPassword, setActionPassword] = useState("");
  const [showActionPw, setShowActionPw] = useState(false);
  const [deleteOriginal, setDeleteOriginal] = useState(true);

  // Mandatory 2-step Setup / Recovery Key Gate modal
  const [setupOpen, setSetupOpen] = useState(false);
  const [setupStep, setSetupStep] = useState<1 | 2>(1);
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [showSetupPw, setShowSetupPw] = useState(false);
  const [strength, setStrength] = useState<PasswordStrengthReport | null>(null);
  const [issuedRecoveryKey, setIssuedRecoveryKey] = useState<string | null>(
    null
  );
  const [recoverySavedAck, setRecoverySavedAck] = useState(false);
  const [copiedRk, setCopiedRk] = useState(false);

  // Recovery Key Reset modal
  const [resetOpen, setResetOpen] = useState(false);
  const [resetRkInput, setResetRkInput] = useState("");
  const [resetNewPw, setResetNewPw] = useState("");

  // Unlock / Decrypt prompt modal
  const [unlockTarget, setUnlockTarget] = useState<SafeVaultEntry | null>(null);
  const [unlockPassword, setUnlockPassword] = useState("");
  const [removeVaultAfterDecrypt, setRemoveVaultAfterDecrypt] = useState(true);

  useEffect(() => {
    void loadSafeVaultStatus();
  }, [loadSafeVaultStatus]);

  useEffect(() => {
    if (!setupOpen && !resetOpen) return;
    const pw = resetOpen ? resetNewPw : newPassword;
    let active = true;
    void api
      .assessVaultPasswordStrength(pw)
      .then((rep) => {
        if (active) setStrength(rep);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [newPassword, resetNewPw, setupOpen, resetOpen]);

  const initialized = status?.initialized ?? false;
  const entries = (status?.entries ?? []).filter((e) =>
    tab === "quick"
      ? e.mode === "QUICK_LOCK"
      : e.mode === "ENCRYPTED_VAULT"
  );

  const openSetupGate = () => {
    setSetupStep(1);
    setNewPassword("");
    setConfirmPassword("");
    setIssuedRecoveryKey(null);
    setRecoverySavedAck(false);
    setCopiedRk(false);
    setSetupOpen(true);
  };

  const handleCreateMasterPassword = async () => {
    if (!strength?.meetsMinimum || newPassword !== confirmPassword) return;
    const res = await initSafeVault(newPassword);
    if (res) {
      setIssuedRecoveryKey(res.recoveryKey);
      setRecoverySavedAck(false);
      setSetupStep(2);
    }
  };

  const handleResetPasswordSubmit = async () => {
    if (!resetRkInput.trim() || !strength?.meetsMinimum) return;
    const res = await resetSafeVaultWithRecovery(resetRkInput, resetNewPw);
    if (res) {
      setResetOpen(false);
      setResetRkInput("");
      setResetNewPw("");
      setIssuedRecoveryKey(res.recoveryKey);
      setRecoverySavedAck(false);
      setCopiedRk(false);
      setSetupStep(2);
      setSetupOpen(true);
    }
  };

  const handleCopyRecoveryKey = async () => {
    if (!issuedRecoveryKey) return;
    try {
      await navigator.clipboard.writeText(issuedRecoveryKey);
      setCopiedRk(true);
      pushToast(
        "success",
        isEn ? "Copied Recovery Key to clipboard." : "Đã sao chép Mã cứu hộ vào bộ nhớ tạm."
      );
    } catch {
      pushToast(
        "warning",
        isEn ? "Could not access clipboard — please save the .txt file." : "Không thể truy cập clipboard — hãy bấm Lưu tệp .txt."
      );
    }
  };

  const handleDownloadRecoveryTxt = () => {
    if (!issuedRecoveryKey) return;
    const content = [
      "DriveShift v5.0 — Safe Vault Recovery Key (OFFLINE)",
      "====================================================",
      `Recovery Key: ${issuedRecoveryKey}`,
      `Created At  : ${new Date().toISOString()}`,
      "",
      "KEEP THIS FILE IN A SAFE PLACE (USB / PASSWORD MANAGER).",
      "DriveShift operates 100% offline and cannot recover lost keys.",
    ].join("\n");
    const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "DriveShift_SafeVault_RecoveryKey.txt";
    a.click();
    URL.revokeObjectURL(url);
    pushToast(
      "success",
      isEn
        ? "Saved DriveShift_SafeVault_RecoveryKey.txt."
        : "Đã tải xuống tệp DriveShift_SafeVault_RecoveryKey.txt."
    );
  };

  const handlePickFolder = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select folder to Quick Lock" : "Chọn thư mục cần Khóa nhanh"
    );
    if (picked) {
      setFolderPath(picked);
    } else if (!folderPath) {
      setFolderPath("D:\\PrivateDocs\\HopDong2026");
    }
  };

  const handlePickFile = async () => {
    const picked = await pickFiles(
      isEn ? "Select file to Encrypt" : "Chọn tệp tin cần Mã hóa ChaCha20-Poly1305"
    );
    if (picked.length > 0) {
      setFilePath(picked[0]);
    } else if (!filePath) {
      setFilePath("C:\\Users\\Demo\\Documents\\KeHoachTaiChinh2026.pdf");
    }
  };

  const handlePrimaryProtectAction = async () => {
    if (!initialized) {
      openSetupGate();
      return;
    }
    if (!actionPassword.trim()) {
      pushToast(
        "warning",
        isEn ? "Enter your Safe Vault password first." : "Hãy nhập mật khẩu Két bảo vệ trước."
      );
      return;
    }
    if (tab === "quick") {
      if (!folderPath.trim()) {
        pushToast(
          "warning",
          isEn ? "Select a folder to lock." : "Hãy chọn thư mục cần khóa."
        );
        return;
      }
      const res = await quickLockVaultFolder(folderPath.trim(), actionPassword);
      if (res) {
        setFolderPath("");
        setActionPassword("");
      }
    } else {
      if (!filePath.trim()) {
        pushToast(
          "warning",
          isEn ? "Select a file to encrypt." : "Hãy chọn tệp cần mã hóa."
        );
        return;
      }
      const res = await encryptVaultFile(
        filePath.trim(),
        actionPassword,
        deleteOriginal
      );
      if (res) {
        setFilePath("");
        setActionPassword("");
      }
    }
  };

  const handleConfirmUnlock = async () => {
    if (!unlockTarget || !unlockPassword.trim()) return;
    if (unlockTarget.mode === "QUICK_LOCK") {
      const res = await quickUnlockVaultFolder(unlockTarget.id, unlockPassword);
      if (res) {
        setUnlockTarget(null);
        setUnlockPassword("");
      }
    } else {
      const res = await decryptVaultFile(
        unlockTarget.id,
        unlockPassword,
        removeVaultAfterDecrypt
      );
      if (res) {
        setUnlockTarget(null);
        setUnlockPassword("");
      }
    }
  };

  const strengthColor = (score: number) => {
    if (score >= 4) return "bg-[var(--ok)]";
    if (score === 3) return "bg-emerald-500";
    if (score === 2) return "bg-[var(--warn)]";
    return "bg-[var(--danger)]";
  };

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="vault"
        state={busy ? "running" : loading ? "scanning" : "idle"}
        eyebrow={
          isEn
            ? "ChaCha20-Poly1305 · Argon2id · NTFS DACL"
            : "Mã hóa ChaCha20-Poly1305 · Argon2id · Khóa NTFS"
        }
        title={isEn ? "Safe Vault & Folder Lock" : "Két bảo vệ & Mã hóa dữ liệu"}
        subtitle={
          initialized
            ? isEn
              ? `${status?.lockedCount ?? 0} locked folders · ${status?.encryptedCount ?? 0} encrypted files · ${formatBytes(status?.totalProtectedBytes ?? 0)} protected offline.`
              : `${status?.lockedCount ?? 0} thư mục đang khóa · ${status?.encryptedCount ?? 0} tệp mã hóa · ${formatBytes(status?.totalProtectedBytes ?? 0)} đang được bảo vệ ngoại tuyến.`
            : isEn
              ? "Create a master password and save your 24-character Recovery Key before locking or encrypting files."
              : "Thiết lập mật khẩu chính và lưu Mã cứu hộ 24 ký tự trước khi khóa hoặc mã hóa dữ liệu lần đầu."
        }
        actions={
          !initialized ? (
            <button
              type="button"
              onClick={openSetupGate}
              disabled={busy}
              className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-3.5 py-2 text-[13px] font-semibold"
            >
              <KeyRound className="h-4 w-4" />
              {isEn ? "Set Up Vault & Recovery Key" : "Thiết lập Két & Mã cứu hộ"}
            </button>
          ) : (
            <>
              <button
                type="button"
                onClick={() => {
                  setResetRkInput("");
                  setResetNewPw("");
                  setResetOpen(true);
                }}
                disabled={busy}
                className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12.5px] font-medium"
              >
                <KeyRound className="h-3.5 w-3.5" />
                {isEn ? "Reset via Recovery Key" : "Quên mật khẩu"}
              </button>
              <button
                type="button"
                onClick={() => void loadSafeVaultStatus()}
                disabled={loading}
                className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-2.5 py-1.5 text-[12.5px]"
                aria-label={isEn ? "Refresh vault" : "Tải lại két"}
              >
                <RefreshCw
                  className={cn("h-3.5 w-3.5", loading && "animate-spin")}
                />
              </button>
            </>
          )
        }
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <IosSegmentedControl
            value={tab}
            onChange={(v) => setTab(v)}
            options={[
              {
                id: "quick",
                label: isEn ? "Quick Lock" : "Khóa nhanh",
              },
              {
                id: "encrypt",
                label: isEn ? "Encrypted Vault" : "Két mã hóa",
              },
            ]}
          />
          <p className="text-[12px] text-[var(--text-secondary)]">
            {tab === "quick" ? (
              <>
                <span className="font-semibold text-[var(--warn)]">● </span>
                {isEn
                  ? "NTFS DACL: Blocks casual access on this Windows PC instantly (0 extra disk space)."
                  : "NTFS DACL: Chặn truy cập thông thường trên máy này tức thì (không tốn thêm dung lượng)."}
              </>
            ) : (
              <>
                <span className="font-semibold text-[var(--ok)]">● </span>
                {isEn
                  ? "ChaCha20-Poly1305 + Argon2id (64 KB chunks): True encryption — safe even if drive is removed."
                  : "Mã hóa thật ChaCha20-Poly1305 (khối 64 KB + BLAKE3) — an toàn ngay cả khi rút ổ cứng."}
              </>
            )}
          </p>
        </div>
      </PageMascotHero>

      {/* Action Form Section */}
      <IosSection
        title={
          tab === "quick"
            ? isEn
              ? "Lock a Folder with NTFS DACL"
              : "Khóa nhanh một thư mục (NTFS DACL)"
            : isEn
              ? "Encrypt a File into Safe Vault (.dsvault)"
              : "Mã hóa tệp tin vào Két (.dsvault)"
        }
        footer={
          tab === "encrypt"
            ? isEn
              ? `Encrypted containers are stored at ${status?.defaultVaultDir ?? "SafeVault"} and verified with BLAKE3 before touching the original file.`
              : `Tệp mã hóa lưu tại ${status?.defaultVaultDir ?? "SafeVault"}, luôn kiểm định đối chiếu BLAKE3 trước khi xóa bản gốc.`
            : isEn
              ? "System folders, Program Files, AppData roots, and NTFS Junctions are hard-blocked."
              : "Thư mục hệ thống Windows, Program Files, gốc AppData và NTFS Junction luôn được chặn cứng."
        }
      >
        <div className="space-y-3 p-4">
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={tab === "quick" ? folderPath : filePath}
              onChange={(e) =>
                tab === "quick"
                  ? setFolderPath(e.target.value)
                  : setFilePath(e.target.value)
              }
              placeholder={
                tab === "quick"
                  ? isEn
                    ? "Select or paste local NTFS folder path..."
                    : "Chọn hoặc dán đường dẫn thư mục NTFS cần khóa..."
                  : isEn
                    ? "Select or paste local file path to encrypt..."
                    : "Chọn hoặc dán đường dẫn tệp cần mã hóa..."
              }
              className="min-w-[220px] flex-1 rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
            />
            <button
              type="button"
              onClick={tab === "quick" ? handlePickFolder : handlePickFile}
              className="btn-ios-secondary inline-flex shrink-0 items-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
            >
              {tab === "quick" ? (
                <FolderLock className="h-3.5 w-3.5" />
              ) : (
                <FileLock2 className="h-3.5 w-3.5" />
              )}
              {tab === "quick"
                ? isEn
                  ? "Browse Folder"
                  : "Chọn thư mục"
                : isEn
                  ? "Browse File"
                  : "Chọn tệp"}
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="relative min-w-[220px] flex-1">
              <input
                type={showActionPw ? "text" : "password"}
                value={actionPassword}
                onChange={(e) => setActionPassword(e.target.value)}
                disabled={!initialized}
                placeholder={
                  initialized
                    ? isEn
                      ? "Enter Safe Vault master password..."
                      : "Nhập mật khẩu chính Két bảo vệ..."
                    : isEn
                      ? "Complete Recovery Key setup first..."
                      : "Cần thiết lập Mật khẩu & Mã cứu hộ trước..."
                }
                className="w-full rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] py-2 pl-3 pr-9 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none disabled:opacity-60"
              />
              <button
                type="button"
                onClick={() => setShowActionPw((v) => !v)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                aria-label={isEn ? "Toggle password visibility" : "Hiện/ẩn mật khẩu"}
              >
                {showActionPw ? (
                  <EyeOff className="h-4 w-4" />
                ) : (
                  <Eye className="h-4 w-4" />
                )}
              </button>
            </div>

            <button
              type="button"
              onClick={() => void handlePrimaryProtectAction()}
              disabled={busy}
              className="btn-ios-primary inline-flex shrink-0 items-center gap-1.5 rounded-[9px] px-4 py-2 text-[13px] font-semibold disabled:opacity-50"
            >
              <Lock className="h-3.5 w-3.5" />
              {!initialized
                ? isEn
                  ? "Set Up Vault First"
                  : "Thiết lập Két trước"
                : tab === "quick"
                  ? isEn
                    ? "Lock Folder"
                    : "Khóa thư mục"
                  : isEn
                    ? "Encrypt File"
                    : "Mã hóa vào Két"}
            </button>
          </div>

          {tab === "encrypt" && (
            <div className="flex items-center justify-between gap-3 pt-1">
              <div className="min-w-0">
                <p className="text-[12.5px] font-medium text-[var(--text-primary)]">
                  {isEn
                    ? "Remove original plaintext after BLAKE3 verification"
                    : "Xóa bản gốc sau khi xác minh toàn vẹn BLAKE3"}
                </p>
                <p className="text-[11.5px] text-[var(--text-muted)]">
                  {isEn
                    ? "Original file is NEVER touched if power drops or verification fails."
                    : "Bản gốc tuyệt đối không bị xóa nếu xảy ra lỗi ghi hoặc mất điện giữa chừng."}
                </p>
              </div>
              <IosSwitch
                checked={deleteOriginal}
                onChange={setDeleteOriginal}
                ariaLabel={
                  isEn ? "Remove original after verify" : "Xóa bản gốc sau xác minh"
                }
              />
            </div>
          )}
        </div>
      </IosSection>

      {/* Protected Entries List */}
      {entries.length === 0 ? (
        <MascotEmptyState
          variant="vault"
          title={
            tab === "quick"
              ? isEn
                ? "No quick-locked folders yet"
                : "Chưa có thư mục nào đang khóa nhanh"
              : isEn
                ? "No encrypted vault files yet"
                : "Chưa có tệp nào trong Két mã hóa"
          }
          description={
            tab === "quick"
              ? isEn
                ? "Pick a personal NTFS folder above to block casual local read/write access instantaneously."
                : "Chọn một thư mục cá nhân ở trên để chặn truy cập đọc/ghi tức thì bằng quyền NTFS DACL."
              : isEn
                ? "Pick any confidential file to encrypt with streaming ChaCha20-Poly1305 (64 KB chunks) and verify via BLAKE3."
                : "Chọn tệp tin nhạy cảm để mã hóa chuẩn ChaCha20-Poly1305 theo khối 64 KB, tự đối chiếu BLAKE3 trước khi xóa bản gốc."
          }
          highlights={
            isEn
              ? ["Zero cloud storage", "24-char Recovery Key", "Power-loss safe"]
              : ["100% ngoại tuyến", "Mã cứu hộ 24 ký tự", "An toàn khi mất điện"]
          }
        />
      ) : (
      <IosSection
        title={
          tab === "quick"
            ? isEn
              ? `Quick-Locked Folders (${entries.length})`
              : `Thư mục Khóa nhanh (${entries.length})`
            : isEn
              ? `Encrypted Vault Files (${entries.length})`
              : `Tệp trong Két mã hóa (${entries.length})`
        }
      >
        {entries.map((entry) => {
            const isLocked = entry.status === "LOCKED";
            return (
              <IosListRow
                key={entry.id}
                icon={
                  isLocked ? (
                    <Lock className="h-[17px] w-[17px] text-[var(--accent)]" />
                  ) : (
                    <LockOpen className="h-[17px] w-[17px] text-[var(--ok)]" />
                  )
                }
                title={entry.displayName}
                subtitle={
                  <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[12px]">
                    <span
                      className={cn(
                        "font-medium",
                        isLocked ? "text-[var(--warn)]" : "text-[var(--ok)]"
                      )}
                    >
                      ●{" "}
                      {isLocked
                        ? entry.mode === "QUICK_LOCK"
                          ? isEn
                            ? "Locked"
                            : "Đang khóa"
                          : isEn
                            ? "Encrypted"
                            : "Đã mã hóa"
                        : isEn
                          ? "Unlocked"
                          : "Đã mở"}
                    </span>
                    <span className="truncate text-[var(--text-muted)]">
                      {entry.originalPath}
                    </span>
                  </span>
                }
                trailing={
                  <div className="flex shrink-0 items-center gap-2">
                    <span className="text-[12.5px] font-medium tabular-nums text-[var(--text-secondary)]">
                      {formatBytes(entry.sizeBytes)}
                    </span>
                    {isLocked ? (
                      <button
                        type="button"
                        onClick={() => {
                          setUnlockTarget(entry);
                          setUnlockPassword("");
                        }}
                        disabled={busy}
                        className="btn-ios-secondary inline-flex items-center gap-1 rounded-[8px] px-2.5 py-1 text-[12px] font-medium"
                      >
                        <Unlock className="h-3.5 w-3.5" />
                        {entry.mode === "QUICK_LOCK"
                          ? isEn
                            ? "Unlock"
                            : "Mở khóa"
                          : isEn
                            ? "Decrypt"
                            : "Giải mã"}
                      </button>
                    ) : (
                      <button
                        type="button"
                        onClick={() => void removeVaultEntryRecord(entry.id)}
                        disabled={busy}
                        className="btn-ios-secondary inline-flex items-center gap-1 rounded-[8px] px-2 py-1 text-[12px] text-[var(--text-muted)] hover:text-[var(--danger)]"
                        aria-label={isEn ? "Remove record" : "Xóa khỏi danh sách"}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    )}
                  </div>
                }
              />
            );
          })}
      </IosSection>
      )}

      {/* Mandatory 2-Step Recovery Key Gate Modal */}
      {setupOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <div className="surface-card w-full max-w-[480px] rounded-[14px] p-5 shadow-2xl">
            <div className="flex items-center gap-2.5">
              <KeyRound className="h-5 w-5 text-[var(--accent)]" />
              <h2 className="text-[17px] font-bold text-[var(--text-primary)]">
                {setupStep === 1
                  ? isEn
                    ? "Step 1/2 — Create Master Password"
                    : "Bước 1/2 — Tạo mật khẩu chính Két bảo vệ"
                  : isEn
                    ? "Step 2/2 — Save Your 24-Char Recovery Key"
                    : "Bước 2/2 — Lưu Mã cứu hộ 24 ký tự (Bắt buộc)"}
              </h2>
            </div>

            {setupStep === 1 ? (
              <div className="mt-4 space-y-3">
                <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                  {isEn
                    ? "DriveShift protects your Master Vault Key locally with Argon2id + ChaCha20-Poly1305. Next, you will receive a 24-character Recovery Key in case you ever forget this password."
                    : "DriveShift bảo vệ khóa chủ hoàn toàn ngoại tuyến bằng Argon2id + ChaCha20-Poly1305. Ở bước tiếp theo, hệ thống sẽ cấp Mã cứu hộ 24 ký tự phòng khi bạn quên mật khẩu."}
                </p>

                <div className="space-y-2">
                  <div className="relative">
                    <input
                      type={showSetupPw ? "text" : "password"}
                      value={newPassword}
                      onChange={(e) => setNewPassword(e.target.value)}
                      placeholder={
                        isEn
                          ? "Master password (min 8 chars, 2+ classes)"
                          : "Mật khẩu chính (tối thiểu 8 ký tự, 2 nhóm ký tự)"
                      }
                      className="w-full rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] py-2 pl-3 pr-9 text-[13px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                    />
                    <button
                      type="button"
                      onClick={() => setShowSetupPw((v) => !v)}
                      className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)]"
                      aria-label="Toggle password"
                    >
                      {showSetupPw ? (
                        <EyeOff className="h-4 w-4" />
                      ) : (
                        <Eye className="h-4 w-4" />
                      )}
                    </button>
                  </div>

                  <input
                    type={showSetupPw ? "text" : "password"}
                    value={confirmPassword}
                    onChange={(e) => setConfirmPassword(e.target.value)}
                    placeholder={
                      isEn ? "Confirm master password" : "Nhập lại mật khẩu chính"
                    }
                    className="w-full rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-[13px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </div>

                {/* Live Argon2id Password Strength Bar */}
                <div className="space-y-1.5">
                  <div className="grid grid-cols-4 gap-1.5">
                    {[1, 2, 3, 4].map((lvl) => (
                      <div
                        key={lvl}
                        className={cn(
                          "h-1.5 rounded-full transition-colors",
                          (strength?.score ?? 0) >= lvl
                            ? strengthColor(strength?.score ?? 0)
                            : "bg-[var(--fill-secondary)]"
                        )}
                      />
                    ))}
                  </div>
                  <div className="flex items-center justify-between text-[11.5px]">
                    <span className="font-medium text-[var(--text-secondary)]">
                      {strength
                        ? isEn
                          ? strength.labelEn
                          : strength.labelVi
                        : isEn
                          ? "Enter password"
                          : "Nhập mật khẩu"}
                    </span>
                    {confirmPassword && confirmPassword !== newPassword && (
                      <span className="text-[var(--danger)]">
                        {isEn ? "Passwords do not match" : "Mật khẩu nhập lại chưa khớp"}
                      </span>
                    )}
                  </div>
                </div>

                <div className="mt-4 flex justify-end gap-2 pt-2">
                  <button
                    type="button"
                    onClick={() => setSetupOpen(false)}
                    className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
                  >
                    {isEn ? "Cancel" : "Hủy"}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleCreateMasterPassword()}
                    disabled={
                      busy ||
                      !strength?.meetsMinimum ||
                      newPassword !== confirmPassword
                    }
                    className="btn-ios-primary rounded-[9px] px-4 py-2 text-[12.5px] font-semibold disabled:opacity-45"
                  >
                    {isEn
                      ? "Generate Recovery Key →"
                      : "Tạo Mã cứu hộ 24 ký tự →"}
                  </button>
                </div>
              </div>
            ) : (
              <div className="mt-4 space-y-4">
                <p className="text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                  {isEn
                    ? "This Recovery Key is shown ONCE and is never stored in plaintext. Save it now — it is the only way to reset a forgotten password without losing encrypted files."
                    : "Mã cứu hộ này chỉ hiển thị DUY NHẤT 1 LẦN và không được lưu dạng văn bản gốc. Hãy lưu ngay để luôn có thể đặt lại mật khẩu mà không mất dữ liệu đã mã hóa."}
                </p>

                <div className="rounded-[10px] border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-3.5 text-center">
                  <code className="select-all font-mono text-[15px] font-bold tracking-[0.08em] text-[var(--text-primary)]">
                    {issuedRecoveryKey}
                  </code>
                </div>

                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => void handleCopyRecoveryKey()}
                    className="btn-ios-secondary inline-flex flex-1 items-center justify-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
                  >
                    {copiedRk ? (
                      <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" />
                    )}
                    {isEn ? "Copy Key" : "Sao chép mã"}
                  </button>
                  <button
                    type="button"
                    onClick={handleDownloadRecoveryTxt}
                    className="btn-ios-secondary inline-flex flex-1 items-center justify-center gap-1.5 rounded-[8px] px-3 py-2 text-[12.5px] font-medium"
                  >
                    <Download className="h-3.5 w-3.5" />
                    {isEn ? "Save .txt File" : "Lưu tệp .txt"}
                  </button>
                </div>

                <label className="flex cursor-pointer items-start gap-2.5 rounded-[8px] bg-[var(--bg-elevated)] p-3 text-[12.5px] text-[var(--text-primary)]">
                  <input
                    type="checkbox"
                    checked={recoverySavedAck}
                    onChange={(e) => setRecoverySavedAck(e.target.checked)}
                    className="mt-0.5 h-4 w-4 accent-[var(--accent)]"
                  />
                  <span>
                    {isEn
                      ? "I have saved this 24-character Recovery Key in a safe place."
                      : "Tôi đã lưu mã cứu hộ 24 ký tự này ở nơi an toàn."}
                  </span>
                </label>

                <div className="flex justify-end pt-1">
                  <button
                    type="button"
                    onClick={() => setSetupOpen(false)}
                    disabled={!recoverySavedAck}
                    className="btn-ios-primary rounded-[9px] px-4 py-2 text-[13px] font-semibold disabled:opacity-40"
                  >
                    {isEn ? "Confirm & Unlock Vault" : "Xác nhận & Hoàn tất"}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Recovery Key Password Reset Modal */}
      {resetOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <div className="surface-card w-full max-w-[460px] rounded-[14px] p-5 shadow-2xl">
            <h2 className="text-[17px] font-bold text-[var(--text-primary)]">
              {isEn
                ? "Reset Password via Recovery Key"
                : "Đặt lại mật khẩu bằng Mã cứu hộ"}
            </h2>
            <p className="mt-1 text-[12.5px] text-[var(--text-secondary)]">
              {isEn
                ? "All existing encrypted .dsvault files remain 100% decryptable after reset."
                : "Mọi tệp .dsvault đã mã hóa trước đó vẫn giải mã nguyên vẹn 100% sau khi đặt lại mật khẩu."}
            </p>
            <div className="mt-4 space-y-2.5">
              <input
                type="text"
                value={resetRkInput}
                onChange={(e) => setResetRkInput(e.target.value)}
                placeholder="XXXX-XXXX-XXXX-XXXX-XXXX-XXXX"
                className="w-full rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[13px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <input
                type="password"
                value={resetNewPw}
                onChange={(e) => setResetNewPw(e.target.value)}
                placeholder={
                  isEn
                    ? "New master password (min 8 chars)"
                    : "Mật khẩu chính mới (tối thiểu 8 ký tự)"
                }
                className="w-full rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-[13px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setResetOpen(false)}
                className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px]"
              >
                {isEn ? "Cancel" : "Hủy"}
              </button>
              <button
                type="button"
                onClick={() => void handleResetPasswordSubmit()}
                disabled={busy || !resetRkInput.trim() || !strength?.meetsMinimum}
                className="btn-ios-primary rounded-[9px] px-4 py-2 text-[12.5px] font-semibold disabled:opacity-45"
              >
                {isEn ? "Reset Password" : "Đặt lại mật khẩu"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Unlock / Decrypt Password Modal */}
      {unlockTarget && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <div className="surface-card w-full max-w-[440px] rounded-[14px] p-5 shadow-2xl">
            <h2 className="text-[16px] font-bold text-[var(--text-primary)]">
              {unlockTarget.mode === "QUICK_LOCK"
                ? isEn
                  ? `Unlock "${unlockTarget.displayName}"`
                  : `Mở khóa "${unlockTarget.displayName}"`
                : isEn
                  ? `Decrypt "${unlockTarget.displayName}"`
                  : `Giải mã "${unlockTarget.displayName}"`}
            </h2>
            <p className="mt-1 truncate text-[12px] text-[var(--text-muted)]">
              {unlockTarget.originalPath}
            </p>
            <input
              type="password"
              autoFocus
              value={unlockPassword}
              onChange={(e) => setUnlockPassword(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleConfirmUnlock();
              }}
              placeholder={
                isEn ? "Enter Safe Vault master password" : "Nhập mật khẩu Két bảo vệ"
              }
              className="mt-3 w-full rounded-[8px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-[13px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            />

            {unlockTarget.mode === "ENCRYPTED_VAULT" && (
              <div className="mt-3 flex items-center justify-between gap-3">
                <span className="text-[12.5px] text-[var(--text-secondary)]">
                  {isEn
                    ? "Delete .dsvault container after verified restore"
                    : "Xóa tệp .dsvault sau khi khôi phục khớp BLAKE3"}
                </span>
                <IosSwitch
                  checked={removeVaultAfterDecrypt}
                  onChange={setRemoveVaultAfterDecrypt}
                  ariaLabel="Remove vault file after decrypt"
                />
              </div>
            )}

            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setUnlockTarget(null)}
                className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px]"
              >
                {isEn ? "Cancel" : "Hủy"}
              </button>
              <button
                type="button"
                onClick={() => void handleConfirmUnlock()}
                disabled={busy || !unlockPassword.trim()}
                className="btn-ios-primary rounded-[9px] px-4 py-2 text-[12.5px] font-semibold disabled:opacity-45"
              >
                {unlockTarget.mode === "QUICK_LOCK"
                  ? isEn
                    ? "Unlock Folder"
                    : "Mở khóa ngay"
                  : isEn
                    ? "Decrypt & Verify"
                    : "Giải mã & Xác minh"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
