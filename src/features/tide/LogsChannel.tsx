import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, Search, Trash2, Unplug, X } from "lucide-react";
import { PageHeader, copyToClipboard, formatBytes, useToastStore } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type { ActiveConnectionItem, LogEntry, TideLogLevel } from "../../types";

type SubView = "connections" | "logs";
type FilterLevel = "all" | "info" | "warning" | "error";
type ConnFilter = "all" | "proxy" | "direct";

const LEVEL_FILTERS: { id: FilterLevel; label: string }[] = [
  { id: "all", label: "ALL" },
  { id: "info", label: "INFO" },
  { id: "warning", label: "WARN" },
  { id: "error", label: "ERROR" },
];

const CONN_FILTERS: { id: ConnFilter; label: string }[] = [
  { id: "all", label: "ALL" },
  { id: "proxy", label: "PROXY" },
  { id: "direct", label: "DIRECT" },
];

function isDirectConnection(conn: ActiveConnectionItem): boolean {
  const chains = conn.chains ?? [];
  return chains.some((c) => c.trim().toUpperCase() === "DIRECT");
}

function formatConnLine(conn: ActiveConnectionItem): string {
  const net = (conn.network ?? conn.metadata?.network ?? "tcp").toUpperCase();
  const proc = extractProcessName(conn);
  const procPart = proc ? ` [${proc}]` : "";
  return `[${net}]${procPart} ${formatTarget(conn)} | ${formatChains(conn)} | ${formatRule(conn)} | ↓${formatBytes(conn.download ?? 0)} ↑${formatBytes(conn.upload ?? 0)}`;
}

function formatTime(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function levelTextTone(level: TideLogLevel): string {
  switch (level) {
    case "error":
      return "text-[var(--swiss-danger)] font-medium";
    case "warning":
      return "text-[var(--swiss-warning)]";
    case "debug":
      return "text-[var(--swiss-ink-muted)]";
    default:
      return "text-[var(--swiss-accent)]";
  }
}

function formatLogLine(entry: LogEntry): string {
  const lv = entry.level === "warning" ? "WARN" : entry.level.toUpperCase();
  return `${formatTime(entry.timeMs)} [${entry.source.toUpperCase()}] [${lv}] ${entry.text}`;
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

export function sortConnectionsActiveFirst(
  list: ActiveConnectionItem[]
): ActiveConnectionItem[] {
  return [...list].sort((a, b) => {
    const speedA = (a.downSpeed ?? 0) + (a.upSpeed ?? 0);
    const speedB = (b.downSpeed ?? 0) + (b.upSpeed ?? 0);
    const activeA = speedA > 0 ? 1 : 0;
    const activeB = speedB > 0 ? 1 : 0;
    if (activeA !== activeB) return activeB - activeA;
    if (activeA === 1 && speedA !== speedB) return speedB - speedA;
    const startDiff = parseStartMs(b.start) - parseStartMs(a.start);
    if (startDiff !== 0) return startDiff;
    return (b.download ?? 0) + (b.upload ?? 0) - ((a.download ?? 0) + (a.upload ?? 0));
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

function formatDuration(start: string | number | undefined): string {
  if (start === undefined || start === null || start === "") return "—";
  const startMs =
    typeof start === "number"
      ? start < 1_000_000_000_000
        ? start * 1000
        : start
      : Date.parse(start);
  if (!Number.isFinite(startMs)) return "—";
  const secs = Math.max(0, Math.floor((Date.now() - startMs) / 1000));
  if (secs < 60) return `${secs}s`;
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `${mins}m ${secs % 60}s`;
  const hrs = Math.floor(mins / 60);
  return `${hrs}h ${mins % 60}m`;
}

export function LogsChannel() {
  const logs = useAppStore((s) => s.logs);
  const logsPaused = useAppStore((s) => s.logsPaused);
  const connections = useAppStore((s) => s.connections);
  const connectionsPaused = useAppStore((s) => s.connectionsPaused);
  const connectionsTruncated = useAppStore((s) => s.connectionsTruncated);
  const connectionsTotalCount = useAppStore((s) => s.connectionsTotalCount);
  const connectionsDisconnected = useAppStore((s) => s.connectionsDisconnected);
  const savingPersonalRules = useAppStore((s) => s.savingPersonalRules);
  const controller = useAppStore((s) => s.controller);

  const clearLogs = useAppStore((s) => s.clearLogs);
  const toggleLogsPaused = useAppStore((s) => s.toggleLogsPaused);
  const toggleConnectionsPaused = useAppStore((s) => s.toggleConnectionsPaused);
  const startConnectionWatch = useAppStore((s) => s.startConnectionWatch);
  const stopConnectionWatch = useAppStore((s) => s.stopConnectionWatch);
  const closeConnection = useAppStore((s) => s.closeConnection);
  const closeAllConnections = useAppStore((s) => s.closeAllConnections);
  const addPersonalRule = useAppStore((s) => s.addPersonalRule);
  const pushToast = useToastStore((s) => s.pushToast);

  const [subView, setSubView] = useState<SubView>("connections");
  const [connFilter, setConnFilter] = useState<ConnFilter>("all");
  const [levelFilter, setLevelFilter] = useState<FilterLevel>("all");
  const [keyword, setKeyword] = useState("");
  const [copiedId, setCopiedId] = useState<number | "all" | null>(null);
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const copyTimerRef = useRef<number | null>(null);
  const aliveRef = useRef(true);

  const isRunning = controller?.engineState === "running";
  const sessionEpoch = controller?.sessionEpoch ?? 0;

  useEffect(() => {
    if (subView === "connections" && isRunning) {
      void startConnectionWatch();
      return () => {
        stopConnectionWatch();
      };
    }
    stopConnectionWatch();
    return undefined;
  }, [subView, isRunning, sessionEpoch, startConnectionWatch, stopConnectionWatch]);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
        copyTimerRef.current = null;
      }
    };
  }, []);

  const markCopied = (target: number | "all") => {
    setCopiedId(target);
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      if (!aliveRef.current) return;
      setCopiedId(null);
      copyTimerRef.current = null;
    }, 1500);
  };

  const filteredConnections = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    const list = connections.filter((c) => {
      const direct = isDirectConnection(c);
      if (connFilter === "direct" && !direct) return false;
      if (connFilter === "proxy" && direct) return false;
      if (!q) return true;
      const target = formatTarget(c).toLowerCase();
      const rule = formatRule(c).toLowerCase();
      const chains = formatChains(c).toLowerCase();
      const proc = (extractProcessName(c) ?? "").toLowerCase();
      return (
        target.includes(q) ||
        rule.includes(q) ||
        chains.includes(q) ||
        proc.includes(q)
      );
    });
    return sortConnectionsActiveFirst(list);
  }, [connections, connFilter, keyword]);

  const filteredLogs = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    return logs.filter((entry) => {
      if (levelFilter !== "all" && entry.level !== levelFilter) return false;
      if (q && !entry.text.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [logs, levelFilter, keyword]);

  const handleCopyLine = async (entry: LogEntry) => {
    const ok = await copyToClipboard(formatLogLine(entry));
    if (!aliveRef.current) return;
    if (!ok) {
      pushToast("error", "复制日志失败");
      return;
    }
    markCopied(entry.id);
    pushToast("success", "已复制该条日志");
  };

  const handleCopyAll = async () => {
    if (subView === "connections") {
      if (filteredConnections.length === 0) return;
      const ok = await copyToClipboard(filteredConnections.map(formatConnLine).join("\n"));
      if (!aliveRef.current) return;
      if (!ok) {
        pushToast("error", "复制连接列表失败");
        return;
      }
      markCopied("all");
      pushToast("success", `已复制 ${filteredConnections.length} 条活跃连接`);
      return;
    }
    if (filteredLogs.length === 0) return;
    const ok = await copyToClipboard(filteredLogs.map(formatLogLine).join("\n"));
    if (!aliveRef.current) return;
    if (!ok) {
      pushToast("error", "复制日志失败");
      return;
    }
    markCopied("all");
    pushToast("success", `已复制 ${filteredLogs.length} 条日志`);
  };

  useEffect(() => {
    if (subView !== "logs" || logsPaused) return;
    const el = viewportRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [subView, filteredLogs.length, logsPaused]);

  const isPaused = subView === "connections" ? connectionsPaused : logsPaused;

  return (
    <div className="h-full flex flex-col overflow-hidden bg-[var(--swiss-bg)]">
      <div className="shrink-0 w-full max-w-[1440px] mx-auto px-8 pt-7 pb-4">
        <PageHeader
          eyebrow="04 · CONNECTIONS"
          title="连接与日志"
          right={
            <div className="flex items-end gap-6 shrink-0">
              {/* Sub-view Editorial Tabs */}
              <div
                role="tablist"
                aria-label="视图切换"
                className="inline-flex items-center gap-4 shrink-0"
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={subView === "connections"}
                  onClick={() => setSubView("connections")}
                  className={`relative pb-1.5 font-mono text-[11px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                    subView === "connections"
                      ? "text-[var(--swiss-ink)] font-medium"
                      : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                  }`}
                >
                  <span>CONNECTIONS</span>
                  {subView === "connections" && (
                    <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                  )}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={subView === "logs"}
                  onClick={() => setSubView("logs")}
                  className={`relative pb-1.5 font-mono text-[11px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                    subView === "logs"
                      ? "text-[var(--swiss-ink)] font-medium"
                      : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                  }`}
                >
                  <span>LOGS</span>
                  {subView === "logs" && (
                    <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                  )}
                </button>
              </div>

              {/* Frameless Bottom-Rule Search */}
              <div className="relative w-44 border-b border-[var(--swiss-rule)] focus-within:border-[var(--swiss-ink)] transition-colors shrink-0">
                <Search className="w-3 h-3 text-[var(--swiss-ink-muted)] absolute left-0 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="text"
                  value={keyword}
                  onChange={(e) => setKeyword(e.target.value)}
                  placeholder={subView === "connections" ? "过滤域名 / 规则 / 进程" : "过滤关键词"}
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

              {/* Pause / Copy / Clear Minimal Triggers */}
              <div className="flex items-end gap-4 shrink-0">
                <button
                  type="button"
                  aria-pressed={isPaused}
                  data-tooltip={
                    subView === "connections"
                      ? connectionsPaused
                        ? "恢复连接列表刷新"
                        : "暂停连接列表刷新"
                      : logsPaused
                        ? "恢复接收与自动滚动"
                        : "暂停日志流滚动"
                  }
                  onClick={subView === "connections" ? toggleConnectionsPaused : toggleLogsPaused}
                  className={`relative pb-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                    isPaused
                      ? "text-[var(--swiss-warning)] font-medium"
                      : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)]"
                  }`}
                >
                  <span>{isPaused ? "PAUSED" : "PAUSE"}</span>
                  {isPaused && (
                    <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--swiss-warning)]" />
                  )}
                </button>

                <button
                  type="button"
                  disabled={
                    subView === "connections"
                      ? filteredConnections.length === 0
                      : filteredLogs.length === 0
                  }
                  aria-label={subView === "connections" ? "复制当前连接列表" : "复制当前筛选日志"}
                  data-tooltip={
                    copiedId === "all"
                      ? "已复制"
                      : subView === "connections"
                        ? `复制当前连接列表（${filteredConnections.length} 条）`
                        : `复制当前视图日志（${filteredLogs.length} 条）`
                  }
                  onClick={() => void handleCopyAll()}
                  className="pb-1.5 inline-flex items-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] disabled:opacity-35 transition-colors cursor-pointer"
                >
                  {copiedId === "all" ? (
                    <Check className="w-3.5 h-3.5 text-[var(--swiss-success)]" />
                  ) : (
                    <Copy className="w-3.5 h-3.5" />
                  )}
                </button>

                {subView === "connections" ? (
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
                ) : (
                  <button
                    type="button"
                    aria-label="清空当前视图日志"
                    data-tooltip="清空当前视图日志"
                    onClick={clearLogs}
                    className="pb-1.5 inline-flex items-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            </div>
          }
        />
      </div>

      {/* Frameless Editorial Stream Stage */}
      <div className="flex-1 min-h-0 px-8 pb-6">
        <div className="h-full w-full max-w-[1440px] mx-auto flex flex-col overflow-hidden">
          {/* Sub-bar: Filter Index Tabs + Stream Status Metadata */}
          <div className="shrink-0 pb-2.5 border-b border-[var(--swiss-rule)] flex items-end justify-between gap-4">
            <div className="flex items-center gap-4">
              {subView === "connections"
                ? CONN_FILTERS.map((cf) => {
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
                  })
                : LEVEL_FILTERS.map((lv) => {
                    const active = levelFilter === lv.id;
                    return (
                      <button
                        key={lv.id}
                        type="button"
                        onClick={() => setLevelFilter(lv.id)}
                        className={`relative pb-2.5 -mb-[11px] font-mono text-[10.5px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                          active
                            ? "text-[var(--swiss-ink)] font-medium"
                            : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                        }`}
                      >
                        <span>{lv.label}</span>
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
                    subView === "connections" && connectionsDisconnected
                      ? "bg-[var(--swiss-warning)]"
                      : isRunning && !isPaused
                        ? "bg-[var(--brand-signal)] signal-pulse"
                        : "border border-[var(--swiss-ink-muted)] bg-transparent"
                  }`}
                />
                <span>
                  {subView === "connections"
                    ? isRunning
                      ? connectionsDisconnected
                        ? "DISCONNECTED"
                        : connectionsPaused
                          ? "PAUSED"
                          : "LIVE"
                      : "STANDBY"
                    : isRunning
                      ? logsPaused
                        ? "PAUSED"
                        : "LIVE"
                      : "WAITING"}
                </span>
              </span>
              <span className="text-[var(--swiss-rule-strong)]">/</span>
              <span>
                {subView === "connections"
                  ? connectionsTruncated
                    ? `${filteredConnections.length} / ${connectionsTotalCount} ACTIVE（已截断）`
                    : `${filteredConnections.length} / ${connections.length} ACTIVE`
                  : `${filteredLogs.length} / ${logs.length} LINES`}
              </span>
            </div>
          </div>

          {/* Connections List */}
          <div
            className={`flex-1 min-h-0 overflow-y-auto divide-y divide-[var(--swiss-rule)] ${
              subView === "connections" ? "block" : "hidden"
            }`}
          >
            {filteredConnections.length > 0 ? (
              filteredConnections.map((conn) => {
                const proc = extractProcessName(conn);
                const net = (conn.network ?? conn.metadata?.network ?? "tcp").toUpperCase();
                const connId = String(conn.id);
                const ruleTarget = extractRuleTarget(conn);
                const downSpeed = conn.downSpeed ?? 0;
                const upSpeed = conn.upSpeed ?? 0;
                const isLiveTransfer = downSpeed + upSpeed > 0;
                return (
                  <div
                    key={connId}
                    className="group py-3 flex items-center justify-between gap-4 hover:bg-[var(--swiss-surface)]/45 transition-colors"
                  >
                    <div className="min-w-0 flex-1 space-y-1">
                      <div className="flex items-center gap-2.5 min-w-0 font-mono">
                        {isLiveTransfer && (
                          <span
                            aria-hidden="true"
                            className="w-1.5 h-1.5 rounded-full bg-[var(--brand-signal)] shrink-0"
                          />
                        )}
                        <span className="text-[10px] tracking-[0.12em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                          {net}
                        </span>
                        <span className="text-[13px] font-medium text-[var(--swiss-ink)] truncate">
                          {formatTarget(conn)}
                        </span>
                        {proc && (
                          <span className="text-[10.5px] text-[var(--swiss-accent)] shrink-0">
                            / {proc}
                          </span>
                        )}
                      </div>
                      <div className="flex items-center gap-2 flex-wrap font-mono text-[10.5px] text-[var(--swiss-ink-muted)]">
                        <span className="text-[var(--swiss-ink-secondary)]">
                          {formatChains(conn)}
                        </span>
                        <span className="text-[var(--swiss-rule-strong)]">·</span>
                        <span className="truncate">{formatRule(conn)}</span>
                      </div>
                    </div>

                    <div className="shrink-0 flex items-center gap-4 font-mono text-[11px] tabular-nums">
                      {ruleTarget && (
                        <div className="flex items-center gap-1.5 text-[10px] tracking-[0.12em] uppercase opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity">
                          <button
                            type="button"
                            disabled={savingPersonalRules}
                            data-tooltip={`将 ${ruleTarget} 加入始终直连`}
                            onClick={() => void addPersonalRule(ruleTarget, "direct")}
                            className="text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] disabled:opacity-35 transition-colors cursor-pointer"
                          >
                            DIRECT
                          </button>
                          <span className="text-[var(--swiss-rule-strong)]">/</span>
                          <button
                            type="button"
                            disabled={savingPersonalRules}
                            data-tooltip={`将 ${ruleTarget} 加入始终代理`}
                            onClick={() => void addPersonalRule(ruleTarget, "proxy")}
                            className="text-[var(--swiss-ink-muted)] hover:text-[var(--brand-signal)] disabled:opacity-35 transition-colors cursor-pointer"
                          >
                            PROXY
                          </button>
                        </div>
                      )}
                      <div className="text-right">
                        <div className="text-[var(--swiss-ink-secondary)]">
                          ↓ {formatBytes(conn.download ?? 0)} · ↑ {formatBytes(conn.upload ?? 0)}
                        </div>
                        <div className="text-[10px] flex items-center justify-end gap-2">
                          {isLiveTransfer && (
                            <span className="text-[var(--brand-signal)]">
                              {downSpeed >= upSpeed
                                ? `↓ ${formatBytes(downSpeed)}/s`
                                : `↑ ${formatBytes(upSpeed)}/s`}
                            </span>
                          )}
                          <span className="text-[var(--swiss-ink-muted)]">
                            {formatDuration(conn.start)}
                          </span>
                        </div>
                      </div>
                      <button
                        type="button"
                        aria-label="断开此连接"
                        data-tooltip="断开此连接"
                        onClick={() => void closeConnection(connId)}
                        className="w-6 h-6 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-danger)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity cursor-pointer"
                      >
                        <X className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })
            ) : (
              <div className="h-full flex items-center justify-center font-mono text-[11.5px] tracking-[0.04em] text-[var(--swiss-ink-muted)]">
                {!isRunning
                  ? "系统代理未连接。开启代理后将在此实时显示活跃连接、命中规则与出站节点。"
                  : connections.length === 0
                    ? "当前暂无活跃代理连接。"
                    : "当前过滤条件下无匹配连接。"}
              </div>
            )}
          </div>

          {/* Logs Stream */}
          <div
            ref={viewportRef}
            className={`flex-1 min-h-0 overflow-y-auto py-3 font-mono text-[11.5px] leading-relaxed divide-y divide-[var(--swiss-rule)]/45 ${
              subView === "logs" ? "block" : "hidden"
            }`}
          >
            {filteredLogs.length > 0 ? (
              filteredLogs.map((entry) => (
                <div
                  key={entry.id}
                  className="group flex items-baseline gap-3 py-1.5 hover:bg-[var(--swiss-surface)]/45 transition-colors"
                >
                  <span className="text-[10.5px] text-[var(--swiss-ink-muted)] tabular-nums shrink-0">
                    {formatTime(entry.timeMs)}
                  </span>
                  <span className="text-[10px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)] w-10 shrink-0">
                    {entry.source}
                  </span>
                  <span
                    className={`text-[10px] tracking-[0.1em] uppercase w-11 shrink-0 ${levelTextTone(entry.level)}`}
                  >
                    {entry.level === "warning" ? "WARN" : entry.level}
                  </span>
                  <span className="flex-1 min-w-0 text-[var(--swiss-ink)]/90 break-all whitespace-pre-wrap">
                    {entry.text}
                  </span>
                  <button
                    type="button"
                    aria-label="复制此条日志"
                    data-tooltip={copiedId === entry.id ? "已复制" : "复制此条日志"}
                    onClick={() => void handleCopyLine(entry)}
                    className="w-5 h-5 shrink-0 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity cursor-pointer"
                  >
                    {copiedId === entry.id ? (
                      <Check className="w-3 h-3 text-[var(--swiss-success)]" />
                    ) : (
                      <Copy className="w-3 h-3" />
                    )}
                  </button>
                </div>
              ))
            ) : (
              <div className="h-full flex items-center justify-center font-mono text-[11.5px] tracking-[0.04em] text-[var(--swiss-ink-muted)]">
                {logs.length === 0
                  ? "暂无日志记录。连接代理或导入订阅后将实时输出宿主与 Concord 内核日志。"
                  : "当前筛选条件下无匹配日志。"}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
