import { useCallback, useEffect, useState } from "react";
import {
  CheckCircle2,
  EyeOff,
  FolderOpen,
  PackageX,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import { IosListRow, IosSection, IosSwitch } from "../components/ios/IosPrimitives";
import { cn } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api } from "../lib/tauri";
import type { PrivacyShieldAudit } from "../types";

export function PrivacyShieldPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const [audit, setAudit] = useState<PrivacyShieldAudit | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ ok: boolean; text: string } | null>(
    null
  );
  const [selectedBloat, setSelectedBloat] = useState<string[]>([]);
  const [removingBloat, setRemovingBloat] = useState(false);

  const loadAudit = useCallback(async (includeBloatware = true) => {
    setLoading(true);
    try {
      const res = await api.auditPrivacyShield(includeBloatware);
      setAudit(res);
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAudit(true);
  }, [loadAudit]);

  const mergeAuditPreservingBloatware = (fresh: PrivacyShieldAudit) => {
    setAudit((prev) => ({
      ...fresh,
      bloatwareApps:
        fresh.bloatwareApps.length > 0
          ? fresh.bloatwareApps
          : prev?.bloatwareApps ?? [],
    }));
  };

  const handleApplyTier = async (mode: "recommended" | "all") => {
    if (!audit || busy) return;
    const ids = audit.rules
      .filter((r) => (mode === "all" ? true : r.tier === "recommended"))
      .map((r) => r.id);
    if (ids.length === 0) return;

    setBusy(true);
    setNotice(null);
    try {
      const res = await api.applyPrivacyRules(ids);
      mergeAuditPreservingBloatware(res.audit);
      setNotice({ ok: true, text: isEn ? res.messageEn : res.messageVi });
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const handleToggleRule = async (ruleId: string, enable: boolean) => {
    if (busy) return;
    setBusy(true);
    setNotice(null);
    try {
      const res = enable
        ? await api.applyPrivacyRules([ruleId])
        : await api.revertPrivacyRule(ruleId);
      mergeAuditPreservingBloatware(res.audit);
      setNotice({ ok: true, text: isEn ? res.messageEn : res.messageVi });
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const handleRestoreDefaults = async () => {
    if (busy) return;
    setBusy(true);
    setNotice(null);
    try {
      const res = await api.restorePrivacyDefaults();
      mergeAuditPreservingBloatware(res.audit);
      setNotice({ ok: true, text: isEn ? res.messageEn : res.messageVi });
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const toggleBloat = (fullName: string) => {
    setSelectedBloat((prev) =>
      prev.includes(fullName)
        ? prev.filter((x) => x !== fullName)
        : [...prev, fullName]
    );
  };

  const handleRemoveBloat = async () => {
    if (selectedBloat.length === 0 || removingBloat) return;
    setRemovingBloat(true);
    setNotice(null);
    try {
      const res = await api.removeCuratedBloatware(selectedBloat);
      setSelectedBloat([]);
      setNotice({
        ok: res.failed.length === 0,
        text: isEn ? res.messageEn : res.messageVi,
      });
      await loadAudit(true);
    } catch (err) {
      setNotice({
        ok: false,
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setRemovingBloat(false);
    }
  };

  const recommendedRules = (audit?.rules ?? []).filter(
    (r) => r.tier === "recommended"
  );
  const deepRules = (audit?.rules ?? []).filter((r) => r.tier === "deep");

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="guardian"
        state={loading || busy ? "scanning" : "idle"}
        eyebrow={
          isEn
            ? "Windows 11 Privacy Shield · Zero Admin · .reg Undo"
            : "Lá chắn Riêng tư Windows 11 · Không cần Admin · Hoàn tác .reg"
        }
        title={
          isEn
            ? "Windows 11 Privacy Shield & Debloater"
            : "Tắt Quảng cáo Windows 11 & Gỡ App Rác"
        }
        subtitle={
          isEn
            ? "Disable Start Menu ads, Bing Web Search, Lock Screen tips, and safely remove pre-installed bloatware with automatic UTF-16LE .reg backup."
            : "Tắt quảng cáo Start Menu, Bing Search, gợi ý màn hình khóa và gỡ app thừa có sẵn của Windows — luôn tự động lưu bản sao lưu .reg để hoàn tác 1 chạm."
        }
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={loading || busy}
              onClick={() => void handleApplyTier("recommended")}
              className="btn-ios-primary inline-flex items-center gap-1.5 rounded-[9px] px-3.5 py-2 text-[12.5px] font-semibold disabled:opacity-45"
            >
              <Sparkles className="h-3.5 w-3.5" />
              {isEn ? "Apply Recommended (1-Click)" : "Áp dụng mức An toàn (1 chạm)"}
            </button>
            <button
              type="button"
              disabled={loading || busy}
              onClick={() => void handleApplyTier("all")}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[9px] px-3 py-2 text-[12.5px] font-semibold disabled:opacity-45"
            >
              <ShieldCheck className="h-3.5 w-3.5 text-[var(--ok)]" />
              {isEn ? "Protect All 10" : "Bảo vệ cả 10 mục"}
            </button>
            <button
              type="button"
              disabled={loading || busy}
              onClick={() => void loadAudit(true)}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[9px] px-3 py-2 text-[12.5px] font-medium disabled:opacity-45"
            >
              <RefreshCw className={cn("h-3.5 w-3.5", loading && "animate-spin")} />
              {isEn ? "Rescan" : "Quét lại"}
            </button>
          </div>
        }
      />

      {/* Score & Undo Banner */}
      <div className="surface-card flex flex-col gap-3 rounded-[14px] p-4 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-3.5">
          <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-[12px] bg-[var(--accent-soft)] font-mono text-[16px] font-bold text-[var(--accent)] tabular-nums">
            {audit ? `${audit.protectedCount}/${audit.totalCount}` : "--"}
          </div>
          <div>
            <p className="text-[14px] font-semibold text-[var(--text-primary)]">
              {isEn
                ? `Privacy Protection Score: ${audit?.scorePercent ?? 0}%`
                : `Điểm bảo vệ quyền riêng tư: ${audit?.scorePercent ?? 0}%`}
            </p>
            <p className="text-[12px] text-[var(--text-secondary)]">
              {audit?.hasUndoBackup
                ? isEn
                  ? "Original Windows Registry snapshot (.reg) is safely backed up on disk."
                  : "Đã lưu bản sao lưu Registry gốc (.reg) trên máy — bạn có thể khôi phục bất kỳ lúc nào."
                : isEn
                  ? "An automatic UTF-16LE .reg backup will be created before any first change."
                  : "Hệ thống sẽ tự động tạo file sao lưu .reg chuẩn Windows trước khi thay đổi bất kỳ khóa nào."}
            </p>
          </div>
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-2">
          {audit?.undoRegPath && (
            <button
              type="button"
              onClick={() => void api.openPathInExplorer(audit.undoRegPath!)}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12px] font-medium"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              {isEn ? "View .reg Backup" : "Xem file .reg"}
            </button>
          )}
          <button
            type="button"
            disabled={!audit?.hasUndoBackup || busy}
            onClick={() => void handleRestoreDefaults()}
            className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12px] font-semibold disabled:opacity-40"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            {isEn ? "Restore Windows Defaults" : "Khôi phục mặc định"}
          </button>
        </div>
      </div>

      {notice && (
        <div
          className={cn(
            "surface-card rounded-[12px] px-4 py-3 text-[12.5px] font-medium",
            notice.ok
              ? "bg-[var(--ok-soft)] text-[var(--ok)]"
              : "bg-[var(--warn-soft)] text-[var(--warn)]"
          )}
        >
          ● {notice.text}
        </div>
      )}

      {/* Tier 1: Recommended Safe Rules */}
      <IosSection
        title={
          isEn
            ? `Recommended Privacy Rules (${recommendedRules.filter((r) => r.protected).length}/${recommendedRules.length})`
            : `Mục khuyến nghị an toàn tuyệt đối (${recommendedRules.filter((r) => r.protected).length}/${recommendedRules.length})`
        }
        footer={
          isEn
            ? "100% HKEY_CURRENT_USER rules — never breaks Windows Update, Microsoft Store, or Sign-in."
            : "100% thiết lập cấp người dùng (HKEY_CURRENT_USER) — không ảnh hưởng Windows Update hay Microsoft Store."
        }
      >
        {recommendedRules.map((rule) => (
          <IosListRow
            key={rule.id}
            icon={
              rule.protected ? (
                <CheckCircle2 className="h-[17px] w-[17px] text-[var(--ok)]" />
              ) : (
                <EyeOff className="h-[17px] w-[17px] text-[var(--text-muted)]" />
              )
            }
            title={isEn ? rule.titleEn : rule.titleVi}
            subtitle={isEn ? rule.descEn : rule.descVi}
            trailing={
              <div className="flex items-center gap-2.5">
                <span
                  className={cn(
                    "text-[11.5px] font-semibold",
                    rule.protected
                      ? "text-[var(--ok)]"
                      : "text-[var(--text-muted)]"
                  )}
                >
                  {rule.protected
                    ? isEn
                      ? "Protected"
                      : "Đang chặn"
                    : isEn
                      ? "Default"
                      : "Mặc định"}
                </span>
                <IosSwitch
                  checked={rule.protected}
                  disabled={busy}
                  onChange={(next) => void handleToggleRule(rule.id, next)}
                  ariaLabel={isEn ? rule.titleEn : rule.titleVi}
                />
              </div>
            }
          />
        ))}
      </IosSection>

      {/* Tier 2: Deep Rules */}
      <IosSection
        title={
          isEn
            ? `Deep Telemetry & Bing Search (${deepRules.filter((r) => r.protected).length}/${deepRules.length})`
            : `Tối ưu sâu: Tắt Bing Search & Nhắm mục tiêu (${deepRules.filter((r) => r.protected).length}/${deepRules.length})`
        }
      >
        {deepRules.map((rule) => (
          <IosListRow
            key={rule.id}
            icon={
              rule.protected ? (
                <CheckCircle2 className="h-[17px] w-[17px] text-[var(--ok)]" />
              ) : (
                <EyeOff className="h-[17px] w-[17px] text-[var(--text-muted)]" />
              )
            }
            title={isEn ? rule.titleEn : rule.titleVi}
            subtitle={isEn ? rule.descEn : rule.descVi}
            trailing={
              <div className="flex items-center gap-2.5">
                <span
                  className={cn(
                    "text-[11.5px] font-semibold",
                    rule.protected
                      ? "text-[var(--ok)]"
                      : "text-[var(--text-muted)]"
                  )}
                >
                  {rule.protected
                    ? isEn
                      ? "Protected"
                      : "Đang chặn"
                    : isEn
                      ? "Default"
                      : "Mặc định"}
                </span>
                <IosSwitch
                  checked={rule.protected}
                  disabled={busy}
                  onChange={(next) => void handleToggleRule(rule.id, next)}
                  ariaLabel={isEn ? rule.titleEn : rule.titleVi}
                />
              </div>
            }
          />
        ))}
      </IosSection>

      {/* Curated Safe Windows 11 Bloatware Debloater */}
      <IosSection
        title={
          isEn
            ? `Curated Safe Windows 11 Bloatware (${audit?.bloatwareApps.length ?? 0} detected)`
            : `Ứng dụng thừa Windows 11 có thể gỡ an toàn (${audit?.bloatwareApps.length ?? 0} phát hiện)`
        }
        action={
          selectedBloat.length > 0 ? (
            <button
              type="button"
              disabled={removingBloat}
              onClick={() => void handleRemoveBloat()}
              className="inline-flex items-center gap-1.5 rounded-[8px] bg-[var(--danger)] px-3 py-1.5 text-[12px] font-semibold text-white hover:brightness-110 disabled:opacity-45"
            >
              <Trash2 className="h-3.5 w-3.5" />
              {removingBloat
                ? isEn
                  ? "Removing..."
                  : "Đang gỡ..."
                : isEn
                  ? `Remove Selected (${selectedBloat.length})`
                  : `Gỡ đã chọn (${selectedBloat.length})`}
            </button>
          ) : undefined
        }
        footer={
          isEn
            ? "Hard-block list protects Microsoft Store, Xbox, Photos, Calculator, Terminal, and Windows Security from accidental removal."
            : "Danh sách bảo vệ cứng luôn giữ nguyên Microsoft Store, Xbox, Ảnh, Máy tính, Terminal và Windows Security — không bao giờ làm hỏng hệ thống."
        }
      >
        {!audit || audit.bloatwareApps.length === 0 ? (
          <div className="flex items-center gap-2.5 px-4 py-5 text-[12.5px] text-[var(--text-secondary)]">
            <ShieldCheck className="h-4 w-4 text-[var(--ok)]" />
            <span>
              {loading
                ? isEn
                  ? "Scanning installed Windows inbox apps..."
                  : "Đang quét danh sách ứng dụng có sẵn trên Windows..."
                : isEn
                  ? "Clean! None of the curated bloatware apps are installed."
                  : "Máy rất sạch! Không phát hiện ứng dụng quảng cáo/thừa nào trong danh sách."}
            </span>
          </div>
        ) : (
          audit.bloatwareApps.map((app) => {
            const checked = selectedBloat.includes(app.packageName);
            return (
              <IosListRow
                key={app.packageFullName}
                icon={
                  <PackageX className="h-[17px] w-[17px] text-[var(--text-secondary)]" />
                }
                title={app.displayName}
                subtitle={isEn ? app.descEn : app.descVi}
                onClick={() => toggleBloat(app.packageName)}
                trailing={
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => toggleBloat(app.packageName)}
                    onClick={(e) => e.stopPropagation()}
                    className="h-4 w-4 cursor-pointer accent-[var(--accent)]"
                    aria-label={app.displayName}
                  />
                }
              />
            );
          })
        )}
      </IosSection>
    </div>
  );
}
