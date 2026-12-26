import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { APP_META } from "../../app.meta";
import { isTauriRuntime } from "./tauriRuntime";

/**
 * Reads the runtime application version from Tauri when running in the desktop shell,
 * falling back to `APP_META.version` (or an explicit fallback) in browser/dev previews.
 */
export function useAppVersion(fallback = APP_META.version): string {
  const [version, setVersion] = useState(fallback);

  useEffect(() => {
    setVersion(fallback);
    if (!isTauriRuntime()) return;

    let alive = true;
    void getVersion()
      .then((v) => {
        if (alive && v) setVersion(v);
      })
      .catch(() => {});

    return () => {
      alive = false;
    };
  }, [fallback]);

  return version;
}
