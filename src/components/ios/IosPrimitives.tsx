import { useId, type ReactNode } from "react";
import { motion, useReducedMotion } from "motion/react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { cn, formatBytes } from "../../lib/format";
import { SPRING_FLUID, SPRING_SNAPPY } from "../../lib/motionPresets";

/** Refined Desktop Tactile Toggle Switch (Color-Restrained Graphite/Pearl) */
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
        "group/sw relative inline-flex h-[24px] w-[42px] shrink-0 cursor-pointer items-center rounded-full p-[2px] transition-all duration-200 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50 focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-card)] active:scale-[0.96] disabled:cursor-not-allowed disabled:opacity-40",
        checked
          ? "bg-[var(--switch-on)] hover:brightness-110 dark:hover:brightness-95"
          : "bg-[var(--fill-secondary)] hover:bg-[var(--border-strong)]"
      )}
    >
      <span
        className={cn(
          "pointer-events-none block h-[20px] w-[20px] rounded-full shadow-[0_1px_3px_rgba(0,0,0,0.24)] transition-transform duration-200 ease-out group-active/sw:scale-95",
          checked
            ? "translate-x-[18px] bg-[var(--switch-thumb-on)]"
            : "translate-x-0 bg-white"
        )}
      />
    </button>
  );
}

/** Editorial Desktop Grouped Section — Crisp 14.5px Sentence-Case Heading + Accent Bar */
export function IosSection({
  title,
  subtitle,
  stepNumber,
  count,
  badge,
  footer,
  action,
  variant = "card",
  children,
  className,
}: {
  title?: string;
  subtitle?: ReactNode;
  stepNumber?: string;
  count?: number;
  badge?: ReactNode;
  footer?: string;
  action?: ReactNode;
  variant?: "card" | "recessed";
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={cn("space-y-2.5", className)}>
      {(title || action) && (
        <div className="space-y-1 px-0.5">
          <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5">
            {title ? (
              <div className="flex min-w-0 flex-wrap items-center gap-2">
                {stepNumber ? (
                  <span className="inline-flex h-[20px] min-w-[24px] shrink-0 items-center justify-center rounded-[6px] bg-[var(--accent-soft)] px-1.5 text-[11.5px] font-bold leading-none text-[var(--accent)] tabular-nums">
                    {stepNumber}
                  </span>
                ) : (
                  <span
                    aria-hidden
                    className="h-[14px] w-[3px] shrink-0 rounded-full bg-[var(--accent)]"
                  />
                )}
                <h3 className="font-display text-[15px] font-semibold leading-snug tracking-[-0.01em] text-[var(--text-primary)]">
                  {title}
                </h3>
                {typeof count === "number" && (
                  <span className="inline-flex h-[20px] min-w-[22px] items-center justify-center rounded-full bg-[var(--fill-tertiary)] px-1.5 text-[11.5px] font-semibold leading-none text-[var(--text-secondary)] tabular-nums">
                    {count}
                  </span>
                )}
                {badge}
              </div>
            ) : (
              <span />
            )}
            {action}
          </div>
          {subtitle && (
            <p className="pl-[11px] text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
              {subtitle}
            </p>
          )}
        </div>
      )}
      <div
        className={cn(
          variant === "recessed"
            ? "divide-y divide-[var(--border-subtle)]"
            : "surface-card overflow-hidden rounded-[12px] divide-y divide-[var(--border-subtle)]"
        )}
      >
        {children}
      </div>
      {footer && (
        <p className="ml-1 border-l-2 border-[var(--border-strong)] pl-2.5 text-[12px] leading-relaxed text-[var(--text-secondary)]">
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

/** Apple iOS Touch-Friendly List Row with Clear Typographic Hierarchy */
export function IosListRow({
  icon,
  title,
  badge,
  subtitle,
  value,
  chevron,
  trailing,
  onClick,
  disabled,
  dimmed,
  singleLineSubtitle,
}: {
  icon?: ReactNode;
  title: ReactNode;
  badge?: ReactNode;
  subtitle?: ReactNode;
  value?: ReactNode;
  chevron?: boolean;
  trailing?: ReactNode;
  onClick?: () => void;
  disabled?: boolean;
  dimmed?: boolean;
  singleLineSubtitle?: boolean;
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
        "flex w-full items-center justify-between gap-4 px-4 py-3.5 text-left transition-all duration-150 focus:outline-none focus-visible:bg-[var(--bg-elevated)]",
        interactive &&
          "cursor-pointer hover:bg-[var(--bg-elevated)] active:bg-[var(--fill-tertiary)]",
        disabled && "cursor-not-allowed opacity-45",
        !disabled && dimmed && "opacity-65 hover:opacity-85"
      )}
    >
      <div className="flex min-w-0 flex-1 items-center gap-3.5">
        {icon}
        <div className="min-w-0 flex-1">
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <span className="truncate text-[13.5px] font-semibold leading-snug tracking-[-0.01em] text-[var(--text-primary)]">
              {title}
            </span>
            {badge}
          </div>
          {subtitle && (
            <div
              className={cn(
                "mt-0.5 text-[12.5px] leading-relaxed text-[var(--text-secondary)]",
                singleLineSubtitle ? "truncate" : "line-clamp-2"
              )}
            >
              {subtitle}
            </div>
          )}
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-3">
        {value && (
          <span
            className={cn(
              "text-[13.5px] font-semibold tabular-nums tracking-[-0.01em]",
              dimmed ? "text-[var(--text-muted)]" : "text-[var(--text-primary)]"
            )}
          >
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
          ? "flex w-full items-center rounded-[9px] bg-[var(--fill-tertiary)] p-[3px]"
          : "inline-flex shrink-0 items-center rounded-[9px] bg-[var(--fill-tertiary)] p-[3px]",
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
              "relative whitespace-nowrap shrink-0 rounded-[7px] px-3 py-1.5 text-[12.5px] font-semibold leading-none transition-colors duration-150 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50",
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
                className="pointer-events-none absolute inset-0 z-0 rounded-[7px] bg-[var(--seg-active)] shadow-[0_1px_2px_rgba(0,0,0,0.12)] dark:shadow-[0_1px_3px_rgba(0,0,0,0.35),inset_0_1px_0_rgba(255,255,255,0.08)]"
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
  const projectedFree = freeBytes + reclaimClamped;

  const keepPct = (keepUsed / safeTotal) * 100;
  const reclaimPct = (reclaimClamped / safeTotal) * 100;
  const usedPctDisplay = Math.round((usedBytes / safeTotal) * 100);
  const usedRatio = usedBytes / safeTotal;
  const isCritical = freeBytes < 15 * 1024 ** 3 || usedRatio > 0.88;
  const reduced = useReducedMotion();

  return (
    <div className="hairline-b pb-4 space-y-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 flex-wrap items-center gap-3">
          <span className="text-[14.5px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]">
            {driveLabel}
          </span>
          {headerSlot}
        </div>
        <div className="flex items-center gap-3.5">
          {rightSlot}
          <span className="text-[12.5px] font-medium tabular-nums text-[var(--text-secondary)]">
            {formatBytes(usedBytes)}{" "}
            <span className="text-[var(--text-muted)]">
              / {formatBytes(safeTotal)} ({usedPctDisplay}%)
            </span>
          </span>
        </div>
      </div>

      {/* High-Contrast Proportional Storage Bar */}
      <div className="flex h-[8px] w-full overflow-hidden rounded-full bg-[var(--fill-secondary)]/75 gap-[2px]">
        <motion.div
          className="h-full rounded-l-full"
          initial={false}
          animate={{ width: `${Math.min(100, keepPct)}%` }}
          transition={reduced ? { duration: 0 } : SPRING_FLUID}
          style={{
            backgroundColor: "var(--storage-used)",
          }}
        />
        {reclaimPct > 0.4 && (
          <motion.div
            className="relative h-full overflow-hidden rounded-r-full"
            initial={false}
            animate={{ width: `${Math.min(100 - keepPct, reclaimPct)}%` }}
            transition={reduced ? { duration: 0 } : SPRING_FLUID}
            style={{
              background: "linear-gradient(90deg, #f0602b 0%, #df4a16 100%)",
            }}
          >
            {!reduced && (
              <span
                aria-hidden
                className="animate-shimmer pointer-events-none absolute inset-y-0 left-0 w-1/2 bg-gradient-to-r from-transparent via-white/30 to-transparent"
              />
            )}
          </motion.div>
        )}
      </div>

      {/* Clear Quantitative Legend answering "How much free now & after?" */}
      <div className="flex flex-wrap items-center gap-x-5 gap-y-1 text-[12px] text-[var(--text-secondary)]">
        <span className="inline-flex items-center gap-1.5 tabular-nums">
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--storage-used)" }}
          />
          <span>
            {isEn ? "In use" : "Đang dùng"} ·{" "}
            <span className="font-semibold text-[var(--text-primary)]">
              {formatBytes(keepUsed)}
            </span>
          </span>
        </span>
        {reclaimClamped > 0 && (
          <span className="inline-flex items-center gap-1.5 tabular-nums">
            <span className="h-2 w-2 rounded-full bg-[var(--accent)]" />
            <span className="font-medium text-[var(--accent)]">
              {isEn ? "Est. reclaim" : "Ước tính dọn"} ·{" "}
              <span className="font-semibold">
                ~{formatBytes(reclaimClamped)}
              </span>
            </span>
          </span>
        )}
        <span
          className={cn(
            "ml-auto inline-flex items-center gap-1 font-medium tabular-nums",
            isCritical ? "text-[var(--warn)]" : "text-[var(--text-secondary)]"
          )}
        >
          <span>
            {isEn ? "Free:" : "Còn trống:"}{" "}
            <span className="font-semibold text-[var(--text-primary)]">
              {formatBytes(freeBytes)}
            </span>
          </span>
          {reclaimClamped > 0 && (
            <span className="font-semibold text-[var(--ok)]">
              → {formatBytes(projectedFree)}
            </span>
          )}
        </span>
      </div>
    </div>
  );
}
