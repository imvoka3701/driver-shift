import { useEffect } from "react";
import {
  AlertTriangle,
  Bell,
  FolderOpen,
  Globe,
  Moon,
  MousePointerClick,
  Power,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import {
  IosAppIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { Language } from "../types";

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
    <div className="space-y-6">
      {/* Large Apple iOS Settings Title */}
      <div className="flex items-end justify-between gap-4">
        <div>
          <h1 className="text-[28px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn ? "Settings" : "Cài đặt"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Changes save automatically. Everything runs offline on your PC."
              : "Mọi thay đổi tự động lưu ngay lập tức. Hoạt động 100% ngoại tuyến."}
          </p>
        </div>

        <button
          type="button"
          disabled={guardianEvaluating}
          onClick={() => void evaluateGuardianNow(false)}
          className="text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 disabled:opacity-40 transition"
        >
          {guardianEvaluating
            ? isEn
              ? "Checking..."
              : "Đang kiểm tra..."
            : isEn
              ? "Check Now"
              : "Kiểm tra ngay"}
        </button>
      </div>

      {/* Live Alerts (Only displayed when something actually needs attention!) */}
      {guardianReport && guardianReport.alerts.length > 0 && (
        <IosSection title={isEn ? "Needs Attention" : "Cần chú ý"}>
          {guardianReport.alerts.map((al) => (
            <IosListRow
              key={al.ruleId}
              icon={
                <IosAppIcon
                  color={al.severity === "CRITICAL" ? "red" : "orange"}
                >
                  <AlertTriangle className="h-4 w-4" />
                </IosAppIcon>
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
              <IosAppIcon color={rule.enabled ? "orange" : "gray"}>
                <Bell className="h-4 w-4" />
              </IosAppIcon>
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
          icon={
            <IosAppIcon color="orange">
              <Power className="h-4 w-4" />
            </IosAppIcon>
          }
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
          icon={
            <IosAppIcon color="indigo">
              <Sparkles className="h-4 w-4" />
            </IosAppIcon>
          }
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
          icon={
            <IosAppIcon color="blue">
              <MousePointerClick className="h-4 w-4" />
            </IosAppIcon>
          }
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
          icon={
            <IosAppIcon color="orange">
              <FolderOpen className="h-4 w-4" />
            </IosAppIcon>
          }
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
          icon={
            <IosAppIcon color="teal">
              <ShieldCheck className="h-4 w-4" />
            </IosAppIcon>
          }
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
          icon={
            <IosAppIcon color="gray">
              <Moon className="h-4 w-4" />
            </IosAppIcon>
          }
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
          icon={
            <IosAppIcon color="gray">
              <Globe className="h-4 w-4" />
            </IosAppIcon>
          }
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
      </IosSection>

      <p className="pb-4 text-center text-[12px] text-[var(--text-muted)]">
        DriveShift v{bootstrap?.appVersion ?? "4.0.0"} ·{" "}
        {isEn
          ? "100% Pure Rust · Offline · Zero Admin Required"
          : "Thuần Rust 100% · Ngoại tuyến hoàn toàn · Không cần quyền Admin"}
      </p>
    </div>
  );
}
