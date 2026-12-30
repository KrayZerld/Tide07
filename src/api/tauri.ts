import { invokeTyped, isTauriRuntime, type ThemeMode, type UiScale } from "../shell";
import type {
  AppConfig,
  AppUpdateInfo,
  AutoRefreshConfig,
  AutostartStatus,
  ControllerSnapshot,
  ExitIpReport,
  GeoAssetsStatus,
  GeoUpdateResult,
  PersonalRuleAction,
  ProxyGroupsResponse,
  ProxyMode,
  RuntimeSummary,
  ServiceConnectivityReport,
  ServicePresetsResponse,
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
  startConnectionWatch: () => invokeTyped<void>("start_connection_watch"),
  stopConnectionWatch: () => invokeTyped<void>("stop_connection_watch"),
  closeConnections: (ids?: string[], all?: boolean) =>
    invokeTyped<void>("close_connections", { ids: ids ?? null, all: all ?? false }),
  toggleFavoriteNode: (nodeName: string) =>
    invokeTyped<ControllerSnapshot>("toggle_favorite_node", { nodeName }),
  startDelayTest: (proxies: string[], url?: string, runId?: number) =>
    invokeTyped<number>("start_delay_test", {
      proxies,
      url: url ?? null,
      runId: runId ?? null,
    }),
  cancelDelayTest: () => invokeTyped<void>("cancel_delay_test"),
  getAutostartStatus: () => invokeTyped<AutostartStatus>("get_autostart_status"),
  setAutostartEnabled: (enabled: boolean) =>
    invokeTyped<AutostartStatus>("set_autostart_enabled", { enabled }),
  setSilentStartEnabled: (enabled: boolean) =>
    invokeTyped<ControllerSnapshot>("set_silent_start_enabled", { enabled }),
  getGeoStatus: () => invokeTyped<GeoAssetsStatus>("get_geo_status"),
  updateGeoAssets: () => invokeTyped<GeoUpdateResult>("update_geo_assets"),
  probeExitIpInfo: (runId: number) =>
    invokeTyped<ExitIpReport>("probe_exit_ip_info", { runId }),
  probeServicesStatus: (runId: number) =>
    invokeTyped<ServiceConnectivityReport>("probe_services_status", { runId }),
  getServicePresets: () => invokeTyped<ServicePresetsResponse>("get_service_presets"),
  setServiceCheckIds: (ids: string[]) =>
    invokeTyped<string[]>("set_service_check_ids", { ids }),
  setIpv6Enabled: (enabled: boolean) =>
    invokeTyped<ControllerSnapshot>("set_ipv6_enabled", { enabled }),
  setPersonalRules: (directRules: string[], proxyRules: string[]) =>
    invokeTyped<ControllerSnapshot>("set_personal_rules", { directRules, proxyRules }),
  addPersonalRule: (entry: string, action: PersonalRuleAction) =>
    invokeTyped<ControllerSnapshot>("add_personal_rule", { entry, action }),
  checkAppUpdate: () => invokeTyped<AppUpdateInfo>("check_app_update"),
  openReleaseUrl: (url: string) => invokeTyped<void>("open_release_url", { url }),
};

export { isTauriRuntime };
