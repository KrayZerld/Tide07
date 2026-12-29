type SwissSwitchBaseProps = {
  checked: boolean;
  onToggle: () => void;
  disabled?: boolean;
  /**
   * Checked dot tone:
   * - "accent" (default): uses `--brand-signal` dot
   * - "ink": uses `--swiss-ink` monochrome dot
   */
  tone?: "accent" | "ink";
};

export type SwissSwitchProps = SwissSwitchBaseProps &
  (
    | { ariaLabel: string; ariaLabelledBy?: string }
    | { ariaLabel?: string; ariaLabelledBy: string }
  );

/**
 * Accessible Swiss editorial toggle switch (`ON ● / OFF ○`, `role="switch"`).
 * Requires either `ariaLabel` or `ariaLabelledBy` so assistive technologies always have a label.
 */
export function SwissSwitch({
  checked,
  onToggle,
  disabled = false,
  ariaLabel,
  ariaLabelledBy,
  tone = "accent",
}: SwissSwitchProps) {
  const checkedDot =
    tone === "accent" ? "bg-[var(--brand-signal)]" : "bg-[var(--swiss-ink)]";

  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      aria-labelledby={ariaLabelledBy}
      disabled={disabled}
      onClick={onToggle}
      className="shrink-0 inline-flex items-center gap-2 font-mono text-[10.5px] tracking-[0.16em] uppercase transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--swiss-focus-ring)] rounded-[2px]"
    >
      <span
        className={
          checked
            ? "text-[var(--swiss-ink)] font-medium"
            : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
        }
      >
        {checked ? "ON" : "OFF"}
      </span>
      <span
        className={`w-2 h-2 rounded-full transition-colors ${
          checked
            ? checkedDot
            : "border border-[var(--swiss-ink-muted)] bg-transparent"
        }`}
      />
    </button>
  );
}
