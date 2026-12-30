import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, Search, Trash2, Unplug, X } from "lucide-react";
import {
  PageHeader,
  computeVirtualWindow,
  copyToClipboard,
  formatBytes,
  useToastStore,
} from "../../shell";
import {
  CONNECTION_ACTIVE_COOLDOWN_MS,
  useAppStore,
} from "../../store/useAppStore";
import type { ActiveConnectionItem, PersonalRuleAction } from "../../types";

type ConnTab = "active" | "idle" | "history";
type ConnFilter = "all" | "proxy" | "direct";

const CONN_ROW_HEIGHT = 72;
const VIRTUALIZE_THRESHOLD = 50;
const VIRTUAL_OVERSCAN = 8;

const CONN_FILTERS: { id: ConnFilter; label: string }[] = [
  { id: "all", label: "ALL" },
  { id: "proxy", label: "PROXY" },
  { id: "direct", label: "DIRECT" },
];

function isDirectConnection(conn: ActiveConnectionItem): boolean {
  const chains = conn.chains ?? [];
  return chains.some((c) => c.trim().toUpperCase() === "DIRECT");
}

function formatConnLine(conn: ActiveConnectionItem, isHistory = false): string {
  const net = (conn.network ?? conn.metadata?.network ?? "tcp").toUpperCase();
  const proc = extractProcessName(conn);
  const procPart = proc ? ` [${proc}]` : "";
  const statePrefix = isHistory ? "[CLOSED] " : "";
  return `${statePrefix}[${net}]${procPart} ${formatTarget(conn)} | ${formatChains(conn)} | ${formatRule(conn)} | ↓${formatBytes(conn.download ?? 0)} ↑${formatBytes(conn.upload ?? 0)}`;
}

function formatTime(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function extractProcessName(conn: ActiveConnectionItem): string | null {
  const proc = (conn.process ?? conn.metadata?.process)?.trim();
  if (proc) return proc;
  const path = (conn.processPath ?? conn.metadata?.processPath)?.trim();
  if (!path) return null;
  const seg = path.split(/[\\/]/).pop()?.trim();
  return seg || null;
}

function extractRuleTarget(conn: ActiveConnectionItem): string | null {
  const host =
    conn.sniffHost?.trim() ||
    conn.host?.trim() ||
    conn.metadata?.host?.trim() ||
    conn.destinationIp?.trim() ||
    conn.destinationIP?.trim() ||
    conn.metadata?.destinationIP?.trim() ||
    "";
  return host || null;
}

function formatTarget(conn: ActiveConnectionItem): string {
  const host = extractRuleTarget(conn) ?? "—";
  const port = conn.destinationPort ?? conn.metadata?.destinationPort;
  if (port !== undefined && port !== null && String(port).trim() !== "") {
    return `${host}:${port}`;
  }
  return host;
}

function parseStartMs(start: string | number | undefined): number {
  if (start === undefined || start === null || start === "") return 0;
  if (typeof start === "number") {
    if (!Number.isFinite(start)) return 0;
    return start < 1_000_000_000_000 ? start * 1000 : start;
  }
  const parsed = Date.parse(start);
  return Number.isFinite(parsed) ? parsed : 0;
}

export function isConnectionInActiveWindow(
  conn: ActiveConnectionItem,
  nowMs: number
): boolean {
  if ((conn.downSpeed ?? 0) + (conn.upSpeed ?? 0) > 0) return true;
  if (conn.lastActiveAt && conn.lastActiveAt > 0) {
    return nowMs - conn.lastActiveAt <= CONNECTION_ACTIVE_COOLDOWN_MS;
  }
  return false;
}

function compareStableByStart(a: ActiveConnectionItem, b: ActiveConnectionItem): number {
  const startDiff = parseStartMs(b.start) - parseStartMs(a.start);
  if (startDiff !== 0) return startDiff;
  return String(b.id).localeCompare(String(a.id));
}

/**
 * Stable active-first ordering: active transferring connections (including those
 * within the 4s cooldown window) are pinned above idle connections, while within
 * each tier rows remain stably ordered by start time instead of shuffling every
 * second on instantaneous byte-rate fluctuations.
 */
export function sortConnectionsActiveFirst(
  list: ActiveConnectionItem[],
  nowMs: number = Date.now()
): ActiveConnectionItem[] {
  return [...list].sort((a, b) => {
    const activeA = isConnectionInActiveWindow(a, nowMs) ? 1 : 0;
    const activeB = isConnectionInActiveWindow(b, nowMs) ? 1 : 0;
    if (activeA !== activeB) return activeB - activeA;
    return compareStableByStart(a, b);
  });
}

export function partitionLiveConnections(
  list: ActiveConnectionItem[],
  nowMs: number = Date.now()
): { active: ActiveConnectionItem[]; idle: ActiveConnectionItem[] } {
  const active: ActiveConnectionItem[] = [];
  const idle: ActiveConnectionItem[] = [];
  for (const conn of list) {
    if (isConnectionInActiveWindow(conn, nowMs)) {
      active.push(conn);
    } else {
      idle.push(conn);
    }
  }
  active.sort(compareStableByStart);
  idle.sort(compareStableByStart);
  return { active, idle };
}

function sortHistoryConnections(list: ActiveConnectionItem[]): ActiveConnectionItem[] {
  return [...list].sort((a, b) => {
    const closedDiff = (b.closedAt ?? 0) - (a.closedAt ?? 0);
    if (closedDiff !== 0) return closedDiff;
    return String(b.id).localeCompare(String(a.id));
  });
}

function formatChains(conn: ActiveConnectionItem): string {
  if (!conn.chains || conn.chains.length === 0) return "—";
  return [...conn.chains].reverse().join(" → ");
}

function formatRule(conn: ActiveConnectionItem): string {
  const r = conn.rule?.trim() || "—";
  const p = conn.rulePayload?.trim();
  return p ? `${r}(${p})` : r;
}

function formatDuration(
  start: string | number | undefined,
  endMs: number = Date.now()
): string {
  if (start === undefined || start === null || start === "") return "—";
  const startMs = parseStartMs(start);
  if (startMs <= 0) return "—";
  const secs = Math.max(0, Math.floor((endMs - startMs) / 1000));
  if (secs < 60) return `${secs}s`;
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `${mins}m ${secs % 60}s`;
  const hrs = Math.floor(mins / 60);
  return `${hrs}h ${mins % 60}m`;
}

function matchesConnFilter(
  conn: ActiveConnectionItem,
  connFilter: ConnFilter,
  queryLower: string
): boolean {
  const direct = isDirectConnection(conn);
  if (connFilter === "direct" && !direct) return false;
  if (connFilter === "proxy" && direct) return false;
  if (!queryLower) return true;
  const target = formatTarget(conn).toLowerCase();
  const rule = formatRule(conn).toLowerCase();
  const chains = formatChains(conn).toLowerCase();
  const proc = (extractProcessName(conn) ?? "").toLowerCase();
  return (
    target.includes(queryLower) ||
    rule.includes(queryLower) ||
    chains.includes(queryLower) ||
    proc.includes(queryLower)
  );
}

interface ConnectionRowProps {
  conn: ActiveConnectionItem;
  status: ConnTab;
  nowMs: number;
  savingPersonalRules: boolean;
  onAddPersonalRule: (entry: string, action: PersonalRuleAction) => void;
  onCloseConnection: (id: string) => void;
}

const ConnectionRow = memo(function ConnectionRow({
  conn,
  status,
  nowMs,
  savingPersonalRules,
  onAddPersonalRule,
  onCloseConnection,
}: ConnectionRowProps) {
  const proc = extractProcessName(conn);
  const net = (conn.network ?? conn.metadata?.network ?? "tcp").toUpperCase();
  const connId = String(conn.id);
  const ruleTarget = extractRuleTarget(conn);
  const downSpeed = conn.downSpeed ?? 0;
  const upSpeed = conn.upSpeed ?? 0;
  const hasInstantSpeed = status === "active" && downSpeed + upSpeed > 0;
  const isHistory = status === "history";

  return (
    <div
      className={`group h-[72px] px-1.5 flex items-center justify-between gap-5 border-b border-[var(--swiss-rule)] hover:bg-[var(--swiss-surface)]/45 transition-colors ${
        isHistory ? "opacity-80 hover:opacity-100" : status === "idle" ? "opacity-92 hover:opacity-100" : ""
      }`}
    >
      <div className="min-w-0 flex-1 space-y-1.5">
        <div className="flex items-center gap-2.5 min-w-0 font-mono">
          <span className="text-[10.5px] tracking-[0.12em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
            {net}
          </span>
          <span
            className={`text-[13.5px] font-medium truncate ${
              isHistory ? "text-[var(--swiss-ink-secondary)]" : "text-[var(--swiss-ink)]"
            }`}
          >
            {formatTarget(conn)}
          </span>
          {proc && (
            <span
              className={`text-[11px] shrink-0 ${
                isHistory ? "text-[var(--swiss-ink-muted)]" : "text-[var(--swiss-accent)]"
              }`}
            >
              / {proc}
            </span>
          )}
        </div>
        <div className="flex items-center gap-2 font-mono text-[11px] text-[var(--swiss-ink-muted)] min-w-0">
          <span className="text-[var(--swiss-ink-secondary)] shrink-0">
            {formatChains(conn)}
          </span>
          <span className="text-[var(--swiss-rule-strong)] shrink-0">·</span>
          <span className="truncate">{formatRule(conn)}</span>
        </div>
      </div>

      <div className="shrink-0 flex items-center gap-4 font-mono text-[11.5px] tabular-nums">
        {ruleTarget && (
          <div className="flex items-center gap-1.5 text-[10px] tracking-[0.12em] uppercase opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity">
            <button
              type="button"
              disabled={savingPersonalRules}
              data-tooltip={`将 ${ruleTarget} 加入始终直连`}
              onClick={() => onAddPersonalRule(ruleTarget, "direct")}
              className="text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] disabled:opacity-35 transition-colors cursor-pointer"
            >
              DIRECT
            </button>
            <span className="text-[var(--swiss-rule-strong)]">/</span>
            <button
              type="button"
              disabled={savingPersonalRules}
              data-tooltip={`将 ${ruleTarget} 加入始终代理`}
              onClick={() => onAddPersonalRule(ruleTarget, "proxy")}
              className="text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-accent)] disabled:opacity-35 transition-colors cursor-pointer"
            >
              PROXY
            </button>
          </div>
        )}
        <div className="text-right min-w-[164px] space-y-1">
          <div className="text-[var(--swiss-ink-secondary)] leading-[17px]">
            ↓ {formatBytes(conn.download ?? 0)} · ↑ {formatBytes(conn.upload ?? 0)}
          </div>
          <div className="h-[16px] text-[10.5px] leading-[16px] flex items-center justify-end gap-2">
            {isHistory ? (
              <>
                <span className="text-[var(--swiss-ink-muted)] tracking-[0.08em] uppercase">
                  CLOSED {conn.closedAt ? formatTime(conn.closedAt) : ""}
                </span>
                <span className="text-[var(--swiss-rule-strong)]">·</span>
                <span className="text-[var(--swiss-ink-muted)]">
                  {formatDuration(conn.start, conn.closedAt ?? nowMs)}
                </span>
              </>
            ) : status === "active" ? (
              <>
                {hasInstantSpeed ? (
                  <span className="text-[var(--swiss-accent)]">
                    {downSpeed >= upSpeed
                      ? `↓ ${formatBytes(downSpeed)}/s`
                      : `↑ ${formatBytes(upSpeed)}/s`}
                  </span>
                ) : (
                  <span className="text-[var(--swiss-accent)]/70 tracking-[0.08em] uppercase">
                    ACTIVE
                  </span>
                )}
                <span className="text-[var(--swiss-ink-muted)]">
                  {formatDuration(conn.start, nowMs)}
                </span>
              </>
            ) : (
              <>
                <span className="text-[var(--swiss-ink-muted)]/75 tracking-[0.08em] uppercase">
                  IDLE
                </span>
                <span className="text-[var(--swiss-ink-muted)]">
                  {formatDuration(conn.start, nowMs)}
                </span>
              </>
            )}
          </div>
        </div>
        {isHistory ? (
          <span aria-hidden="true" className="w-6 h-6 shrink-0" />
        ) : (
          <button
            type="button"
            aria-label="断开此连接"
            data-tooltip="断开此连接"
            onClick={() => onCloseConnection(connId)}
            className="w-6 h-6 shrink-0 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-danger)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        )}
      </div>
    </div>
  );
});

export function LogsChannel() {
  const connections = useAppStore((s) => s.connections);
  const connectionHistory = useAppStore((s) => s.connectionHistory);
  const connectionsPaused = useAppStore((s) => s.connectionsPaused);
  const connectionsTruncated = useAppStore((s) => s.connectionsTruncated);
  const connectionsTotalCount = useAppStore((s) => s.connectionsTotalCount);
  const connectionsDisconnected = useAppStore((s) => s.connectionsDisconnected);
  const savingPersonalRules = useAppStore((s) => s.savingPersonalRules);
  const controller = useAppStore((s) => s.controller);

  const clearConnectionHistory = useAppStore((s) => s.clearConnectionHistory);
  const toggleConnectionsPaused = useAppStore((s) => s.toggleConnectionsPaused);
  const startConnectionWatch = useAppStore((s) => s.startConnectionWatch);
  const stopConnectionWatch = useAppStore((s) => s.stopConnectionWatch);
  const closeConnection = useAppStore((s) => s.closeConnection);
  const closeAllConnections = useAppStore((s) => s.closeAllConnections);
  const addPersonalRule = useAppStore((s) => s.addPersonalRule);
  const pushToast = useToastStore((s) => s.pushToast);

  const [activeTab, setActiveTab] = useState<ConnTab>("active");
  const [connFilter, setConnFilter] = useState<ConnFilter>("all");
  const [keyword, setKeyword] = useState("");
  const [copiedAll, setCopiedAll] = useState(false);
  const [orderLocked, setOrderLocked] = useState(false);
  const [connScrollTop, setConnScrollTop] = useState(0);
  const [connViewportHeight, setConnViewportHeight] = useState(600);

  const connViewportRef = useRef<HTMLDivElement | null>(null);
  const tabButtonRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const scrollRafRef = useRef<number | null>(null);
  const copyTimerRef = useRef<number | null>(null);
  const aliveRef = useRef(true);
  const lockedIdsRef = useRef<string[] | null>(null);

  const isRunning = controller?.engineState === "running";
  const sessionEpoch = controller?.sessionEpoch ?? 0;

  useEffect(() => {
    if (isRunning) {
      void startConnectionWatch();
      return () => {
        stopConnectionWatch();
      };
    }
    stopConnectionWatch();
    return undefined;
  }, [isRunning, sessionEpoch, startConnectionWatch, stopConnectionWatch]);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
        copyTimerRef.current = null;
      }
      if (scrollRafRef.current !== null) {
        window.cancelAnimationFrame(scrollRafRef.current);
        scrollRafRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    const el = connViewportRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    setConnViewportHeight(el.clientHeight || 600);
    const ro = new ResizeObserver((entries) => {
      const h = entries[0]?.contentRect.height;
      if (h && h > 0) {
        setConnViewportHeight(h);
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Release order lock and reset scroll when switching tabs, filters, or proxy sessions.
  useEffect(() => {
    lockedIdsRef.current = null;
    setOrderLocked(false);
    if (connViewportRef.current) {
      connViewportRef.current.scrollTop = 0;
    }
    setConnScrollTop(0);
  }, [activeTab, connFilter, keyword, sessionEpoch, isRunning]);

  // Anchor reference timestamp to snapshot updates so scrolling or hovering
  // never invalidates memoized partitions or ConnectionRow props.
  const nowMs = useMemo(() => Date.now(), [connections, connectionHistory]);

  const { filteredActive, filteredIdle, filteredHistory, liveById, historyById } =
    useMemo(() => {
      const q = keyword.trim().toLowerCase();
      const liveMap = new Map<string, ActiveConnectionItem>();
      const matchingLive: ActiveConnectionItem[] = [];
      for (const c of connections) {
        liveMap.set(String(c.id), c);
        if (matchesConnFilter(c, connFilter, q)) {
          matchingLive.push(c);
        }
      }
      const { active, idle } = partitionLiveConnections(matchingLive, nowMs);

      const histMap = new Map<string, ActiveConnectionItem>();
      const matchingHist: ActiveConnectionItem[] = [];
      for (const h of connectionHistory) {
        const key = String(h.id);
        histMap.set(key, h);
        if (!liveMap.has(key) && matchesConnFilter(h, connFilter, q)) {
          matchingHist.push(h);
        }
      }
      const sortedHist = sortHistoryConnections(matchingHist);

      return {
        filteredActive: active,
        filteredIdle: idle,
        filteredHistory: sortedHist,
        liveById: liveMap,
        historyById: histMap,
      };
    }, [connections, connectionHistory, connFilter, keyword, nowMs]);

  const currentTabList = useMemo(() => {
    if (activeTab === "active") return filteredActive;
    if (activeTab === "idle") return filteredIdle;
    return filteredHistory;
  }, [activeTab, filteredActive, filteredIdle, filteredHistory]);

  const displayItems = useMemo<{ conn: ActiveConnectionItem; status: ConnTab }[]>(() => {
    if (orderLocked && lockedIdsRef.current) {
      const out: { conn: ActiveConnectionItem; status: ConnTab }[] = [];
      for (const id of lockedIdsRef.current) {
        const live = liveById.get(id);
        if (live) {
          out.push({
            conn: live,
            status: isConnectionInActiveWindow(live, nowMs) ? "active" : "idle",
          });
          continue;
        }
        const hist = historyById.get(id);
        if (hist) {
          out.push({ conn: hist, status: "history" });
        }
      }
      return out;
    }
    return currentTabList.map((conn) => ({ conn, status: activeTab }));
  }, [orderLocked, liveById, historyById, currentTabList, activeTab, nowMs]);

  const virtualWin = useMemo(
    () =>
      computeVirtualWindow({
        itemCount: displayItems.length,
        rowHeight: CONN_ROW_HEIGHT,
        overscan: VIRTUAL_OVERSCAN,
        visibleTop: connScrollTop,
        viewportHeight: connViewportHeight,
        threshold: VIRTUALIZE_THRESHOLD,
      }),
    [displayItems.length, connScrollTop, connViewportHeight]
  );

  const visibleItems = useMemo(
    () => displayItems.slice(virtualWin.startIndex, virtualWin.endIndex),
    [displayItems, virtualWin.startIndex, virtualWin.endIndex]
  );

  const handleLockOrder = useCallback(() => {
    if (currentTabList.length === 0) return;
    if (!lockedIdsRef.current) {
      lockedIdsRef.current = currentTabList.map((c) => String(c.id));
      setOrderLocked(true);
    }
  }, [currentTabList]);

  const handleUnlockOrder = useCallback(() => {
    lockedIdsRef.current = null;
    setOrderLocked(false);
  }, []);

  const handleConnScroll = useCallback(() => {
    const el = connViewportRef.current;
    if (!el) return;
    if (scrollRafRef.current !== null) return;
    scrollRafRef.current = window.requestAnimationFrame(() => {
      scrollRafRef.current = null;
      if (!aliveRef.current || !connViewportRef.current) return;
      setConnScrollTop(connViewportRef.current.scrollTop);
    });
  }, []);

  const handleAddPersonalRule = useCallback(
    (entry: string, action: PersonalRuleAction) => {
      void addPersonalRule(entry, action);
    },
    [addPersonalRule]
  );

  const handleCloseConnection = useCallback(
    (id: string) => {
      void closeConnection(id);
    },
    [closeConnection]
  );

  const handleClearHistory = useCallback(() => {
    clearConnectionHistory();
    lockedIdsRef.current = null;
    setOrderLocked(false);
  }, [clearConnectionHistory]);

  const handleCopyAll = async () => {
    if (currentTabList.length === 0) return;
    const isHist = activeTab === "history";
    const lines = currentTabList.map((c) => formatConnLine(c, isHist));
    const ok = await copyToClipboard(lines.join("\n"));
    if (!aliveRef.current) return;
    if (!ok) {
      pushToast("error", "复制连接列表失败");
      return;
    }
    setCopiedAll(true);
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      if (!aliveRef.current) return;
      setCopiedAll(false);
      copyTimerRef.current = null;
    }, 1500);
    pushToast("success", `已复制 ${lines.length} 条连接记录`);
  };

  const tabItems: { id: ConnTab; label: string; count: number }[] = [
    { id: "active", label: "ACTIVE", count: filteredActive.length },
    { id: "idle", label: "IDLE", count: filteredIdle.length },
    { id: "history", label: "HISTORY", count: filteredHistory.length },
  ];

  const liveTotalFiltered = filteredActive.length + filteredIdle.length;

  return (
    <div className="h-full flex flex-col overflow-hidden bg-[var(--swiss-bg)]">
      <div className="shrink-0 w-full max-w-[1440px] mx-auto px-4 sm:px-8 pt-7 pb-4">
        <PageHeader
          eyebrow="04 · CONNECTIONS"
          title="连接"
          right={
            <div className="flex items-end gap-6 shrink-0">
              {/* Primary 3-Tab Switch: ACTIVE / IDLE / HISTORY */}
              <div
                role="tablist"
                aria-label="连接状态视图"
                className="inline-flex items-center gap-4 shrink-0"
              >
                {tabItems.map((tab, idx) => {
                  const selected = activeTab === tab.id;
                  return (
                    <button
                      key={tab.id}
                      id={`tide-conn-tab-${tab.id}`}
                      ref={(el) => {
                        tabButtonRefs.current[idx] = el;
                      }}
                      type="button"
                      role="tab"
                      aria-selected={selected}
                      aria-controls="tide-conn-panel"
                      tabIndex={selected ? 0 : -1}
                      onClick={() => setActiveTab(tab.id)}
                      onKeyDown={(e) => {
                        if (e.altKey || e.ctrlKey || e.metaKey || e.nativeEvent.isComposing) {
                          return;
                        }
                        if (e.key === "ArrowRight" || e.key === "ArrowDown") {
                          e.preventDefault();
                          const next = (idx + 1) % tabItems.length;
                          tabButtonRefs.current[next]?.focus();
                          setActiveTab(tabItems[next].id);
                        } else if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
                          e.preventDefault();
                          const prev = (idx - 1 + tabItems.length) % tabItems.length;
                          tabButtonRefs.current[prev]?.focus();
                          setActiveTab(tabItems[prev].id);
                        } else if (e.key === "Home") {
                          e.preventDefault();
                          tabButtonRefs.current[0]?.focus();
                          setActiveTab(tabItems[0].id);
                        } else if (e.key === "End") {
                          e.preventDefault();
                          const last = tabItems.length - 1;
                          tabButtonRefs.current[last]?.focus();
                          setActiveTab(tabItems[last].id);
                        }
                      }}
                      className={`relative pb-1.5 inline-flex items-baseline gap-1.5 font-mono text-[11px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                        selected
                          ? "text-[var(--swiss-ink)] font-medium"
                          : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                      }`}
                    >
                      <span>{tab.label}</span>
                      <span
                        className={`text-[10px] tabular-nums ${
                          selected
                            ? tab.id === "active"
                              ? "text-[var(--swiss-accent)]"
                              : "text-[var(--swiss-ink-secondary)]"
                            : "text-[var(--swiss-ink-muted)]/75"
                        }`}
                      >
                        {tab.count}
                      </span>
                      {selected && (
                        <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                      )}
                    </button>
                  );
                })}
              </div>

              {/* Frameless Bottom-Rule Search */}
              <div className="relative w-44 border-b border-[var(--swiss-rule)] focus-within:border-[var(--swiss-ink)] transition-colors shrink-0">
                <Search className="w-3 h-3 text-[var(--swiss-ink-muted)] absolute left-0 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="text"
                  value={keyword}
                  onChange={(e) => setKeyword(e.target.value)}
                  placeholder="过滤域名 / 规则 / 进程"
                  className={`w-full h-7 pl-5 bg-transparent text-xs font-mono text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)] ${
                    keyword ? "pr-5" : "pr-1"
                  }`}
                />
                {keyword && (
                  <button
                    type="button"
                    aria-label="清空过滤词"
                    onClick={() => setKeyword("")}
                    className="w-4 h-4 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] absolute right-0 top-1/2 -translate-y-1/2 cursor-pointer"
                  >
                    <X className="w-3 h-3" />
                  </button>
                )}
              </div>

              {/* Pause / Copy / Close-All or Clear-History Minimal Triggers */}
              <div className="flex items-end gap-4 shrink-0">
                <button
                  type="button"
                  aria-pressed={connectionsPaused}
                  data-tooltip={
                    connectionsPaused ? "恢复连接列表刷新" : "暂停连接列表刷新"
                  }
                  onClick={toggleConnectionsPaused}
                  className={`relative pb-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                    connectionsPaused
                      ? "text-[var(--swiss-warning)] font-medium"
                      : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)]"
                  }`}
                >
                  <span>{connectionsPaused ? "PAUSED" : "PAUSE"}</span>
                  {connectionsPaused && (
                    <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--swiss-warning)]" />
                  )}
                </button>

                <button
                  type="button"
                  disabled={currentTabList.length === 0}
                  aria-label="复制当前连接列表"
                  data-tooltip={
                    copiedAll
                      ? "已复制"
                      : `复制当前列表（${currentTabList.length} 条）`
                  }
                  onClick={() => void handleCopyAll()}
                  className="pb-1.5 inline-flex items-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] disabled:opacity-35 transition-colors cursor-pointer"
                >
                  {copiedAll ? (
                    <Check className="w-3.5 h-3.5 text-[var(--swiss-success)]" />
                  ) : (
                    <Copy className="w-3.5 h-3.5" />
                  )}
                </button>

                {activeTab === "history" ? (
                  <button
                    type="button"
                    disabled={connectionHistory.length === 0}
                    aria-label="清空历史连接"
                    data-tooltip="清空历史连接记录"
                    onClick={handleClearHistory}
                    className="pb-1.5 inline-flex items-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] disabled:opacity-35 transition-colors cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={!isRunning || connections.length === 0}
                    aria-label="断开全部活跃连接"
                    data-tooltip="断开全部活跃连接"
                    onClick={() => void closeAllConnections()}
                    className="pb-1.5 inline-flex items-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-danger)] disabled:opacity-35 transition-colors cursor-pointer"
                  >
                    <Unplug className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            </div>
          }
        />
      </div>

      {/* Frameless Editorial Stream Stage */}
      <div className="flex-1 min-h-0 px-4 sm:px-8 pb-6">
        <div className="h-full w-full max-w-[1440px] mx-auto flex flex-col overflow-hidden">
          {/* Sub-bar: Route Filter Tabs + Stream Status Metadata */}
          <div className="shrink-0 pb-2.5 border-b border-[var(--swiss-rule)] flex items-end justify-between gap-4">
            <div className="flex items-center gap-4">
              {CONN_FILTERS.map((cf) => {
                const active = connFilter === cf.id;
                return (
                  <button
                    key={cf.id}
                    type="button"
                    onClick={() => setConnFilter(cf.id)}
                    className={`relative pb-2.5 -mb-[11px] font-mono text-[10.5px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                      active
                        ? "text-[var(--swiss-ink)] font-medium"
                        : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                    }`}
                  >
                    <span>{cf.label}</span>
                    {active && (
                      <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                    )}
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-3 font-mono text-[10px] tracking-[0.14em] uppercase text-[var(--swiss-ink-muted)] tabular-nums">
              <span className="inline-flex items-center gap-2">
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    connectionsDisconnected
                      ? "bg-[var(--swiss-warning)]"
                      : orderLocked && isRunning && !connectionsPaused
                        ? "bg-[var(--swiss-accent)]"
                        : isRunning && !connectionsPaused
                          ? "bg-[var(--brand-signal)] signal-pulse"
                          : "border border-[var(--swiss-ink-muted)] bg-transparent"
                  }`}
                />
                <span>
                  {isRunning
                    ? connectionsDisconnected
                      ? "DISCONNECTED"
                      : connectionsPaused
                        ? "PAUSED"
                        : orderLocked
                          ? "LOCKED"
                          : "LIVE"
                    : "STANDBY"}
                </span>
              </span>
              <span className="text-[var(--swiss-rule-strong)]">/</span>
              <span>
                {connectionsTruncated && activeTab !== "history"
                  ? `${liveTotalFiltered} / ${connectionsTotalCount} LIVE（已截断）`
                  : `${currentTabList.length} ${activeTab.toUpperCase()}`}
              </span>
            </div>
          </div>

          {/* Virtualized 72px Connection List */}
          <div
            ref={connViewportRef}
            role="tabpanel"
            id="tide-conn-panel"
            aria-labelledby={`tide-conn-tab-${activeTab}`}
            onScroll={handleConnScroll}
            onMouseEnter={handleLockOrder}
            onMouseLeave={handleUnlockOrder}
            className="flex-1 min-h-0 overflow-y-auto"
          >
            {displayItems.length > 0 ? (
              <div
                style={{
                  paddingTop: virtualWin.topPadPx,
                  paddingBottom: virtualWin.bottomPadPx,
                }}
              >
                {visibleItems.map((item) => (
                  <ConnectionRow
                    key={String(item.conn.id)}
                    conn={item.conn}
                    status={item.status}
                    nowMs={nowMs}
                    savingPersonalRules={savingPersonalRules}
                    onAddPersonalRule={handleAddPersonalRule}
                    onCloseConnection={handleCloseConnection}
                  />
                ))}
              </div>
            ) : (
              <div className="h-full min-h-[260px] flex flex-col items-center justify-center text-center p-6 gap-2.5">
                <p className="font-mono text-[13px] tracking-[0.06em] text-[var(--swiss-ink)]">
                  {!isRunning
                    ? "系统代理未连接"
                    : activeTab === "active"
                      ? "当前暂无活跃连接"
                      : activeTab === "idle"
                        ? "当前暂无空闲连接"
                        : "暂无历史连接记录"}
                </p>
                <p className="text-xs text-[var(--swiss-ink-muted)] max-w-[360px]">
                  {!isRunning
                    ? "开启代理后，将在此实时追踪活跃、空闲与已关闭的连接。"
                    : activeTab === "active"
                      ? "正在传输数据的实时会话会置顶显示在此列表中。"
                      : activeTab === "idle"
                        ? "暂未收发数据的保活长连接会归类至此视图。"
                        : "断开或结束后的连接摘要会保留在历史记录中。"}
                </p>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
