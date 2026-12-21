import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Bell,
  Download,
  ExternalLink,
  FolderOpen,
  Globe,
  Moon,
  MousePointerClick,
  Power,
  RefreshCw,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api, pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { AppUpdateCheckResult, Language } from "../types";

export function GuardianPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const bootstrap = useAppStore((s) => s.bootstrap);
  const rules = useAppStore((s) => s.autopilotRules);
  const guardianReport = useAppStore((s) => s.guardianReport);
  const guardianEvaluating = useAppStore((s) => s.guardianEvaluating);
  const loadAutopilotRules = useAppStore((s) => s.loadAutopilotRules);
  const updateAutopilotRule = useAppStore((s) => s.updateAutopilotRule);
  const evaluateGuardianNow = useAppStore((s) => s.evaluateGuardianNow);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);
  const addDroppedPaths = useAppStore((s) => s.addDroppedPaths);
  const solveAutopilotPlan = useAppStore((s) => s.solveAutopilotPlan);
  const saveSettings = useAppStore((s) => s.saveSettings);
  const contextMenuEnabled = useAppStore((s) => s.contextMenuEnabled);
  const contextMenuDetails = useAppStore((s) => s.contextMenuDetails);
  const toggleExplorerContextMenu = useAppStore(
    (s) => s.toggleExplorerContextMenu
  );
  const startupDetails = useAppStore((s) => s.startupDetails);
  const loadWindowsStartupDetails = useAppStore(
    (s) => s.loadWindowsStartupDetails
  );
  const toggleWindowsStartup = useAppStore((s) => s.toggleWindowsStartup);

  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<AppUpdateCheckResult | null>(
    null
  );
  const [updateError, setUpdateError] = useState<string | null>(null);

  const handleCheckAppUpdate = async () => {
    setCheckingUpdate(true);
    setUpdateError(null);
    try {
      const res = await api.checkAppUpdate();
      setUpdateInfo(res);
    } catch (err) {
      setUpdateError(err instanceof Error ? err.message : String(err));
    } finally {
      setCheckingUpdate(false);
    }
  };

  useEffect(() => {
    void loadAutopilotRules();
    void loadWindowsStartupDetails();
  }, [loadAutopilotRules, loadWindowsStartupDetails]);

  const settings = bootstrap?.settings;

  // Instant iOS-style auto-save helper (zero "Save" buttons!)
  const patchSettings = (partial: Partial<NonNullable<typeof settings>>) => {
    if (!settings) return;
    void saveSettings({ ...settings, ...partial }, { silent: true });
  };

  const handleBrowseVault = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select Default Storage Folder" : "Chọn thư mục lưu dữ liệu mặc định"
    );
    if (picked) {
      patchSettings({ defaultTargetRoot: picked });
    }
  };

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="guardian"
        state={guardianEvaluating ? "scanning" : "idle"}
        eyebrow={
          isEn
            ? "24/7 Guardian & System Preferences"
            : "Bảo vệ 24/7 & Tùy chỉnh hệ thống"
        }
        title={isEn ? "Settings & Guardian" : "Cài đặt & Canh ổ đĩa"}
        subtitle={
          isEn
            ? "Changes save automatically. ShiftBot monitors your drives quietly offline with zero cloud telemetry."
            : "Mọi thay đổi tự lưu ngay lập tức. ShiftBot canh ổ đĩa hoàn toàn ngoại tuyến, không tốn CPU nền."
        }
        actions={
          <button
            type="button"
            disabled={guardianEvaluating}
            onClick={() => void evaluateGuardianNow(false)}
            className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
          >
            <RefreshCw
              className={cn("h-3.5 w-3.5", guardianEvaluating && "animate-spin")}
            />
            {guardianEvaluating
              ? isEn
                ? "Checking..."
                : "Đang kiểm tra..."
              : isEn
                ? "Check Now"
                : "Kiểm tra ngay"}
          </button>
        }
      />

      {/* Live Alerts (Only displayed when something actually needs attention!) */}
      {guardianReport && guardianReport.alerts.length > 0 && (
        <IosSection title={isEn ? "Needs Attention" : "Cần chú ý"}>
          {guardianReport.alerts.map((al) => (
            <IosListRow
              key={al.ruleId}
              icon={
                <AlertTriangle
                  className={cn(
                    "h-[18px] w-[18px]",
                    al.severity === "CRITICAL"
                      ? "text-[var(--danger)]"
                      : "text-[var(--warn)]"
                  )}
                />
              }
              title={isEn ? al.titleEn : al.titleVi}
              subtitle={isEn ? al.detailEn : al.detailVi}
              value={formatBytes(al.reclaimableBytes)}
              trailing={
                <button
                  type="button"
                  onClick={() => {
                    if (
                      al.kind === "COLD_DOWNLOADS" &&
                      al.suggestedPaths.length > 0
                    ) {
                      setActiveTab("cockpit");
                      setCockpitSubTab("manual");
                      void addDroppedPaths(al.suggestedPaths);
                    } else if (al.kind === "STALE_SAFETY_BACKUP") {
                      setActiveTab("vault");
                    } else {
                      const gb = Math.max(
                        10,
                        Math.round(al.reclaimableBytes / 1024 ** 3)
                      );
                      setActiveTab("autopilot");
                      void solveAutopilotPlan({ targetGb: gb });
                    }
                  }}
                  className="btn-ios-primary px-3.5 py-1.5 text-[12.5px]"
                >
                  {al.kind === "COLD_DOWNLOADS" && al.suggestedPaths.length > 0
                    ? isEn
                      ? "Move"
                      : "Chuyển ngay"
                    : al.kind === "STALE_SAFETY_BACKUP"
                      ? isEn
                        ? "Review"
                        : "Xem"
                      : isEn
                        ? "Free Now"
                        : "Giải phóng"}
                </button>
              }
            />
          ))}
        </IosSection>
      )}

      {/* Group 1: Smart Background Protection (Guardian 24/7) */}
      <IosSection
        title={isEn ? "Automatic Protection" : "Tự động canh ổ đĩa"}
        footer={
          isEn
            ? "Alerts appear at most once every 6 hours per rule so you are never spammed."
            : "Thông báo chỉ hiện tối đa 1 lần mỗi 6 giờ cho mỗi quy tắc để không làm phiền bạn."
        }
      >
        {rules.map((rule) => (
          <IosListRow
            key={rule.id}
            icon={
              <Bell
                className={cn(
                  "h-[17px] w-[17px]",
                  rule.enabled
                    ? "text-[var(--accent)]"
                    : "text-[var(--text-muted)]"
                )}
              />
            }
            title={isEn ? rule.nameEn : rule.nameVi}
            subtitle={isEn ? rule.descriptionEn : rule.descriptionVi}
            onClick={() =>
              void updateAutopilotRule(
                rule.id,
                !rule.enabled,
                rule.thresholdBytes,
                rule.minAgeDays,
                rule.targetRoot
              )
            }
            trailing={
              <IosSwitch
                checked={rule.enabled}
                onChange={(next) =>
                  void updateAutopilotRule(
                    rule.id,
                    next,
                    rule.thresholdBytes,
                    rule.minAgeDays,
                    rule.targetRoot
                  )
                }
                ariaLabel={rule.nameVi}
              />
            }
          />
        ))}
      </IosSection>

      {/* Group 2: Windows System Integration */}
      <IosSection title={isEn ? "Windows Integration" : "Tích hợp Windows"}>
        <IosListRow
          icon={<Power className="h-[17px] w-[17px] text-[var(--text-secondary)]" />}
          title={
            isEn ? "Start Silently with Windows" : "Tự khởi động cùng Windows"
          }
          subtitle={
            startupDetails?.isEphemeralExe
              ? isEn
                ? "Install permanently before enabling startup"
                : "Cần cài đặt cố định trước khi bật tự khởi động"
              : isEn
                ? "Runs quietly in the System Tray after login"
                : "Chạy thu gọn siêu nhẹ ở khay hệ thống khi mở máy"
          }
          trailing={
            <IosSwitch
              checked={startupDetails?.enabled ?? false}
              onChange={(next) => void toggleWindowsStartup(next)}
              ariaLabel="Windows Startup"
            />
          }
        />

        <IosListRow
          icon={<Sparkles className="h-[17px] w-[17px] text-[var(--text-secondary)]" />}
          title={
            isEn
              ? "Keep Running in System Tray"
              : "Thu gọn xuống khay hệ thống khi đóng"
          }
          subtitle={
            isEn
              ? "Pressing X hides the window instead of stopping background monitoring"
              : "Bấm X sẽ ẩn gọn xuống khay hệ thống thay vì tắt hẳn ứng dụng"
          }
          trailing={
            <IosSwitch
              checked={settings?.minimizeToTray ?? false}
              onChange={(next) => patchSettings({ minimizeToTray: next })}
              ariaLabel="Minimize to Tray"
            />
          }
        />

        <IosListRow
          icon={<MousePointerClick className="h-[17px] w-[17px] text-[var(--text-secondary)]" />}
          title={
            isEn
              ? "Explorer Right-Click Menu"
              : "Menu chuột phải File Explorer"
          }
          subtitle={
            contextMenuDetails?.isEphemeralExe
              ? isEn
                ? "Recommended after installing the permanent release"
                : "Khuyên bật sau khi cài đặt bản chính thức"
              : isEn
                ? 'Right-click any folder to "Move with DriveShift"'
                : 'Chuột phải thư mục bất kỳ để chọn "Di chuyển với DriveShift"'
          }
          trailing={
            <IosSwitch
              checked={contextMenuEnabled}
              onChange={(next) => void toggleExplorerContextMenu(next)}
              ariaLabel="Explorer Context Menu"
            />
          }
        />

        <IosListRow
          icon={<FolderOpen className="h-[17px] w-[17px] text-[var(--text-secondary)]" />}
          title={isEn ? "Default Destination Folder" : "Thư mục lưu mặc định"}
          subtitle={
            settings?.defaultTargetRoot ||
            (isEn ? "Auto-detect secondary NTFS drive" : "Tự chọn ổ NTFS phụ")
          }
          chevron
          onClick={() => void handleBrowseVault()}
        />
      </IosSection>

      {/* Group 3: Safety & Appearance */}
      <IosSection title={isEn ? "Appearance & Safety" : "Giao diện & An toàn"}>
        <IosListRow
          icon={<ShieldCheck className="h-[17px] w-[17px] text-[var(--ok)]" />}
          title={
            isEn ? "24-Hour Safety Backup" : "Giữ bản dự phòng 24 giờ khi chuyển"
          }
          subtitle={
            isEn
              ? "Temporarily keeps a copy on C: so you can verify apps before freeing space"
              : "Giữ tạm bản gốc trên C: để bạn kiểm tra ứng dụng rồi mới dọn hẳn"
          }
          trailing={
            <IosSwitch
              checked={settings?.defaultKeepSafetyBackup ?? false}
              onChange={(next) =>
                patchSettings({ defaultKeepSafetyBackup: next })
              }
              ariaLabel="24h Safety Backup"
            />
          }
        />

        <IosListRow
          icon={<Moon className="h-[17px] w-[17px] text-[var(--text-secondary)]" />}
          title={isEn ? "Appearance" : "Giao diện"}
          trailing={
            <IosSegmentedControl<"system" | "light" | "dark">
              value={settings?.theme ?? "system"}
              onChange={(theme) => patchSettings({ theme })}
              options={[
                { id: "system", label: isEn ? "Auto" : "Tự động" },
                { id: "light", label: isEn ? "Light" : "Sáng" },
                { id: "dark", label: isEn ? "Dark" : "Tối" },
              ]}
            />
          }
        />

        <IosListRow
          icon={<Globe className="h-[17px] w-[17px] text-[var(--text-secondary)]" />}
          title={isEn ? "Language" : "Ngôn ngữ"}
          trailing={
            <IosSegmentedControl<Language>
              value={settings?.language ?? "vi"}
              onChange={(language) => patchSettings({ language })}
              options={[
                { id: "vi", label: "Tiếng Việt" },
                { id: "en", label: "English" },
              ]}
            />
          }
        />

        <IosListRow
          icon={<Download className="h-[17px] w-[17px] text-[var(--accent)]" />}
          title={isEn ? "DriveShift App Updates" : "Kiểm tra bản cập nhật DriveShift"}
          subtitle={
            updateError
              ? updateError
              : updateInfo
                ? updateInfo.hasUpdate
                  ? isEn
                    ? `New version v${updateInfo.latestVersion} available on GitHub Releases!`
                    : `Có phiên bản mới v${updateInfo.latestVersion} trên GitHub Releases!`
                  : isEn
                    ? `You are on the latest version (v${updateInfo.currentVersion}).`
                    : `Bạn đang dùng phiên bản mới nhất (v${updateInfo.currentVersion}).`
                : isEn
                  ? "Check GitHub Releases over pure-Rust HTTPS (no background telemetry)"
                  : "Kiểm tra bản phát hành mới nhất từ GitHub Releases (thuần Rust, không gửi dữ liệu)"
          }
          trailing={
            <div className="flex items-center gap-2">
              {updateInfo?.hasUpdate && (
                <a
                  href={updateInfo.releaseUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="btn-ios-primary inline-flex items-center gap-1 rounded-[8px] px-2.5 py-1.5 text-[12px] font-semibold"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  {isEn ? "Download" : "Tải về"}
                </a>
              )}
              <button
                type="button"
                disabled={checkingUpdate}
                onClick={() => void handleCheckAppUpdate()}
                className="btn-ios-secondary inline-flex items-center gap-1 rounded-[8px] px-2.5 py-1.5 text-[12px] font-medium disabled:opacity-45"
              >
                <RefreshCw
                  className={cn("h-3.5 w-3.5", checkingUpdate && "animate-spin")}
                />
                {checkingUpdate
                  ? isEn
                    ? "Checking..."
                    : "Đang kiểm tra..."
                  : isEn
                    ? "Check"
                    : "Kiểm tra"}
              </button>
            </div>
          }
        />
      </IosSection>

      <p className="pb-4 text-center text-[12px] text-[var(--text-muted)]">
        DriveShift v{bootstrap?.appVersion ?? "4.1.0"} ·{" "}
        {isEn
          ? "100% Pure Rust · Offline · Zero Admin Required"
          : "Thuần Rust 100% · Ngoại tuyến hoàn toàn · Không cần quyền Admin"}
      </p>
    </div>
  );
}
