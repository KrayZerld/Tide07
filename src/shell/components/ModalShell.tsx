import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { X } from "lucide-react";
import { APP_META } from "../../app.meta";
import {
  BASE_OVERLAY_Z_INDEX,
  ensureOverlayFocusTracker,
  isTopOverlay,
  popOverlay,
  pushOverlay,
} from "../lib/overlayStack";

const FOCUSABLE_SELECTOR =
  'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

function getFocusableElements(container: HTMLElement): HTMLElement[] {
  const candidates = container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR);
  return Array.from(candidates).filter((el) => {
    if (el.tabIndex < 0) return false;
    if (el.hasAttribute("hidden") || el.closest("[hidden]")) return false;
    if (typeof window !== "undefined" && typeof window.getComputedStyle === "function") {
      const style = window.getComputedStyle(el);
      if (style.display === "none" || style.visibility === "hidden") return false;
    }
    return true;
  });
}

export interface ModalShellProps {
  open: boolean;
  onClose: () => void;
  /** Section eyebrow displayed next to `NAME / XX ·` (e.g. "ABOUT · COLOPHON", "SETTINGS") */
  eyebrow: string;
  /** Tailwind max-width class (default: "max-w-[520px]") */
  maxWidthClassName?: string;
  closeAriaLabel?: string;
  children: ReactNode;
}

/**
 * Standard Swiss modal container (`rounded-[6px]`, 1px hairline header, ESC & backdrop dismiss).
 * Inputs marked with `data-escape-clear="true"` and a non-empty value handle the first `Escape`
 * themselves (to clear search text) before a subsequent `Escape` dismisses the modal.
 */
export function ModalShell({
  open,
  onClose,
  eyebrow,
  maxWidthClassName = "max-w-[520px]",
  closeAriaLabel = "关闭弹窗",
  children,
}: ModalShellProps) {
  const [zIndex, setZIndex] = useState(BASE_OVERLAY_Z_INDEX);
  const onCloseRef = useRef(onClose);
  const dialogRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    ensureOverlayFocusTracker();
  }, []);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useLayoutEffect(() => {
    if (!open) return;
    const dialogEl = dialogRef.current;
    const overlayId = Symbol("modal");
    const assignedZIndex = pushOverlay(overlayId, () => dialogRef.current);
    setZIndex(assignedZIndex);
    if (dialogEl && !dialogEl.contains(document.activeElement)) {
      dialogEl.focus();
    }

    const onKeyDown = (e: KeyboardEvent) => {
      if (!isTopOverlay(overlayId)) return;

      if (e.key === "Escape" && !e.isComposing && e.keyCode !== 229) {
        const input = e.target;
        if (input instanceof HTMLInputElement && input.dataset.escapeClear === "true" && input.value) {
          return;
        }
        e.preventDefault();
        e.stopImmediatePropagation();
        onCloseRef.current();
        return;
      }

      if (e.key === "Tab" && dialogEl) {
        const focusables = getFocusableElements(dialogEl);
        if (focusables.length === 0) {
          e.preventDefault();
          dialogEl.focus();
          return;
        }
        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        const active = document.activeElement;

        if (!dialogEl.contains(active)) {
          e.preventDefault();
          (e.shiftKey ? last : first).focus();
        } else if (e.shiftKey) {
          if (active === first || active === dialogEl) {
            e.preventDefault();
            last.focus();
          }
        } else if (active === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      popOverlay(overlayId, dialogEl);
    };
  }, [open]);

  if (!open || typeof document === "undefined") return null;

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label={eyebrow}
      style={{ zIndex }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className="fixed inset-0 bg-black/35 flex items-center justify-center p-4"
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={`swiss-modal modal-enter outline-none w-full overflow-hidden flex flex-col text-[var(--swiss-ink)] ${maxWidthClassName}`}
      >
        <div className="h-10 px-4 border-b border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex items-center justify-between gap-3 select-none shrink-0">
          <div className="flex items-center gap-2.5 min-w-0">
            <span className="font-mono text-[11px] font-semibold tracking-[0.14em] flex items-center gap-1 shrink-0">
              <span>{APP_META.brandWord}</span>
              <span className="text-[var(--swiss-ink-muted)]">/</span>
              <span style={{ color: "var(--brand-signal)" }}>{APP_META.code}</span>
            </span>
            <span className="text-[var(--swiss-rule-strong)]">·</span>
            <span className="swiss-mono-label truncate">{eyebrow}</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={closeAriaLabel}
            className="w-7 h-7 rounded-[3px] flex items-center justify-center text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer shrink-0"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {children}
      </div>
    </div>,
    document.body
  );
}
