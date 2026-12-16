import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Bell,
  CheckCircle2,
  Database,
  FolderOpen,
  Globe,
  MousePointerClick,
  RefreshCw,
  Save,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react";
import { cn, formatBytes, formatDateTimeVi } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { pickSingleFolder } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { AutopilotRule, Language, VerifyLevel } from "../types";

function RuleCard({
  rule,
  isEn,
  onSave,
}: {
  rule: AutopilotRule;
  isEn: boolean;
  onSave: (
    ruleId: string,
    enabled: boolean,
    thresholdBytes: number,
    minAgeDays: number,
    targetRoot: string
  ) => Promise<void>;
}) {
  const isGbRule =
    rule.kind === "LOW_DRIVE_SPACE" || rule.kind === "HEAVY_CACHE_THRESHOLD";
  const unitDivisor = isGbRule ? 1024 ** 3 : 1024 ** 2;

  const [enabled, setEnabled] = useState(rule.enabled);
  const [thresholdNum, setThresholdNum] = useState(
    Math.round(rule.thresholdBytes / unitDivisor)
  );
  const [ageDays, setAgeDays] = useState(rule.minAgeDays);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setEnabled(rule.enabled);
    setThresholdNum(Math.round(rule.thresholdBytes / unitDivisor));
    setAgeDays(rule.minAgeDays);
  }, [rule, unitDivisor]);

  const handleToggle = async (next: boolean) => {
    setEnabled(next);
    setSaving(true);
    await onSave(
      rule.id,
      next,
      Math.max(0, thresholdNum) * unitDivisor,
      Math.max(0, ageDays),
      rule.targetRoot
    );
    setSaving(false);
  };

  const handleSaveParams = async () => {
    setSaving(true);
    await onSave(
      rule.id,
      enabled,
      Math.max(0, thresholdNum) * unitDivisor,
      Math.max(0, ageDays),
      rule.targetRoot
    );
    setSaving(false);
  };

  return (
    <div className="surface-card rounded-xl p-4 space-y-3">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span
              className={cn(
                "h-2 w-2 rounded-full",
                enabled ? "bg-[var(--ok)]" : "bg-[var(--text-muted)]"
              )}
            />
            <h4 className="text-[13.5px] font-semibold text-[var(--text-primary)]">
              {isEn ? rule.nameEn : rule.nameVi}
            </h4>
          </div>
          <p className="mt-1 text-[12px] text-[var(--text-secondary)]">
            {isEn ? rule.descriptionEn : rule.descriptionVi}
          </p>
        </div>

        <button
          type="button"
          disabled={saving}
          onClick={() => void handleToggle(!enabled)}
          className={cn(
            "shrink-0 rounded-md border px-2.5 py-1 font-mono text-[11px] font-bold transition",
            enabled
              ? "border-[var(--ok)]/40 bg-[var(--ok-soft)] text-[var(--ok)]"
              : "border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-muted)]"
          )}
        >
          {enabled ? "ON" : "OFF"}
        </button>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
        <div className="flex flex-wrap items-center gap-3 font-mono text-[11.5px]">
          {rule.kind !== "STALE_SAFETY_BACKUP" && (
            <label className="flex items-center gap-1.5 text-[var(--text-secondary)]">
              <span>{isEn ? "Threshold" : "Ngưỡng"}:</span>
              <input
                type="number"
                min={1}
                max={isGbRule ? 500 : 10000}
                value={thresholdNum}
                onChange={(e) => setThresholdNum(Number(e.target.value))}
                className="w-20 rounded border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2 py-1 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <span className="text-[var(--text-muted)]">
                {isGbRule ? "GB" : "MB"}
              </span>
            </label>
          )}

          {(rule.kind === "COLD_DOWNLOADS" ||
            rule.kind === "STALE_SAFETY_BACKUP") && (
            <label className="flex items-center gap-1.5 text-[var(--text-secondary)]">
              <span>{isEn ? "Min age" : "Tối thiểu"}:</span>
              <input
                type="number"
                min={1}
                max={365}
                value={ageDays}
                onChange={(e) => setAgeDays(Number(e.target.value))}
                className="w-16 rounded border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2 py-1 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <span className="text-[var(--text-muted)]">
                {isEn ? "days" : "ngày"}
              </span>
            </label>
          )}

          {rule.lastTriggeredAt && (
            <span className="text-[10.5px] text-[var(--text-muted)]">
              {isEn ? "Last triggered" : "Kích hoạt gần nhất"}:{" "}
              {formatDateTimeVi(rule.lastTriggeredAt)}
            </span>
          )}
        </div>

        <button
          type="button"
          disabled={saving}
          onClick={() => void handleSaveParams()}
          className="inline-flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
        >
          <Save className="h-3 w-3" />
          <span>{isEn ? "Apply" : "Lưu"}</span>
        </button>
      </div>
    </div>
  );
}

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

  // Settings form synced with bootstrap
  const [defaultTargetRoot, setDefaultTargetRoot] = useState(
    bootstrap?.settings.defaultTargetRoot ?? ""
  );
  const [defaultVerifyLevel, setDefaultVerifyLevel] = useState<VerifyLevel>(
    bootstrap?.settings.defaultVerifyLevel ?? "BLAKE3"
  );
  const [defaultKeepSafetyBackup, setDefaultKeepSafetyBackup] = useState(
    bootstrap?.settings.defaultKeepSafetyBackup ?? false
  );
  const [theme, setTheme] = useState<"system" | "light" | "dark">(
    bootstrap?.settings.theme ?? "dark"
  );
  const [language, setLanguage] = useState<Language>(
    bootstrap?.settings.language ?? "vi"
  );
  const [minimizeToTray, setMinimizeToTray] = useState(
    bootstrap?.settings.minimizeToTray ?? false
  );
  const [ctxBusy, setCtxBusy] = useState(false);
  const [startupBusy, setStartupBusy] = useState(false);

  useEffect(() => {
    void loadAutopilotRules();
    void loadWindowsStartupDetails();
  }, [loadAutopilotRules, loadWindowsStartupDetails]);

  useEffect(() => {
    if (!bootstrap) return;
    setDefaultTargetRoot(bootstrap.settings.defaultTargetRoot);
    setDefaultVerifyLevel(bootstrap.settings.defaultVerifyLevel);
    setDefaultKeepSafetyBackup(bootstrap.settings.defaultKeepSafetyBackup);
    setTheme(bootstrap.settings.theme);
    setLanguage(bootstrap.settings.language);
    setMinimizeToTray(bootstrap.settings.minimizeToTray);
  }, [bootstrap]);

  const handleSaveSettings = async () => {
    await saveSettings({
      defaultTargetRoot,
      defaultVerifyLevel,
      defaultKeepSafetyBackup,
      theme,
      language,
      minimizeToTray,
    });
  };

  const handleBrowseVault = async () => {
    const picked = await pickSingleFolder(
      isEn ? "Select Default Vault Folder" : "Chọn thư mục Vault mặc định"
    );
    if (picked) setDefaultTargetRoot(picked);
  };

  const handleToggleContextMenu = async () => {
    setCtxBusy(true);
    await toggleExplorerContextMenu(!contextMenuEnabled);
    setCtxBusy(false);
  };

  const handleToggleStartup = async () => {
    setStartupBusy(true);
    await toggleWindowsStartup(!(startupDetails?.enabled ?? false));
    setStartupBusy(false);
  };

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <div className="flex items-center gap-2 font-mono text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--accent)]">
            <ShieldCheck className="h-3.5 w-3.5" />
            <span>
              {isEn
                ? "24/7 LOCAL BACKGROUND GUARDIAN · ZERO CLOUD"
                : "GUARDIAN CANH Ổ ĐĨA 24/7 · 100% OFFLINE"}
            </span>
          </div>
          <h2 className="mt-1 text-[22px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn
              ? "Autopilot Rules & System Settings"
              : "Luật Autopilot & Cài đặt Hệ thống"}
          </h2>
          <p className="mt-0.5 text-[13px] text-[var(--text-secondary)]">
            {isEn
              ? "Proactive deterministic thresholds stored in SQLite WAL. Runs silently in Windows System Tray with zero LLM tokens."
              : "Các ngưỡng tự động lưu trong SQLite WAL. Chạy ngầm ở khay hệ thống Windows, cảnh báo tức thì trước khi ổ C: đầy đỏ."}
          </p>
        </div>

        <button
          type="button"
          onClick={() => void evaluateGuardianNow(false)}
          disabled={guardianEvaluating}
          className="btn-vermilion inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-[12.5px]"
        >
          <RefreshCw
            className={cn("h-3.5 w-3.5", guardianEvaluating && "animate-spin")}
          />
          <span>
            {guardianEvaluating
              ? isEn
                ? "Evaluating..."
                : "Đang kiểm tra..."
              : isEn
                ? "Evaluate Rules Now"
                : "Kiểm tra luật ngay"}
          </span>
        </button>
      </div>

      {/* Live Guardian Evaluation Alerts */}
      {guardianReport && (
        <section className="surface-card rounded-xl p-4 space-y-3">
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-2 text-[12.5px] font-semibold text-[var(--text-primary)]">
              <Bell className="h-4 w-4 text-[var(--accent)]" />
              {isEn
                ? `Live Guardian Report (${guardianReport.alerts.length} alert(s))`
                : `Báo cáo Guardian (${guardianReport.alerts.length} cảnh báo)`}
            </span>
            <span className="font-mono text-[11px] text-[var(--text-muted)]">
              {formatDateTimeVi(guardianReport.evaluatedAt)}
            </span>
          </div>

          {guardianReport.alerts.length === 0 ? (
            <div className="flex items-center gap-2.5 rounded-lg border border-[var(--ok)]/30 bg-[var(--ok-soft)] px-3.5 py-2.5 text-[12.5px] text-[var(--ok)]">
              <CheckCircle2 className="h-4 w-4 shrink-0" />
              <span>
                {isEn
                  ? "All enabled rules passed — no storage bottlenecks detected."
                  : "Tất cả luật đang bật đều an toàn — chưa phát hiện điểm nghẽn dung lượng."}
              </span>
            </div>
          ) : (
            <div className="space-y-2">
              {guardianReport.alerts.map((al) => (
                <div
                  key={al.ruleId}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3.5 py-2.5"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <AlertTriangle
                        className={cn(
                          "h-3.5 w-3.5 shrink-0",
                          al.severity === "CRITICAL"
                            ? "text-[var(--danger)]"
                            : al.severity === "WARNING"
                              ? "text-[var(--warn)]"
                              : "text-[var(--accent)]"
                        )}
                      />
                      <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                        {isEn ? al.titleEn : al.titleVi}
                      </span>
                      <span className="font-mono text-[11px] font-bold text-[var(--ok)]">
                        {formatBytes(al.reclaimableBytes)}
                      </span>
                    </div>
                    <p className="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                      {isEn ? al.detailEn : al.detailVi}
                    </p>
                  </div>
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
                    className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-[var(--accent)]/50 bg-[var(--accent-soft)] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--accent)] hover:bg-[var(--accent)] hover:text-white transition"
                  >
                    <Sparkles className="h-3 w-3" />
                    <span>
                      {al.kind === "COLD_DOWNLOADS" &&
                      al.suggestedPaths.length > 0
                        ? isEn
                          ? "Stage in Move Queue"
                          : "Đẩy vào hàng đợi chuyển"
                        : al.kind === "STALE_SAFETY_BACKUP"
                          ? isEn
                            ? "Open Vault"
                            : "Mở Kho Vault"
                          : isEn
                            ? "Solve Now"
                            : "Giải phóng ngay"}
                    </span>
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {/* 4 Built-in SQLite Offline Rules */}
      <section className="space-y-3">
        <h3 className="text-[12px] font-bold uppercase tracking-wider text-[var(--text-muted)]">
          {isEn ? "Deterministic Local Rules" : "4 Luật Giám Sát Nội Bộ"}
        </h3>
        <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
          {rules.map((rule) => (
            <RuleCard
              key={rule.id}
              rule={rule}
              isEn={isEn}
              onSave={updateAutopilotRule}
            />
          ))}
        </div>
      </section>

      {/* Windows Native Integration & Engine Preferences */}
      <section className="surface-card rounded-xl p-5 space-y-5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <SlidersHorizontal className="h-4 w-4 text-[var(--accent)]" />
            <h3 className="text-[14px] font-bold text-[var(--text-primary)]">
              {isEn
                ? "Windows Integration & Engine Preferences"
                : "Tích hợp Windows & Cài đặt Động cơ"}
            </h3>
          </div>
          <button
            type="button"
            onClick={() => void handleSaveSettings()}
            className="btn-vermilion inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-[12px]"
          >
            <Save className="h-3.5 w-3.5" />
            <span>{isEn ? "Save Settings" : "Lưu cài đặt"}</span>
          </button>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          {/* Tray Guardian on Close */}
          <label className="surface-elevated flex cursor-pointer items-start justify-between gap-3 rounded-lg p-3.5">
            <div>
              <p className="text-[13px] font-semibold text-[var(--text-primary)]">
                {isEn
                  ? "Minimize to System Tray on Close"
                  : "Thu nhỏ xuống khay hệ thống khi bấm X"}
              </p>
              <p className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                {isEn
                  ? "Keep Guardian monitoring C: free space silently in Windows Tray (quit anytime from tray menu)."
                  : "Giữ Guardian canh ổ C: chạy ngầm siêu nhẹ ở khay hệ thống (bấm phải icon để thoát hẳn)."}
              </p>
            </div>
            <input
              type="checkbox"
              checked={minimizeToTray}
              onChange={(e) => setMinimizeToTray(e.target.checked)}
              className="mt-1 h-4 w-4 shrink-0 accent-[var(--accent)]"
            />
          </label>

          {/* Explorer Context Menu (HKCU asInvoker) */}
          <div className="surface-elevated flex items-start justify-between gap-3 rounded-lg p-3.5">
            <div>
              <div className="flex items-center gap-1.5 text-[13px] font-semibold text-[var(--text-primary)]">
                <MousePointerClick className="h-3.5 w-3.5 text-[var(--accent)]" />
                <span>
                  {isEn
                    ? "Explorer Right-Click Menu (HKCU)"
                    : "Menu chuột phải File Explorer (HKCU)"}
                </span>
              </div>
              <p className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                {isEn
                  ? 'Adds "Move with DriveShift" to folder right-click menu — zero Admin UAC.'
                  : 'Thêm "Di chuyển với DriveShift" vào menu chuột phải thư mục — không cần Admin.'}
              </p>
              {contextMenuDetails?.isEphemeralExe && (
                <p className="mt-1 font-mono text-[10.5px] text-[var(--warn)]">
                  {isEn
                    ? "Running from dev/temp path — install .msi before enabling permanently."
                    : "Đang chạy từ bản debug/temp — nên bật sau khi cài bản .msi cố định."}
                </p>
              )}
            </div>
            <button
              type="button"
              disabled={ctxBusy}
              onClick={() => void handleToggleContextMenu()}
              className={cn(
                "shrink-0 rounded-md border px-2.5 py-1 font-mono text-[11px] font-bold transition",
                contextMenuEnabled
                  ? "border-[var(--ok)]/40 bg-[var(--ok-soft)] text-[var(--ok)]"
                  : "border-[var(--border-strong)] bg-[var(--bg-card)] text-[var(--text-secondary)]"
              )}
            >
              {contextMenuEnabled ? "ENABLED" : "OFF"}
            </button>
          </div>

          {/* Windows Startup Minimized (HKCU Run) */}
          <div className="surface-elevated flex items-start justify-between gap-3 rounded-lg p-3.5 md:col-span-2">
            <div>
              <p className="text-[13px] font-semibold text-[var(--text-primary)]">
                {isEn
                  ? "Start Minimized with Windows (HKCU Run)"
                  : "Khởi động thu gọn cùng Windows (HKCU Run)"}
              </p>
              <p className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                {isEn
                  ? "Auto-starts Guardian silently in System Tray with 6-hour anti-spam toast cooldown. Zero Admin UAC required."
                  : "Tự chạy ngầm Guardian ở khay hệ thống kèm chống spam thông báo 6 giờ/luật. Chạy hoàn toàn quyền User (asInvoker)."}
              </p>
              {startupDetails?.isEphemeralExe && (
                <p className="mt-1 font-mono text-[10.5px] text-[var(--warn)]">
                  {isEn
                    ? "Running from Temp/Downloads — install permanently before enabling Windows startup."
                    : "Đang chạy từ thư mục Temp/Downloads — hãy cài cố định trước khi bật tự khởi động."}
                </p>
              )}
            </div>
            <button
              type="button"
              disabled={startupBusy}
              onClick={() => void handleToggleStartup()}
              className={cn(
                "shrink-0 rounded-md border px-2.5 py-1 font-mono text-[11px] font-bold transition",
                startupDetails?.enabled
                  ? "border-[var(--ok)]/40 bg-[var(--ok-soft)] text-[var(--ok)]"
                  : "border-[var(--border-strong)] bg-[var(--bg-card)] text-[var(--text-secondary)]"
              )}
            >
              {startupDetails?.enabled ? "ENABLED" : "OFF"}
            </button>
          </div>
        </div>

        {/* Default Target Vault + Verify + Theme + Language */}
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div className="space-y-1.5">
            <label className="text-[11.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              {isEn ? "Default Vault Root" : "Thư mục Vault mặc định"}
            </label>
            <div className="flex gap-2">
              <input
                value={defaultTargetRoot}
                onChange={(e) => setDefaultTargetRoot(e.target.value)}
                className="w-full rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 font-mono text-[12px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                onClick={() => void handleBrowseVault()}
                className="shrink-0 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] transition"
              >
                <FolderOpen className="h-4 w-4" />
              </button>
            </div>
          </div>

          <div className="space-y-1.5">
            <label className="text-[11.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              {isEn ? "Integrity Verification" : "Mức xác minh toàn vẹn"}
            </label>
            <div className="grid grid-cols-2 gap-2">
              {(["BLAKE3", "FAST"] as VerifyLevel[]).map((lvl) => (
                <button
                  key={lvl}
                  type="button"
                  onClick={() => setDefaultVerifyLevel(lvl)}
                  className={cn(
                    "rounded-lg border px-3 py-2 text-left text-[12px] font-semibold transition",
                    defaultVerifyLevel === lvl
                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                  )}
                >
                  {lvl === "BLAKE3"
                    ? "BLAKE3 Full Hash"
                    : isEn
                      ? "Fast Metadata"
                      : "Nhanh (Size + Mtime)"}
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-1.5">
            <label className="text-[11.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              {isEn ? "Interface Theme" : "Giao diện"}
            </label>
            <div className="grid grid-cols-3 gap-2">
              {(["dark", "light", "system"] as const).map((th) => (
                <button
                  key={th}
                  type="button"
                  onClick={() => setTheme(th)}
                  className={cn(
                    "rounded-lg border px-2.5 py-2 text-[12px] font-semibold capitalize transition",
                    theme === th
                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                  )}
                >
                  {th}
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-1.5">
            <label className="inline-flex items-center gap-1.5 text-[11.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              <Globe className="h-3.5 w-3.5" />
              <span>{isEn ? "Language" : "Ngôn ngữ"}</span>
            </label>
            <div className="grid grid-cols-2 gap-2">
              {(
                [
                  { id: "vi", label: "Tiếng Việt" },
                  { id: "en", label: "English" },
                ] as const
              ).map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setLanguage(item.id)}
                  className={cn(
                    "rounded-lg border px-3 py-2 text-[12px] font-semibold transition",
                    language === item.id
                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                  )}
                >
                  {item.label}
                </button>
              ))}
            </div>
          </div>
        </div>

        <label className="flex cursor-pointer items-center gap-2.5 text-[12.5px] text-[var(--text-secondary)]">
          <input
            type="checkbox"
            checked={defaultKeepSafetyBackup}
            onChange={(e) => setDefaultKeepSafetyBackup(e.target.checked)}
            className="h-4 w-4 accent-[var(--accent)]"
          />
          <span>
            {isEn
              ? "Keep temporary 24h ._driveshift_bak safety net on source drive by default"
              : "Mặc định giữ bản sao lưu dự phòng 24h (._driveshift_bak) trên ổ nguồn"}
          </span>
        </label>

        {bootstrap?.dbPath && (
          <div className="hairline-t flex items-center gap-2 pt-3 font-mono text-[11px] text-[var(--text-muted)]">
            <Database className="h-3.5 w-3.5 shrink-0" />
            <span className="truncate">SQLite WAL: {bootstrap.dbPath}</span>
          </div>
        )}
      </section>
    </div>
  );
}
