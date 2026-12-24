import { invokeTyped, isTauriRuntime, type ThemeMode, type UiScale } from "../shell";
import type {
  AppConfig,
  ControllerSnapshot,
  ProxyGroupsResponse,
  ProxyMode,
  RuntimeSummary,
} from "../types";

export const api = {
  getConfig: () => invokeTyped<AppConfig>("get_app_config"),
  setTheme: (theme: ThemeMode) => invokeTyped<AppConfig>("set_theme", { theme }),
  setUiScale: (scale: UiScale) => invokeTyped<AppConfig>("set_ui_scale", { scale }),
  getRuntimeSummary: () => invokeTyped<RuntimeSummary>("get_runtime_summary"),
  getControllerState: () => invokeTyped<ControllerSnapshot>("get_controller_state"),
  importSubscription: (url: string) =>
    invokeTyped<ControllerSnapshot>("import_subscription", { url }),
  connectProxy: () => invokeTyped<ControllerSnapshot>("connect_proxy"),
  disconnectProxy: () => invokeTyped<ControllerSnapshot>("disconnect_proxy"),
  setProxyMode: (mode: ProxyMode) =>
    invokeTyped<ControllerSnapshot>("set_proxy_mode", { mode }),
  getProxyGroups: () => invokeTyped<ProxyGroupsResponse>("get_proxy_groups"),
  selectProxyNode: (group: string, proxy: string) =>
    invokeTyped<unknown>("select_proxy_node", { group, proxy }),
  startTrafficWatch: () => invokeTyped<void>("start_traffic_watch"),
  stopTrafficWatch: () => invokeTyped<void>("stop_traffic_watch"),
  startDelayTest: (proxies: string[], url?: string) =>
    invokeTyped<void>("start_delay_test", { proxies, url: url ?? null }),
  cancelDelayTest: () => invokeTyped<void>("cancel_delay_test"),
};

export { isTauriRuntime };
