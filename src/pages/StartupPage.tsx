import { useEffect, useMemo } from "react";
import {
  Power,
  RotateCcw,
  ShieldCheck,
  ShieldEllipsis,
  Zap,
} from "lucide-react";
import {
  IosAppIcon,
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
  { vi: string; en: string; cls: string }
> = {
  HIGH: {
    vi: "Tác động cao",
    en: "High impact",
    cls: "bg-[var(--danger-soft)] text-[var(--danger)]",
  },
  MEDIUM: {
    vi: "Trung bình",
    en: "Medium",
    cls: "bg-[var(--warn-soft)] text-[var(--warn)]",
  },
  LOW: {
    vi: "Nhẹ",
    en: "Low",
    cls: "bg-[var(--fill-tertiary)] text-[var(--text-secondary)]",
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
    <div className="space-y-6">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="text-[26px] font-bold tracking-tight text-[var(--text-primary)]">
            {isEn ? "Windows Startup" : "Quản lý Khởi động Windows"}
          </h1>
          <p className="mt-0.5 text-[14px] text-[var(--text-secondary)]">
            {isEn
              ? "Toggle startup apps cleanly using Windows' official StartupApproved standard — 100% synced with Task Manager."
              : "Bật/tắt ứng dụng mở cùng Windows theo đúng chuẩn Task Manager (StartupApproved) — không xóa khóa Registry gốc."}
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-3 pt-1.5">
          {(inventory?.auditHistoryCount ?? 0) > 0 && (
            <button
              type="button"
              disabled={loading}
              onClick={() => void restoreAllStartupDefaults()}
              className="inline-flex items-center gap-1.5 text-[13.5px] font-medium text-[var(--accent)] hover:opacity-75 disabled:opacity-40 transition"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              <span>{isEn ? "Restore Defaults" : "Khôi phục ban đầu"}</span>
            </button>
          )}
          <button
            type="button"
            disabled={loading}
            onClick={() => void loadStartupEntries()}
            className="text-[13.5px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-40 transition"
          >
            {loading
              ? isEn
                ? "Loading..."
                : "Đang tải..."
              : isEn
                ? "Refresh"
                : "Làm mới"}
          </button>
        </div>
      </div>

      {/* Summary Hero Bar */}
      <section className="surface-hero-glass rounded-2xl p-5 flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-3.5">
          <IosAppIcon color="orange">
            <Zap className="h-4 w-4" />
          </IosAppIcon>
          <div>
            <p className="text-[15.5px] font-bold text-[var(--text-primary)] tabular-nums">
              {inventory?.enabledCount ?? 0}{" "}
              {isEn ? "apps launching at sign-in" : "ứng dụng đang chạy cùng Windows"}
            </p>
            <p className="text-[12.5px] text-[var(--text-secondary)] tabular-nums">
              {inventory?.disabledCount ?? 0}{" "}
              {isEn
                ? "paused · every change is recorded for 1-click undo"
                : "đang tạm tắt · mọi thay đổi đều ghi nhật ký để hoàn tác 1 chạm"}
            </p>
          </div>
        </div>
      </section>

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
          <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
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
                  <IosAppIcon color={entry.enabled ? "orange" : "gray"}>
                    <Power className="h-4 w-4" />
                  </IosAppIcon>
                }
                title={
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="truncate font-semibold">{entry.name}</span>
                    <span
                      className={cn(
                        "shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-semibold",
                        impact.cls
                      )}
                    >
                      {isEn ? impact.en : impact.vi}
                    </span>
                    {entry.recommendedKeep && (
                      <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)]">
                        <ShieldCheck className="h-3 w-3" />
                        <span>{isEn ? "Keep" : "Khuyên giữ"}</span>
                      </span>
                    )}
                  </div>
                }
                subtitle={
                  <span className="block truncate">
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
                <IosAppIcon color="gray">
                  <ShieldEllipsis className="h-4 w-4" />
                </IosAppIcon>
              }
              title={
                <div className="flex flex-wrap items-center gap-2">
                  <span className="truncate font-medium">{entry.name}</span>
                  {entry.recommendedKeep && (
                    <span className="shrink-0 rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)]">
                      {isEn ? "System Core" : "Khuyên giữ"}
                    </span>
                  )}
                </div>
              }
              subtitle={
                <span className="block truncate">
                  {entry.publisherHint || entry.command}
                </span>
              }
              trailing={
                <span className="rounded-full bg-[var(--fill-tertiary)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--text-secondary)]">
                  {entry.enabled
                    ? isEn
                      ? "On · Read-only"
                      : "Đang bật · Chỉ xem"
                    : isEn
                      ? "Off · Read-only"
                      : "Đang tắt · Chỉ xem"}
                </span>
              }
            />
          ))}
        </IosSection>
      )}
    </div>
  );
}
