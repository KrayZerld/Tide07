import { useLayoutEffect, useRef } from "react";
import { APP_META } from "../../app.meta";

export type ThemeMode = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

export const THEME_CYCLE_ORDER: readonly ThemeMode[] = ["system", "light", "dark"];
const THEME_CACHE_KEY = `${APP_META.code}:theme-mode`;

export function readCachedThemeMode(): ThemeMode {
  try {
    if (typeof localStorage === "undefined") return "system";
    const cached = localStorage.getItem(THEME_CACHE_KEY);
    return cached === "light" || cached === "dark" || cached === "system"
      ? cached
      : "system";
  } catch {
    return "system";
  }
}

export function writeCachedThemeMode(mode: ThemeMode): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(THEME_CACHE_KEY, mode);
  } catch {
    // Ignore storage quota or restricted context errors
  }
}

export function nextThemeMode(mode: ThemeMode): ThemeMode {
  switch (mode) {
    case "system":
      return "light";
    case "light":
      return "dark";
    case "dark":
      return "system";
  }
}

export function formatThemeLabel(mode: ThemeMode, resolved: ResolvedTheme): string {
  const resolvedLabel = resolved === "dark" ? "深色" : "浅色";
  switch (mode) {
    case "system":
      return `跟随系统（${resolvedLabel}）`;
    case "light":
      return "浅色模式";
    case "dark":
      return "深色模式";
  }
}

export function getSystemTheme(): ResolvedTheme {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return "light";
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function resolveTheme(
  mode: ThemeMode,
  surfacePreset: "dual" | "darkroom" = APP_META.surfacePreset
): ResolvedTheme {
  if (surfacePreset === "darkroom") return "dark";
  if (mode === "light" || mode === "dark") return mode;
  return getSystemTheme();
}

export function applyThemeAttr(
  resolved: ResolvedTheme,
  surfacePreset: "dual" | "darkroom" = APP_META.surfacePreset
): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.setAttribute("data-theme", surfacePreset === "darkroom" ? "dark" : resolved);
  if (surfacePreset === "darkroom") {
    root.setAttribute("data-surface", "darkroom");
  } else {
    root.removeAttribute("data-surface");
  }
}

export function useThemeSync(
  themeMode: ThemeMode,
  onResolvedChange?: (resolved: ResolvedTheme) => void
): void {
  const onResolvedChangeRef = useRef(onResolvedChange);
  useLayoutEffect(() => {
    onResolvedChangeRef.current = onResolvedChange;
  }, [onResolvedChange]);

  useLayoutEffect(() => {
    const preset = APP_META.surfacePreset;
    const sync = () => {
      const next = resolveTheme(themeMode, preset);
      applyThemeAttr(next, preset);
      onResolvedChangeRef.current?.(next);
    };

    sync();

    if (
      preset === "darkroom" ||
      typeof window === "undefined" ||
      typeof window.matchMedia !== "function"
    ) {
      return;
    }

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  }, [themeMode]);
}
