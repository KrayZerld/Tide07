import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { create } from "zustand";
import { api, isTauriRuntime } from "../api/tauri";
import {
  formatError,
  nextThemeMode,
  readCachedThemeMode,
  resolveTheme,
  useToastStore,
  writeCachedThemeMode,
  type ResolvedTheme,
  type ThemeMode,
} from "../shell";
import type {
  ControllerSnapshot,
  DelayRunEvent,
  GroupInfo,
  NodeInfo,
  ProxyMode,
  RuntimeSummary,
  TrafficSample,
} from "../types";

interface AppState {
  ready: boolean;
  themeMode: ThemeMode;
  resolvedTheme: ResolvedTheme;
  commandPaletteOpen: boolean;
  aboutOpen: boolean;
  importModalOpen: boolean;
  runtimeSummary: RuntimeSummary | null;

  controller: ControllerSnapshot | null;
  traffic: TrafficSample;
  groups: GroupInfo[];
  nodesByName: Record<string, NodeInfo>;
  activeGroup: string | null;
  delays: Record<string, number>;
  testingDelay: boolean;
  importing: boolean;
  togglingConnection: boolean;

  bootstrap: () => Promise<void>;
  bindBackendEvents: () => Promise<() => void>;
  setThemeMode: (mode: ThemeMode) => Promise<void>;
  cycleTheme: () => Promise<void>;
  setResolvedTheme: (resolved: ResolvedTheme) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setAboutOpen: (open: boolean) => void;
  setImportModalOpen: (open: boolean) => void;

  importSubscription: (url: string) => Promise<boolean>;
  toggleConnection: () => Promise<void>;
  setProxyMode: (mode: ProxyMode) => Promise<void>;
  refreshGroups: () => Promise<void>;
  setActiveGroup: (group: string) => void;
  selectNode: (group: string, proxy: string) => Promise<void>;
  toggleDelayTest: () => Promise<void>;
}

const ZERO_TRAFFIC: TrafficSample = { up: 0, down: 0, totalUp: 0, totalDown: 0 };

let themeReqSeq = 0;
let themeSaveChain: Promise<void> = Promise.resolve();
let persistedTheme: ThemeMode = readCachedThemeMode();
let hasPersistedThemeWrite = false;
let lastThemeWriteFailed = false;
let bootstrapInFlight: Promise<void> | null = null;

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

export const useAppStore = create<AppState>((set, get) => ({
  ready: false,
  themeMode: persistedTheme,
  resolvedTheme: resolveTheme(persistedTheme),
  commandPaletteOpen: false,
  aboutOpen: false,
  importModalOpen: false,
  runtimeSummary: null,

  controller: null,
  traffic: ZERO_TRAFFIC,
  groups: [],
  nodesByName: {},
  activeGroup: null,
  delays: {},
  testingDelay: false,
  importing: false,
  togglingConnection: false,

  bootstrap: async () => {
    if (!isTauriRuntime()) {
      set({ ready: true });
      return;
    }
    if (bootstrapInFlight) {
      return bootstrapInFlight;
    }
    const run = (async () => {
      const seqAtStart = themeReqSeq;
      try {
        const [cfg, summary, controller] = await Promise.all([
          api.getConfig(),
          api.getRuntimeSummary(),
          api.getControllerState(),
        ]);
        if (seqAtStart === themeReqSeq) {
          persistedTheme = cfg.theme;
          writeCachedThemeMode(cfg.theme);
          lastThemeWriteFailed = false;
          set({
            ready: true,
            themeMode: cfg.theme,
            resolvedTheme: resolveTheme(cfg.theme),
            runtimeSummary: summary,
            controller,
          });
        } else {
          if (!hasPersistedThemeWrite) {
            persistedTheme = cfg.theme;
            writeCachedThemeMode(cfg.theme);
          }
          set({
            ready: true,
            runtimeSummary: summary,
            controller,
            ...(!hasPersistedThemeWrite && lastThemeWriteFailed
              ? {
                  themeMode: cfg.theme,
                  resolvedTheme: resolveTheme(cfg.theme),
                }
              : {}),
          });
          if (!hasPersistedThemeWrite && lastThemeWriteFailed) {
            lastThemeWriteFailed = false;
          }
        }

        if (controller.engineState === "running") {
          void get().refreshGroups();
          void api.startTrafficWatch().catch(() => {});
        }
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
    const unlisteners: UnlistenFn[] = [];
    unlisteners.push(
      await listen<ControllerSnapshot>("tide://state", (event) => {
        const snap = event.payload;
        set({
          controller: snap,
          ...(snap.engineState !== "running" ? { traffic: ZERO_TRAFFIC } : {}),
        });
        if (snap.engineState === "running") {
          void get().refreshGroups();
          void api.startTrafficWatch().catch(() => {});
        }
      })
    );
    unlisteners.push(
      await listen<TrafficSample>("tide://traffic", (event) => {
        set({ traffic: event.payload });
      })
    );
    unlisteners.push(
      await listen<DelayRunEvent>("tide://delay", (event) => {
        const payload = event.payload;
        if (payload.type === "done") {
          set({ testingDelay: false });
          return;
        }
        set((state) => ({
          delays: {
            ...state.delays,
            [payload.name]: payload.value,
          },
        }));
      })
    );

    return () => {
      for (const unlisten of unlisteners) {
        unlisten();
      }
      void api.stopTrafficWatch().catch(() => {});
    };
  },

  setThemeMode: async (mode) => {
    const reqSeq = ++themeReqSeq;
    lastThemeWriteFailed = false;
    set({ themeMode: mode, resolvedTheme: resolveTheme(mode) });
    if (!isTauriRuntime()) {
      persistedTheme = mode;
      writeCachedThemeMode(mode);
      return;
    }

    const task = themeSaveChain.then(async () => {
      if (reqSeq !== themeReqSeq) return;
      try {
        await api.setTheme(mode);
        persistedTheme = mode;
        writeCachedThemeMode(mode);
        hasPersistedThemeWrite = true;
        lastThemeWriteFailed = false;
      } catch (err) {
        if (reqSeq === themeReqSeq) {
          lastThemeWriteFailed = true;
          set({
            themeMode: persistedTheme,
            resolvedTheme: resolveTheme(persistedTheme),
          });
          useToastStore
            .getState()
            .pushToast("error", formatError(err, "保存主题设置失败").message);
        }
      }
    });
    themeSaveChain = task.catch(() => {});
    await task;
  },

  cycleTheme: async () => {
    const next = nextThemeMode(get().themeMode);
    await get().setThemeMode(next);
  },

  setResolvedTheme: (resolved) => set({ resolvedTheme: resolved }),
  setCommandPaletteOpen: (open) => set({ commandPaletteOpen: open }),
  setAboutOpen: (open) => set({ aboutOpen: open }),
  setImportModalOpen: (open) => set({ importModalOpen: open }),

  importSubscription: async (url) => {
    const trimmed = url.trim();
    if (!trimmed) {
      useToastStore.getState().pushToast("error", "请先粘贴 Clash YAML 订阅链接");
      return false;
    }
    if (!isTauriRuntime()) {
      useToastStore.getState().pushToast("info", "浏览器预览模式无法拉取真实订阅");
      return false;
    }
    set({ importing: true });
    try {
      const snap = await api.importSubscription(trimmed);
      set({ controller: snap, importing: false, importModalOpen: false, delays: {} });
      await get().refreshGroups();
      const warnSuffix =
        snap.warningCount > 0 ? `（含 ${snap.warningCount} 条配置警告）` : "";
      useToastStore.getState().pushToast("success", `订阅已验证并加载${warnSuffix}`);
      return true;
    } catch (err) {
      set({ importing: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "导入订阅失败").message);
      return false;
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
        ...(snap.engineState !== "running" ? { traffic: ZERO_TRAFFIC } : {}),
      });
      if (snap.engineState === "running") {
        await get().refreshGroups();
        void api.startTrafficWatch().catch(() => {});
        useToastStore
          .getState()
          .pushToast("success", `已连接 · 端口 ${snap.mixedPort ?? 7890}`);
      } else {
        useToastStore.getState().pushToast("info", "已断开代理并恢复系统设置");
      }
    } catch (err) {
      set({ togglingConnection: false });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, isRunning ? "断开失败" : "连接失败").message);
    }
  },

  setProxyMode: async (mode) => {
    if (!isTauriRuntime()) return;
    try {
      const snap = await api.setProxyMode(mode);
      set({ controller: snap });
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
      set({ groups: visible, nodesByName, activeGroup: nextActive });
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
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "切换节点失败").message);
    }
  },

  toggleDelayTest: async () => {
    if (!isTauriRuntime()) return;
    if (get().testingDelay) {
      await api.cancelDelayTest().catch(() => {});
      set({ testingDelay: false });
      return;
    }
    const currentGroup = get().groups.find((g) => g.name === get().activeGroup);
    const members = currentGroup?.all ?? [];
    if (members.length === 0) {
      useToastStore.getState().pushToast("info", "当前策略组没有可测速的节点");
      return;
    }
    set({ testingDelay: true });
    try {
      await api.startDelayTest(members, currentGroup?.testUrl);
    } catch (err) {
      set({ testingDelay: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "启动并发测速失败").message);
    }
  },
}));
