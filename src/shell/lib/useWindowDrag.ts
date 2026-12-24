import { useCallback, type MouseEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { formatError, isTauriRuntime } from "./tauriRuntime";
import { useToastStore } from "./useToastStore";

export const DEFAULT_NO_DRAG_SELECTOR =
  'button, input, select, textarea, a, [contenteditable="true"], [role="button"], [role="switch"], [role="combobox"], [role="listbox"], [data-no-drag]';

export interface UseWindowDragOptions {
  /** CSS selector for interactive descendants that must not trigger window drag or maximize */
  noDragSelector?: string;
  /** Whether double-clicking the drag region toggles window maximize (default: true) */
  toggleMaximizeOnDoubleClick?: boolean;
}

/**
 * Provides a frameless titlebar `onMouseDown` handler with interactive-element exclusion,
 * left-button dragging, and optional double-click maximize toggle.
 */
export function useWindowDrag(options: UseWindowDragOptions = {}) {
  const {
    noDragSelector = DEFAULT_NO_DRAG_SELECTOR,
    toggleMaximizeOnDoubleClick = true,
  } = options;
  const pushToast = useToastStore((s) => s.pushToast);

  return useCallback(
    (e: MouseEvent<HTMLElement>) => {
      if (!isTauriRuntime()) return;
      if (e.target instanceof Element && e.target.closest(noDragSelector)) {
        return;
      }
      if (e.buttons === 1) {
        const win = getCurrentWindow();
        if (toggleMaximizeOnDoubleClick && e.detail === 2) {
          void win
            .toggleMaximize()
            .catch((err) => pushToast("error", formatError(err, "切换窗口尺寸失败").message));
        } else {
          void win.startDragging().catch(() => {});
        }
      }
    },
    [noDragSelector, pushToast, toggleMaximizeOnDoubleClick]
  );
}
