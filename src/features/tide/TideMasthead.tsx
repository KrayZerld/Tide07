import { useShallow } from "zustand/react/shallow";
import { ChannelMasthead, type ChannelItem } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type { TideChannel } from "../../types";

export const PRIMARY_CHANNELS: readonly (ChannelItem<TideChannel> & {
  titleCn: string;
})[] = [
  {
    index: "01",
    label: "CONSOLE",
    id: "console",
    titleCn: "控制台",
    tooltip: "控制台 · 连接开关与实时速率",
  },
  {
    index: "02",
    label: "PROXIES",
    id: "proxies",
    titleCn: "代理节点",
    tooltip: "代理 · 策略组与节点延迟测速",
  },
  {
    index: "03",
    label: "PROFILES",
    id: "profiles",
    titleCn: "订阅配置",
    tooltip: "订阅 · 多订阅聚合与静默刷新",
  },
  {
    index: "04",
    label: "CONNECTIONS",
    id: "logs",
    titleCn: "连接与日志",
    tooltip: "连接 · 实时活跃连接追踪与内核日志流",
  },
  {
    index: "05",
    label: "CONFIGS",
    id: "settings",
    titleCn: "系统配置",
    tooltip: "配置 · 开机启动、路由资源与便携存储",
  },
];

export function TideMasthead() {
  const { channel, historyIndex, historyLength, navigate, goBack, goForward } =
    useAppStore(
      useShallow((s) => ({
        channel: s.channel,
        historyIndex: s.historyIndex,
        historyLength: s.history.length,
        navigate: s.navigate,
        goBack: s.goBack,
        goForward: s.goForward,
      }))
    );

  const activePrimary: TideChannel | null =
    channel === "console" ||
    channel === "proxies" ||
    channel === "profiles" ||
    channel === "logs" ||
    channel === "settings"
      ? channel
      : null;

  return (
    <ChannelMasthead
      channels={PRIMARY_CHANNELS}
      activeChannel={activePrimary}
      onSelectChannel={navigate}
      onBrandClick={() => navigate("about")}
      brandActive={channel === "about"}
      accentIndicator
      className="tide-masthead-editorial border-b-0"
      history={{
        canGoBack: historyIndex > 0,
        canGoForward: historyIndex < historyLength - 1,
        onBack: goBack,
        onForward: goForward,
      }}
      closeTooltip="最小化到系统托盘"
    />
  );
}
