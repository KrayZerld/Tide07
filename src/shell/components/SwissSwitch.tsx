type SwissSwitchBaseProps = {
  checked: boolean;
  onToggle: () => void;
  disabled?: boolean;
  /**
   * Checked track tone:
   * - "accent" (default): uses `--brand-signal` track
   * - "ink": uses `--swiss-ink` monochrome track
   */
  tone?: "accent" | "ink";
};

export type SwissSwitchProps = SwissSwitchBaseProps &
  (
    | { ariaLabel: string; ariaLabelledBy?: string }
    | { ariaLabel?: string; ariaLabelledBy: string }
  );

/**
 * Accessible Swiss toggle switch (`role="switch"`) shared across Settings pages.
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
  const checkedTrack =
    tone === "accent" ? "bg-[var(--brand-signal)]" : "bg-[var(--swiss-ink)]";
  const thumbColor =
    tone === "accent" ? "bg-[var(--swiss-accent-ink)]" : "bg-[var(--swiss-bg)]";

  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      aria-labelledby={ariaLabelledBy}
      disabled={disabled}
      onClick={onToggle}
      className={`w-10 h-5 rounded-full p-0.5 transition-[background-color,filter] shrink-0 cursor-pointer hover:brightness-110 disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--swiss-focus-ring)] ${
        checked ? checkedTrack : "bg-[var(--swiss-rule-strong)]/50"
      }`}
    >
      <div
        className={`w-4 h-4 rounded-full ${thumbColor} transition-transform duration-150 ${
          checked ? "translate-x-5" : "translate-x-0"
        }`}
      />
    </button>
  );
}
