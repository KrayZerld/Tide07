import { useEffect, useState } from "react";

function prefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Mounts an overlay/drawer immediately when `open` turns true, flips `visible` on the next
 * animation frame for CSS transitions, and unmounts after `exitMs` once closed.
 * Respects `prefers-reduced-motion: reduce` by skipping delayed exit unmounting.
 */
export function useAnimatedPresence(open: boolean, exitMs = 220) {
  const [shouldRender, setShouldRender] = useState(open);
  const [visible, setVisible] = useState(open);

  useEffect(() => {
    if (open) {
      setShouldRender(true);
      if (prefersReducedMotion()) {
        setVisible(true);
        return;
      }
      let raf2: number | null = null;
      const raf1 = window.requestAnimationFrame(() => {
        raf2 = window.requestAnimationFrame(() => {
          setVisible(true);
        });
      });
      return () => {
        window.cancelAnimationFrame(raf1);
        if (raf2 !== null) window.cancelAnimationFrame(raf2);
      };
    }

    setVisible(false);
    if (prefersReducedMotion() || exitMs <= 0) {
      setShouldRender(false);
      return;
    }

    const timer = window.setTimeout(() => {
      setShouldRender(false);
    }, exitMs);
    return () => window.clearTimeout(timer);
  }, [open, exitMs]);

  return { shouldRender, visible };
}
