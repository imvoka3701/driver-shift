import { useEffect, useMemo } from "react";
import {
  Power,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  ShieldEllipsis,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import {
  IosListRow,
  IosSection,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { useAppStore } from "../stores/useAppStore";
import type { StartupImpact } from "../types";

const IMPACT_META: Record<
  StartupImpact,
  { vi: string; en: string; color: string }
> = {
  HIGH: {
    vi: "Tác động cao",
    en: "High impact",
    color: "text-[var(--danger)]",
  },
  MEDIUM: {
    vi: "Trung bình",
    en: "Medium",
    color: "text-[var(--warn)]",
  },
  LOW: {
    vi: "Nhẹ",
    en: "Low",
    color: "text-[var(--text-muted)]",
  },
};

export function StartupPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const inventory = useAppStore((s) => s.startupInventory);
  const loading = useAppStore((s) => s.startupLoading);
  const busyId = useAppStore((s) => s.startupBusyId);
  const loadStartupEntries = useAppStore((s) => s.loadStartupEntries);
  const toggleStartupEntry = useAppStore((s) => s.toggleStartupEntry);
  const restoreAllStartupDefaults = useAppStore(
    (s) => s.restoreAllStartupDefaults
  );

  useEffect(() => {
    if (!inventory && !loading) {
      void loadStartupEntries();
    }
  }, [inventory, loading, loadStartupEntries]);

  const { userEntries, systemEntries } = useMemo(() => {
    const all = inventory?.entries ?? [];
    return {
      userEntries: all.filter((e) => e.editableAsInvoker),
      systemEntries: all.filter((e) => !e.editableAsInvoker),
    };
  }, [inventory]);

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="startup"
        state={loading || busyId ? "scanning" : "idle"}
        eyebrow={
          isEn
            ? "Windows StartupApproved · 1-Click Undo"
            : "Chuẩn Task Manager (StartupApproved) · Hoàn tác 1 chạm"
        }
        title={isEn ? "Windows Startup Manager" : "Quản lý Khởi động Windows"}
        subtitle={
          isEn
            ? `${inventory?.enabledCount ?? 0} apps launching at sign-in · ${inventory?.disabledCount ?? 0} paused safely without deleting original Registry keys.`
            : `${inventory?.enabledCount ?? 0} ứng dụng đang chạy cùng Windows · ${inventory?.disabledCount ?? 0} đang tạm tắt an toàn, không xóa khóa Registry gốc.`
        }
        actions={
          <>
            {(inventory?.auditHistoryCount ?? 0) > 0 && (
              <button
                type="button"
                disabled={loading}
                onClick={() => void restoreAllStartupDefaults()}
                className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12.5px] font-medium"
              >
                <RotateCcw className="h-3.5 w-3.5" />
                <span>{isEn ? "Restore Defaults" : "Khôi phục ban đầu"}</span>
              </button>
            )}
            <button
              type="button"
              disabled={loading}
              onClick={() => void loadStartupEntries()}
              className="btn-ios-secondary inline-flex items-center gap-1.5 rounded-[8px] px-3 py-1.5 text-[12.5px] font-medium"
            >
              <RefreshCw className={cn("h-3.5 w-3.5", loading && "animate-spin")} />
              <span>{isEn ? "Refresh" : "Làm mới"}</span>
            </button>
          </>
        }
      />

      {/* Group 1: User HKCU Editable Entries */}
      <IosSection
        title={
          isEn
            ? `Your Apps (${userEntries.length} · Instant Toggle)`
            : `Ứng dụng của bạn (${userEntries.length} · Gạt bật/tắt tức thì)`
        }
        footer={
          isEn
            ? "Switches update Windows StartupApproved immediately without needing Administrator privileges."
            : "Công tắc lưu ngay lập tức theo chuẩn StartupApproved của Windows, không cần quyền Admin."
        }
      >
        {userEntries.length === 0 ? (
          <div className="px-5 py-8 text-center text-[13.5px] text-[var(--text-secondary)]">
            {loading
              ? isEn
                ? "Reading Windows startup entries..."
                : "Đang đọc danh sách ứng dụng khởi động..."
              : isEn
                ? "No user startup entries found."
                : "Không có ứng dụng người dùng nào trong mục khởi động."}
          </div>
        ) : (
          userEntries.map((entry) => {
            const impact = IMPACT_META[entry.impact] ?? IMPACT_META.LOW;
            const isBusy = busyId === entry.id;
            return (
              <IosListRow
                key={entry.id}
                icon={
                  <Power
                    className={cn(
                      "h-[17px] w-[17px]",
                      entry.enabled
                        ? "text-[var(--accent)]"
                        : "text-[var(--text-muted)]"
                    )}
                  />
                }
                title={
                  <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                    <span className="truncate font-semibold text-[var(--text-primary)]">
                      {entry.name}
                    </span>
                    <span className={cn("shrink-0 text-[11.5px] font-medium", impact.color)}>
                      ● {isEn ? impact.en : impact.vi}
                    </span>
                    {entry.recommendedKeep && (
                      <span className="inline-flex shrink-0 items-center gap-1 text-[11.5px] font-medium text-[var(--ok)]">
                        <ShieldCheck className="h-3 w-3" />
                        {isEn ? "Keep" : "Khuyên giữ"}
                      </span>
                    )}
                  </div>
                }
                subtitle={
                  <span className="block truncate font-mono text-[11.5px] text-[var(--text-muted)]">
                    {entry.publisherHint
                      ? `${entry.publisherHint} · ${entry.command}`
                      : entry.command}
                  </span>
                }
                trailing={
                  <IosSwitch
                    checked={entry.enabled}
                    disabled={isBusy}
                    onChange={(next) => void toggleStartupEntry(entry.id, next)}
                    ariaLabel={entry.name}
                  />
                }
              />
            );
          })
        )}
      </IosSection>

      {/* Group 2: Machine-Wide HKLM Read-Only Transparent Section */}
      {systemEntries.length > 0 && (
        <IosSection
          title={
            isEn
              ? `System-Wide Components (${systemEntries.length} · Read-Only)`
              : `Thành phần toàn máy (${systemEntries.length} · Chỉ xem)`
          }
          footer={
            isEn
              ? "Machine-wide HKLM entries (audio drivers, Windows Security) require Administrator elevation and are displayed transparently in read-only mode."
              : "Các thành phần cấp toàn máy HKLM (driver âm thanh, Windows Security...) cần quyền Quản trị nên hiển thị ở chế độ Chỉ xem an toàn."
          }
        >
          {systemEntries.map((entry) => (
            <IosListRow
              key={entry.id}
              icon={
                <ShieldEllipsis className="h-[17px] w-[17px] text-[var(--text-muted)]" />
              }
              title={
                <div className="flex flex-wrap items-center gap-2">
                  <span className="truncate font-medium">{entry.name}</span>
                  {entry.recommendedKeep && (
                    <span className="shrink-0 text-[11.5px] font-medium text-[var(--ok)]">
                      ● {isEn ? "System Core" : "Khuyên giữ"}
                    </span>
                  )}
                </div>
              }
              subtitle={
                <span className="block truncate font-mono text-[11.5px] text-[var(--text-muted)]">
                  {entry.publisherHint || entry.command}
                </span>
              }
              trailing={
                <span className="shrink-0 text-[12px] font-medium text-[var(--text-muted)]">
                  {entry.enabled
                    ? isEn
                      ? "● On (Read-only)"
                      : "● Đang bật (Chỉ xem)"
                    : isEn
                      ? "● Off (Read-only)"
                      : "● Đang tắt (Chỉ xem)"}
                </span>
              }
            />
          ))}
        </IosSection>
      )}
    </div>
  );
}
