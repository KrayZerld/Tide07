import type { SwissSelectOption } from "../components/SwissSelect";

export type UiScale = 1 | 1.1 | 1.2;

export const UI_SCALE_OPTIONS: readonly SwissSelectOption<UiScale>[] = [
  { value: 1, label: "100% 标准" },
  { value: 1.1, label: "110% 舒适" },
  { value: 1.2, label: "120% 宽松" },
];

/**
 * Snap an arbitrary numeric scale factor to one of the supported WebView zoom presets (`1`, `1.1`, `1.2`).
 */
export function sanitizeUiScale(scale: number | undefined | null): UiScale {
  if (typeof scale !== "number" || !Number.isFinite(scale)) return 1;
  if (scale >= 1.15) return 1.2;
  if (scale >= 1.05) return 1.1;
  return 1;
}
