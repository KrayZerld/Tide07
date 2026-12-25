import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { create } from "zustand";
import { api, isTauriRuntime } from "../api/tauri";
import { formatError, useToastStore } from "../shell";
import type {
  AutoRefreshConfig,
  ControllerSnapshot,
  DelayRunEvent,
  GroupInfo,
  LogEntry,
  NodeInfo,
  ProxyMode,
  RawCoreLogEntry,
  RuntimeSummary,
  TideChannel,
  TideLogLevel,
  TrafficPoint,
  TrafficSample,
} from "../types";

interface AppState {
  ready: boolean;
  channel: TideChannel;
  history: TideChannel[];
  historyIndex: number;
  commandPaletteOpen: boolean;
  runtimeSummary: RuntimeSummary | null;

  controller: ControllerSnapshot | null;
  traffic: TrafficSample;
  trafficHistory: TrafficPoint[];
  groups: GroupInfo[];
  nodesByName: Record<string, NodeInfo>;
  nodeOriginalNames: Record<string, string>;
  activeGroup: string | null;
  delays: Record<string, number>;
  testingDelay: boolean;
  testingNodeName: string | null;
  delayProgress: { current: number; total: number } | null;
  importing: boolean;
  refreshingProfileId: string | null;
  switchingProfileId: string | null;
  togglingConnection: boolean;

  logs: LogEntry[];
  logsPaused: boolean;

  bootstrap: () => Promise<void>;
  bindBackendEvents: () => Promise<() => void>;
  navigate: (next: TideChannel) => void;
  goBack: () => void;
  goForward: () => void;
  setCommandPaletteOpen: (open: boolean) => void;

  importSubscription: (url: string, name?: string) => Promise<boolean>;
  refreshSubscription: () => Promise<boolean>;
  refreshProfile: (id: string) => Promise<boolean>;
  switchProfile: (id: string) => Promise<boolean>;
  renameProfile: (id: string, name: string) => Promise<boolean>;
  deleteProfile: (id: string) => Promise<boolean>;
  setPoolMode: (enabled: boolean) => Promise<boolean>;
  setProfilePoolEnabled: (id: string, enabled: boolean) => Promise<boolean>;
  setAutoRefresh: (config: AutoRefreshConfig) => Promise<void>;
  toggleConnection: () => Promise<void>;
  setProxyMode: (mode: ProxyMode) => Promise<void>;
  refreshGroups: () => Promise<void>;
  setActiveGroup: (group: string) => void;
  selectNode: (group: string, proxy: string) => Promise<void>;
  toggleDelayTest: (visibleNodes?: string[]) => Promise<void>;
  testSingleNode: (name: string) => Promise<void>;

  appendHostLog: (level: TideLogLevel, text: string) => void;
  clearLogs: () => void;
  toggleLogsPaused: () => void;
}

const ZERO_TRAFFIC: TrafficSample = { up: 0, down: 0, totalUp: 0, totalDown: 0 };
const MAX_TRAFFIC_POINTS = 36;
const MAX_LOG_ENTRIES = 500;

let bootstrapInFlight: Promise<void> | null = null;
let nextLogId = 1;

function normalizeLogLevel(raw: string): TideLogLevel {
  const lower = raw.trim().toLowerCase();
  if (lower === "error" || lower === "err") return "error";
  if (lower === "warning" || lower === "warn") return "warning";
  if (lower === "debug" || lower === "trace") return "debug";
  return "info";
}

function normalizeTimeMs(raw: number): number {
  if (!Number.isFinite(raw) || raw <= 0) return Date.now();
  return raw < 1_000_000_000_000 ? raw * 1000 : raw;
}

function pickVisibleGroups(order: string[], rawGroups: GroupInfo[]): GroupInfo[] {
  const byName = new Map(rawGroups.map((g) => [g.name, g]));
  const ordered: GroupInfo[] = [];
  for (const name of order) {
    const g = byName.get(name);
    if (g && !g.hidden && g.name !== "GLOBAL") {
      ordered.push(g);
    }
  }
  if (ordered.length > 0) return ordered;
  return rawGroups.filter((g) => !g.hidden);
}

let nextDelayRunId = 1;
let activeDelayRunId: number | null = null;
let trafficWatchedEpoch: number | null = null;
let logWatchedEpoch: number | null = null;
let activeListenerEpoch = 0;

function syncCoreWatchers(snap: ControllerSnapshot | null) {
  if (snap?.engineState === "running") {
    const epoch = snap.sessionEpoch;
    if (trafficWatchedEpoch !== epoch) {
      trafficWatchedEpoch = epoch;
      void api.startTrafficWatch().catch(() => {
        if (trafficWatchedEpoch === epoch) {
          trafficWatchedEpoch = null;
        }
      });
    }
    if (logWatchedEpoch !== epoch) {
      logWatchedEpoch = epoch;
      void api.startLogWatch().catch(() => {
        if (logWatchedEpoch === epoch) {
          logWatchedEpoch = null;
        }
      });
    }
  } else {
    trafficWatchedEpoch = null;
    logWatchedEpoch = null;
  }
}

export const useAppStore = create<AppState>((set, get) => ({
  ready: false,
  channel: "console",
  history: ["console"],
  historyIndex: 0,
  commandPaletteOpen: false,
  runtimeSummary: null,

  controller: null,
  traffic: ZERO_TRAFFIC,
  trafficHistory: [],
  groups: [],
  nodesByName: {},
  nodeOriginalNames: {},
  activeGroup: null,
  delays: {},
  testingDelay: false,
  testingNodeName: null,
  delayProgress: null,
  importing: false,
  refreshingProfileId: null,
  switchingProfileId: null,
  togglingConnection: false,

  logs: [],
  logsPaused: false,

  bootstrap: async () => {
    if (!isTauriRuntime()) {
      set({ ready: true });
      return;
    }
    if (bootstrapInFlight) {
      return bootstrapInFlight;
    }
    const run = (async () => {
      try {
        const [summary, controller] = await Promise.all([
          api.getRuntimeSummary(),
          api.getControllerState(),
        ]);
        set({
          ready: true,
          runtimeSummary: summary,
          controller,
        });

        if (controller.hasProfile) {
          void get().refreshGroups();
        }
        syncCoreWatchers(controller);
      } catch (err) {
        set({ ready: true });
        useToastStore
          .getState()
          .pushToast("error", formatError(err, "初始化配置失败").message);
      }
    })().finally(() => {
      bootstrapInFlight = null;
    });
    bootstrapInFlight = run;
    return run;
  },

  bindBackendEvents: async () => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    const listenerEpoch = ++activeListenerEpoch;
    const unlisteners: UnlistenFn[] = [];
    const cleanup = () => {
      for (const unlisten of unlisteners) {
        unlisten();
      }
      unlisteners.length = 0;
      // Only the currently active listener instance may stop shared host watchers.
      if (activeListenerEpoch === listenerEpoch) {
        trafficWatchedEpoch = null;
        logWatchedEpoch = null;
        void api.stopTrafficWatch().catch(() => {});
        void api.stopLogWatch().catch(() => {});
      }
    };

    try {
      unlisteners.push(
        await listen<ControllerSnapshot>("tide://state", (event) => {
          const snap = event.payload;
          set((state) => ({
            controller: snap,
            ...(snap.engineState !== "running"
              ? { traffic: ZERO_TRAFFIC, trafficHistory: [] }
              : { traffic: state.traffic }),
            ...(!snap.hasProfile ? { groups: [], nodesByName: {}, activeGroup: null } : {}),
          }));
          if (snap.hasProfile) {
            void get().refreshGroups();
          }
          syncCoreWatchers(snap);
        })
      );
      unlisteners.push(
        await listen<TrafficSample>("tide://traffic", (event) => {
          const sample = event.payload;
          set((state) => {
            const next = [
              ...state.trafficHistory,
              { up: sample.up, down: sample.down },
            ];
            if (next.length > MAX_TRAFFIC_POINTS) {
              next.splice(0, next.length - MAX_TRAFFIC_POINTS);
            }
            return { traffic: sample, trafficHistory: next };
          });
        })
      );
      unlisteners.push(
        await listen<DelayRunEvent>("tide://delay", (event) => {
          const payload = event.payload;
          if (payload.runId !== undefined && payload.runId !== activeDelayRunId) {
            return;
          }
          if (payload.type === "done") {
            activeDelayRunId = null;
            set({ testingDelay: false, testingNodeName: null, delayProgress: null });
            return;
          }
          if (payload.type === "testing") {
            set({
              testingNodeName: payload.name,
              delayProgress: { current: payload.index, total: payload.total },
            });
            return;
          }
          set((state) => ({
            delays: {
              ...state.delays,
              [payload.name]: payload.value,
            },
            delayProgress: state.delayProgress
              ? {
                  current: Math.min(
                    state.delayProgress.total,
                    state.delayProgress.current + 1
                  ),
                  total: state.delayProgress.total,
                }
              : null,
          }));
        })
      );
      unlisteners.push(
        await listen<RawCoreLogEntry[]>("tide://logs", (event) => {
          if (get().logsPaused) return;
          const incoming = event.payload;
          if (!Array.isArray(incoming) || incoming.length === 0) return;
          const mapped: LogEntry[] = incoming.map((entry) => ({
            id: nextLogId++,
            source: "core",
            level: normalizeLogLevel(entry.level ?? "info"),
            timeMs: normalizeTimeMs(entry.time),
            text: entry.text ?? "",
          }));
          set((state) => {
            const merged = [...state.logs, ...mapped];
            if (merged.length > MAX_LOG_ENTRIES) {
              merged.splice(0, merged.length - MAX_LOG_ENTRIES);
            }
            return { logs: merged };
          });
        })
      );
    } catch (err) {
      cleanup();
      throw err;
    }

    return cleanup;
  },

  navigate: (next) => {
    set((state) => {
      if (state.channel === next) return state;
      const sliced = state.history.slice(0, state.historyIndex + 1);
      sliced.push(next);
      return {
        channel: next,
        history: sliced,
        historyIndex: sliced.length - 1,
      };
    });
  },

  goBack: () => {
    set((state) => {
      if (state.historyIndex <= 0) return state;
      const nextIdx = state.historyIndex - 1;
      return {
        channel: state.history[nextIdx],
        historyIndex: nextIdx,
      };
    });
  },

  goForward: () => {
    set((state) => {
      if (state.historyIndex >= state.history.length - 1) return state;
      const nextIdx = state.historyIndex + 1;
      return {
        channel: state.history[nextIdx],
        historyIndex: nextIdx,
      };
    });
  },

  setCommandPaletteOpen: (open) => set({ commandPaletteOpen: open }),

  importSubscription: async (url, name) => {
    const trimmed = url.trim();
    if (!trimmed) {
      useToastStore.getState().pushToast("error", "请先粘贴 Clash YAML 订阅链接");
      return false;
    }
    if (!isTauriRuntime()) {
      useToastStore.getState().pushToast("info", "浏览器预览模式无法拉取真实订阅");
      return false;
    }
    const prevCount = get().controller?.profiles.length ?? 0;
    set({ importing: true });
    get().appendHostLog("info", "开始下载并校验新 Clash YAML 订阅…");
    try {
      const snap = await api.importSubscription(trimmed, name);
      set({ controller: snap, importing: false });
      if (snap.hasProfile) {
        await get().refreshGroups();
      }
      const added = snap.profiles[snap.profiles.length - 1];
      const msg =
        prevCount === 0
          ? `已导入并启用订阅「${added?.name ?? "默认订阅"}」`
          : `已添加订阅「${added?.name ?? "新订阅"}」到列表`;
      get().appendHostLog("info", msg);
      useToastStore.getState().pushToast("success", msg);
      return true;
    } catch (err) {
      set({ importing: false });
      const message = formatError(err, "导入订阅失败").message;
      get().appendHostLog("error", `订阅导入失败: ${message}`);
      useToastStore.getState().pushToast("error", message);
      return false;
    }
  },

  refreshSubscription: async () => {
    const activeId = get().controller?.activeProfileId;
    if (!activeId) {
      useToastStore.getState().pushToast("info", "尚未导入任何订阅");
      return false;
    }
    return get().refreshProfile(activeId);
  },

  refreshProfile: async (id) => {
    if (!isTauriRuntime()) {
      useToastStore.getState().pushToast("info", "浏览器预览模式无法刷新订阅");
      return false;
    }
    const targetName = get().controller?.profiles.find((p) => p.id === id)?.name ?? id;
    set({ refreshingProfileId: id });
    get().appendHostLog("info", `正在刷新订阅「${targetName}」…`);
    try {
      const snap = await api.refreshProfile(id);
      const isActive = snap.activeProfileId === id;
      set({
        controller: snap,
        refreshingProfileId: null,
        ...(isActive ? { delays: {} } : {}),
      });
      if (isActive) {
        await get().refreshGroups();
      }
      get().appendHostLog("info", `订阅「${targetName}」已刷新并原子保存`);
      useToastStore.getState().pushToast("success", `订阅「${targetName}」已更新`);
      return true;
    } catch (err) {
      set({ refreshingProfileId: null });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, "刷新订阅失败").message;
      get().appendHostLog("error", `订阅「${targetName}」刷新失败: ${message}`);
      useToastStore.getState().pushToast("error", message);
      return false;
    }
  },

  switchProfile: async (id) => {
    if (!isTauriRuntime()) return false;
    const targetName = get().controller?.profiles.find((p) => p.id === id)?.name ?? id;
    set({ switchingProfileId: id });
    try {
      const snap = await api.switchProfile(id);
      set({ controller: snap, switchingProfileId: null, delays: {} });
      if (snap.engineState === "running") {
        await get().refreshGroups();
      }
      get().appendHostLog("info", `已切换至订阅「${targetName}」`);
      useToastStore.getState().pushToast("success", `已切换至「${targetName}」`);
      return true;
    } catch (err) {
      set({ switchingProfileId: null });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, "切换订阅失败").message;
      get().appendHostLog("error", `切换订阅「${targetName}」失败: ${message}`);
      useToastStore.getState().pushToast("error", message);
      return false;
    }
  },

  renameProfile: async (id, name) => {
    if (!isTauriRuntime()) return false;
    try {
      const snap = await api.renameProfile(id, name);
      set({ controller: snap });
      useToastStore.getState().pushToast("success", "订阅名称已更新");
      return true;
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "重命名订阅失败").message);
      return false;
    }
  },

  deleteProfile: async (id) => {
    if (!isTauriRuntime()) return false;
    const target = get().controller?.profiles.find((p) => p.id === id);
    const wasRunningActive =
      target?.isActive && get().controller?.engineState === "running";
    try {
      const snap = await api.deleteProfile(id);
      set({
        controller: snap,
        ...(snap.engineState !== "running"
          ? { traffic: ZERO_TRAFFIC, trafficHistory: [], groups: [], nodesByName: {}, delays: {} }
          : {}),
      });
      const msg = wasRunningActive
        ? `已断开代理并删除订阅「${target?.name ?? ""}」`
        : `已删除订阅「${target?.name ?? ""}」`;
      get().appendHostLog("info", msg);
      useToastStore.getState().pushToast("info", msg);
      return true;
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "删除订阅失败").message);
      return false;
    }
  },

  setPoolMode: async (enabled) => {
    if (!isTauriRuntime()) return false;
    set({ switchingProfileId: "__pool__" });
    try {
      const snap = await api.setPoolMode(enabled);
      set({ controller: snap, switchingProfileId: null, delays: {} });
      if (snap.hasProfile) {
        await get().refreshGroups();
      }
      const label = enabled ? "已开启聚合模式（POOL）" : "已关闭聚合模式，恢复订阅原生配置";
      get().appendHostLog("info", label);
      useToastStore.getState().pushToast("success", label);
      return true;
    } catch (err) {
      set({ switchingProfileId: null });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, "切换聚合模式失败").message;
      get().appendHostLog("error", message);
      useToastStore.getState().pushToast("error", message);
      return false;
    }
  },

  setProfilePoolEnabled: async (id, enabled) => {
    if (!isTauriRuntime()) return false;
    const targetName = get().controller?.profiles.find((p) => p.id === id)?.name ?? id;
    set({ switchingProfileId: id });
    try {
      const snap = await api.setProfilePoolEnabled(id, enabled);
      set({
        controller: snap,
        switchingProfileId: null,
        delays: {},
        ...(snap.engineState !== "running"
          ? { traffic: ZERO_TRAFFIC, trafficHistory: [] }
          : {}),
        ...(!snap.hasProfile ? { groups: [], nodesByName: {}, activeGroup: null } : {}),
      });
      if (snap.hasProfile) {
        await get().refreshGroups();
      }
      const msg = enabled
        ? `已将「${targetName}」加入聚合节点池`
        : `已将「${targetName}」从聚合节点池停用`;
      get().appendHostLog("info", msg);
      useToastStore.getState().pushToast("info", msg);
      return true;
    } catch (err) {
      set({ switchingProfileId: null });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, "更新订阅聚合状态失败").message;
      get().appendHostLog("error", message);
      useToastStore.getState().pushToast("error", message);
      return false;
    }
  },

  setAutoRefresh: async (config) => {
    if (!isTauriRuntime()) return;
    try {
      const snap = await api.setAutoRefresh(config);
      set({ controller: snap });
      const desc =
        config.intervalHours === 0
          ? "已关闭后台静默刷新"
          : `已启用每 ${config.intervalHours} 小时静默刷新（${config.scope === "all" ? "全部订阅" : "仅当前启用"}）`;
      get().appendHostLog("info", desc);
      useToastStore.getState().pushToast("success", desc);
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "保存静默刷新设置失败").message);
    }
  },

  toggleConnection: async () => {
    if (!isTauriRuntime() || get().togglingConnection) return;
    const isRunning = get().controller?.engineState === "running";
    set({ togglingConnection: true });
    try {
      const snap = isRunning ? await api.disconnectProxy() : await api.connectProxy();
      set({
        controller: snap,
        togglingConnection: false,
        ...(snap.engineState !== "running"
          ? { traffic: ZERO_TRAFFIC, trafficHistory: [] }
          : {}),
      });
      if (snap.engineState === "running") {
        await get().refreshGroups();
        syncCoreWatchers(snap);
        get().appendHostLog(
          "info",
          `代理已启动并接管系统代理 · 127.0.0.1:${snap.mixedPort ?? 7890}`
        );
        useToastStore
          .getState()
          .pushToast("success", `已连接 · 端口 ${snap.mixedPort ?? 7890}`);
      } else {
        syncCoreWatchers(snap);
        get().appendHostLog("info", "已停止内核并归还 Windows 系统代理");
        useToastStore.getState().pushToast("info", "已断开代理并恢复系统设置");
      }
    } catch (err) {
      set({ togglingConnection: false });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, isRunning ? "断开失败" : "连接失败").message;
      get().appendHostLog("error", message);
      useToastStore.getState().pushToast("error", message);
    }
  },

  setProxyMode: async (mode) => {
    if (!isTauriRuntime()) return;
    try {
      const snap = await api.setProxyMode(mode);
      set({ controller: snap });
      get().appendHostLog("info", `代理模式已切换为 ${mode.toUpperCase()}`);
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "切换代理模式失败").message);
    }
  },

  refreshGroups: async () => {
    if (!isTauriRuntime()) return;
    try {
      const res = await api.getProxyGroups();
      const visible = pickVisibleGroups(res.order, res.groups);
      const nodesByName: Record<string, NodeInfo> = {};
      for (const n of res.nodes) {
        nodesByName[n.name] = n;
      }
      const prevActive = get().activeGroup;
      const nextActive =
        prevActive && visible.some((g) => g.name === prevActive)
          ? prevActive
          : (visible[0]?.name ?? null);
      set({
        groups: visible,
        nodesByName,
        nodeOriginalNames: res.nodeOriginalNames ?? {},
        activeGroup: nextActive,
      });
    } catch {
      // Sidecar may not be booted yet; ignore silently.
    }
  },

  setActiveGroup: (group) => set({ activeGroup: group }),

  selectNode: async (group, proxy) => {
    if (!isTauriRuntime()) return;
    try {
      await api.selectProxyNode(group, proxy);
      set((state) => ({
        groups: state.groups.map((g) => (g.name === group ? { ...g, now: proxy } : g)),
      }));
      get().appendHostLog("info", `策略组 [${group}] 已切换至节点 ${proxy}`);
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "切换节点失败").message);
    }
  },

  toggleDelayTest: async (visibleNodes) => {
    if (!isTauriRuntime()) return;
    if (get().testingDelay) {
      activeDelayRunId = null;
      await api.cancelDelayTest().catch(() => {});
      set({ testingDelay: false, testingNodeName: null, delayProgress: null });
      get().appendHostLog("info", "已取消节点测速");
      return;
    }
    const groups = get().groups;
    const groupNames = new Set(groups.map((g) => g.name));
    const currentGroup = groups.find((g) => g.name === get().activeGroup) ?? groups[0];
    const members =
      visibleNodes && visibleNodes.length > 0
        ? visibleNodes.filter((name) => !groupNames.has(name))
        : (currentGroup?.all ?? []).filter((name) => !groupNames.has(name));
    if (members.length === 0) {
      useToastStore.getState().pushToast("info", "当前没有可测速的节点");
      return;
    }
    const runId = nextDelayRunId++;
    activeDelayRunId = runId;
    set({
      testingDelay: true,
      testingNodeName: null,
      delayProgress: { current: 0, total: members.length },
    });
    get().appendHostLog(
      "info",
      `开始测速代理组 [${currentGroup?.name}]（共 ${members.length} 个节点，3 路微并发 / 2.5s 超时）`
    );
    try {
      await api.startDelayTest(members, currentGroup?.testUrl, runId);
    } catch (err) {
      if (activeDelayRunId === runId) {
        activeDelayRunId = null;
        set({ testingDelay: false, testingNodeName: null, delayProgress: null });
      }
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "启动节点测速失败").message);
    }
  },

  testSingleNode: async (name) => {
    if (!isTauriRuntime()) return;
    const currentGroup =
      get().groups.find((g) => g.name === get().activeGroup) ?? get().groups[0];
    const runId = nextDelayRunId++;
    activeDelayRunId = runId;
    set({
      testingDelay: true,
      testingNodeName: name,
      delayProgress: { current: 0, total: 1 },
    });
    try {
      await api.startDelayTest([name], currentGroup?.testUrl, runId);
    } catch (err) {
      if (activeDelayRunId === runId) {
        activeDelayRunId = null;
        set({ testingDelay: false, testingNodeName: null, delayProgress: null });
      }
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "单节点测速失败").message);
    }
  },

  appendHostLog: (level, text) => {
    set((state) => {
      const merged: LogEntry[] = [
        ...state.logs,
        {
          id: nextLogId++,
          source: "host",
          level,
          timeMs: Date.now(),
          text,
        },
      ];
      if (merged.length > MAX_LOG_ENTRIES) {
        merged.splice(0, merged.length - MAX_LOG_ENTRIES);
      }
      return { logs: merged };
    });
  },

  clearLogs: () => set({ logs: [] }),
  toggleLogsPaused: () => set((state) => ({ logsPaused: !state.logsPaused })),
}));
