import { useMemo } from "react";
import {
  ArrowDown,
  ArrowRight,
  ArrowUp,
  Cpu,
  Database,
  Globe,
  Link2,
  ShieldCheck,
} from "lucide-react";
import { PageHeader, SwissSwitch, formatBytes, useToastStore } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type { ProxyMode } from "../../types";

const MODES: { id: ProxyMode; code: string; label: string }[] = [
  { id: "rule", code: "RULE", label: "规则" },
  { id: "global", code: "GLOBAL", label: "全局" },
  { id: "direct", code: "DIRECT", label: "直连" },
];

function formatUpdatedAt(ms: number | null | undefined): string {
  if (!ms) return "尚未记录";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function ConsoleChannel() {
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);
  const controller = useAppStore((s) => s.controller);
  const traffic = useAppStore((s) => s.traffic);
  const trafficHistory = useAppStore((s) => s.trafficHistory);
  const groups = useAppStore((s) => s.groups);
  const activeGroup = useAppStore((s) => s.activeGroup);
  const togglingConnection = useAppStore((s) => s.togglingConnection);

  const toggleConnection = useAppStore((s) => s.toggleConnection);
  const setProxyMode = useAppStore((s) => s.setProxyMode);
  const navigate = useAppStore((s) => s.navigate);
  const pushToast = useToastStore((s) => s.pushToast);

  const coreReady = runtimeSummary?.concordBinExists ?? false;
  const mmdbReady = runtimeSummary?.mmdbExists ?? false;
  const geositeReady = runtimeSummary?.geositeExists ?? false;
  const geoAllReady = mmdbReady && geositeReady;
  const engineState = controller?.engineState ?? "stopped";
  const isRunning = engineState === "running";
  const isStarting = engineState === "starting" || togglingConnection;
  const proxyMode: ProxyMode = controller?.mode ?? "rule";

  const poolMode = controller?.poolMode ?? true;
  const enabledPoolCount = useMemo(
    () => (controller?.profiles ?? []).filter((p) => p.enabledInPool).length,
    [controller?.profiles]
  );

  const activeProfile = useMemo(() => {
    const list = controller?.profiles ?? [];
    if (poolMode && controller?.poolBaseProfileId) {
      return (
        list.find((p) => p.id === controller.poolBaseProfileId) ??
        list.find((p) => p.enabledInPool) ??
        list[0] ??
        null
      );
    }
    return list.find((p) => p.isActive) ?? list[0] ?? null;
  }, [controller?.profiles, controller?.poolBaseProfileId, poolMode]);

  const activeQuotaHint = useMemo(() => {
    const info = activeProfile?.userInfo;
    if (!info) return null;
    const used = info.upload + info.download;
    const usageText =
      info.total > 0
        ? `${formatBytes(used)} / ${formatBytes(info.total)}`
        : `已用 ${formatBytes(used)}`;
    if (!info.expire || info.expire <= 0) return usageText;
    const days = Math.ceil((info.expire * 1000 - Date.now()) / 86_400_000);
    return `${usageText} · ${days <= 0 ? "已到期" : `余 ${days} 天`}`;
  }, [activeProfile]);

  const currentGroup = useMemo(
    () => groups.find((g) => g.name === activeGroup) ?? groups[0] ?? null,
    [groups, activeGroup]
  );

  const sparkMax = useMemo(() => {
    let maxVal = 1024;
    for (const pt of trafficHistory) {
      if (pt.down > maxVal) maxVal = pt.down;
      if (pt.up > maxVal) maxVal = pt.up;
    }
    return maxVal;
  }, [trafficHistory]);

  const proxyOwnershipLabel =
    controller?.proxyState === "owned"
      ? "WinINet 已接管"
      : controller?.proxyState === "applying"
        ? "正在写入系统代理"
        : controller?.proxyState === "ownershipLost"
          ? "外部已修改代理设置"
          : "系统代理已释放";

  return (
    <div className="h-full overflow-y-auto bg-[var(--swiss-bg)]">
      <div className="page-enter w-full max-w-[1040px] mx-auto px-6 py-6 space-y-5">
        <PageHeader
          eyebrow="01 · CONSOLE"
          title="控制台"
          right={
            <div
              role="radiogroup"
              aria-label="代理模式"
              className="inline-flex rounded-[4px] border border-[var(--swiss-rule)] bg-[var(--swiss-surface)] p-0.5"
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
                    className={`px-3 py-1 text-[11px] font-mono tracking-[0.06em] rounded-[3px] transition-colors cursor-pointer ${
                      active
                        ? "bg-[var(--swiss-accent)] text-[var(--swiss-accent-ink)] font-semibold"
                        : "text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)]"
                    }`}
                  >
                    {m.code} · {m.label}
                  </button>
                );
              })}
            </div>
          }
        />

        {/* Primary 2-Column Stage: Power Control + Real-time Telemetry */}
        <section className="grid grid-cols-1 md:grid-cols-12 gap-4">
          {/* Connection Switch Card */}
          <div className="md:col-span-7 swiss-darkroom-card p-5 flex flex-col justify-between gap-5">
            <div className="flex items-start justify-between gap-4">
              <div className="min-w-0 space-y-1.5">
                <div className="flex items-center gap-2">
                  <span
                    className={`w-2 h-2 rounded-full shrink-0 ${
                      isRunning
                        ? "bg-[var(--brand-signal)] signal-pulse"
                        : engineState === "error"
                          ? "bg-[var(--swiss-danger)]"
                          : isStarting
                            ? "bg-[var(--swiss-warning)] signal-pulse"
                            : "bg-[var(--swiss-ink-muted)]"
                    }`}
                  />
                  <span className="font-mono text-[11px] tracking-[0.12em] uppercase text-[var(--swiss-ink-muted)]">
                    SYSTEM PROXY TUNNEL
                  </span>
                </div>
                <div className="text-[22px] font-semibold tracking-[-0.02em] font-mono tabular-nums text-[var(--swiss-ink)] leading-tight">
                  {isRunning
                    ? `127.0.0.1:${controller?.mixedPort ?? 7890}`
                    : isStarting
                      ? "INITIALIZING…"
                      : engineState === "error"
                        ? "CONNECTION FAULT"
                        : "STANDBY"}
                </div>
                <p className="text-xs text-[var(--swiss-ink-secondary)] leading-relaxed">
                  {controller?.lastError
                    ? controller.lastError
                    : isRunning
                      ? `${proxyOwnershipLabel} · 单端口 Mixed 代理运行正常`
                      : !coreReady
                        ? "未在 bin/ 目录检测到 concord.exe 内核"
                        : controller?.hasProfile
                          ? "单订阅配置已就绪，点击右侧开关即可接管系统代理"
                          : "尚未导入 Clash YAML 订阅，请先前往 03 PROFILES 导入"}
                </p>
              </div>

              <div className="shrink-0 pt-1">
                <SwissSwitch
                  checked={isRunning}
                  disabled={isStarting || !coreReady}
                  onToggle={() => {
                    if (!controller?.hasProfile) {
                      pushToast("info", "请先导入 Clash YAML 订阅链接");
                      navigate("profiles");
                      return;
                    }
                    void toggleConnection();
                  }}
                  ariaLabel="连接代理开关"
                />
              </div>
            </div>

            <div className="pt-4 border-t border-[var(--swiss-rule)] flex items-center justify-between gap-3">
              <div className="min-w-0 flex items-center gap-2 text-xs">
                <ShieldCheck className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)] shrink-0" />
                <span className="text-[var(--swiss-ink-muted)] shrink-0">当前节点</span>
                <span className="font-mono text-[var(--swiss-ink)] truncate">
                  {isRunning && currentGroup?.now
                    ? `${currentGroup.name} → ${currentGroup.now}`
                    : "未连接"}
                </span>
              </div>
              <button
                type="button"
                onClick={() => navigate("proxies")}
                className="h-7 px-2.5 shrink-0 inline-flex items-center gap-1.5 text-[11.5px] font-mono rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
              >
                <span>02 PROXIES</span>
                <ArrowRight className="w-3 h-3" />
              </button>
            </div>
          </div>

          {/* Live Traffic Telemetry Card */}
          <div className="md:col-span-5 swiss-darkroom-card p-5 flex flex-col justify-between gap-4">
            <div className="flex items-center justify-between">
              <span className="font-mono text-[11px] tracking-[0.12em] uppercase text-[var(--swiss-ink-muted)]">
                LIVE TELEMETRY
              </span>
              <span className="font-mono text-[10.5px] text-[var(--swiss-ink-muted)] tabular-nums">
                {isRunning ? "1Hz STREAM" : "IDLE"}
              </span>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="p-3 rounded-[4px] bg-[var(--swiss-bg)] border border-[var(--swiss-rule)]">
                <div className="flex items-center gap-1 font-mono text-[10px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                  <ArrowDown className="w-3 h-3 text-[var(--brand-signal)]" />
                  DOWNLINK
                </div>
                <div className="mt-1.5 font-mono text-[16px] font-semibold tabular-nums text-[var(--swiss-ink)]">
                  {formatBytes(traffic.down)}/s
                </div>
                <div className="mt-0.5 font-mono text-[10.5px] tabular-nums text-[var(--swiss-ink-muted)]">
                  Σ {formatBytes(traffic.totalDown)}
                </div>
              </div>

              <div className="p-3 rounded-[4px] bg-[var(--swiss-bg)] border border-[var(--swiss-rule)]">
                <div className="flex items-center gap-1 font-mono text-[10px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                  <ArrowUp className="w-3 h-3 text-[var(--swiss-ink-secondary)]" />
                  UPLINK
                </div>
                <div className="mt-1.5 font-mono text-[16px] font-semibold tabular-nums text-[var(--swiss-ink)]">
                  {formatBytes(traffic.up)}/s
                </div>
                <div className="mt-0.5 font-mono text-[10.5px] tabular-nums text-[var(--swiss-ink-muted)]">
                  Σ {formatBytes(traffic.totalUp)}
                </div>
              </div>
            </div>

            {/* Minimalist Oscilloscope Bar Strip */}
            <div className="h-12 px-2 py-1.5 rounded-[4px] bg-[#070709] border border-[var(--swiss-rule)] flex items-end gap-[3px] overflow-hidden">
              {Array.from({ length: 36 }).map((_, idx) => {
                const offset = trafficHistory.length - 36 + idx;
                const pt = offset >= 0 ? trafficHistory[offset] : null;
                const downPct = pt ? Math.max(6, Math.round((pt.down / sparkMax) * 100)) : 4;
                return (
                  <div
                    key={idx}
                    className="flex-1 h-full flex items-end"
                  >
                    <div
                      className="w-full rounded-[1px] transition-all duration-200"
                      style={{
                        height: `${downPct}%`,
                        backgroundColor: pt && isRunning
                          ? "var(--brand-signal)"
                          : "rgba(255,255,255,0.08)",
                        opacity: pt && isRunning ? 0.85 : 1,
                      }}
                    />
                  </div>
                );
              })}
            </div>
          </div>
        </section>

        {/* Bottom 3-Column Portable Environment Summary */}
        <section className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <button
            type="button"
            onClick={() => navigate("profiles")}
            className="text-left p-4 rounded-[4px] bg-[var(--swiss-surface)] border border-[var(--swiss-rule)] hover:border-[var(--swiss-rule-strong)] hover:bg-[var(--swiss-hover)]/40 transition-colors cursor-pointer space-y-2"
          >
            <div className="flex items-center justify-between">
              <span className="font-mono text-[10.5px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                SUBSCRIPTION
              </span>
              <Link2 className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)]" />
            </div>
            <div className="font-mono text-[13px] font-medium text-[var(--swiss-ink)] truncate">
              {poolMode
                ? enabledPoolCount > 0
                  ? `聚合模式 · ${enabledPoolCount} 条订阅`
                  : "聚合模式 · 未启用订阅"
                : activeProfile?.name ??
                  controller?.subscriptionHost ??
                  (controller?.hasProfile ? "本地已缓存配置" : "未配置")}
            </div>
            <div className="font-mono text-[11px] text-[var(--swiss-ink-muted)] tabular-nums truncate">
              {activeQuotaHint ?? `更新于 ${formatUpdatedAt(controller?.subscriptionUpdatedAt)}`}
            </div>
          </button>

          <div className="p-4 rounded-[4px] bg-[var(--swiss-surface)] border border-[var(--swiss-rule)] space-y-2">
            <div className="flex items-center justify-between">
              <span className="font-mono text-[10.5px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                CONCORD CORE
              </span>
              <Cpu className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)]" />
            </div>
            <div className="font-mono text-[13px] font-medium text-[var(--swiss-ink)] flex items-center gap-2">
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  coreReady ? "bg-[var(--swiss-success)]" : "bg-[var(--swiss-danger)]"
                }`}
              />
              <span>{coreReady ? "Sidecar Ready" : "Missing concord.exe"}</span>
            </div>
            <div className="font-mono text-[11px] text-[var(--swiss-ink-muted)] tabular-nums">
              会话纪元 #{controller?.sessionEpoch ?? 0} · 修订 r{controller?.configRevision ?? 0}
            </div>
          </div>

          <div className="p-4 rounded-[4px] bg-[var(--swiss-surface)] border border-[var(--swiss-rule)] space-y-2">
            <div className="flex items-center justify-between">
              <span className="font-mono text-[10.5px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                GEO · PORTABLE
              </span>
              {geoAllReady ? (
                <Globe className="w-3.5 h-3.5 text-[var(--swiss-success)]" />
              ) : (
                <Database className="w-3.5 h-3.5 text-[var(--swiss-warning)]" />
              )}
            </div>
            <div className="font-mono text-[13px] font-medium text-[var(--swiss-ink)]">
              {geoAllReady
                ? "MMDB + GeoSite 已就绪"
                : mmdbReady
                  ? "缺少 GeoSite.dat"
                  : "离线规则库未就绪"}
            </div>
            <div className="font-mono text-[11px] text-[var(--swiss-ink-muted)] truncate">
              {runtimeSummary?.dataDir ?? "data/"}
            </div>
          </div>
        </section>
      </div>
    </div>
  );
}
