import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { detectIsMacOS, isTauriRuntime } from "./tauriRuntime";

/**
 * Returns `true` when running on macOS with native overlay traffic lights enabled
 * (`decorations: true` + `titleBarStyle: "Overlay"`). Falls back to `false` when
 * decorations are disabled so custom `WindowControls` remain accessible.
 */
export function useNativeTrafficLights(): boolean {
  const isMac = detectIsMacOS();
  const [hasTrafficLights, setHasTrafficLights] = useState(
    () => isMac && isTauriRuntime()
  );

  useEffect(() => {
    if (!isMac || !isTauriRuntime()) {
      setHasTrafficLights(false);
      return;
    }

    let disposed = false;
    try {
      void getCurrentWindow()
        .isDecorated()
        .then((decorated) => {
          if (!disposed) setHasTrafficLights(decorated);
        })
        .catch(() => {
          if (!disposed) setHasTrafficLights(false);
        });
    } catch {
      setHasTrafficLights(false);
    }

    return () => {
      disposed = true;
    };
  }, [isMac]);

  return hasTrafficLights;
}
