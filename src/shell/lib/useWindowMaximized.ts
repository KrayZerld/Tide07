import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriRuntime } from "./tauriRuntime";

/**
 * Tracks the current Tauri window maximize state with StrictMode-safe async cleanup
 * and 120ms resize debouncing to avoid IPC storms while dragging window edges.
 */
export function useWindowMaximized(enabled = true): boolean {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!enabled || !isTauriRuntime()) {
      setMaximized(false);
      return;
    }

    let disposed = false;
    let unlisten: (() => void) | null = null;
    let resizeTimer: number | null = null;

    try {
      const win = getCurrentWindow();
      void win
        .isMaximized()
        .then((val) => {
          if (!disposed) setMaximized(val);
        })
        .catch(() => {});

      void win
        .onResized(() => {
          if (disposed) return;
          if (resizeTimer !== null) {
            window.clearTimeout(resizeTimer);
          }
          resizeTimer = window.setTimeout(() => {
            resizeTimer = null;
            void win
              .isMaximized()
              .then((val) => {
                if (!disposed) setMaximized(val);
              })
              .catch(() => {});
          }, 120);
        })
        .then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlisten = fn;
          }
        })
        .catch(() => {});
    } catch {
      // Ignore outside Tauri runtime
    }

    return () => {
      disposed = true;
      if (resizeTimer !== null) {
        window.clearTimeout(resizeTimer);
        resizeTimer = null;
      }
      if (unlisten) {
        unlisten();
        unlisten = null;
      }
    };
  }, [enabled]);

  return maximized;
}
