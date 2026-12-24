import { ArrowDown, ArrowUp, Gauge, Link2, RefreshCw } from "lucide-react";
import { ModalShell, SwissSwitch, useToastStore } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type { ProxyMode } from "../../types";

const MODES: { id: ProxyMode; label: string }[] = [
  { id: "rule", label: "规则" },
  { id: "global", label: "全局" },
  { id: "direct", label: "直连" },
];

export function TideWorkspace() {
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);
  const proxyMode = useAppStore((s) => s.proxyMode);
  const setProxyMode = useAppStore((s) => s.setProxyMode);
  const importModalOpen = useAppStore((s) => s.importModalOpen);
  const setImportModalOpen = useAppStore((s) => s.setImportModalOpen);
  const pushToast = useToastStore((s) => s.pushToast);

  const coreReady = runtimeSummary?.concordBinExists ?? false;

  return (
    <main className="flex-1 min-h-0 flex flex-col overflow-hidden bg-[var(--swiss-bg)]">
      {/* Layer 2: Primary Control Card */}
      <section className="shrink-0 p-4 border-b border-[var(--swiss-rule)] bg-[var(--swiss-surface)]">
        <div className="flex items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span
                className="inline-block w-2 h-2 rounded-full shrink-0"
                style={{
                  backgroundColor: coreReady
                    ? "var(--swiss-ink-muted)"
                    : "var(--swiss-warning)",
                }}
              />
              <span className="text-sm font-semibold tracking-tight text-[var(--swiss-ink)]">
                未连接
              </span>
            </div>
            <p className="mt-1 text-xs font-mono text-[var(--swiss-ink-muted)] truncate">
              {coreReady
                ? "Concord 内核就绪 · 等待导入订阅"
                : "未检测到 bin/concord.exe（Phase 2 接入）"}
            </p>
          </div>
          <SwissSwitch
            checked={false}
            onToggle={() => {
              pushToast("info", "Phase 2 将接入 Concord Sidecar 与系统代理接管");
            }}
            ariaLabel="连接开关"
          />
        </div>

        {/* Hairline grid: traffic + 3-mode selector */}
        <div className="mt-3 pt-3 border-t border-[var(--swiss-rule)] flex items-center justify-between gap-3">
          <div className="flex items-center gap-3 font-mono text-[11px] tabular-nums text-[var(--swiss-ink-secondary)]">
            <span className="inline-flex items-center gap-1">
              <ArrowUp className="w-3 h-3 text-[var(--swiss-ink-muted)]" />
              0 B/s
            </span>
            <span className="inline-flex items-center gap-1">
              <ArrowDown className="w-3 h-3 text-[var(--swiss-ink-muted)]" />
              0 B/s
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
                  onClick={() => setProxyMode(m.id)}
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
            尚未导入订阅
          </span>
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            data-tooltip="刷新当前订阅"
            onClick={() => pushToast("info", "请先导入 Clash YAML 订阅链接")}
            className="h-7 px-2 inline-flex items-center justify-center rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
          >
            <RefreshCw className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => setImportModalOpen(true)}
            className="h-7 px-2.5 text-xs font-medium rounded-[3px] border border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)] text-[var(--swiss-accent)] hover:bg-[var(--swiss-accent)] hover:text-[var(--swiss-accent-ink)] transition-colors cursor-pointer"
          >
            导入订阅
          </button>
        </div>
      </section>

      {/* Layer 4: Node List Area */}
      <section className="flex-1 min-h-0 flex flex-col overflow-hidden">
        <div className="shrink-0 px-4 py-2 border-b border-[var(--swiss-rule)] flex items-center justify-between">
          <span className="swiss-mono-label">NODES · 0</span>
          <button
            type="button"
            data-tooltip="并发测速"
            onClick={() => pushToast("info", "导入订阅后可执行有界并发测速")}
            className="h-6 px-2 inline-flex items-center gap-1 text-[11px] rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
          >
            <Gauge className="w-3 h-3" />
            测速
          </button>
        </div>

        <div className="flex-1 min-h-0 overflow-y-auto p-4 flex flex-col items-center justify-center text-center">
          <p className="text-xs font-medium text-[var(--swiss-ink-secondary)]">
            即开即用 · 单订阅便携模式
          </p>
          <p className="mt-1.5 text-[11px] text-[var(--swiss-ink-muted)] max-w-[260px] leading-relaxed">
            粘贴一个 Clash YAML 订阅链接即可启动。所有配置、WebView2 数据与内核缓存均保存在同级{" "}
            <span className="font-mono text-[var(--swiss-ink-secondary)]">data/</span> 目录。
          </p>
        </div>
      </section>

      <ModalShell
        open={importModalOpen}
        onClose={() => setImportModalOpen(false)}
        eyebrow="SUBSCRIPTION"
        maxWidthClassName="max-w-[360px]"
      >
        <div className="p-4 space-y-3">
          <label className="block text-xs text-[var(--swiss-ink-secondary)]">
            Clash YAML 订阅链接（由用户手动粘贴，不自动读取剪贴板）
          </label>
          <input
            type="url"
            placeholder="https://example.com/subscription.yaml"
            className="w-full h-8 px-2.5 text-xs font-mono rounded-[3px] border border-[var(--swiss-rule)] bg-[var(--swiss-bg)] text-[var(--swiss-ink)] focus:outline-none focus:border-[var(--swiss-accent)]"
          />
          <div className="flex justify-end gap-2 pt-1">
            <button
              type="button"
              onClick={() => setImportModalOpen(false)}
              className="h-7 px-3 text-xs rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] cursor-pointer"
            >
              取消
            </button>
            <button
              type="button"
              onClick={() => {
                setImportModalOpen(false);
                pushToast("info", "订阅拉取与配置校验将在 Phase 2 接入");
              }}
              className="h-7 px-3 text-xs font-medium rounded-[3px] bg-[var(--swiss-accent)] text-[var(--swiss-accent-ink)] cursor-pointer"
            >
              验证并导入
            </button>
          </div>
        </div>
      </ModalShell>
    </main>
  );
}
