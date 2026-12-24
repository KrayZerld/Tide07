import { useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Gauge,
  Link2,
  Loader2,
  RefreshCw,
  Search,
  Square,
} from "lucide-react";
import { ModalShell, SwissSwitch, formatBytes, useToastStore } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type { ProxyMode } from "../../types";

const MODES: { id: ProxyMode; label: string }[] = [
  { id: "rule", label: "规则" },
  { id: "global", label: "全局" },
  { id: "direct", label: "直连" },
];

function delayTone(ms: number | undefined): string {
  if (ms === undefined) return "text-[var(--swiss-ink-muted)]";
  if (ms <= 0) return "text-[var(--swiss-danger)]";
  if (ms < 180) return "text-[var(--swiss-success)]";
  if (ms < 400) return "text-[var(--swiss-warning)]";
  return "text-[var(--swiss-danger)]";
}

function formatDelay(ms: number | undefined): string {
  if (ms === undefined) return "—";
  if (ms <= 0) return "超时";
  return `${ms} ms`;
}

export function TideWorkspace() {
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);
  const controller = useAppStore((s) => s.controller);
  const traffic = useAppStore((s) => s.traffic);
  const groups = useAppStore((s) => s.groups);
  const nodesByName = useAppStore((s) => s.nodesByName);
  const activeGroup = useAppStore((s) => s.activeGroup);
  const delays = useAppStore((s) => s.delays);
  const testingDelay = useAppStore((s) => s.testingDelay);
  const importing = useAppStore((s) => s.importing);
  const togglingConnection = useAppStore((s) => s.togglingConnection);
  const importModalOpen = useAppStore((s) => s.importModalOpen);

  const setImportModalOpen = useAppStore((s) => s.setImportModalOpen);
  const importSubscription = useAppStore((s) => s.importSubscription);
  const toggleConnection = useAppStore((s) => s.toggleConnection);
  const setProxyMode = useAppStore((s) => s.setProxyMode);
  const setActiveGroup = useAppStore((s) => s.setActiveGroup);
  const selectNode = useAppStore((s) => s.selectNode);
  const toggleDelayTest = useAppStore((s) => s.toggleDelayTest);
  const pushToast = useToastStore((s) => s.pushToast);

  const [urlDraft, setUrlDraft] = useState("");
  const [nodeFilter, setNodeFilter] = useState("");

  const coreReady = runtimeSummary?.concordBinExists ?? false;
  const engineState = controller?.engineState ?? "stopped";
  const isRunning = engineState === "running";
  const isStarting = engineState === "starting" || togglingConnection;
  const proxyMode: ProxyMode = controller?.mode ?? "rule";

  const currentGroup = useMemo(
    () => groups.find((g) => g.name === activeGroup) ?? groups[0] ?? null,
    [groups, activeGroup]
  );

  const filteredMembers = useMemo(() => {
    const members = currentGroup?.all ?? [];
    const q = nodeFilter.trim().toLowerCase();
    if (!q) return members;
    return members.filter((name) => name.toLowerCase().includes(q));
  }, [currentGroup, nodeFilter]);

  const statusDotColor = isRunning
    ? "var(--brand-signal)"
    : engineState === "error"
      ? "var(--swiss-danger)"
      : isStarting || !coreReady
        ? "var(--swiss-warning)"
        : "var(--swiss-ink-muted)";

  const statusHeadline = isRunning
    ? `已连接 · :${controller?.mixedPort ?? 7890}`
    : isStarting
      ? "正在连接…"
      : engineState === "error"
        ? "连接异常"
        : "未连接";

  const statusSubline = isRunning
    ? currentGroup?.now
      ? `${currentGroup.name} → ${currentGroup.now}`
      : "系统代理已接管"
    : controller?.lastError
      ? controller.lastError
      : !coreReady
        ? "未检测到 bin/concord.exe"
        : controller?.hasProfile
          ? "已就绪 · 点击右侧开关即可连接"
          : "请先导入 Clash YAML 订阅链接";

  const handleSubmitImport = async () => {
    const ok = await importSubscription(urlDraft);
    if (ok) {
      setUrlDraft("");
    }
  };

  const handleRefreshSub = async () => {
    const currentUrl = controller?.subscriptionUrl;
    if (!currentUrl) {
      setImportModalOpen(true);
      return;
    }
    await importSubscription(currentUrl);
  };

  return (
    <main className="flex-1 min-h-0 flex flex-col overflow-hidden bg-[var(--swiss-bg)]">
      {/* Layer 2: Primary Control Card */}
      <section className="shrink-0 p-4 border-b border-[var(--swiss-rule)] bg-[var(--swiss-surface)]">
        <div className="flex items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span
                className="inline-block w-2 h-2 rounded-full shrink-0"
                style={{ backgroundColor: statusDotColor }}
              />
              <span className="text-sm font-semibold tracking-tight font-mono tabular-nums text-[var(--swiss-ink)]">
                {statusHeadline}
              </span>
            </div>
            <p className="mt-1 text-xs font-mono text-[var(--swiss-ink-muted)] truncate">
              {statusSubline}
            </p>
          </div>
          <SwissSwitch
            checked={isRunning}
            disabled={isStarting || !coreReady}
            onToggle={() => {
              if (!controller?.hasProfile) {
                pushToast("info", "请先导入订阅链接");
                setImportModalOpen(true);
                return;
              }
              void toggleConnection();
            }}
            ariaLabel="连接开关"
          />
        </div>

        <div className="mt-3 pt-3 border-t border-[var(--swiss-rule)] flex items-center justify-between gap-3">
          <div className="flex items-center gap-3 font-mono text-[11px] tabular-nums text-[var(--swiss-ink-secondary)]">
            <span className="inline-flex items-center gap-1">
              <ArrowUp className="w-3 h-3 text-[var(--swiss-ink-muted)]" />
              {formatBytes(traffic.up)}/s
            </span>
            <span className="inline-flex items-center gap-1">
              <ArrowDown className="w-3 h-3 text-[var(--swiss-ink-muted)]" />
              {formatBytes(traffic.down)}/s
            </span>
          </div>

          <div
            role="radiogroup"
            aria-label="代理模式"
            className="inline-flex rounded-[4px] border border-[var(--swiss-rule)] bg-[var(--swiss-bg)] p-0.5"
          >
            {MODES.map((m) => {
              const active = proxyMode === m.id;
              return (
                <button
                  key={m.id}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  onClick={() => void setProxyMode(m.id)}
                  className={`px-2.5 py-0.5 text-[11px] rounded-[3px] transition-colors cursor-pointer ${
                    active
                      ? "bg-[var(--swiss-accent)] text-[var(--swiss-accent-ink)] font-medium"
                      : "text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)]"
                  }`}
                >
                  {m.label}
                </button>
              );
            })}
          </div>
        </div>
      </section>

      {/* Layer 3: Single Subscription Bar */}
      <section className="shrink-0 px-4 py-2.5 border-b border-[var(--swiss-rule)] flex items-center justify-between gap-2 bg-[var(--swiss-bg)]">
        <div className="min-w-0 flex items-center gap-2">
          <Link2 className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)] shrink-0" />
          <span className="text-xs text-[var(--swiss-ink-secondary)] truncate">
            {controller?.hasProfile ? "单订阅配置已就绪" : "尚未导入订阅"}
          </span>
          {(controller?.warningCount ?? 0) > 0 && (
            <span
              data-tooltip={`内核报告 ${controller?.warningCount} 条配置警告`}
              className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[3px] text-[10px] font-mono tabular-nums border border-[var(--swiss-rule)] text-[var(--swiss-warning)] shrink-0"
            >
              <AlertTriangle className="w-2.5 h-2.5" />
              {controller?.warningCount}
            </span>
          )}
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            disabled={importing}
            data-tooltip="刷新当前订阅"
            onClick={() => void handleRefreshSub()}
            className="h-7 px-2 inline-flex items-center justify-center rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] disabled:opacity-50 transition-colors cursor-pointer"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${importing ? "animate-spin" : ""}`} />
          </button>
          <button
            type="button"
            disabled={importing}
            onClick={() => setImportModalOpen(true)}
            className="h-7 px-2.5 text-xs font-medium rounded-[3px] border border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)] text-[var(--swiss-accent)] hover:bg-[var(--swiss-accent)] hover:text-[var(--swiss-accent-ink)] disabled:opacity-50 transition-colors cursor-pointer"
          >
            {controller?.hasProfile ? "更换订阅" : "导入订阅"}
          </button>
        </div>
      </section>

      {/* Layer 4: Node List Area */}
      <section className="flex-1 min-h-0 flex flex-col overflow-hidden">
        {/* Group tabs (only when multiple visible groups exist) */}
        {groups.length > 1 && (
          <div className="shrink-0 px-3 py-1.5 border-b border-[var(--swiss-rule)] flex items-center gap-1 overflow-x-auto bg-[var(--swiss-surface)]">
            {groups.map((g) => {
              const active = g.name === currentGroup?.name;
              return (
                <button
                  key={g.name}
                  type="button"
                  onClick={() => setActiveGroup(g.name)}
                  className={`px-2 py-0.5 text-[11px] rounded-[3px] whitespace-nowrap transition-colors cursor-pointer ${
                    active
                      ? "bg-[var(--swiss-bg)] text-[var(--swiss-ink)] font-medium border border-[var(--swiss-rule-strong)]"
                      : "text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)]"
                  }`}
                >
                  {g.name}
                </button>
              );
            })}
          </div>
        )}

        {/* Toolbar: filter + delay test */}
        <div className="shrink-0 px-4 py-2 border-b border-[var(--swiss-rule)] flex items-center justify-between gap-2">
          <div className="relative flex-1 min-w-0">
            <Search className="w-3 h-3 text-[var(--swiss-ink-muted)] absolute left-2 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              type="text"
              value={nodeFilter}
              onChange={(e) => setNodeFilter(e.target.value)}
              placeholder={`筛选节点 (${filteredMembers.length})`}
              className="w-full h-6 pl-6 pr-2 text-[11px] rounded-[3px] border border-[var(--swiss-rule)] bg-[var(--swiss-bg)] text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)] focus:outline-none focus:border-[var(--swiss-accent)]"
            />
          </div>
          <button
            type="button"
            disabled={!isRunning || filteredMembers.length === 0}
            data-tooltip={testingDelay ? "取消当前测速" : "并发测速（最多 10 路）"}
            onClick={() => void toggleDelayTest()}
            className="h-6 px-2 shrink-0 inline-flex items-center gap-1 text-[11px] rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] disabled:opacity-45 transition-colors cursor-pointer"
          >
            {testingDelay ? (
              <>
                <Square className="w-2.5 h-2.5 fill-current" />
                停止
              </>
            ) : (
              <>
                <Gauge className="w-3 h-3" />
                测速
              </>
            )}
          </button>
        </div>

        {/* Scrollable node list */}
        {filteredMembers.length > 0 && currentGroup ? (
          <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-[var(--swiss-rule)]">
            {filteredMembers.map((name) => {
              const selected = currentGroup.now === name;
              const nodeType = nodesByName[name]?.type;
              const delay = delays[name];
              return (
                <button
                  key={name}
                  type="button"
                  onClick={() => void selectNode(currentGroup.name, name)}
                  className={`w-full px-4 py-2 text-left flex items-center justify-between gap-2 transition-colors cursor-pointer ${
                    selected
                      ? "bg-[var(--swiss-accent-soft)]"
                      : "hover:bg-[var(--swiss-hover)]"
                  }`}
                  style={{
                    boxShadow: selected
                      ? "inset 2px 0 0 0 var(--brand-signal)"
                      : undefined,
                  }}
                >
                  <div className="min-w-0 flex items-center gap-2">
                    <span
                      className={`text-xs truncate ${
                        selected
                          ? "font-medium text-[var(--swiss-ink)]"
                          : "text-[var(--swiss-ink-secondary)]"
                      }`}
                    >
                      {name}
                    </span>
                    {nodeType && (
                      <span className="px-1 py-0.5 text-[9px] font-mono uppercase rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-muted)] shrink-0">
                        {nodeType}
                      </span>
                    )}
                  </div>
                  <span
                    className={`text-[11px] font-mono tabular-nums shrink-0 ${delayTone(delay)}`}
                  >
                    {formatDelay(delay)}
                  </span>
                </button>
              );
            })}
          </div>
        ) : (
          <div className="flex-1 min-h-0 overflow-y-auto p-4 flex flex-col items-center justify-center text-center">
            <p className="text-xs font-medium text-[var(--swiss-ink-secondary)]">
              {controller?.hasProfile
                ? isRunning
                  ? "未匹配到符合条件的节点"
                  : "连接代理后将展示可用节点"
                : "即开即用 · 单订阅便携模式"}
            </p>
            <p className="mt-1.5 text-[11px] text-[var(--swiss-ink-muted)] max-w-[260px] leading-relaxed">
              所有配置、WebView2 数据与内核缓存均保存在同级{" "}
              <span className="font-mono text-[var(--swiss-ink-secondary)]">data/</span> 目录。
            </p>
          </div>
        )}
      </section>

      <ModalShell
        open={importModalOpen}
        onClose={() => {
          if (!importing) setImportModalOpen(false);
        }}
        eyebrow="SUBSCRIPTION"
        maxWidthClassName="max-w-[360px]"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleSubmitImport();
          }}
          className="p-4 space-y-3"
        >
          <label className="block text-xs text-[var(--swiss-ink-secondary)]">
            Clash YAML 订阅链接（请手动粘贴，Tide07 不会自动读取剪贴板）
          </label>
          <input
            type="url"
            value={urlDraft}
            onChange={(e) => setUrlDraft(e.target.value)}
            disabled={importing}
            data-escape-clear="true"
            placeholder="https://example.com/subscription.yaml"
            className="w-full h-8 px-2.5 text-xs font-mono rounded-[3px] border border-[var(--swiss-rule)] bg-[var(--swiss-bg)] text-[var(--swiss-ink)] focus:outline-none focus:border-[var(--swiss-accent)]"
          />
          <div className="flex justify-end gap-2 pt-1">
            <button
              type="button"
              disabled={importing}
              onClick={() => setImportModalOpen(false)}
              className="h-7 px-3 text-xs rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] disabled:opacity-50 cursor-pointer"
            >
              取消
            </button>
            <button
              type="submit"
              disabled={importing || !urlDraft.trim()}
              className="h-7 px-3 inline-flex items-center gap-1.5 text-xs font-medium rounded-[3px] bg-[var(--swiss-accent)] text-[var(--swiss-accent-ink)] disabled:opacity-50 cursor-pointer"
            >
              {importing && <Loader2 className="w-3 h-3 animate-spin" />}
              {importing ? "校验中…" : "验证并导入"}
            </button>
          </div>
        </form>
      </ModalShell>
    </main>
  );
}
