import type { ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { detectIsMacOS } from "../lib/tauriRuntime";
import { useNativeTrafficLights } from "../lib/useNativeTrafficLights";
import { useWindowDrag } from "../lib/useWindowDrag";
import { BrandLockup } from "./BrandLockup";
import { WindowControls } from "./WindowControls";

export interface ChannelItem<T extends string = string> {
  /** 2-digit Swiss editorial channel index (e.g. "01", "02") */
  index: string;
  /** Uppercase channel label (e.g. "DAILY", "CALENDAR") */
  label: string;
  /** Channel identifier */
  id: T;
  /** Optional tooltip description */
  tooltip?: string;
  /** Optional shortcut hint shown in tooltip (defaults to Ctrl/⌘ + index when omitted) */
  shortcut?: string;
}

export interface ChannelMastheadProps<T extends string = string> {
  /** Numbered primary navigation channels */
  channels: readonly ChannelItem<T>[];
  /** Currently active channel id (or null if viewing an auxiliary page like about/settings) */
  activeChannel: T | null;
  /** Called when a channel tab is selected */
  onSelectChannel: (id: T) => void;
  /** Called when the left BrandLockup is clicked (typically navigates to Colophon/About) */
  onBrandClick?: () => void;
  /** Highlight the BrandLockup bottom indicator when the standalone About page is active */
  brandActive?: boolean;
  /** Optional back/forward history controls */
  history?: {
    canGoBack: boolean;
    canGoForward: boolean;
    onBack: () => void;
    onForward: () => void;
  };
  /** Optional right-side business controls (search, status pills, account, settings) */
  rightSlot?: ReactNode;
  /** Tooltip for the window close button (default: "最小化到系统托盘") */
  closeTooltip?: string;
  /**
   * Active bottom indicator color:
   * - false (default): restrained `--swiss-ink` hairline (Aria01 editorial style)
   * - true: `--brand-signal` accent hairline (no glow)
   */
  accentIndicator?: boolean;
  /** Optional extra className on the <header> element */
  className?: string;
}

/**
 * Multi-channel Swiss editorial masthead (`h-[var(--masthead-h)]`, 48px default).
 * Unifies BrandLockup, optional history controls, numbered channel tabs, drag spacer, right slot, and WindowControls.
 */
export function ChannelMasthead<T extends string = string>({
  channels,
  activeChannel,
  onSelectChannel,
  onBrandClick,
  brandActive = false,
  history,
  rightSlot,
  closeTooltip = "最小化到系统托盘",
  accentIndicator = false,
  className = "",
}: ChannelMastheadProps<T>) {
  const isMac = detectIsMacOS();
  const hasNativeTrafficLights = useNativeTrafficLights();
  const handleTitlebarMouseDown = useWindowDrag();
  const indicatorBg = accentIndicator ? "bg-[var(--brand-signal)]" : "bg-[var(--swiss-ink)]";

  return (
    <header
      onMouseDown={handleTitlebarMouseDown}
      className={`relative z-40 h-[var(--masthead-h)] shrink-0 flex items-center justify-between bg-[var(--swiss-surface)] border-b border-[var(--swiss-rule)] select-none ${
        hasNativeTrafficLights ? "pl-[76px] pr-5" : "pl-5 pr-0"
      } ${className}`}
    >
      {/* Left: Brand Lockup + Optional History + Numbered Channels */}
      <div className="flex items-center gap-4 min-w-0 h-full">
        <div className="relative h-full flex items-center shrink-0">
          <BrandLockup onClick={onBrandClick} className="!px-0 hover:!bg-transparent" />
          {brandActive && (
            <span
              className={`absolute bottom-0 left-0 right-0 h-[2px] ${indicatorBg} pointer-events-none`}
            />
          )}
        </div>

        {history && (
          <>
            <div className="h-4 w-[1px] bg-[var(--swiss-rule)] shrink-0" />
            <div className="flex items-center gap-0.5 shrink-0">
              <button
                type="button"
                disabled={!history.canGoBack}
                onClick={history.onBack}
                aria-label="后退"
                data-tooltip={history.canGoBack ? "后退" : undefined}
                data-tooltip-kbd={history.canGoBack ? (isMac ? "⌥←" : "Alt+←") : undefined}
                data-tooltip-side="bottom"
                className="w-7 h-7 inline-flex items-center justify-center rounded-[3px] text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] hover:bg-[var(--swiss-hover)] disabled:opacity-30 disabled:pointer-events-none transition-colors cursor-pointer"
              >
                <ChevronLeft className="w-3.5 h-3.5 stroke-[1.75]" />
              </button>
              <button
                type="button"
                disabled={!history.canGoForward}
                onClick={history.onForward}
                aria-label="前进"
                data-tooltip={history.canGoForward ? "前进" : undefined}
                data-tooltip-kbd={history.canGoForward ? (isMac ? "⌥→" : "Alt+→") : undefined}
                data-tooltip-side="bottom"
                className="w-7 h-7 inline-flex items-center justify-center rounded-[3px] text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] hover:bg-[var(--swiss-hover)] disabled:opacity-30 disabled:pointer-events-none transition-colors cursor-pointer"
              >
                <ChevronRight className="w-3.5 h-3.5 stroke-[1.75]" />
              </button>
            </div>
          </>
        )}

        <div className="h-4 w-[1px] bg-[var(--swiss-rule)] shrink-0" />

        <nav
          aria-label="主频道导航"
          className="flex items-center gap-1.5 h-full overflow-x-auto no-scrollbar"
        >
          {channels.map((ch, idx) => {
            const active = activeChannel === ch.id;
            const defaultShortcut = idx < 9 ? `${isMac ? "⌘" : "Ctrl+"}${idx + 1}` : undefined;
            return (
              <button
                key={ch.id}
                type="button"
                onClick={() => onSelectChannel(ch.id)}
                aria-current={active ? "page" : undefined}
                data-tooltip={ch.tooltip}
                data-tooltip-kbd={ch.tooltip ? (ch.shortcut ?? defaultShortcut) : undefined}
                data-tooltip-side="bottom"
                className={`relative h-full px-2.5 inline-flex items-center gap-1.5 font-mono text-[11.5px] tracking-[0.12em] uppercase whitespace-nowrap shrink-0 transition-colors cursor-pointer ${
                  active
                    ? "text-[var(--swiss-ink)] font-semibold"
                    : "text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)]"
                }`}
              >
                <span
                  className={`text-[10.5px] tracking-[0.06em] transition-colors ${
                    active ? "text-[var(--brand-signal)]" : "text-[var(--swiss-ink-muted)]"
                  }`}
                >
                  {ch.index}
                </span>
                <span>{ch.label}</span>
                {active && (
                  <span
                    className={`absolute bottom-0 left-2.5 right-2.5 h-[2px] ${indicatorBg} pointer-events-none`}
                  />
                )}
              </button>
            );
          })}
        </nav>
      </div>

      {/* Dedicated Empty Drag Region Spacer */}
      <div className="flex-1 h-full min-w-[24px]" />

      {/* Right: Business Controls + Native/Custom Window Controls */}
      <div className="flex items-center gap-2.5 h-full shrink-0">
        {rightSlot}
        <WindowControls closeTooltip={closeTooltip} />
      </div>
    </header>
  );
}
