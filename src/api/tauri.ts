import { invokeTyped, isTauriRuntime, type ThemeMode, type UiScale } from "../shell";
import type { AppConfig, RuntimeSummary } from "../types";

export const api = {
  getConfig: () => invokeTyped<AppConfig>("get_app_config"),
  setTheme: (theme: ThemeMode) => invokeTyped<AppConfig>("set_theme", { theme }),
  setUiScale: (scale: UiScale) => invokeTyped<AppConfig>("set_ui_scale", { scale }),
  getRuntimeSummary: () => invokeTyped<RuntimeSummary>("get_runtime_summary"),
};

export { isTauriRuntime };
