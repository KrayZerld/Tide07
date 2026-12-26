import { useEffect, useRef } from "react";
import { getOverlayCount } from "./overlayStack";

export interface GlobalShortcutHandlers {
  /** Triggered on `Ctrl/Cmd + K` (runs even when an overlay is open so palette can toggle) */
  onCommandPalette?: () => void;
  /** Triggered on `Ctrl/Cmd + ,` */
  onSettings?: () => void;
  /** Triggered on `Ctrl/Cmd + 1..9` with 0-based channel index */
  onChannelIndex?: (index: number) => void;
  /** Triggered on `Alt + ArrowLeft` */
  onBack?: () => void;
  /** Triggered on `Alt + ArrowRight` */
  onForward?: () => void;
  /** Maximum numbered channel shortcut to intercept (default: 9) */
  channelCount?: number;
}

function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.tagName === "SELECT" ||
    target.isContentEditable
  ) {
    return true;
  }
  return (
    target.closest(
      '[role="combobox"], [role="listbox"], [role="switch"], [role="radio"], [role="radiogroup"], [aria-haspopup="listbox"]'
    ) !== null
  );
}

/**
 * Shared global keyboard shortcut listener with IME, key-repeat, editable-field,
 * and `overlayStack` penetration guards.
 */
export function useGlobalShortcuts(handlers: GlobalShortcutHandlers): void {
  const ref = useRef(handlers);
  useEffect(() => {
    ref.current = handlers;
  }, [handlers]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing || e.repeat || e.keyCode === 229) {
        return;
      }

      const h = ref.current;
      const mod = e.ctrlKey || e.metaKey;

      // Ctrl/Cmd+K is allowed to toggle CommandPalette even when overlays are active.
      if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k" && h.onCommandPalette) {
        e.preventDefault();
        h.onCommandPalette();
        return;
      }

      // Guard remaining navigation shortcuts when a modal/palette is on top or user is typing.
      if (getOverlayCount() > 0 || isEditableElement(e.target)) {
        return;
      }

      if (mod && !e.altKey && !e.shiftKey && e.key === "," && h.onSettings) {
        e.preventDefault();
        h.onSettings();
        return;
      }

      if (mod && !e.altKey && !e.shiftKey && h.onChannelIndex && /^[1-9]$/.test(e.key)) {
        const max = Math.min(9, h.channelCount ?? 9);
        const idx = Number.parseInt(e.key, 10) - 1;
        if (idx >= 0 && idx < max) {
          e.preventDefault();
          h.onChannelIndex(idx);
          return;
        }
      }

      if (e.altKey && !mod && !e.shiftKey) {
        if (e.key === "ArrowLeft" && h.onBack) {
          e.preventDefault();
          h.onBack();
        } else if (e.key === "ArrowRight" && h.onForward) {
          e.preventDefault();
          h.onForward();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}
