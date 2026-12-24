import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown } from "lucide-react";
import {
  BASE_OVERLAY_Z_INDEX,
  isTopOverlay,
  popOverlay,
  pushOverlay,
} from "../lib/overlayStack";

export interface SwissSelectOption<T extends string | number> {
  value: T;
  label: string;
}

export interface SwissSelectProps<T extends string | number> {
  value: T;
  options: readonly SwissSelectOption<T>[];
  onChange: (value: T) => void;
  ariaLabel: string;
  /** Shown when `value` does not match any option (default: "—") */
  placeholder?: string;
  size?: "md" | "sm";
  mono?: boolean;
  disabled?: boolean;
  className?: string;
}

interface MenuPosition {
  top?: number;
  bottom?: number;
  left: number;
  minWidth: number;
  maxHeight: number;
}

const VIEWPORT_MARGIN = 8;
const MENU_GAP = 4;
const MAX_MENU_HEIGHT = 320;

function computeMenuPosition(triggerRect: DOMRect): MenuPosition {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const spaceBelow = Math.max(0, vh - triggerRect.bottom - VIEWPORT_MARGIN - MENU_GAP);
  const spaceAbove = Math.max(0, triggerRect.top - VIEWPORT_MARGIN - MENU_GAP);
  const openUpward = spaceBelow < 160 && spaceAbove > spaceBelow;
  const availableHeight = openUpward ? spaceAbove : spaceBelow;
  const maxHeight = Math.max(0, Math.min(MAX_MENU_HEIGHT, Math.floor(vh * 0.5), availableHeight));

  const minWidth = Math.round(Math.min(260, Math.max(triggerRect.width, 96)));
  const maxLeft = Math.max(VIEWPORT_MARGIN, vw - minWidth - VIEWPORT_MARGIN);
  const left = Math.min(Math.max(VIEWPORT_MARGIN, triggerRect.left), maxLeft);

  if (openUpward) {
    return {
      bottom: Math.round(vh - triggerRect.top + MENU_GAP),
      left: Math.round(left),
      minWidth,
      maxHeight: Math.round(maxHeight),
    };
  }
  return {
    top: Math.round(triggerRect.bottom + MENU_GAP),
    left: Math.round(left),
    minWidth,
    maxHeight: Math.round(maxHeight),
  };
}

/**
 * Accessible Swiss custom combobox/listbox control (`rounded-[3px]` trigger + Portal `rounded-[6px]` menu).
 * Integrates with `overlayStack` so `Escape` closes only the menu (never leaking into a parent `ModalShell`),
 * avoids `overflow-hidden` clipping via `createPortal`, auto-flips within viewport bounds, and preserves
 * full keyboard navigation (`ArrowUp/Down`, `Home/End`, `Enter/Space`, `Escape`, `Tab`) and ARIA semantics.
 */
export function SwissSelect<T extends string | number>({
  value,
  options,
  onChange,
  ariaLabel,
  placeholder = "—",
  size = "md",
  mono = false,
  disabled = false,
  className = "",
}: SwissSelectProps<T>) {
  const [open, setOpen] = useState(false);
  const [highlightedIndex, setHighlightedIndex] = useState(-1);
  const [zIndex, setZIndex] = useState(BASE_OVERLAY_Z_INDEX);
  const [pos, setPos] = useState<MenuPosition | null>(null);

  const containerRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const optionRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const listboxId = useId();

  const selectedIndex = options.findIndex((opt) => opt.value === value);
  const selectedOption = selectedIndex >= 0 ? options[selectedIndex] : undefined;

  const updatePosition = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    if (rect.bottom < 0 || rect.top > window.innerHeight) {
      setOpen(false);
      return;
    }
    setPos(computeMenuPosition(rect));
  }, []);

  // Close or clamp highlight whenever disabled/options change dynamically while open.
  useEffect(() => {
    if (!open) return;
    if (disabled || options.length === 0) {
      setOpen(false);
      setHighlightedIndex(-1);
      return;
    }
    setHighlightedIndex((prev) =>
      prev < 0 ? 0 : Math.min(prev, options.length - 1)
    );
  }, [open, disabled, options.length]);

  // Register on overlayStack so Escape closes only this menu and never leaks to parent ModalShell.
  useLayoutEffect(() => {
    if (!open) return;
    const overlayId = Symbol("swiss-select");
    const assignedZ = pushOverlay(overlayId, () => menuRef.current);
    setZIndex(assignedZ);
    updatePosition();

    const onKeyDownCapture = (e: globalThis.KeyboardEvent) => {
      if (!isTopOverlay(overlayId)) return;
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        setOpen(false);
        triggerRef.current?.focus({ preventScroll: true });
        return;
      }
      if (e.key === "Tab") {
        // Close menu and keep focus on trigger so any parent ModalShell Tab trap remains intact.
        e.preventDefault();
        e.stopImmediatePropagation();
        setOpen(false);
        triggerRef.current?.focus({ preventScroll: true });
      }
    };

    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (
        containerRef.current?.contains(target) ||
        menuRef.current?.contains(target)
      ) {
        return;
      }
      setOpen(false);
    };

    const onBlur = () => setOpen(false);
    const onViewportChange = () => updatePosition();

    window.addEventListener("keydown", onKeyDownCapture, true);
    document.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("blur", onBlur);
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);

    return () => {
      window.removeEventListener("keydown", onKeyDownCapture, true);
      document.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("resize", onViewportChange);
      window.removeEventListener("scroll", onViewportChange, true);
      popOverlay(overlayId, menuRef.current);
    };
  }, [open, updatePosition]);

  // Keep keyboard-highlighted option visible inside scrollable long lists.
  useEffect(() => {
    if (!open || highlightedIndex < 0) return;
    const el = optionRefs.current[highlightedIndex];
    if (el && typeof el.scrollIntoView === "function") {
      el.scrollIntoView({ block: "nearest" });
    }
  }, [open, highlightedIndex]);

  const openMenu = () => {
    if (disabled || options.length === 0) return;
    setHighlightedIndex(selectedIndex >= 0 ? selectedIndex : 0);
    setOpen(true);
  };

  const commitSelection = (idx: number) => {
    if (disabled) return;
    const opt = options[idx];
    if (!opt) return;
    if (opt.value !== value) {
      onChange(opt.value);
    }
    setOpen(false);
    triggerRef.current?.focus({ preventScroll: true });
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLButtonElement>) => {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (disabled || options.length === 0) return;

    if (!open) {
      if (
        e.key === "ArrowDown" ||
        e.key === "ArrowUp" ||
        e.key === "Enter" ||
        e.key === " "
      ) {
        e.preventDefault();
        e.stopPropagation();
        openMenu();
      }
      return;
    }

    switch (e.key) {
      case "Escape":
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
        break;
      case "ArrowDown":
        e.preventDefault();
        e.stopPropagation();
        setHighlightedIndex((prev) => (prev < options.length - 1 ? prev + 1 : 0));
        break;
      case "ArrowUp":
        e.preventDefault();
        e.stopPropagation();
        setHighlightedIndex((prev) => (prev > 0 ? prev - 1 : options.length - 1));
        break;
      case "Home":
        e.preventDefault();
        e.stopPropagation();
        setHighlightedIndex(0);
        break;
      case "End":
        e.preventDefault();
        e.stopPropagation();
        setHighlightedIndex(options.length - 1);
        break;
      case "Enter":
      case " ":
        e.preventDefault();
        e.stopPropagation();
        if (highlightedIndex >= 0) {
          commitSelection(highlightedIndex);
        }
        break;
      case "Tab":
        setOpen(false);
        break;
    }
  };

  const triggerSizing =
    size === "sm"
      ? "h-7 px-2.5 text-[12px] min-w-[96px]"
      : "h-8 px-3 text-[12.5px] min-w-[168px]";

  const activeDescendantId =
    open && highlightedIndex >= 0 && highlightedIndex < options.length
      ? `${listboxId}-option-${highlightedIndex}`
      : undefined;

  return (
    <div ref={containerRef} className={`relative shrink-0 select-none ${className}`}>
      <button
        ref={triggerRef}
        type="button"
        role="combobox"
        disabled={disabled}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listboxId : undefined}
        aria-activedescendant={activeDescendantId}
        onClick={() => (open ? setOpen(false) : openMenu())}
        onKeyDown={handleKeyDown}
        className={`${triggerSizing} ${mono ? "font-mono tabular-nums" : ""} rounded-[3px] bg-[var(--swiss-surface-alt)] border ${
          open
            ? "border-[var(--swiss-rule-strong)]"
            : "border-[var(--swiss-rule)] hover:border-[var(--swiss-rule-strong)]"
        } text-[var(--swiss-ink)] flex items-center justify-between gap-2.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--swiss-focus-ring)] disabled:opacity-40 disabled:cursor-not-allowed transition-colors cursor-pointer`}
      >
        <span className={`truncate ${selectedOption ? "" : "text-[var(--swiss-ink-muted)]"}`}>
          {selectedOption ? selectedOption.label : placeholder}
        </span>
        <ChevronDown
          className={`w-3.5 h-3.5 text-[var(--swiss-ink-muted)] shrink-0 transition-transform duration-150 ${
            open ? "rotate-180 text-[var(--swiss-ink)]" : ""
          }`}
        />
      </button>

      {open &&
        pos &&
        typeof document !== "undefined" &&
        createPortal(
          <div
            ref={menuRef}
            id={listboxId}
            role="listbox"
            aria-label={ariaLabel}
            className="fixed max-w-[260px] py-1 rounded-[6px] border border-[var(--swiss-float-border)] bg-[var(--swiss-float-bg)] swiss-float overflow-y-auto"
            style={{
              zIndex,
              top: pos.top,
              bottom: pos.bottom,
              left: pos.left,
              minWidth: pos.minWidth,
              maxHeight: pos.maxHeight,
              backdropFilter: "blur(var(--swiss-float-blur))",
              WebkitBackdropFilter: "blur(var(--swiss-float-blur))",
            }}
          >
            {options.map((opt, idx) => {
              const isSelected = opt.value === value;
              const isHighlighted = idx === highlightedIndex;
              return (
                <button
                  key={String(opt.value)}
                  ref={(el) => {
                    optionRefs.current[idx] = el;
                  }}
                  id={`${listboxId}-option-${idx}`}
                  type="button"
                  role="option"
                  tabIndex={-1}
                  aria-selected={isSelected}
                  onMouseEnter={() => setHighlightedIndex(idx)}
                  onMouseDown={(e) => {
                    // Prevent trigger blur before click commits selection
                    e.preventDefault();
                  }}
                  onClick={() => commitSelection(idx)}
                  className={`w-full px-3 py-1.5 text-left flex items-center justify-between gap-3 transition-colors cursor-pointer ${
                    size === "sm" ? "text-[12px]" : "text-[12.5px]"
                  } ${mono ? "font-mono tabular-nums" : ""} ${
                    isHighlighted
                      ? "bg-[var(--swiss-hover)] text-[var(--swiss-ink)]"
                      : isSelected
                        ? "text-[var(--swiss-ink)]"
                        : "text-[var(--swiss-ink-secondary)]"
                  }`}
                >
                  <span className="truncate">{opt.label}</span>
                  <Check
                    className={`w-3.5 h-3.5 shrink-0 ${
                      isSelected ? "text-[var(--brand-signal)] opacity-100" : "opacity-0"
                    }`}
                  />
                </button>
              );
            })}
          </div>,
          document.body
        )}
    </div>
  );
}
