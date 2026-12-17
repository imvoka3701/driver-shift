import type { ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { cn, formatBytes } from "../../lib/format";

/** Authentic Apple iOS Spring Pill Toggle Switch */
export function IosSwitch({
  checked,
  onChange,
  disabled,
  ariaLabel,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  ariaLabel?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        if (!disabled) onChange(!checked);
      }}
      className={cn(
        "relative inline-flex h-[28px] w-[48px] shrink-0 cursor-pointer items-center rounded-full p-[2px] transition-colors duration-200 focus:outline-none disabled:cursor-not-allowed disabled:opacity-45",
        checked ? "bg-[var(--accent)]" : "bg-[var(--fill-secondary)]"
      )}
    >
      <span
        className={cn(
          "pointer-events-none block h-[24px] w-[24px] rounded-full bg-white shadow-[0_2px_4px_rgba(0,0,0,0.2)] transition-transform duration-200",
          checked ? "translate-x-[20px]" : "translate-x-0"
        )}
      />
    </button>
  );
}

/** Apple iOS Inset Grouped List Section */
export function IosSection({
  title,
  footer,
  action,
  children,
  className,
}: {
  title?: string;
  footer?: string;
  action?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={cn("space-y-2", className)}>
      {(title || action) && (
        <div className="flex items-center justify-between px-4">
          {title ? (
            <h3 className="text-[12.5px] font-medium uppercase tracking-[0.04em] text-[var(--text-muted)]">
              {title}
            </h3>
          ) : (
            <span />
          )}
          {action}
        </div>
      )}
      <div className="surface-card overflow-hidden rounded-2xl divide-y divide-[var(--border-subtle)]">
        {children}
      </div>
      {footer && (
        <p className="px-4 text-[12px] leading-relaxed text-[var(--text-muted)]">
          {footer}
        </p>
      )}
    </section>
  );
}

/** Apple iOS Squircle App Icon Badge (32px) */
export function IosAppIcon({
  color,
  children,
}: {
  color: "blue" | "green" | "orange" | "indigo" | "pink" | "teal" | "red" | "gray";
  children: ReactNode;
}) {
  const bgMap: Record<typeof color, string> = {
    blue: "bg-[var(--accent)]",
    green: "bg-[#0D9468]",
    orange: "bg-[#EA4E17]",
    indigo: "bg-[#4F46E5]",
    pink: "bg-[#E11D48]",
    teal: "bg-[#0D9488]",
    red: "bg-[#DC2626]",
    gray: "bg-[#64748B]",
  };
  return (
    <span
      className={cn(
        "inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-[9px] text-white shadow-xs",
        bgMap[color]
      )}
    >
      {children}
    </span>
  );
}

/** Apple iOS Touch-Friendly List Row */
export function IosListRow({
  icon,
  title,
  subtitle,
  value,
  chevron,
  trailing,
  onClick,
  disabled,
}: {
  icon?: ReactNode;
  title: ReactNode;
  subtitle?: ReactNode;
  value?: ReactNode;
  chevron?: boolean;
  trailing?: ReactNode;
  onClick?: () => void;
  disabled?: boolean;
}) {
  const interactive = Boolean(onClick) && !disabled;
  const useButtonTag = interactive && !trailing;
  const Comp = useButtonTag ? "button" : "div";

  return (
    <Comp
      {...(useButtonTag
        ? { type: "button" as const, onClick }
        : interactive
          ? { onClick }
          : {})}
      className={cn(
        "flex w-full items-center justify-between gap-3.5 px-4 py-3.5 text-left transition-colors",
        interactive &&
          "cursor-pointer hover:bg-[var(--bg-elevated)] active:bg-[var(--fill-secondary)]",
        disabled && "opacity-50"
      )}
    >
      <div className="flex min-w-0 flex-1 items-center gap-3.5">
        {icon}
        <div className="min-w-0 flex-1">
          <div className="truncate text-[14.5px] font-medium leading-snug text-[var(--text-primary)]">
            {title}
          </div>
          {subtitle && (
            <div className="mt-0.5 line-clamp-2 text-[12.5px] leading-snug text-[var(--text-secondary)]">
              {subtitle}
            </div>
          )}
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-2.5">
        {value && (
          <span className="text-[13.5px] font-medium tabular-nums text-[var(--text-secondary)]">
            {value}
          </span>
        )}
        {trailing}
        {chevron && (
          <ChevronRight className="h-4 w-4 text-[var(--text-muted)]/70" />
        )}
      </div>
    </Comp>
  );
}

/** Apple iOS Segmented Pill Control */
export function IosSegmentedControl<T extends string>({
  options,
  value,
  onChange,
  className,
}: {
  options: { id: T; label: string }[];
  value: T;
  onChange: (next: T) => void;
  className?: string;
}) {
  const isFullWidth = Boolean(className?.includes("w-full"));
  return (
    <div
      className={cn(
        isFullWidth
          ? "flex w-full items-center rounded-xl bg-[var(--fill-tertiary)] p-1"
          : "inline-flex shrink-0 items-center rounded-xl bg-[var(--fill-tertiary)] p-1",
        className
      )}
    >
      {options.map((opt) => {
        const active = value === opt.id;
        return (
          <button
            key={opt.id}
            type="button"
            onClick={() => onChange(opt.id)}
            className={cn(
              "whitespace-nowrap shrink-0 rounded-[9px] px-3 py-1.5 text-[12.5px] font-semibold leading-none transition-all duration-150",
              isFullWidth && "flex-1",
              active
                ? "bg-[var(--seg-active)] text-[var(--text-primary)] shadow-[0_1px_3px_rgba(0,0,0,0.16)]"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            )}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

/** Apple iOS Push-View Back Navigation Header */
export function IosBackHeader({
  backLabel,
  onBack,
  right,
}: {
  backLabel: string;
  onBack: () => void;
  right?: ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-3">
      <button
        type="button"
        onClick={onBack}
        className="inline-flex items-center gap-1 rounded-full py-1 pl-1 pr-3 text-[14.5px] font-medium text-[var(--accent)] hover:bg-[var(--accent-soft)] transition"
      >
        <ChevronLeft className="h-5 w-5" />
        <span>{backLabel}</span>
      </button>
      {right}
    </div>
  );
}

/** Apple iPhone Storage-Inspired Multi-Segment Capacity Bar */
export function IosStorageBar({
  driveLabel,
  totalBytes,
  usedBytes,
  reclaimableBytes,
  isEn,
}: {
  driveLabel: string;
  totalBytes: number;
  usedBytes: number;
  reclaimableBytes: number;
  isEn: boolean;
}) {
  const safeTotal = Math.max(1, totalBytes);
  const freeBytes = Math.max(0, safeTotal - usedBytes);
  const reclaimClamped = Math.min(usedBytes, Math.max(0, reclaimableBytes));
  const keepUsed = Math.max(0, usedBytes - reclaimClamped);

  const keepPct = (keepUsed / safeTotal) * 100;
  const reclaimPct = (reclaimClamped / safeTotal) * 100;
  const usedRatio = usedBytes / safeTotal;
  const isCritical = freeBytes < 15 * 1024 ** 3 || usedRatio > 0.88;

  return (
    <div className="surface-card rounded-2xl p-5 space-y-3.5">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <div className="flex items-baseline gap-2">
          <span className="text-[16px] font-semibold text-[var(--text-primary)]">
            {driveLabel}
          </span>
          <span
            className={cn(
              "text-[13px] font-medium tabular-nums",
              isCritical ? "text-[var(--danger)]" : "text-[var(--text-secondary)]"
            )}
          >
            {formatBytes(freeBytes)} {isEn ? "available" : "còn trống"}
          </span>
        </div>
        <span className="text-[13px] tabular-nums text-[var(--text-muted)]">
          {formatBytes(usedBytes)} / {formatBytes(safeTotal)}
        </span>
      </div>

      {/* Multi-segment DriveShift Storage Bar */}
      <div className="flex h-[18px] w-full overflow-hidden rounded-lg bg-[var(--fill-tertiary)] gap-[2px]">
        <div
          className="h-full transition-all duration-500 rounded-l-lg"
          style={{
            width: `${Math.min(100, keepPct)}%`,
            backgroundColor: isCritical ? "var(--danger)" : "var(--storage-used)",
          }}
        />
        {reclaimPct > 0.4 && (
          <div
            className="h-full transition-all duration-500"
            style={{
              width: `${Math.min(100 - keepPct, reclaimPct)}%`,
              backgroundColor: "var(--accent)",
            }}
          />
        )}
      </div>

      {/* Clean Legend Dots */}
      <div className="flex flex-wrap items-center gap-x-5 gap-y-1.5 text-[12px] text-[var(--text-secondary)]">
        <span className="inline-flex items-center gap-1.5">
          <span
            className="h-2.5 w-2.5 rounded-full"
            style={{
              backgroundColor: isCritical ? "var(--danger)" : "var(--storage-used)",
            }}
          />
          <span>{isEn ? "System & Apps" : "Hệ thống & Ứng dụng"}</span>
        </span>
        {reclaimClamped > 0 && (
          <span className="inline-flex items-center gap-1.5">
            <span className="h-2.5 w-2.5 rounded-full bg-[var(--accent)]" />
            <span className="font-medium text-[var(--text-primary)]">
              {isEn ? "Can Free Now" : "Có thể giải phóng"} (+
              {formatBytes(reclaimClamped)})
            </span>
          </span>
        )}
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2.5 w-2.5 rounded-full bg-[var(--fill-secondary)]" />
          <span>{isEn ? "Free Space" : "Dung lượng trống"}</span>
        </span>
      </div>
    </div>
  );
}
