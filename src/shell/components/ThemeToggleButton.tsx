import { Monitor, Moon, Sun } from "lucide-react";
import { APP_META } from "../../app.meta";
import {
  formatThemeLabel,
  nextThemeMode,
  type ResolvedTheme,
  type ThemeMode,
} from "../lib/useTheme";

export interface ThemeToggleButtonProps {
  mode: ThemeMode;
  resolved: ResolvedTheme;
  onChange: (next: ThemeMode) => void;
  className?: string;
}

function nextActionHint(mode: ThemeMode): string {
  switch (mode) {
    case "system":
      return "点击切换为浅色";
    case "light":
      return "点击切换为深色";
    case "dark":
      return "点击恢复跟随系统";
  }
}

/**
 * 3-state Swiss titlebar theme cycle button (`system → light → dark → system`).
 * Automatically hidden when `APP_META.surfacePreset === "darkroom"`.
 */
export function ThemeToggleButton({
  mode,
  resolved,
  onChange,
  className = "h-full w-9 border-l border-[var(--swiss-rule)]",
}: ThemeToggleButtonProps) {
  if (APP_META.surfacePreset === "darkroom") return null;

  const tooltip = `主题：${formatThemeLabel(mode, resolved)} · ${nextActionHint(mode)}`;

  return (
    <button
      type="button"
      onClick={() => onChange(nextThemeMode(mode))}
      aria-label={tooltip}
      data-tooltip={tooltip}
      data-tooltip-side="bottom"
      className={`flex items-center justify-center text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer shrink-0 ${className}`}
    >
      {mode === "system" ? (
        <Monitor className="w-3.5 h-3.5 stroke-[1.75]" />
      ) : mode === "light" ? (
        <Sun className="w-3.5 h-3.5 stroke-[1.75]" />
      ) : (
        <Moon className="w-3.5 h-3.5 stroke-[1.75]" />
      )}
    </button>
  );
}
