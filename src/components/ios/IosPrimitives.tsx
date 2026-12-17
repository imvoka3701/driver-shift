import { useId, type ReactNode } from "react";
import { motion, useReducedMotion } from "motion/react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { cn, formatBytes } from "../../lib/format";
import { SPRING_FLUID, SPRING_SNAPPY } from "../../lib/motionPresets";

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

/** Minimal Monochrome Frosted Glass Icon Badge (DriveShift v5.0 Concept) */
export function IosGlassIcon({
  active = false,
  children,
}: {
  active?: boolean;
  children: ReactNode;
}) {
  return (
    <span
      className={cn(
        "inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-[9px] transition-colors",
        active
          ? "bg-[var(--accent-soft)] text-[var(--accent)]"
          : "bg-[var(--bg-elevated)] text-[var(--text-secondary)] dark:bg-white/[0.065] dark:text-[#C5CBD8] dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]"
      )}
    >
      {children}
    </span>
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

/** Apple iOS Segmented Pill Control with spring-sliding active pill */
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
  const pillId = useId();
  const reduced = useReducedMotion();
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
              "relative whitespace-nowrap shrink-0 rounded-[9px] px-3 py-1.5 text-[12.5px] font-semibold leading-none transition-colors duration-150 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50",
              isFullWidth && "flex-1",
              active
                ? "text-[var(--text-primary)]"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            )}
          >
            {active && (
              <motion.span
                layoutId={pillId}
                transition={reduced ? { duration: 0 } : SPRING_SNAPPY}
                className="pointer-events-none absolute inset-0 z-0 rounded-[9px] bg-[var(--seg-active)] shadow-[0_1px_4px_rgba(0,0,0,0.22)] dark:shadow-[0_2px_6px_rgba(0,0,0,0.4),inset_0_1px_0_rgba(255,255,255,0.1)]"
              />
            )}
            <span className="relative z-10">{opt.label}</span>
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

/** DriveShift v5.0 Sleek Multi-Segment Capacity Bar (Concept 1:1) */
export function IosStorageBar({
  driveLabel,
  totalBytes,
  usedBytes,
  reclaimableBytes,
  isEn,
  headerSlot,
  rightSlot,
}: {
  driveLabel: string;
  totalBytes: number;
  usedBytes: number;
  reclaimableBytes: number;
  isEn: boolean;
  headerSlot?: ReactNode;
  rightSlot?: ReactNode;
}) {
  const safeTotal = Math.max(1, totalBytes);
  const freeBytes = Math.max(0, safeTotal - usedBytes);
  const reclaimClamped = Math.min(usedBytes, Math.max(0, reclaimableBytes));
  const keepUsed = Math.max(0, usedBytes - reclaimClamped);

  const keepPct = (keepUsed / safeTotal) * 100;
  const appsPct = keepPct * 0.62;
  const sysPct = keepPct * 0.38;
  const reclaimPct = (reclaimClamped / safeTotal) * 100;
  const usedRatio = usedBytes / safeTotal;
  const isCritical = freeBytes < 15 * 1024 ** 3 || usedRatio > 0.88;
  const reduced = useReducedMotion();

  return (
    <div className="surface-card rounded-2xl px-5 py-4 space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 flex-wrap items-center gap-2.5">
          <span className="text-[15px] font-semibold text-[var(--text-primary)]">
            {driveLabel}
          </span>
          {headerSlot}
          {!headerSlot && (
            <span
              className={cn(
                "text-[12.5px] font-medium tabular-nums",
                isCritical ? "text-[var(--warn)]" : "text-[var(--text-secondary)]"
              )}
            >
              {formatBytes(freeBytes)} {isEn ? "available" : "còn trống"}
            </span>
          )}
        </div>
        <div className="flex items-center gap-3">
          {rightSlot}
          <span className="text-[12.5px] tabular-nums text-[var(--text-muted)]">
            {formatBytes(usedBytes)} / {formatBytes(safeTotal)}
          </span>
        </div>
      </div>

      {/* Sleek Concept Multi-Segment Liquid Storage Bar */}
      <div className="flex h-[11px] w-full overflow-hidden rounded-full bg-[var(--fill-tertiary)] gap-[2px] p-[1px]">
        <motion.div
          className="h-full rounded-l-full"
          initial={false}
          animate={{ width: `${Math.min(100, appsPct)}%` }}
          transition={reduced ? { duration: 0 } : SPRING_FLUID}
          style={{
            backgroundColor: "var(--storage-used)",
          }}
        />
        {sysPct > 0.5 && (
          <motion.div
            className="h-full"
            initial={false}
            animate={{ width: `${Math.min(100 - appsPct, sysPct)}%` }}
            transition={reduced ? { duration: 0 } : SPRING_FLUID}
            style={{
              backgroundColor: "var(--fill-secondary)",
            }}
          />
        )}
        {reclaimPct > 0.4 && (
          <motion.div
            className="relative h-full overflow-hidden rounded-r-full"
            initial={false}
            animate={{ width: `${Math.min(100 - keepPct, reclaimPct)}%` }}
            transition={reduced ? { duration: 0 } : SPRING_FLUID}
            style={{
              background: "linear-gradient(90deg, #ff6c2c 0%, #ea4e17 100%)",
              boxShadow: "0 0 12px rgba(255, 90, 31, 0.45)",
            }}
          >
            {!reduced && (
              <span
                aria-hidden
                className="animate-shimmer pointer-events-none absolute inset-y-0 left-0 w-1/2 bg-gradient-to-r from-transparent via-white/35 to-transparent"
              />
            )}
          </motion.div>
        )}
      </div>

      {/* Minimal Concept Legend Dots */}
      <div className="flex flex-wrap items-center gap-x-5 gap-y-1 text-[11.5px] text-[var(--text-secondary)]">
        <span className="inline-flex items-center gap-1.5">
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--storage-used)" }}
          />
          <span>{isEn ? "Apps" : "Ứng dụng"}</span>
        </span>
        <span className="inline-flex items-center gap-1.5">
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--fill-secondary)" }}
          />
          <span>{isEn ? "System" : "Hệ thống"}</span>
        </span>
        {reclaimClamped > 0 && (
          <span className="inline-flex items-center gap-1.5">
            <span className="h-2 w-2 rounded-full bg-[var(--accent)] shadow-[0_0_6px_rgba(255,90,31,0.6)]" />
            <span className="font-medium text-[var(--accent)]">
              {isEn ? "Reclaimable" : "Có thể giải phóng"} (+
              {formatBytes(reclaimClamped)})
            </span>
          </span>
        )}
        <span className="ml-auto hidden sm:inline-flex items-center gap-1.5 text-[var(--text-muted)] tabular-nums">
          <span>
            {formatBytes(freeBytes)} {isEn ? "free" : "trống"}
          </span>
        </span>
      </div>
    </div>
  );
}
