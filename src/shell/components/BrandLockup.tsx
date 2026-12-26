import { APP_META } from "../../app.meta";

export interface BrandLockupProps {
  onClick?: () => void;
  /** Optional toggle state when BrandLockup opens/closes an About view */
  active?: boolean;
  brandWord?: string;
  code?: string;
  tooltip?: string;
  /** Optional stable accessible name independent of dynamic tooltip text */
  ariaLabel?: string;
  className?: string;
}

/**
 * Unified Swiss masthead lockup (`NAME / XX`), clicking opens Colophon by convention.
 */
export function BrandLockup({
  onClick,
  active,
  brandWord = APP_META.brandWord,
  code = APP_META.code,
  tooltip = `关于 ${APP_META.name}`,
  ariaLabel,
  className = "",
}: BrandLockupProps) {
  const inner = (
    <>
      <span className="font-mono text-[12.5px] font-semibold tracking-[0.16em] text-[var(--swiss-ink)] group-hover:opacity-85 transition-opacity">
        {brandWord}
      </span>
      <span className="font-mono text-[11.5px] text-[var(--swiss-ink-muted)]">/</span>
      <span
        className="font-mono text-[12.5px] font-semibold tracking-[0.08em]"
        style={{ color: "var(--brand-signal)" }}
      >
        {code}
      </span>
    </>
  );

  if (!onClick) {
    return (
      <span className={`inline-flex items-center gap-1.5 select-none ${className}`}>
        {inner}
      </span>
    );
  }

  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={ariaLabel ?? tooltip}
      aria-pressed={active}
      data-tooltip={tooltip}
      data-tooltip-side="bottom"
      className={`group h-full px-3.5 inline-flex items-center gap-1.5 transition-colors cursor-pointer select-none ${
        active
          ? "bg-[var(--swiss-accent-soft)]"
          : "hover:bg-[var(--swiss-hover)]"
      } ${className}`}
    >
      {inner}
    </button>
  );
}
