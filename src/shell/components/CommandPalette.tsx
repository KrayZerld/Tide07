import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Search } from "lucide-react";
import { formatError } from "../lib/tauriRuntime";
import {
  BASE_OVERLAY_Z_INDEX,
  ensureOverlayFocusTracker,
  isTopOverlay,
  popOverlay,
  pushOverlay,
} from "../lib/overlayStack";
import { useToastStore } from "../lib/useToastStore";

export interface CommandPaletteItem {
  id: string;
  group: string;
  label: string;
  sublabel?: string;
  keywords?: string;
  shortcut?: string;
  icon?: ReactNode;
  run: () => void | Promise<void>;
}

export interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  items: CommandPaletteItem[];
  /** Optional external / async search items prepended or appended without local filtering */
  asyncItems?: CommandPaletteItem[];
  onQueryChange?: (query: string) => void;
  loading?: boolean;
  placeholder?: string;
  emptyText?: string;
}

export function filterCommandItems(
  items: CommandPaletteItem[],
  query: string
): CommandPaletteItem[] {
  const q = query.trim().toLowerCase();
  if (!q) return items;
  return items.filter(
    (item) =>
      item.label.toLowerCase().includes(q) ||
      item.group.toLowerCase().includes(q) ||
      (item.sublabel?.toLowerCase().includes(q) ?? false) ||
      (item.keywords?.toLowerCase().includes(q) ?? false)
  );
}

export interface GroupedCommandEntry {
  item: CommandPaletteItem;
  index: number;
}

export function groupCommandItems(items: CommandPaletteItem[]): {
  grouped: [string, GroupedCommandEntry[]][];
  orderedItems: CommandPaletteItem[];
} {
  const map = new Map<string, CommandPaletteItem[]>();
  for (const item of items) {
    const list = map.get(item.group) ?? [];
    list.push(item);
    map.set(item.group, list);
  }
  const orderedItems: CommandPaletteItem[] = [];
  const grouped: [string, GroupedCommandEntry[]][] = [];
  for (const [groupName, list] of map.entries()) {
    const entries = list.map((item) => {
      const index = orderedItems.length;
      orderedItems.push(item);
      return { item, index };
    });
    grouped.push([groupName, entries]);
  }
  return { grouped, orderedItems };
}

const EMPTY_ITEMS: CommandPaletteItem[] = [];

/**
 * Zero-dependency Swiss Command Palette (`Ctrl+K`).
 * Supports grouped commands, keyboard navigation, shortcut `.swiss-kbd` badges,
 * and optional async backend search results via `asyncItems` + `onQueryChange`.
 */
export function CommandPalette({
  open,
  onClose,
  items,
  asyncItems = EMPTY_ITEMS,
  onQueryChange,
  loading = false,
  placeholder = "输入命令或搜索关键词…",
  emptyText = "未找到匹配项",
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const [zIndex, setZIndex] = useState(BASE_OVERLAY_Z_INDEX);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const onQueryChangeRef = useRef(onQueryChange);
  const onCloseRef = useRef(onClose);
  const wasOpenRef = useRef(false);
  const orderedItemsRef = useRef<CommandPaletteItem[]>([]);
  const cursorRef = useRef(0);
  const executeRef = useRef<(item: CommandPaletteItem | undefined) => void>(() => {});

  useEffect(() => {
    ensureOverlayFocusTracker();
  }, []);

  useEffect(() => {
    onQueryChangeRef.current = onQueryChange;
  }, [onQueryChange]);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  const execute = useCallback((item: CommandPaletteItem | undefined) => {
    if (!item) return;
    onCloseRef.current();
    try {
      void Promise.resolve(item.run()).catch((err) => {
        useToastStore
          .getState()
          .pushToast("error", formatError(err, `执行「${item.label}」失败`).message);
      });
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, `执行「${item.label}」失败`).message);
    }
  }, []);

  useEffect(() => {
    if (!open) {
      setQuery("");
      setCursor(0);
      if (wasOpenRef.current) {
        wasOpenRef.current = false;
        onQueryChangeRef.current?.("");
      }
      return;
    }
    wasOpenRef.current = true;
  }, [open]);

  useEffect(() => {
    if (!open) return;
    onQueryChangeRef.current?.(query);
  }, [open, query]);

  const combined = useMemo(() => {
    const localFiltered = filterCommandItems(items, query);
    return [...asyncItems, ...localFiltered];
  }, [asyncItems, items, query]);

  const { grouped, orderedItems } = useMemo(() => groupCommandItems(combined), [combined]);
  const safeCursor =
    orderedItems.length === 0 ? 0 : Math.min(cursor, orderedItems.length - 1);

  useLayoutEffect(() => {
    orderedItemsRef.current = orderedItems;
    cursorRef.current = safeCursor;
    executeRef.current = execute;
  }, [execute, orderedItems, safeCursor]);

  useLayoutEffect(() => {
    if (!open) return;
    const dialogEl = dialogRef.current;
    const overlayId = Symbol("command-palette");
    const assignedZIndex = pushOverlay(overlayId, () => inputRef.current ?? dialogRef.current);
    setZIndex(assignedZIndex);
    inputRef.current?.focus();

    const onKeyDown = (e: KeyboardEvent) => {
      if (!isTopOverlay(overlayId)) return;
      if (e.isComposing || e.keyCode === 229) return;
      const noMods = !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        onCloseRef.current();
      } else if (e.key === "Tab") {
        e.preventDefault();
        e.stopImmediatePropagation();
        inputRef.current?.focus();
      } else if (e.key === "ArrowDown" && noMods) {
        e.preventDefault();
        e.stopImmediatePropagation();
        const len = orderedItemsRef.current.length;
        setCursor((c) => (len === 0 ? 0 : (Math.min(c, len - 1) + 1) % len));
      } else if (e.key === "ArrowUp" && noMods) {
        e.preventDefault();
        e.stopImmediatePropagation();
        const len = orderedItemsRef.current.length;
        setCursor((c) => (len === 0 ? 0 : (Math.min(c, len - 1) - 1 + len) % len));
      } else if (e.key === "Enter" && noMods) {
        e.preventDefault();
        e.stopImmediatePropagation();
        executeRef.current(orderedItemsRef.current[cursorRef.current]);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      popOverlay(overlayId, dialogEl);
    };
  }, [open]);

  useEffect(() => {
    setCursor(0);
  }, [query, asyncItems, orderedItems.length]);

  useEffect(() => {
    itemRefs.current[safeCursor]?.scrollIntoView({ block: "nearest" });
  }, [safeCursor]);

  if (!open || typeof document === "undefined") return null;

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label="全局命令面板"
      style={{ zIndex }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className="fixed inset-0 bg-black/35 flex items-start justify-center pt-[12vh] px-4"
    >
      <div
        ref={dialogRef}
        className="swiss-modal modal-enter w-[clamp(420px,46vw,680px)] max-w-[calc(100vw-2rem)] overflow-hidden flex flex-col"
      >
        {/* Search Bar */}
        <div className="h-11 px-3.5 border-b border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex items-center gap-2.5 shrink-0">
          <Search className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)] shrink-0" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={placeholder}
            className="flex-1 bg-transparent text-[13px] text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)]"
          />
          {loading && (
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--swiss-ink-muted)]">
              SEARCHING
            </span>
          )}
          <kbd className="swiss-kbd">ESC</kbd>
        </div>

        {/* Grouped Command List */}
        <div className="max-h-[56vh] overflow-y-auto py-1.5">
          {orderedItems.length === 0 ? (
            <div className="py-10 text-center font-mono text-xs text-[var(--swiss-ink-muted)]">
              {emptyText}
            </div>
          ) : (
            grouped.map(([groupName, entries]) => (
              <div key={groupName} className="mb-1 last:mb-0">
                <div className="px-3.5 pt-2 pb-1 swiss-mono-label">{groupName}</div>
                {entries.map(({ item, index }) => {
                  const active = index === safeCursor;
                  return (
                    <button
                      key={item.id}
                      ref={(el) => {
                        itemRefs.current[index] = el;
                      }}
                      type="button"
                      tabIndex={-1}
                      onMouseEnter={() => setCursor(index)}
                      onClick={() => execute(item)}
                      className={`w-full px-3.5 py-2 flex items-center justify-between gap-3 text-left transition-colors cursor-pointer ${
                        active
                          ? "bg-[var(--swiss-hover)] text-[var(--swiss-ink)]"
                          : "text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-surface)]"
                      }`}
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        {item.icon && (
                          <span className="w-4 h-4 flex items-center justify-center shrink-0 text-[var(--swiss-ink-muted)]">
                            {item.icon}
                          </span>
                        )}
                        <div className="min-w-0">
                          <div className="text-[13px] font-medium text-[var(--swiss-ink)] truncate">
                            {item.label}
                          </div>
                          {item.sublabel && (
                            <div className="font-mono text-[11px] text-[var(--swiss-ink-muted)] truncate">
                              {item.sublabel}
                            </div>
                          )}
                        </div>
                      </div>
                      {item.shortcut && (
                        <kbd className="swiss-kbd shrink-0">{item.shortcut}</kbd>
                      )}
                    </button>
                  );
                })}
              </div>
            ))
          )}
        </div>

        {/* Footer Hints */}
        <div className="h-8 px-3.5 border-t border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex items-center justify-between text-[11px] text-[var(--swiss-ink-muted)] select-none shrink-0">
          <div className="flex items-center gap-3">
            <span className="flex items-center gap-1">
              <kbd className="swiss-kbd">↑</kbd>
              <kbd className="swiss-kbd">↓</kbd>
              <span>选择</span>
            </span>
            <span className="flex items-center gap-1">
              <kbd className="swiss-kbd">↵</kbd>
              <span>执行</span>
            </span>
          </div>
          <span className="font-mono text-[10.5px]">{orderedItems.length} ITEMS</span>
        </div>
      </div>
    </div>,
    document.body
  );
}
