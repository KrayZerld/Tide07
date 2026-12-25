import { useEffect, useMemo, useRef, useState } from "react";
import { Pause, Play, Search, Trash2 } from "lucide-react";
import { PageHeader } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type { TideLogLevel } from "../../types";

type FilterLevel = "all" | "info" | "warning" | "error";

const LEVEL_FILTERS: { id: FilterLevel; label: string }[] = [
  { id: "all", label: "ALL" },
  { id: "info", label: "INFO" },
  { id: "warning", label: "WARN" },
  { id: "error", label: "ERROR" },
];

function formatTime(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function levelBadgeTone(level: TideLogLevel): string {
  switch (level) {
    case "error":
      return "text-[var(--swiss-danger)] border-[var(--swiss-danger)]/40 bg-[var(--swiss-danger-soft)]";
    case "warning":
      return "text-[var(--swiss-warning)] border-[var(--swiss-warning)]/40";
    case "debug":
      return "text-[var(--swiss-ink-muted)] border-[var(--swiss-rule)]";
    default:
      return "text-[var(--swiss-accent)] border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)]";
  }
}

export function LogsChannel() {
  const logs = useAppStore((s) => s.logs);
  const logsPaused = useAppStore((s) => s.logsPaused);
  const controller = useAppStore((s) => s.controller);
  const clearLogs = useAppStore((s) => s.clearLogs);
  const toggleLogsPaused = useAppStore((s) => s.toggleLogsPaused);

  const [levelFilter, setLevelFilter] = useState<FilterLevel>("all");
  const [keyword, setKeyword] = useState("");
  const viewportRef = useRef<HTMLDivElement | null>(null);

  const filteredLogs = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    return logs.filter((entry) => {
      if (levelFilter !== "all" && entry.level !== levelFilter) return false;
      if (q && !entry.text.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [logs, levelFilter, keyword]);

  useEffect(() => {
    if (logsPaused) return;
    const el = viewportRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [filteredLogs.length, logsPaused]);

  const isRunning = controller?.engineState === "running";

  return (
    <div className="h-full flex flex-col overflow-hidden bg-[var(--swiss-bg)]">
      <div className="shrink-0 w-full max-w-[1040px] mx-auto px-6 pt-6 pb-4 space-y-4">
        <PageHeader
          eyebrow="04 · LOGS"
          title="运行日志"
          right={
            <div className="flex items-center gap-2">
              <div className="inline-flex rounded-[4px] border border-[var(--swiss-rule)] bg-[var(--swiss-surface)] p-0.5">
                {LEVEL_FILTERS.map((lv) => {
                  const active = levelFilter === lv.id;
                  return (
                    <button
                      key={lv.id}
                      type="button"
                      onClick={() => setLevelFilter(lv.id)}
                      className={`px-2 py-0.5 text-[10.5px] font-mono rounded-[3px] transition-colors cursor-pointer ${
                        active
                          ? "bg-[var(--swiss-accent)] text-[var(--swiss-accent-ink)] font-semibold"
                          : "text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)]"
                      }`}
                    >
                      {lv.label}
                    </button>
                  );
                })}
              </div>

              <div className="relative w-44">
                <Search className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)] absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="text"
                  value={keyword}
                  onChange={(e) => setKeyword(e.target.value)}
                  placeholder="过滤关键词"
                  className="w-full h-7 pl-8 pr-2.5 text-xs swiss-field"
                />
              </div>

              <button
                type="button"
                aria-pressed={logsPaused}
                data-tooltip={logsPaused ? "恢复接收与自动滚动" : "暂停日志流滚动"}
                onClick={toggleLogsPaused}
                className="h-7 px-2.5 inline-flex items-center gap-1.5 text-[11px] font-mono border border-[var(--swiss-rule)] swiss-toggle-btn cursor-pointer"
              >
                {logsPaused ? <Play className="w-3 h-3" /> : <Pause className="w-3 h-3" />}
                <span>{logsPaused ? "已暂停" : "暂停"}</span>
              </button>

              <button
                type="button"
                data-tooltip="清空当前视图日志"
                onClick={clearLogs}
                className="w-7 h-7 inline-flex items-center justify-center rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            </div>
          }
        />
      </div>

      {/* Darkroom Terminal Log Viewport */}
      <div className="flex-1 min-h-0 px-6 pb-6">
        <div className="h-full w-full max-w-[1040px] mx-auto rounded-[4px] border border-[var(--swiss-rule)] bg-[#070709] flex flex-col overflow-hidden">
          <div className="shrink-0 px-3.5 py-2 border-b border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex items-center justify-between font-mono text-[10.5px] text-[var(--swiss-ink-muted)]">
            <span className="flex items-center gap-2">
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  isRunning && !logsPaused
                    ? "bg-[var(--brand-signal)] signal-pulse"
                    : "bg-[var(--swiss-ink-muted)]"
                }`}
              />
              <span>
                {isRunning
                  ? logsPaused
                    ? "STREAM PAUSED"
                    : "CONCORD LOG.WATCH CONNECTED"
                  : "WAITING FOR CORE SESSION"}
              </span>
            </span>
            <span className="tabular-nums">
              {filteredLogs.length} / {logs.length} LINES (MAX 500)
            </span>
          </div>

          <div
            ref={viewportRef}
            className="flex-1 min-h-0 overflow-y-auto p-3 font-mono text-[11.5px] leading-relaxed space-y-1"
          >
            {filteredLogs.length > 0 ? (
              filteredLogs.map((entry) => (
                <div
                  key={entry.id}
                  className="flex items-start gap-2.5 px-1.5 py-0.5 rounded-[3px] hover:bg-white/[0.03]"
                >
                  <span className="text-[var(--swiss-ink-muted)] tabular-nums shrink-0">
                    {formatTime(entry.timeMs)}
                  </span>
                  <span className="px-1 text-[9.5px] uppercase rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-muted)] shrink-0">
                    {entry.source}
                  </span>
                  <span
                    className={`px-1 text-[9.5px] uppercase rounded-[3px] border shrink-0 ${levelBadgeTone(entry.level)}`}
                  >
                    {entry.level === "warning" ? "WARN" : entry.level}
                  </span>
                  <span className="text-[var(--swiss-ink)] break-all whitespace-pre-wrap">
                    {entry.text}
                  </span>
                </div>
              ))
            ) : (
              <div className="h-full flex items-center justify-center text-xs text-[var(--swiss-ink-muted)]">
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
