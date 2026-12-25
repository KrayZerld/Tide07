import { invokeTyped, isTauriRuntime, type ThemeMode, type UiScale } from "../shell";
import type {
  AppConfig,
  AutoRefreshConfig,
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
  importSubscription: (url: string, name?: string) =>
    invokeTyped<ControllerSnapshot>("import_subscription", {
      url,
      name: name?.trim() ? name.trim() : null,
    }),
  refreshSubscription: () => invokeTyped<ControllerSnapshot>("refresh_subscription"),
  refreshProfile: (id: string) => invokeTyped<ControllerSnapshot>("refresh_profile", { id }),
  switchProfile: (id: string) => invokeTyped<ControllerSnapshot>("switch_profile", { id }),
  renameProfile: (id: string, name: string) =>
    invokeTyped<ControllerSnapshot>("rename_profile", { id, name }),
  deleteProfile: (id: string) => invokeTyped<ControllerSnapshot>("delete_profile", { id }),
  setPoolMode: (enabled: boolean) =>
    invokeTyped<ControllerSnapshot>("set_pool_mode", { enabled }),
  setProfilePoolEnabled: (id: string, enabled: boolean) =>
    invokeTyped<ControllerSnapshot>("set_profile_pool_enabled", { id, enabled }),
  setAutoRefresh: (config: AutoRefreshConfig) =>
    invokeTyped<ControllerSnapshot>("set_auto_refresh", { config }),
  connectProxy: () => invokeTyped<ControllerSnapshot>("connect_proxy"),
  disconnectProxy: () => invokeTyped<ControllerSnapshot>("disconnect_proxy"),
  setProxyMode: (mode: ProxyMode) =>
    invokeTyped<ControllerSnapshot>("set_proxy_mode", { mode }),
  getProxyGroups: () => invokeTyped<ProxyGroupsResponse>("get_proxy_groups"),
  selectProxyNode: (group: string, proxy: string) =>
    invokeTyped<unknown>("select_proxy_node", { group, proxy }),
  startTrafficWatch: () => invokeTyped<void>("start_traffic_watch"),
  stopTrafficWatch: () => invokeTyped<void>("stop_traffic_watch"),
  startLogWatch: () => invokeTyped<void>("start_log_watch"),
  stopLogWatch: () => invokeTyped<void>("stop_log_watch"),
  startDelayTest: (proxies: string[], url?: string, runId?: number) =>
    invokeTyped<number>("start_delay_test", {
      proxies,
      url: url ?? null,
      runId: runId ?? null,
    }),
  cancelDelayTest: () => invokeTyped<void>("cancel_delay_test"),
};

export { isTauriRuntime };
