import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { create } from "zustand";
import { api, isTauriRuntime } from "../api/tauri";
import { formatError, useToastStore } from "../shell";
import type {
  ActiveConnectionItem,
  AppUpdateInfo,
  AutoRefreshConfig,
  AutostartStatus,
  ConnectionsSnapshotPayload,
  ControllerSnapshot,
  DelayRunEvent,
  ExitIpReport,
  GeoAssetsStatus,
  GroupInfo,
  NodeInfo,
  PersonalRuleAction,
  ProxyMode,
  RuntimeSummary,
  ServiceConnectivityReport,
  ServicePresetMeta,
  TideChannel,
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
  refreshingProfileIds: Record<string, number>;
  switchingProfileId: string | null;
  togglingConnection: boolean;

  connections: ActiveConnectionItem[];
  connectionHistory: ActiveConnectionItem[];
  connectionsPaused: boolean;
  connectionsTruncated: boolean;
  connectionsTotalCount: number;
  connectionsDisconnected: boolean;

  autostart: AutostartStatus | null;
  updatingAutostart: boolean;
  updatingSilentStart: boolean;
  geoStatus: GeoAssetsStatus | null;
  updatingGeo: boolean;

  servicePresets: ServicePresetMeta[];
  selectedServiceIds: string[];
  savingServiceIds: boolean;
  updatingIpv6: boolean;
  savingPersonalRules: boolean;
  updateInfo: AppUpdateInfo | null;
  checkingUpdate: boolean;
  updateCheckError: string | null;

  exitIp: ExitIpReport | null;
  probingIp: boolean;
  exitIpError: string | null;
  services: ServiceConnectivityReport | null;
  probingServices: boolean;
  servicesError: string | null;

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
  toggleFavoriteNode: (nodeName: string) => Promise<void>;
  toggleDelayTest: (visibleNodes?: string[]) => Promise<void>;
  testSingleNode: (name: string) => Promise<void>;

  clearConnectionHistory: () => void;
  toggleConnectionsPaused: () => void;
  startConnectionWatch: () => Promise<void>;
  stopConnectionWatch: () => void;
  closeConnection: (id: string) => Promise<void>;
  closeAllConnections: () => Promise<void>;

  refreshAutostart: () => Promise<void>;
  setAutostart: (enabled: boolean) => Promise<void>;
  setSilentStart: (enabled: boolean) => Promise<void>;
  refreshGeoStatus: () => Promise<void>;
  updateGeoAssets: () => Promise<void>;
  refreshServicePresets: () => Promise<void>;
  setServiceCheckIds: (ids: string[]) => Promise<void>;
  setIpv6Enabled: (enabled: boolean) => Promise<void>;
  setPersonalRules: (directRules: string[], proxyRules: string[]) => Promise<boolean>;
  addPersonalRule: (entry: string, action: PersonalRuleAction) => Promise<boolean>;
  checkAppUpdate: () => Promise<void>;
  openReleaseUrl: (url: string) => Promise<void>;
  probeExitIp: () => Promise<void>;
  probeServices: () => Promise<void>;
  probeDiagnostics: () => Promise<void>;
}

const ZERO_TRAFFIC: TrafficSample = { up: 0, down: 0, totalUp: 0, totalDown: 0 };
const MAX_TRAFFIC_POINTS = 36;
export const CONNECTION_ACTIVE_COOLDOWN_MS = 4000;
export const MAX_CONNECTION_HISTORY = 200;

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

let nextDelayRunId = 1;
let activeDelayRunId: number | null = null;
let nextIpProbeRunId = 1;
let activeIpProbeRunId: number | null = null;
let nextServiceProbeRunId = 1;
let activeServiceProbeRunId: number | null = null;
let autoProbedKey: string | null = null;
let trafficWatchedEpoch: number | null = null;
let lastConnectionWatchGen = 0;
let activeListenerEpoch = 0;
let nodeSwitchProbeTimer: ReturnType<typeof setTimeout> | null = null;
let nodeSelectSeqByGroup = new Map<string, number>();
interface PrevConnRecord {
  down: number;
  up: number;
  ts: number;
  lastActiveAt: number;
  item: ActiveConnectionItem;
}

let prevConnStats = new Map<string, PrevConnRecord>();
let resetConnectionBaselinePending = false;
let prevConnectionsTruncated = false;
let connectionWatchRequestSeq = 0;
let nextProfileRefreshSeq = 1;
const latestProfileRefreshSeqById = new Map<string, number>();

const CLEAR_CONNECTION_VIEW_STATE = {
  connections: [] as ActiveConnectionItem[],
  connectionHistory: [] as ActiveConnectionItem[],
  connectionsTruncated: false,
  connectionsTotalCount: 0,
  connectionsDisconnected: false,
};

function resetConnectionTrackingRefs() {
  prevConnStats.clear();
  resetConnectionBaselinePending = false;
  prevConnectionsTruncated = false;
}

export function resolveDisconnectToast(
  snap: Pick<ControllerSnapshot, "proxyState" | "lastError">,
  releasedMessage: string
): { kind: "info" | "warning"; message: string } {
  if (snap.proxyState === "released") {
    return { kind: "info", message: releasedMessage };
  }
  if (snap.proxyState === "ownershipLost") {
    return {
      kind: "warning",
      message: snap.lastError || "已断开代理，检测到系统代理已被外部修改，未强行覆盖",
    };
  }
  return {
    kind: "warning",
    message:
      snap.lastError || "已停止代理内核，但系统代理未能确认恢复，请检查网络代理设置",
  };
}

const NODE_SWITCH_PROBE_DEBOUNCE_MS = 500;

function clearNodeSwitchProbeTimer() {
  if (nodeSwitchProbeTimer !== null) {
    clearTimeout(nodeSwitchProbeTimer);
    nodeSwitchProbeTimer = null;
  }
}

export function isPrimaryExitGroupForProbe(
  group: string,
  controller: ControllerSnapshot | null,
  groups: GroupInfo[]
): boolean {
  if (
    !controller ||
    controller.engineState !== "running" ||
    controller.proxyState !== "owned" ||
    controller.mode === "direct"
  ) {
    return false;
  }
  if (controller.poolMode) {
    if (group === "PROXY" || (controller.mode === "global" && group === "GLOBAL")) {
      return true;
    }
    if (group === "AUTO" && groups.find((g) => g.name === "PROXY")?.now === "AUTO") {
      return true;
    }
    return false;
  }
  if (controller.mode === "global" && group === "GLOBAL") {
    return true;
  }
  const primarySelect = groups.find((g) => g.type.toLowerCase() === "select") ?? groups[0];
  return primarySelect?.name === group;
}

export function reconcileConnectionSnapshot(
  prevMap: Map<string, PrevConnRecord>,
  prevHistory: ActiveConnectionItem[],
  incomingList: ActiveConnectionItem[],
  nowMs: number,
  resetBaseline: boolean,
  suppressMissingClose = false
): {
  active: ActiveConnectionItem[];
  history: ActiveConnectionItem[];
  nextMap: Map<string, PrevConnRecord>;
} {
  const baseline = resetBaseline ? new Map<string, PrevConnRecord>() : prevMap;
  const nextMap = new Map<string, PrevConnRecord>();
  const activeIds = new Set<string>();

  const active = incomingList.map((item) => {
    const key = String(item.id);
    activeIds.add(key);
    const down = item.download ?? 0;
    const up = item.upload ?? 0;
    const prev = baseline.get(key);
    let downSpeed = 0;
    let upSpeed = 0;
    let lastActiveAt = prev?.lastActiveAt ?? 0;

    if (prev) {
      const deltaDown = Math.max(0, down - prev.down);
      const deltaUp = Math.max(0, up - prev.up);
      const dtSec = (nowMs - prev.ts) / 1000;
      if (dtSec > 0.05) {
        downSpeed = Math.round(deltaDown / dtSec);
        upSpeed = Math.round(deltaUp / dtSec);
      }
      if (deltaDown + deltaUp > 0) {
        lastActiveAt = nowMs;
      }
    } else if (!resetBaseline && down + up > 0) {
      // Newly observed connection that already transferred bytes in its first frame.
      lastActiveAt = nowMs;
    }

    const enriched: ActiveConnectionItem = {
      ...item,
      downSpeed,
      upSpeed,
      lastActiveAt,
      closedAt: undefined,
    };
    nextMap.set(key, { down, up, ts: nowMs, lastActiveAt, item: enriched });
    return enriched;
  });

  if (resetBaseline || suppressMissingClose) {
    return { active, history: prevHistory, nextMap };
  }

  const newlyClosed: ActiveConnectionItem[] = [];
  for (const [key, prev] of baseline.entries()) {
    if (!activeIds.has(key)) {
      newlyClosed.push({
        ...prev.item,
        downSpeed: 0,
        upSpeed: 0,
        closedAt: nowMs,
      });
    }
  }

  if (newlyClosed.length === 0) {
    return { active, history: prevHistory, nextMap };
  }

  newlyClosed.sort((a, b) => {
    const actDiff = (b.lastActiveAt ?? 0) - (a.lastActiveAt ?? 0);
    if (actDiff !== 0) return actDiff;
    return String(b.id).localeCompare(String(a.id));
  });

  const seen = new Set<string>();
  const mergedHistory: ActiveConnectionItem[] = [];
  for (const entry of [...newlyClosed, ...prevHistory]) {
    const key = String(entry.id);
    if (activeIds.has(key) || seen.has(key)) continue;
    seen.add(key);
    mergedHistory.push(entry);
    if (mergedHistory.length >= MAX_CONNECTION_HISTORY) break;
  }

  return { active, history: mergedHistory, nextMap };
}

function resetDelayRunState(): Pick<
  AppState,
  "delays" | "testingDelay" | "testingNodeName" | "delayProgress"
> {
  activeDelayRunId = null;
  return {
    delays: {},
    testingDelay: false,
    testingNodeName: null,
    delayProgress: null,
  };
}

function computeAutoProbeKey(snap: ControllerSnapshot | null): string | null {
  if (!snap) return null;
  if (snap.engineState === "running" && snap.proxyState === "owned") {
    return `running:${snap.sessionEpoch}`;
  }
  if (snap.engineState === "stopped" || snap.engineState === "error") {
    return "direct";
  }
  return null;
}

function triggerDiagnosticsIfTransitioned(
  snap: ControllerSnapshot,
  set: (partial: Partial<AppState>) => void,
  probeDiagnostics: () => Promise<void>
) {
  const nextKey = computeAutoProbeKey(snap);
  if (!nextKey || autoProbedKey === nextKey) {
    return;
  }
  autoProbedKey = nextKey;
  clearNodeSwitchProbeTimer();
  activeIpProbeRunId = null;
  activeServiceProbeRunId = null;
  set({
    exitIp: null,
    exitIpError: null,
    probingIp: false,
    services: null,
    servicesError: null,
    probingServices: false,
  });
  void probeDiagnostics();
}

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
  } else {
    trafficWatchedEpoch = null;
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
  refreshingProfileIds: {},
  switchingProfileId: null,
  togglingConnection: false,

  connections: [],
  connectionHistory: [],
  connectionsPaused: false,
  connectionsTruncated: false,
  connectionsTotalCount: 0,
  connectionsDisconnected: false,

  autostart: null,
  updatingAutostart: false,
  updatingSilentStart: false,
  geoStatus: null,
  updatingGeo: false,

  servicePresets: [
    { id: "google", name: "Google" },
    { id: "github", name: "GitHub" },
    { id: "gemini", name: "Gemini" },
    { id: "chatgpt", name: "ChatGPT" },
    { id: "muse", name: "Muse" },
    { id: "claude", name: "Claude" },
    { id: "youtube", name: "YouTube" },
    { id: "x", name: "X" },
    { id: "steam", name: "Steam" },
    { id: "telegram", name: "Telegram" },
  ],
  selectedServiceIds: ["google", "github", "gemini", "chatgpt", "muse"],
  savingServiceIds: false,
  updatingIpv6: false,
  savingPersonalRules: false,
  updateInfo: null,
  checkingUpdate: false,
  updateCheckError: null,

  exitIp: null,
  probingIp: false,
  exitIpError: null,
  services: null,
  probingServices: false,
  servicesError: null,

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
        const [summary, controller, autostart, geoStatus, presetRes] = await Promise.all([
          api.getRuntimeSummary(),
          api.getControllerState(),
          api.getAutostartStatus().catch(() => null),
          api.getGeoStatus().catch(() => null),
          api.getServicePresets().catch(() => null),
        ]);
        set({
          ready: true,
          runtimeSummary: summary,
          controller,
          autostart,
          geoStatus,
          ...(presetRes
            ? {
                servicePresets: presetRes.presets,
                selectedServiceIds: presetRes.selectedIds,
              }
            : {}),
        });

        if (controller.hasProfile) {
          void get().refreshGroups();
        }
        syncCoreWatchers(controller);
        triggerDiagnosticsIfTransitioned(controller, set, () => get().probeDiagnostics());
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
        connectionWatchRequestSeq += 1;
        void api.stopTrafficWatch().catch(() => {});
        void api.stopConnectionWatch().catch(() => {});
      }
    };

    try {
      unlisteners.push(
        await listen<ConnectionsSnapshotPayload>("tide://connections", (event) => {
          const payload = event.payload;
          let genChanged = false;
          if (typeof payload?.watchGen === "number") {
            if (payload.watchGen < lastConnectionWatchGen) {
              return;
            }
            if (payload.watchGen > lastConnectionWatchGen) {
              genChanged = true;
            }
            lastConnectionWatchGen = payload.watchGen;
          }
          if (get().connectionsPaused && !payload?.disconnected) return;
          const rawList = Array.isArray(payload?.connections) ? payload.connections : [];
          const isTruncated = Boolean(payload?.truncated);
          const resetBaseline =
            genChanged ||
            Boolean(payload?.disconnected) ||
            Boolean(payload?.baselineReset) ||
            resetConnectionBaselinePending;
          const suppressMissingClose = isTruncated || prevConnectionsTruncated;
          const { active, history, nextMap } = reconcileConnectionSnapshot(
            prevConnStats,
            get().connectionHistory,
            rawList,
            Date.now(),
            resetBaseline,
            suppressMissingClose
          );
          prevConnStats = nextMap;
          resetConnectionBaselinePending = false;
          prevConnectionsTruncated = isTruncated;
          set({
            connections: active,
            connectionHistory: history,
            connectionsTruncated: isTruncated,
            connectionsTotalCount:
              typeof payload?.totalCount === "number" ? payload.totalCount : active.length,
            connectionsDisconnected: Boolean(payload?.disconnected),
          });
        })
      );

      unlisteners.push(
        await listen<ControllerSnapshot>("tide://state", (event) => {
          const snap = event.payload;
          set((state) => {
            const revChanged =
              state.controller !== null &&
              state.controller.configRevision !== snap.configRevision;
            const epochChanged =
              state.controller !== null &&
              state.controller.sessionEpoch !== snap.sessionEpoch;
            const resetConns = snap.engineState !== "running" || epochChanged;
            if (resetConns) {
              resetConnectionTrackingRefs();
            }
            return {
              controller: snap,
              ...(resetConns ? CLEAR_CONNECTION_VIEW_STATE : {}),
              ...(snap.engineState !== "running"
                ? { traffic: ZERO_TRAFFIC, trafficHistory: [] }
                : { traffic: state.traffic }),
              ...(!snap.hasProfile ? { groups: [], nodesByName: {}, activeGroup: null } : {}),
              ...(revChanged ? resetDelayRunState() : {}),
            };
          });
          if (snap.hasProfile && snap.engineState !== "error") {
            void get().refreshGroups();
          }
          syncCoreWatchers(snap);
          triggerDiagnosticsIfTransitioned(snap, set, () => get().probeDiagnostics());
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
    try {
      const snap = await api.importSubscription(trimmed, name);
      set((state) => ({
        controller: snap,
        importing: false,
        ...(state.controller !== null &&
        state.controller.configRevision !== snap.configRevision
          ? resetDelayRunState()
          : {}),
      }));
      if (snap.hasProfile) {
        await get().refreshGroups();
      }
      const added = snap.profiles[snap.profiles.length - 1];
      const msg =
        prevCount === 0
          ? `已导入并启用订阅「${added?.name ?? "默认订阅"}」`
          : `已添加订阅「${added?.name ?? "新订阅"}」到列表`;
      useToastStore.getState().pushToast("success", msg);
      return true;
    } catch (err) {
      set({ importing: false });
      const message = formatError(err, "导入订阅失败").message;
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
    const seq = nextProfileRefreshSeq++;
    latestProfileRefreshSeqById.set(id, seq);
    const isLatest = () => latestProfileRefreshSeqById.get(id) === seq;
    set((state) => ({
      refreshingProfileIds: { ...state.refreshingProfileIds, [id]: seq },
    }));
    const clearRefreshing = (state: AppState): Partial<AppState> => {
      if (state.refreshingProfileIds[id] !== seq) return {};
      const next = { ...state.refreshingProfileIds };
      delete next[id];
      return { refreshingProfileIds: next };
    };
    try {
      const snap = await api.refreshProfile(id);
      if (!isLatest()) {
        set((state) => clearRefreshing(state));
        return false;
      }
      const isActive = snap.activeProfileId === id || snap.poolMode;
      set((state) => ({
        controller: snap,
        ...clearRefreshing(state),
        ...(isActive ? resetDelayRunState() : {}),
      }));
      if (isActive && isLatest()) {
        await get().refreshGroups();
      }
      if (!isLatest()) return false;
      useToastStore.getState().pushToast("success", `订阅「${targetName}」已更新`);
      return true;
    } catch (err) {
      set((state) => clearRefreshing(state));
      if (!isLatest()) return false;
      const latest = await api.getControllerState().catch(() => null);
      if (!isLatest()) return false;
      if (latest) set({ controller: latest });
      const message = formatError(err, "刷新订阅失败").message;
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
      set({ controller: snap, switchingProfileId: null, ...resetDelayRunState() });
      if (snap.engineState === "running") {
        await get().refreshGroups();
      }
      useToastStore.getState().pushToast("success", `已切换至「${targetName}」`);
      return true;
    } catch (err) {
      set({ switchingProfileId: null });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, "切换订阅失败").message;
      useToastStore.getState().pushToast("error", message);
      return false;
    }
  },

  renameProfile: async (id, name) => {
    if (!isTauriRuntime()) return false;
    try {
      const snap = await api.renameProfile(id, name);
      set((state) => ({
        controller: snap,
        ...(state.controller !== null &&
        state.controller.configRevision !== snap.configRevision
          ? resetDelayRunState()
          : {}),
      }));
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
    const prevCtrl = get().controller;
    const target = prevCtrl?.profiles.find((p) => p.id === id);
    const wasRunning = prevCtrl?.engineState === "running";
    try {
      const snap = await api.deleteProfile(id);
      const stoppedNow = wasRunning && snap.engineState !== "running";
      if (stoppedNow) {
        resetConnectionTrackingRefs();
      }
      set({
        controller: snap,
        ...resetDelayRunState(),
        ...(snap.engineState !== "running"
          ? {
              ...CLEAR_CONNECTION_VIEW_STATE,
              traffic: ZERO_TRAFFIC,
              trafficHistory: [],
              groups: [],
              nodesByName: {},
            }
          : {}),
      });
      if (stoppedNow) {
        const toast = resolveDisconnectToast(
          snap,
          `已断开代理并删除订阅「${target?.name ?? ""}」`
        );
        useToastStore.getState().pushToast(toast.kind, toast.message);
      } else {
        useToastStore.getState().pushToast("info", `已删除订阅「${target?.name ?? ""}」`);
      }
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
      set({ controller: snap, switchingProfileId: null, ...resetDelayRunState() });
      if (snap.hasProfile) {
        await get().refreshGroups();
      }
      const label = enabled ? "已开启聚合模式（POOL）" : "已关闭聚合模式，恢复订阅原生配置";
      useToastStore.getState().pushToast("success", label);
      return true;
    } catch (err) {
      set({ switchingProfileId: null });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, "切换聚合模式失败").message;
      useToastStore.getState().pushToast("error", message);
      return false;
    }
  },

  setProfilePoolEnabled: async (id, enabled) => {
    if (!isTauriRuntime()) return false;
    const prevCtrl = get().controller;
    const targetName = prevCtrl?.profiles.find((p) => p.id === id)?.name ?? id;
    const wasRunning = prevCtrl?.engineState === "running";
    set({ switchingProfileId: id });
    try {
      const snap = await api.setProfilePoolEnabled(id, enabled);
      const stoppedNow = wasRunning && snap.engineState !== "running";
      if (stoppedNow) {
        resetConnectionTrackingRefs();
      }
      set({
        controller: snap,
        switchingProfileId: null,
        ...resetDelayRunState(),
        ...(snap.engineState !== "running"
          ? { ...CLEAR_CONNECTION_VIEW_STATE, traffic: ZERO_TRAFFIC, trafficHistory: [] }
          : {}),
        ...(!snap.hasProfile ? { groups: [], nodesByName: {}, activeGroup: null } : {}),
      });
      if (snap.hasProfile) {
        await get().refreshGroups();
      }
      if (stoppedNow) {
        const toast = resolveDisconnectToast(
          snap,
          `已将「${targetName}」从聚合节点池停用并断开代理`
        );
        useToastStore.getState().pushToast(toast.kind, toast.message);
      } else {
        const msg = enabled
          ? `已将「${targetName}」加入聚合节点池`
          : `已将「${targetName}」从聚合节点池停用`;
        useToastStore.getState().pushToast("info", msg);
      }
      return true;
    } catch (err) {
      set({ switchingProfileId: null });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, "更新订阅聚合状态失败").message;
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
      if (snap.engineState !== "running") {
        resetConnectionTrackingRefs();
      }
      set({
        controller: snap,
        togglingConnection: false,
        ...(snap.engineState !== "running"
          ? {
              ...CLEAR_CONNECTION_VIEW_STATE,
              traffic: ZERO_TRAFFIC,
              trafficHistory: [],
            }
          : {}),
      });
      if (snap.engineState === "running") {
        await get().refreshGroups();
        syncCoreWatchers(snap);
        triggerDiagnosticsIfTransitioned(snap, set, () => get().probeDiagnostics());
        useToastStore
          .getState()
          .pushToast("success", `已连接 · 端口 ${snap.mixedPort ?? 7890}`);
      } else {
        syncCoreWatchers(snap);
        triggerDiagnosticsIfTransitioned(snap, set, () => get().probeDiagnostics());
        const toast = resolveDisconnectToast(snap, "已断开代理并恢复系统设置");
        useToastStore.getState().pushToast(toast.kind, toast.message);
      }
    } catch (err) {
      set({ togglingConnection: false });
      const latest = await api.getControllerState().catch(() => null);
      if (latest) set({ controller: latest });
      const message = formatError(err, isRunning ? "断开失败" : "连接失败").message;
      useToastStore.getState().pushToast("error", message);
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
    const seq = (nodeSelectSeqByGroup.get(group) ?? 0) + 1;
    nodeSelectSeqByGroup.set(group, seq);
    try {
      await api.selectProxyNode(group, proxy);
      if (nodeSelectSeqByGroup.get(group) !== seq) {
        return;
      }
      set((state) => ({
        groups: state.groups.map((g) => (g.name === group ? { ...g, now: proxy } : g)),
      }));

      const latest = get();
      if (isPrimaryExitGroupForProbe(group, latest.controller, latest.groups)) {
        clearNodeSwitchProbeTimer();
        activeIpProbeRunId = null;
        activeServiceProbeRunId = null;
        set({ probingIp: true, probingServices: true, exitIpError: null, servicesError: null });
        nodeSwitchProbeTimer = setTimeout(() => {
          nodeSwitchProbeTimer = null;
          const curr = get();
          if (isPrimaryExitGroupForProbe(group, curr.controller, curr.groups)) {
            void curr.probeDiagnostics();
          } else {
            set({ probingIp: false, probingServices: false });
          }
        }, NODE_SWITCH_PROBE_DEBOUNCE_MS);
      }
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
      set({ testingDelay: false, testingNodeName: null, delayProgress: null });
      await api.cancelDelayTest().catch(() => {});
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

  clearConnectionHistory: () => set({ connectionHistory: [] }),

  refreshAutostart: async () => {
    if (!isTauriRuntime()) return;
    try {
      const autostart = await api.getAutostartStatus();
      set({ autostart });
    } catch {
      // Ignore quietly on non-Windows or transient registry error.
    }
  },

  setAutostart: async (enabled) => {
    if (!isTauriRuntime() || get().updatingAutostart) return;
    set({ updatingAutostart: true });
    try {
      const autostart = await api.setAutostartEnabled(enabled);
      set({ autostart, updatingAutostart: false });
      const msg = enabled
        ? "已开启开机自启动（用户级注册表，无需管理员权限）"
        : "已关闭开机自启动";
      useToastStore.getState().pushToast("success", msg);
    } catch (err) {
      set({ updatingAutostart: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "更新开机自启动设置失败").message);
    }
  },

  setSilentStart: async (enabled) => {
    if (!isTauriRuntime() || get().updatingSilentStart) return;
    set({ updatingSilentStart: true });
    try {
      const snap = await api.setSilentStartEnabled(enabled);
      set({ controller: snap, updatingSilentStart: false });
      const msg = enabled
        ? "已开启静默启动（启动时驻留托盘并自动开启代理）"
        : "已关闭静默启动";
      useToastStore.getState().pushToast("success", msg);
    } catch (err) {
      set({ updatingSilentStart: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "更新静默启动设置失败").message);
    }
  },

  refreshGeoStatus: async () => {
    if (!isTauriRuntime()) return;
    try {
      const [geoStatus, runtimeSummary] = await Promise.all([
        api.getGeoStatus(),
        api.getRuntimeSummary(),
      ]);
      set({ geoStatus, runtimeSummary });
    } catch {
      // Ignore silently.
    }
  },

  updateGeoAssets: async () => {
    if (!isTauriRuntime() || get().updatingGeo) return;
    set({ updatingGeo: true });
    try {
      const res = await api.updateGeoAssets();
      const summary = await api.getRuntimeSummary().catch(() => get().runtimeSummary);
      set({
        updatingGeo: false,
        geoStatus: res.status,
        runtimeSummary: summary,
      });
      useToastStore
        .getState()
        .pushToast(
          res.appliedImmediately ? "success" : res.pendingRestart ? "info" : "error",
          res.message
        );
    } catch (err) {
      set({ updatingGeo: false });
      const msg = formatError(err, "更新离线路由资源失败").message;
      useToastStore.getState().pushToast("error", msg);
    }
  },

  probeExitIp: async () => {
    if (!isTauriRuntime()) return;
    const ctrl = get().controller;
    if (ctrl?.engineState === "starting" || ctrl?.engineState === "stopping") return;
    const runId = nextIpProbeRunId++;
    activeIpProbeRunId = runId;
    set({ probingIp: true, exitIpError: null });
    try {
      const report = await api.probeExitIpInfo(runId);
      if (activeIpProbeRunId !== runId) return;
      const latest = get().controller;
      const expectProxy = latest?.engineState === "running";
      const routeMismatch =
        report.identity.viaProxy &&
        latest &&
        (latest.sessionEpoch !== report.identity.sessionEpoch ||
          latest.routeGeneration !== report.identity.routeGeneration);
      if (!latest || report.identity.viaProxy !== expectProxy || routeMismatch) {
        set({ probingIp: false });
        return;
      }
      set({ exitIp: report, probingIp: false, exitIpError: null });
    } catch (err) {
      if (activeIpProbeRunId !== runId) return;
      set({
        probingIp: false,
        exitIpError: formatError(err, "出口 IP 探测失败").message,
      });
    }
  },

  probeServices: async () => {
    if (!isTauriRuntime()) return;
    const ctrl = get().controller;
    if (ctrl?.engineState === "starting" || ctrl?.engineState === "stopping") return;
    const runId = nextServiceProbeRunId++;
    activeServiceProbeRunId = runId;
    set({ probingServices: true, servicesError: null });
    try {
      const report = await api.probeServicesStatus(runId);
      if (activeServiceProbeRunId !== runId) return;
      const latest = get().controller;
      const expectProxy = latest?.engineState === "running";
      const routeMismatch =
        report.identity.viaProxy &&
        latest &&
        (latest.sessionEpoch !== report.identity.sessionEpoch ||
          latest.routeGeneration !== report.identity.routeGeneration);
      if (!latest || report.identity.viaProxy !== expectProxy || routeMismatch) {
        set({ probingServices: false });
        return;
      }
      set({ services: report, probingServices: false, servicesError: null });
    } catch (err) {
      if (activeServiceProbeRunId !== runId) return;
      set({
        probingServices: false,
        servicesError: formatError(err, "服务连通性检测失败").message,
      });
    }
  },

  toggleFavoriteNode: async (nodeName) => {
    if (!isTauriRuntime()) return;
    try {
      const snap = await api.toggleFavoriteNode(nodeName);
      set({ controller: snap });
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "更新节点收藏失败").message);
    }
  },

  toggleConnectionsPaused: () =>
    set((s) => {
      if (s.connectionsPaused) {
        // Resuming from pause: force one-shot baseline rebuild on next snapshot so idle connections stay idle.
        prevConnStats.clear();
        resetConnectionBaselinePending = true;
      }
      return { connectionsPaused: !s.connectionsPaused };
    }),

  startConnectionWatch: async () => {
    if (!isTauriRuntime()) return;
    const ctrl = get().controller;
    if (ctrl?.engineState !== "running") return;
    const seq = ++connectionWatchRequestSeq;
    set({ connectionsDisconnected: false });
    try {
      await api.startConnectionWatch();
    } catch {
      if (seq === connectionWatchRequestSeq) {
        set({ connectionsDisconnected: true });
      }
    }
  },

  stopConnectionWatch: () => {
    if (!isTauriRuntime()) return;
    connectionWatchRequestSeq += 1;
    void api.stopConnectionWatch().catch(() => {});
  },

  closeConnection: async (id) => {
    if (!isTauriRuntime()) return;
    try {
      await api.closeConnections([id], false);
      const nowMs = Date.now();
      prevConnStats.delete(id);
      set((s) => {
        const target = s.connections.find((c) => String(c.id) === id);
        const remaining = s.connections.filter((c) => String(c.id) !== id);
        if (!target) return { connections: remaining };
        const closedEntry: ActiveConnectionItem = {
          ...target,
          downSpeed: 0,
          upSpeed: 0,
          closedAt: nowMs,
        };
        const nextHistory = [
          closedEntry,
          ...s.connectionHistory.filter((h) => String(h.id) !== id),
        ].slice(0, MAX_CONNECTION_HISTORY);
        return {
          connections: remaining,
          connectionHistory: nextHistory,
        };
      });
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "断开连接失败").message);
    }
  },

  closeAllConnections: async () => {
    if (!isTauriRuntime()) return;
    try {
      await api.closeConnections(undefined, true);
      const nowMs = Date.now();
      prevConnStats.clear();
      set((s) => {
        const closedBatch: ActiveConnectionItem[] = s.connections.map((c) => ({
          ...c,
          downSpeed: 0,
          upSpeed: 0,
          closedAt: nowMs,
        }));
        const seen = new Set<string>();
        const merged: ActiveConnectionItem[] = [];
        for (const item of [...closedBatch, ...s.connectionHistory]) {
          const key = String(item.id);
          if (seen.has(key)) continue;
          seen.add(key);
          merged.push(item);
          if (merged.length >= MAX_CONNECTION_HISTORY) break;
        }
        return { connections: [], connectionHistory: merged };
      });
      useToastStore.getState().pushToast("success", "已断开全部活跃连接");
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "断开全部连接失败").message);
    }
  },

  refreshServicePresets: async () => {
    if (!isTauriRuntime()) return;
    try {
      const res = await api.getServicePresets();
      set({
        servicePresets: res.presets,
        selectedServiceIds: res.selectedIds,
      });
    } catch {
      // Ignore silently.
    }
  },

  setServiceCheckIds: async (ids) => {
    if (!isTauriRuntime() || get().savingServiceIds) return;
    set({ savingServiceIds: true });
    try {
      const saved = await api.setServiceCheckIds(ids);
      set({ selectedServiceIds: saved, savingServiceIds: false });
      void get().probeServices();
    } catch (err) {
      set({ savingServiceIds: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "保存服务检测预设失败").message);
    }
  },

  setIpv6Enabled: async (enabled) => {
    if (!isTauriRuntime() || get().updatingIpv6) return;
    set({ updatingIpv6: true });
    try {
      const snap = await api.setIpv6Enabled(enabled);
      set({ controller: snap, updatingIpv6: false });
      const msg = enabled ? "已开启 IPv6 解析与转发" : "已关闭 IPv6（优先 IPv4 首包）";
      useToastStore.getState().pushToast("success", msg);
    } catch (err) {
      set({ updatingIpv6: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "更新 IPv6 设置失败").message);
    }
  },

  setPersonalRules: async (directRules, proxyRules) => {
    if (!isTauriRuntime() || get().savingPersonalRules) return false;
    set({ savingPersonalRules: true });
    try {
      const snap = await api.setPersonalRules(directRules, proxyRules);
      set({ controller: snap, savingPersonalRules: false });
      const msg = `已保存个人分流白名单（直连 ${snap.directRules.length} · 代理 ${snap.proxyRules.length}）`;
      useToastStore.getState().pushToast("success", msg);
      return true;
    } catch (err) {
      set({ savingPersonalRules: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "保存个人分流白名单失败").message);
      return false;
    }
  },

  addPersonalRule: async (entry, action) => {
    if (!isTauriRuntime() || get().savingPersonalRules) return false;
    set({ savingPersonalRules: true });
    try {
      const snap = await api.addPersonalRule(entry, action);
      set({ controller: snap, savingPersonalRules: false });
      const label = action === "direct" ? "直连" : "代理";
      const msg = `已将 ${entry} 加入${label}白名单（新连接生效）`;
      useToastStore.getState().pushToast("success", msg);
      return true;
    } catch (err) {
      set({ savingPersonalRules: false });
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "加入个人分流白名单失败").message);
      return false;
    }
  },

  checkAppUpdate: async () => {
    if (!isTauriRuntime() || get().checkingUpdate) return;
    set({ checkingUpdate: true, updateCheckError: null });
    try {
      const info = await api.checkAppUpdate();
      set({ updateInfo: info, checkingUpdate: false, updateCheckError: null });
      if (info.hasUpdate) {
        useToastStore
          .getState()
          .pushToast("info", `发现新版本 v${info.latestVersion}`);
      } else {
        useToastStore
          .getState()
          .pushToast("success", `当前已是最新版本 v${info.currentVersion}`);
      }
    } catch (err) {
      const msg = formatError(err, "检查更新失败").message;
      set({ checkingUpdate: false, updateInfo: null, updateCheckError: msg });
      useToastStore.getState().pushToast("error", msg);
    }
  },

  openReleaseUrl: async (url) => {
    if (!isTauriRuntime()) return;
    try {
      await api.openReleaseUrl(url);
    } catch (err) {
      useToastStore
        .getState()
        .pushToast("error", formatError(err, "打开下载页失败").message);
    }
  },

  probeDiagnostics: async () => {
    await Promise.all([get().probeExitIp(), get().probeServices()]);
  },
}));
