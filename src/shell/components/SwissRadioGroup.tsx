import { useRef, type KeyboardEvent, type ReactNode } from "react";

export interface SwissRadioOption<T extends string | number> {
  value: T;
  label: string;
  icon?: ReactNode;
  disabled?: boolean;
}

type SwissRadioGroupBaseProps<T extends string | number> = {
  value: T;
  options: readonly SwissRadioOption<T>[];
  onChange: (value: T) => void;
  /** Render option labels in tabular monospace */
  mono?: boolean;
  /** Active underline tone: "accent" (default `--brand-signal`) or "ink" (`--swiss-ink`) */
  tone?: "accent" | "ink";
  disabled?: boolean;
  className?: string;
};

export type SwissRadioGroupProps<T extends string | number> =
  SwissRadioGroupBaseProps<T> &
    (
      | { ariaLabel: string; ariaLabelledBy?: never }
      | { ariaLabel?: never; ariaLabelledBy: string }
    );

export function findNextEnabledRadioIndex<T extends string | number>(
  options: readonly SwissRadioOption<T>[],
  start: number,
  delta: 1 | -1
): number {
  if (options.length === 0) return -1;
  for (let step = 0; step < options.length; step++) {
    const idx = (start + delta * step + options.length) % options.length;
    if (!options[idx]?.disabled) return idx;
  }
  return -1;
}

export function resolveRadioTabbableIndex<T extends string | number>(
  options: readonly SwissRadioOption<T>[],
  value: T,
  groupDisabled = false
): number {
  if (groupDisabled || options.length === 0) return -1;
  const selectedIdx = options.findIndex((opt) => opt.value === value && !opt.disabled);
  if (selectedIdx >= 0) return selectedIdx;
  return findNextEnabledRadioIndex(options, 0, 1);
}

/**
 * Accessible Swiss underline segmented radio group (`role="radiogroup"`) for Settings pages.
 * Follows the WAI-ARIA Radio Group pattern with roving `tabIndex`, arrow/Home/End/Space navigation,
 * and disabled-option skipping.
 */
export function SwissRadioGroup<T extends string | number>({
  value,
  options,
  onChange,
  ariaLabel,
  ariaLabelledBy,
  mono = false,
  tone = "accent",
  disabled = false,
  className = "",
}: SwissRadioGroupProps<T>) {
  const btnRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const tabbableIdx = resolveRadioTabbableIndex(options, value, disabled);
  const indicatorClass =
    tone === "ink" ? "bg-[var(--swiss-ink)]" : "bg-[var(--brand-signal)]";

  const focusAndSelect = (idx: number) => {
    if (idx < 0 || idx >= options.length) return;
    const opt = options[idx];
    if (!opt || opt.disabled || disabled) return;
    btnRefs.current[idx]?.focus();
    if (opt.value !== value) {
      onChange(opt.value);
    }
  };

  const handleKeyDown = (idx: number, e: KeyboardEvent<HTMLButtonElement>) => {
    if (disabled || options.length === 0) return;

    switch (e.key) {
      case "ArrowRight":
      case "ArrowDown": {
        e.preventDefault();
        const next = findNextEnabledRadioIndex(options, (idx + 1) % options.length, 1);
        focusAndSelect(next);
        break;
      }
      case "ArrowLeft":
      case "ArrowUp": {
        e.preventDefault();
        const prev = findNextEnabledRadioIndex(
          options,
          (idx - 1 + options.length) % options.length,
          -1
        );
        focusAndSelect(prev);
        break;
      }
      case "Home": {
        e.preventDefault();
        const first = findNextEnabledRadioIndex(options, 0, 1);
        focusAndSelect(first);
        break;
      }
      case "End": {
        e.preventDefault();
        const last = findNextEnabledRadioIndex(options, options.length - 1, -1);
        focusAndSelect(last);
        break;
      }
      case " ": {
        e.preventDefault();
        focusAndSelect(idx);
        break;
      }
    }
  };

  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      aria-labelledby={ariaLabelledBy}
      aria-disabled={disabled || undefined}
      className={`inline-flex items-center gap-5 shrink-0 flex-wrap ${className}`}
    >
      {options.map((opt, idx) => {
        const active = opt.value === value;
        const itemDisabled = disabled || Boolean(opt.disabled);
        const tabIndex = !itemDisabled && idx === tabbableIdx ? 0 : -1;
        return (
          <button
            key={String(opt.value)}
            ref={(el) => {
              btnRefs.current[idx] = el;
            }}
            type="button"
            role="radio"
            aria-checked={active}
            aria-disabled={itemDisabled || undefined}
            disabled={itemDisabled}
            tabIndex={tabIndex}
            onClick={() => {
              if (!itemDisabled && opt.value !== value) {
                onChange(opt.value);
              }
            }}
            onKeyDown={(e) => handleKeyDown(idx, e)}
            className={`relative pb-1.5 inline-flex items-center gap-1.5 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--swiss-focus-ring)] rounded-[2px] ${
              mono
                ? "font-mono text-[11.5px] tracking-[0.06em] tabular-nums"
                : "text-[12px]"
            } ${
              itemDisabled
                ? "opacity-40 cursor-not-allowed text-[var(--swiss-ink-muted)]"
                : active
                  ? "text-[var(--swiss-ink)] font-medium cursor-pointer"
                  : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)] cursor-pointer"
            }`}
          >
            {opt.icon}
            <span>{opt.label}</span>
            {active && (
              <span
                className={`absolute left-0 right-0 bottom-0 h-[1.5px] ${indicatorClass}`}
                aria-hidden="true"
              />
            )}
          </button>
        );
      })}
    </div>
  );
}
