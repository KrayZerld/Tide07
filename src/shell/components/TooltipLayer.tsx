import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

type TooltipSide = "top" | "bottom" | "left" | "right";

interface ActiveTooltip {
  target: HTMLElement;
  text: string;
  kbd: string | null;
  preferredSide: TooltipSide;
}

interface ComputedPosition {
  left: number;
  top: number;
  side: TooltipSide;
}

const SHOW_DELAY_MS = 220;
const EDGE_MARGIN_PX = 10;
const OFFSET_PX = 8;

function resolveTooltipTarget(node: EventTarget | null): HTMLElement | null {
  if (!(node instanceof Element)) return null;
  const el = node.closest<HTMLElement>("[data-tooltip]");
  if (!el) return null;
  const text = el.getAttribute("data-tooltip")?.trim();
  if (!text) return null;
  return el;
}

function parseSide(raw: string | null): TooltipSide {
  if (raw === "bottom" || raw === "left" || raw === "right") return raw;
  return "top";
}

function computeTooltipPosition(
  anchorRect: DOMRect,
  tipRect: DOMRect,
  preferredSide: TooltipSide
): ComputedPosition {
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  let side = preferredSide;
  if (side === "top" && anchorRect.top - tipRect.height - OFFSET_PX < EDGE_MARGIN_PX) {
    side = "bottom";
  } else if (
    side === "bottom" &&
    anchorRect.bottom + tipRect.height + OFFSET_PX > vh - EDGE_MARGIN_PX
  ) {
    side = "top";
  } else if (
    side === "left" &&
    anchorRect.left - tipRect.width - OFFSET_PX < EDGE_MARGIN_PX
  ) {
    side = "right";
  } else if (
    side === "right" &&
    anchorRect.right + tipRect.width + OFFSET_PX > vw - EDGE_MARGIN_PX
  ) {
    side = "left";
  }

  let left = 0;
  let top = 0;
  if (side === "top") {
    left = anchorRect.left + anchorRect.width / 2 - tipRect.width / 2;
    top = anchorRect.top - tipRect.height - OFFSET_PX;
  } else if (side === "bottom") {
    left = anchorRect.left + anchorRect.width / 2 - tipRect.width / 2;
    top = anchorRect.bottom + OFFSET_PX;
  } else if (side === "left") {
    left = anchorRect.left - tipRect.width - OFFSET_PX;
    top = anchorRect.top + anchorRect.height / 2 - tipRect.height / 2;
  } else {
    left = anchorRect.right + OFFSET_PX;
    top = anchorRect.top + anchorRect.height / 2 - tipRect.height / 2;
  }

  left = Math.max(EDGE_MARGIN_PX, Math.min(vw - tipRect.width - EDGE_MARGIN_PX, left));
  top = Math.max(EDGE_MARGIN_PX, Math.min(vh - tipRect.height - EDGE_MARGIN_PX, top));

  return { left, top, side };
}

/**
 * Global zero-wrapper Swiss Portal Tooltip layer.
 * Reads `data-tooltip`, optional `data-tooltip-kbd` & `data-tooltip-side` via event delegation.
 */
export function TooltipLayer() {
  const [active, setActive] = useState<ActiveTooltip | null>(null);
  const [pos, setPos] = useState<ComputedPosition | null>(null);
  const tipRef = useRef<HTMLDivElement | null>(null);
  const timerRef = useRef<number | null>(null);
  const pendingTargetRef = useRef<HTMLElement | null>(null);
  const activeTargetRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const clearTimer = () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
    };

    const hide = () => {
      clearTimer();
      pendingTargetRef.current = null;
      if (activeTargetRef.current !== null) {
        activeTargetRef.current = null;
        setActive(null);
        setPos(null);
      }
    };

    const showFor = (el: HTMLElement, immediate: boolean) => {
      const text = el.getAttribute("data-tooltip")?.trim();
      if (!text) {
        hide();
        return;
      }
      const kbd = el.getAttribute("data-tooltip-kbd")?.trim() || null;
      const preferredSide = parseSide(el.getAttribute("data-tooltip-side"));

      if (activeTargetRef.current === el) {
        setActive((prev) =>
          prev &&
          prev.target === el &&
          prev.text === text &&
          prev.kbd === kbd &&
          prev.preferredSide === preferredSide
            ? prev
            : { target: el, text, kbd, preferredSide }
        );
        return;
      }

      if (!immediate && pendingTargetRef.current === el && timerRef.current !== null) {
        return;
      }

      clearTimer();
      pendingTargetRef.current = el;

      const commit = () => {
        timerRef.current = null;
        if (!el.isConnected) {
          hide();
          return;
        }
        const latestText = el.getAttribute("data-tooltip")?.trim();
        if (!latestText) {
          hide();
          return;
        }
        const latestKbd = el.getAttribute("data-tooltip-kbd")?.trim() || null;
        const latestSide = parseSide(el.getAttribute("data-tooltip-side"));
        activeTargetRef.current = el;
        setActive({
          target: el,
          text: latestText,
          kbd: latestKbd,
          preferredSide: latestSide,
        });
      };

      if (immediate || activeTargetRef.current !== null) {
        commit();
      } else {
        timerRef.current = window.setTimeout(commit, SHOW_DELAY_MS);
      }
    };

    const onPointerOver = (e: PointerEvent) => {
      if (e.buttons !== 0) {
        hide();
        return;
      }
      const target = resolveTooltipTarget(e.target);
      if (!target) {
        if (pendingTargetRef.current || activeTargetRef.current) {
          hide();
        }
        return;
      }
      showFor(target, false);
    };

    const onPointerOut = (e: PointerEvent) => {
      const fromTarget = resolveTooltipTarget(e.target);
      const toTarget = resolveTooltipTarget(e.relatedTarget);
      if (fromTarget && fromTarget !== toTarget && !toTarget) {
        hide();
      }
    };

    const onFocusIn = (e: FocusEvent) => {
      const target = resolveTooltipTarget(e.target);
      if (target && target.matches(":focus-visible")) {
        showFor(target, true);
      }
    };

    const onFocusOut = () => hide();
    const onPointerDown = () => hide();
    const onScroll = () => hide();
    const onBlur = () => hide();
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" || e.key === "Enter" || e.key === " " || e.ctrlKey || e.metaKey) {
        hide();
      }
    };

    document.addEventListener("pointerover", onPointerOver, true);
    document.addEventListener("pointerout", onPointerOut, true);
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("focusin", onFocusIn, true);
    document.addEventListener("focusout", onFocusOut, true);
    document.addEventListener("scroll", onScroll, true);
    window.addEventListener("blur", onBlur);
    window.addEventListener("resize", hide);
    window.addEventListener("keydown", onKeyDown, true);

    return () => {
      clearTimer();
      document.removeEventListener("pointerover", onPointerOver, true);
      document.removeEventListener("pointerout", onPointerOut, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("focusin", onFocusIn, true);
      document.removeEventListener("focusout", onFocusOut, true);
      document.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("resize", hide);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, []);

  useLayoutEffect(() => {
    if (!active || !tipRef.current) {
      setPos(null);
      return;
    }
    if (!active.target.isConnected) {
      activeTargetRef.current = null;
      setActive(null);
      setPos(null);
      return;
    }
    const anchorRect = active.target.getBoundingClientRect();
    const tipRect = tipRef.current.getBoundingClientRect();
    setPos(computeTooltipPosition(anchorRect, tipRect, active.preferredSide));
  }, [active]);

  if (!active || typeof document === "undefined") return null;

  return createPortal(
    <div
      ref={tipRef}
      role="tooltip"
      className="tooltip-enter pointer-events-none fixed z-[120] max-w-[280px] px-2.5 py-1.5 rounded-[3px] border border-[var(--swiss-float-border)] bg-[var(--swiss-float-bg)] text-[11.5px] text-[var(--swiss-ink)] swiss-float flex items-center gap-2 leading-snug select-none"
      style={
        pos
          ? {
              left: Math.round(pos.left),
              top: Math.round(pos.top),
              backdropFilter: "blur(var(--swiss-float-blur))",
              WebkitBackdropFilter: "blur(var(--swiss-float-blur))",
            }
          : { left: -9999, top: -9999, opacity: 0 }
      }
    >
      <span className="break-words">{active.text}</span>
      {active.kbd && <kbd className="swiss-kbd shrink-0">{active.kbd}</kbd>}
    </div>,
    document.body
  );
}
