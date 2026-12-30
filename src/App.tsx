import { useEffect, useMemo } from "react";
import {
  Activity,
  Database,
  Globe,
  Info,
  Link2,
  Power,
  RefreshCw,
  ScrollText,
  Server,
  Settings,
} from "lucide-react";
import { APP_META } from "./app.meta";
import { ConsoleChannel } from "./features/tide/ConsoleChannel";
import { LogsChannel } from "./features/tide/LogsChannel";
import { ProfilesChannel } from "./features/tide/ProfilesChannel";
import { ProxiesChannel } from "./features/tide/ProxiesChannel";
import { SettingsChannel } from "./features/tide/SettingsChannel";
import { PRIMARY_CHANNELS, TideMasthead } from "./features/tide/TideMasthead";
import {
  ColophonPage,
  CommandPalette,
  ToastViewport,
  TooltipLayer,
  useGlobalShortcuts,
  useThemeSync,
  type CommandPaletteItem,
} from "./shell";
import { useAppStore } from "./store/useAppStore";

export function App() {
  const channel = useAppStore((s) => s.channel);
  const commandPaletteOpen = useAppStore((s) => s.commandPaletteOpen);
  const controller = useAppStore((s) => s.controller);
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);

  const bootstrap = useAppStore((s) => s.bootstrap);
  const bindBackendEvents = useAppStore((s) => s.bindBackendEvents);
  const navigate = useAppStore((s) => s.navigate);
  const goBack = useAppStore((s) => s.goBack);
  const goForward = useAppStore((s) => s.goForward);
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const toggleConnection = useAppStore((s) => s.toggleConnection);
  const refreshSubscription = useAppStore((s) => s.refreshSubscription);
  const probeDiagnostics = useAppStore((s) => s.probeDiagnostics);
  const updateGeoAssets = useAppStore((s) => s.updateGeoAssets);

  // Enforce permanent Darkroom surface preset (like Lumi33 / Aria01)
  useThemeSync("dark");

  useEffect(() => {
    void bootstrap();
    let cleanup: (() => void) | undefined;
    let active = true;
    void bindBackendEvents().then((unlisten) => {
      if (active) {
        cleanup = unlisten;
      } else {
        unlisten();
      }
    });
    return () => {
      active = false;
      cleanup?.();
    };
  }, [bootstrap, bindBackendEvents]);

  useGlobalShortcuts({
    onCommandPalette: () =>
      setCommandPaletteOpen(!useAppStore.getState().commandPaletteOpen),
    onSettings: () => navigate("settings"),
    onChannelIndex: (idx) => {
      const target = PRIMARY_CHANNELS[idx];
      if (target) navigate(target.id);
    },
    channelCount: PRIMARY_CHANNELS.length,
    onBack: goBack,
    onForward: goForward,
  });

  const isRunning = controller?.engineState === "running";
  const isMobile =
    runtimeSummary?.platform === "android" || runtimeSummary?.platform === "ios";

  const commandItems = useMemo<CommandPaletteItem[]>(() => {
    return [
      {
        id: "nav-console",
        group: "频道导航",
        label: "01 CONSOLE · 控制台",
        shortcut: "Ctrl+1",
        icon: <Activity className="w-3.5 h-3.5" />,
        run: () => navigate("console"),
      },
      {
        id: "nav-proxies",
        group: "频道导航",
        label: "02 PROXIES · 代理节点",
        shortcut: "Ctrl+2",
        icon: <Server className="w-3.5 h-3.5" />,
        run: () => navigate("proxies"),
      },
      {
        id: "nav-profiles",
        group: "频道导航",
        label: "03 PROFILES · 订阅配置",
        shortcut: "Ctrl+3",
        icon: <Link2 className="w-3.5 h-3.5" />,
        run: () => navigate("profiles"),
      },
      {
        id: "nav-logs",
        group: "频道导航",
        label: "04 CONNECTIONS · 连接",
        shortcut: "Ctrl+4",
        icon: <ScrollText className="w-3.5 h-3.5" />,
        run: () => navigate("logs"),
      },
      {
        id: "nav-configs",
        group: "频道导航",
        label: "05 CONFIGS · 系统配置",
        shortcut: "Ctrl+5",
        icon: <Settings className="w-3.5 h-3.5" />,
        run: () => navigate("settings"),
      },
      {
        id: "act-toggle-proxy",
        group: "快捷操作",
        label: isMobile
          ? isRunning
            ? "断开 VPN 代理隧道"
            : "开启 VPN 代理隧道"
          : isRunning
            ? "断开代理并恢复系统设置"
            : "连接代理并接管系统代理",
        icon: <Power className="w-3.5 h-3.5" />,
        run: () => {
          void toggleConnection();
        },
      },
      {
        id: "act-probe-diag",
        group: "快捷操作",
        label: "重新探测当前 IP 与常用服务连通性",
        icon: <Globe className="w-3.5 h-3.5" />,
        run: () => {
          navigate("console");
          void probeDiagnostics();
        },
      },
      {
        id: "act-update-geo",
        group: "快捷操作",
        label: "在线更新路由资源（MMDB + GeoSite + Ruleset）",
        icon: <Database className="w-3.5 h-3.5" />,
        run: () => {
          void updateGeoAssets();
        },
      },
      {
        id: "act-refresh-sub",
        group: "快捷操作",
        label: "刷新已保存订阅",
        icon: <RefreshCw className="w-3.5 h-3.5" />,
        run: () => {
          navigate("profiles");
          void refreshSubscription();
        },
      },
      {
        id: "sys-about",
        group: "系统",
        label: `关于 ${APP_META.brandWord} / ${APP_META.code}（Colophon）`,
        icon: <Info className="w-3.5 h-3.5" />,
        run: () => navigate("about"),
      },
    ];
  }, [
    isMobile,
    isRunning,
    navigate,
    probeDiagnostics,
    refreshSubscription,
    toggleConnection,
    updateGeoAssets,
  ]);

  return (
    <div className="w-screen h-screen flex flex-col overflow-hidden bg-[var(--swiss-bg)] text-[var(--swiss-ink)] border border-[var(--swiss-rule)]">
      <TideMasthead />

      {/* Full-Canvas No-Bottom-Bar Darkroom Stage */}
      <main className="flex-1 min-h-0 overflow-hidden">
        {channel === "console" && <ConsoleChannel />}
        {channel === "proxies" && <ProxiesChannel />}
        {channel === "profiles" && <ProfilesChannel />}
        {channel === "logs" && <LogsChannel />}
        {channel === "settings" && <SettingsChannel />}
        {channel === "about" && <ColophonPage maxWidthClassName="max-w-[1440px]" />}
      </main>

      <CommandPalette
        open={commandPaletteOpen}
        onClose={() => setCommandPaletteOpen(false)}
        items={commandItems}
      />
      <ToastViewport bottomClassName="bottom-4" />
      <TooltipLayer />
    </div>
  );
}

export default App;
