import { useMemo, useRef } from "react";
import { ArrowUpRight, Loader2, RefreshCw } from "lucide-react";
import { PageHeader, formatBytes, useToastStore } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type {
  IpNetworkType,
  IpPurityLevel,
  ProxyMode,
  ServiceReachStatus,
  TrafficPoint,
} from "../../types";

const MODES: { id: ProxyMode; code: string; label: string }[] = [
  { id: "rule", code: "RULE", label: "规则" },
  { id: "global", code: "GLOBAL", label: "全局" },
  { id: "direct", code: "DIRECT", label: "直连" },
];

const SCOPE_SLOTS = 36;
const SCOPE_W = 680;
const SCOPE_H = 56;
const SCOPE_PAD_TOP = 6;
const SCOPE_PAD_BOTTOM = 4;

function formatUpdatedAt(ms: number | null | undefined): string {
  if (!ms) return "尚未记录";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function ipTypeLabel(ty: IpNetworkType): string | null {
  switch (ty) {
    case "residential":
      return "住宅";
    case "datacenter":
      return "机房";
    case "vpn":
      return "VPN";
    case "proxy":
      return "代理";
    default:
      return null;
  }
}

function purityLabel(level: IpPurityLevel): { label: string; cls: string } {
  switch (level) {
    case "clean":
      return { label: "极佳", cls: "text-[var(--swiss-ink)]" };
    case "good":
      return { label: "良好", cls: "text-[var(--swiss-ink-secondary)]" };
    case "normal":
      return { label: "一般", cls: "text-[var(--swiss-warning)]" };
    case "risky":
      return { label: "高风险", cls: "text-[var(--swiss-danger)]" };
    default:
      return { label: "数据不足", cls: "text-[var(--swiss-ink-muted)]" };
  }
}

function serviceEditorialStyle(status: ServiceReachStatus): {
  label: string;
  valueCls: string;
  nameCls: string;
} {
  switch (status) {
    case "available":
      return {
        label: "可用",
        valueCls: "text-[var(--swiss-ink)]",
        nameCls: "text-[var(--swiss-ink-secondary)]",
      };
    case "restricted":
      return {
        label: "受限",
        valueCls: "text-[var(--swiss-warning)]",
        nameCls: "text-[var(--swiss-ink-secondary)]",
      };
    case "unreachable":
      return {
        label: "不可达",
        valueCls: "text-[var(--swiss-ink-muted)]",
        nameCls: "text-[var(--swiss-ink-muted)] line-through decoration-[var(--swiss-ink-muted)]/60",
      };
  }
}

function buildSmoothPath(coords: readonly { x: number; y: number }[]): string {
  if (coords.length === 0) return "";
  if (coords.length === 1) return `M ${coords[0].x.toFixed(1)} ${coords[0].y.toFixed(1)}`;
  let d = `M ${coords[0].x.toFixed(1)} ${coords[0].y.toFixed(1)}`;
  for (let i = 0; i < coords.length - 1; i++) {
    const p0 = coords[i];
    const p1 = coords[i + 1];
    const midX = ((p0.x + p1.x) / 2).toFixed(1);
    d += ` C ${midX} ${p0.y.toFixed(1)}, ${midX} ${p1.y.toFixed(1)}, ${p1.x.toFixed(1)} ${p1.y.toFixed(1)}`;
  }
  return d;
}

/** Frameless single-stroke tidal curve floating directly in negative space */
function EditorialTideLine({
  history,
  maxVal,
  isRunning,
}: {
  history: readonly TrafficPoint[];
  maxVal: number;
  isRunning: boolean;
}) {
  const { downLine, upLine, lastDown } = useMemo(() => {
    const usableH = SCOPE_H - SCOPE_PAD_TOP - SCOPE_PAD_BOTTOM;
    const baseY = SCOPE_H - SCOPE_PAD_BOTTOM;
    const stepX = SCOPE_W / (SCOPE_SLOTS - 1);

    const downPts: { x: number; y: number }[] = [];
    const upPts: { x: number; y: number }[] = [];

    for (let i = 0; i < SCOPE_SLOTS; i++) {
      const offset = history.length - SCOPE_SLOTS + i;
      const pt = offset >= 0 ? history[offset] : null;
      const x = i * stepX;
      const downRatio = pt && isRunning ? Math.min(1, pt.down / maxVal) : 0;
      const upRatio = pt && isRunning ? Math.min(1, pt.up / maxVal) : 0;
      downPts.push({ x, y: baseY - downRatio * usableH });
      upPts.push({ x, y: baseY - upRatio * usableH });
    }

    return {
      downLine: buildSmoothPath(downPts),
      upLine: buildSmoothPath(upPts),
      lastDown: downPts[downPts.length - 1] ?? { x: SCOPE_W, y: baseY },
    };
  }, [history, maxVal, isRunning]);

  return (
    <div className="w-full h-[56px] overflow-hidden">
      <svg
        viewBox={`0 0 ${SCOPE_W} ${SCOPE_H}`}
        preserveAspectRatio="none"
        className="w-full h-full block"
        aria-hidden="true"
      >
        <line
          x1="0"
          y1={SCOPE_H - SCOPE_PAD_BOTTOM}
          x2={SCOPE_W}
          y2={SCOPE_H - SCOPE_PAD_BOTTOM}
          stroke="rgba(240, 239, 234, 0.1)"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
        />
        <path
          d={upLine}
          fill="none"
          stroke={isRunning ? "rgba(168, 166, 158, 0.42)" : "rgba(240, 239, 234, 0.07)"}
          strokeWidth="1"
          strokeDasharray="2 4"
          vectorEffect="non-scaling-stroke"
        />
        <path
          d={downLine}
          fill="none"
          stroke={isRunning ? "#38bdf8" : "rgba(240, 239, 234, 0.18)"}
          strokeWidth="1.35"
          vectorEffect="non-scaling-stroke"
        />
        {isRunning && (
          <circle
            cx={lastDown.x}
            cy={lastDown.y}
            r="2.4"
            fill="#38bdf8"
            vectorEffect="non-scaling-stroke"
          />
        )}
      </svg>
    </div>
  );
}

export function ConsoleChannel() {
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);
  const controller = useAppStore((s) => s.controller);
  const traffic = useAppStore((s) => s.traffic);
  const trafficHistory = useAppStore((s) => s.trafficHistory);
  const groups = useAppStore((s) => s.groups);
  const activeGroup = useAppStore((s) => s.activeGroup);
  const togglingConnection = useAppStore((s) => s.togglingConnection);
  const geoStatus = useAppStore((s) => s.geoStatus);
  const updatingGeo = useAppStore((s) => s.updatingGeo);

  const exitIp = useAppStore((s) => s.exitIp);
  const probingIp = useAppStore((s) => s.probingIp);
  const exitIpError = useAppStore((s) => s.exitIpError);
  const services = useAppStore((s) => s.services);
  const probingServices = useAppStore((s) => s.probingServices);
  const servicesError = useAppStore((s) => s.servicesError);
  const servicePresets = useAppStore((s) => s.servicePresets);
  const selectedServiceIds = useAppStore((s) => s.selectedServiceIds);

  const toggleConnection = useAppStore((s) => s.toggleConnection);
  const setProxyMode = useAppStore((s) => s.setProxyMode);
  const updateGeoAssets = useAppStore((s) => s.updateGeoAssets);
  const probeExitIp = useAppStore((s) => s.probeExitIp);
  const probeServices = useAppStore((s) => s.probeServices);
  const navigate = useAppStore((s) => s.navigate);
  const pushToast = useToastStore((s) => s.pushToast);
  const modeButtonRefs = useRef<(HTMLButtonElement | null)[]>([]);

  const coreReady = runtimeSummary?.concordBinExists ?? false;
  const mmdbReady = geoStatus ? geoStatus.mmdb.exists : (runtimeSummary?.mmdbExists ?? false);
  const geositeReady = geoStatus
    ? geoStatus.geosite.exists
    : (runtimeSummary?.geositeExists ?? false);
  const geoAllReady = mmdbReady && geositeReady;
  const geoPendingRestart = geoStatus?.pendingRestart ?? false;
  const latestGeoUpdatedAt = useMemo(() => {
    const t1 = geoStatus?.mmdb.updatedAtMs ?? 0;
    const t2 = geoStatus?.geosite.updatedAtMs ?? 0;
    const max = Math.max(t1, t2);
    return max > 0 ? max : null;
  }, [geoStatus]);

  const engineState = controller?.engineState ?? "stopped";
  const isRunning = engineState === "running";
  const isStarting = engineState === "starting" || togglingConnection;
  const proxyMode: ProxyMode = controller?.mode ?? "rule";

  const ipStale =
    exitIp !== null &&
    (exitIp.identity.viaProxy !== isRunning ||
      (isRunning &&
        (exitIp.identity.routeGeneration !== controller?.routeGeneration ||
          exitIp.identity.sessionEpoch !== controller?.sessionEpoch)));
  const servicesStale =
    services !== null &&
    (services.identity.viaProxy !== isRunning ||
      (isRunning &&
        (services.identity.routeGeneration !== controller?.routeGeneration ||
          services.identity.sessionEpoch !== controller?.sessionEpoch)));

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

  const displayedServices = useMemo(() => {
    const byId = new Map(servicePresets.map((p) => [p.id, p]));
    const picked = selectedServiceIds
      .map((id) => byId.get(id))
      .filter((x): x is { id: string; name: string } => Boolean(x));
    return picked.length > 0 ? picked : servicePresets.slice(0, 5);
  }, [servicePresets, selectedServiceIds]);

  const serviceGridColsClass =
    displayedServices.length <= 4
      ? "grid-cols-2 sm:grid-cols-4"
      : displayedServices.length === 5
        ? "grid-cols-2 sm:grid-cols-5"
        : displayedServices.length === 6
          ? "grid-cols-2 sm:grid-cols-3 lg:grid-cols-6"
          : "grid-cols-2 sm:grid-cols-4";

  const proxyOwnershipLabel =
    controller?.proxyState === "owned"
      ? "WinINet 已接管"
      : controller?.proxyState === "applying"
        ? "正在写入系统代理"
        : controller?.proxyState === "ownershipLost"
          ? "外部已修改代理设置"
          : "系统代理已释放";

  const activeRouteTarget =
    isRunning && (currentGroup?.now || controller?.activeNodeLabel)
      ? currentGroup?.now
        ? `${currentGroup.name} → ${currentGroup.now}`
        : controller?.activeNodeLabel
      : "未连接";

  const handleToggleProxy = () => {
    if (!controller?.hasProfile) {
      pushToast("info", "请先导入 Clash YAML 订阅链接");
      navigate("profiles");
      return;
    }
    void toggleConnection();
  };

  const purity = exitIp ? purityLabel(exitIp.purityLevel) : null;
  const networkKind = exitIp ? ipTypeLabel(exitIp.ipType) : null;

  return (
    <div className="h-full overflow-y-auto bg-[var(--swiss-bg)]">
      <div className="page-enter w-full max-w-[1440px] mx-auto px-8 py-7">
        <PageHeader
          eyebrow="01 · CONSOLE"
          title="控制台"
          right={
            <div
              role="radiogroup"
              aria-label="代理模式"
              className="inline-flex items-center gap-5"
            >
              {MODES.map((m, idx) => {
                const active = proxyMode === m.id;
                return (
                  <button
                    key={m.id}
                    ref={(el) => {
                      modeButtonRefs.current[idx] = el;
                    }}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    tabIndex={active ? 0 : -1}
                    onClick={() => void setProxyMode(m.id)}
                    onKeyDown={(e) => {
                      if (e.key === "ArrowRight" || e.key === "ArrowDown") {
                        e.preventDefault();
                        const next = (idx + 1) % MODES.length;
                        modeButtonRefs.current[next]?.focus();
                        void setProxyMode(MODES[next].id);
                      } else if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
                        e.preventDefault();
                        const prev = (idx - 1 + MODES.length) % MODES.length;
                        modeButtonRefs.current[prev]?.focus();
                        void setProxyMode(MODES[prev].id);
                      }
                    }}
                    className={`relative pb-1.5 text-[11px] font-mono tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                      active
                        ? "text-[var(--swiss-ink)] font-medium"
                        : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                    }`}
                  >
                    <span>
                      {m.code} · {m.label}
                    </span>
                    {active && (
                      <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                    )}
                  </button>
                );
              })}
            </div>
          }
        />

        {/* Asymmetric Swedish Editorial Spread (7 : 5) — Pure Hairline Rules, No Boxes */}
        <section className="grid grid-cols-1 lg:grid-cols-12 border-b border-[var(--swiss-rule)]">
          {/* Left Feature Column: Generous Negative Space + Light Display IP + Hairline Engage + Single Tide Line */}
          <div className="lg:col-span-7 lg:pr-10 py-8 lg:border-r lg:border-[var(--swiss-rule)] flex flex-col justify-between gap-9 min-w-0">
            <div className="space-y-5 min-w-0">
              {/* Wide-tracked Editorial Eyebrow */}
              <div className="flex items-center justify-between gap-4 font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                <span className="inline-flex items-center gap-2.5">
                  <span
                    className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                      isRunning
                        ? "bg-[var(--brand-signal)] signal-pulse"
                        : engineState === "error"
                          ? "bg-[var(--swiss-danger)]"
                          : isStarting
                            ? "bg-[var(--swiss-warning)] signal-pulse"
                            : "bg-[var(--swiss-ink-muted)]/60"
                    }`}
                  />
                  <span className={isRunning ? "text-[var(--swiss-ink-secondary)]" : undefined}>
                    {isRunning
                      ? "EGRESS · ENGAGED"
                      : isStarting
                        ? "EGRESS · TRANSITIONING"
                        : engineState === "error"
                          ? "EGRESS · ERROR"
                          : "EGRESS · STANDBY"}
                  </span>
                </span>
                <span className="tabular-nums tracking-[0.12em]">
                  {isRunning ? `127.0.0.1:${controller?.mixedPort ?? 7890}` : "DIRECT"}
                </span>
              </div>

              {/* Light-Weight Oversized Editorial IP Display */}
              <div className="space-y-2.5 min-w-0">
                <div className="flex items-baseline gap-3 min-w-0 flex-wrap">
                  <button
                    type="button"
                    disabled={isStarting || probingIp}
                    onClick={() => void probeExitIp()}
                    data-tooltip={
                      probingIp
                        ? "正在探测 IP…"
                        : ipStale
                          ? "路由已变更，点击重新探测 IP"
                          : "点击重新探测当前 IP"
                    }
                    className={`group max-w-full text-left inline-flex items-center gap-3 font-mono font-semibold tracking-[-0.03em] tabular-nums leading-[1.04] transition-colors cursor-pointer disabled:cursor-wait ${
                      exitIp && exitIp.ip.length > 16
                        ? "text-[22px] sm:text-[28px]"
                        : "text-[34px] sm:text-[44px]"
                    } ${
                      exitIp
                        ? "text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)]"
                        : probingIp
                          ? "text-[var(--swiss-ink-secondary)]"
                          : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)]"
                    }`}
                  >
                    <span className="truncate">
                      {probingIp && !exitIp
                        ? "PROBING…"
                        : exitIp
                          ? exitIp.ip
                          : "IP UNAVAILABLE"}
                    </span>
                    <RefreshCw
                      className={`w-4 h-4 shrink-0 transition-opacity ${
                        probingIp
                          ? "text-[var(--swiss-accent)] animate-spin opacity-100"
                          : ipStale
                            ? "text-[var(--swiss-warning)] opacity-90"
                            : "text-[var(--swiss-ink-muted)] opacity-0 group-hover:opacity-75 group-focus-visible:opacity-75"
                      }`}
                    />
                  </button>

                  {exitIp?.countryCode && (
                    <span className="font-mono text-[12px] tracking-[0.18em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                      / {exitIp.countryCode}
                    </span>
                  )}
                </div>

                {/* Quiet Editorial Caption Line (No Colored Pill Clutter) */}
                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[12px] text-[var(--swiss-ink-secondary)] leading-relaxed">
                  {exitIp && (exitIp.location || exitIp.asnOrg) ? (
                    <span className="truncate">
                      {[exitIp.location, exitIp.asnOrg].filter(Boolean).join(" — ")}
                    </span>
                  ) : !probingIp && exitIpError ? (
                    <button
                      type="button"
                      onClick={() => void probeExitIp()}
                      className="text-left font-mono text-[11.5px] text-[var(--swiss-warning)] hover:underline cursor-pointer"
                    >
                      {exitIpError}（点击重试）
                    </button>
                  ) : (
                    <span className="text-[var(--swiss-ink-muted)]">
                      {isRunning ? "等待出口节点信息…" : "本机直连网络"}
                    </span>
                  )}

                  {!isRunning && exitIp && (
                    <>
                      <span className="text-[var(--swiss-rule-strong)]">·</span>
                      <span className="font-mono text-[11px] text-[var(--swiss-ink-muted)]">
                        本机直连
                      </span>
                    </>
                  )}
                  {networkKind && (
                    <>
                      <span className="text-[var(--swiss-rule-strong)]">·</span>
                      <span className="font-mono text-[11px] text-[var(--swiss-ink-muted)]">
                        {networkKind}
                      </span>
                    </>
                  )}
                  {purity && exitIp && (
                    <>
                      <span className="text-[var(--swiss-rule-strong)]">·</span>
                      <span
                        className={`font-mono text-[11px] ${purity.cls}`}
                        data-tooltip={`数据源: ${exitIp.source}`}
                      >
                        纯净度 {purity.label}
                      </span>
                    </>
                  )}
                  {ipStale && (
                    <>
                      <span className="text-[var(--swiss-rule-strong)]">·</span>
                      <span className="font-mono text-[11px] text-[var(--swiss-warning)]">
                        路由已变更，点击 IP 刷新
                      </span>
                    </>
                  )}
                </div>

                {(controller?.lastError || !coreReady) && (
                  <p className="text-[11.5px] text-[var(--swiss-danger)] leading-snug">
                    {controller?.lastError ?? "未在 bin/ 目录检测到 concord.exe 内核"}
                  </p>
                )}
              </div>

              {/* Minimal Hairline Editorial Engage Bar */}
              <div className="pt-2">
                <button
                  type="button"
                  role="switch"
                  aria-checked={isRunning}
                  aria-label="连接代理开关"
                  disabled={isStarting || !coreReady}
                  data-engaged={isRunning ? "true" : "false"}
                  onClick={handleToggleProxy}
                  className="tide-editorial-engage group w-full py-3.5 px-1 flex items-center gap-4 text-left cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                >
                  <span className="font-mono text-[11.5px] tracking-[0.2em] uppercase text-[var(--swiss-ink)] font-medium shrink-0">
                    {isStarting
                      ? "TRANSITIONING"
                      : isRunning
                        ? "DISENGAGE TUNNEL"
                        : "ENGAGE TUNNEL"}
                  </span>
                  <span className="flex-1 h-[1px] bg-[var(--swiss-rule)] group-hover:bg-[var(--swiss-rule-strong)] transition-colors" />
                  <span className="inline-flex items-center gap-2 font-mono text-[10.5px] tracking-[0.16em] uppercase shrink-0">
                    <span
                      className={
                        isRunning
                          ? "text-[var(--swiss-ink)]"
                          : "text-[var(--swiss-ink-muted)]"
                      }
                    >
                      {isStarting ? "WAIT" : isRunning ? "ON" : "OFF"}
                    </span>
                    {isStarting ? (
                      <Loader2 className="w-3 h-3 animate-spin text-[var(--swiss-warning)]" />
                    ) : (
                      <span
                        className={`w-2 h-2 rounded-full transition-colors ${
                          isRunning
                            ? "bg-[var(--brand-signal)]"
                            : "border border-[var(--swiss-ink-muted)] bg-transparent"
                        }`}
                      />
                    )}
                  </span>
                </button>
              </div>
            </div>

            {/* Frameless Single-Stroke Tidal Curve in Negative Space */}
            <div className="space-y-2.5 pt-2">
              <div className="flex items-baseline justify-between gap-4 font-mono tabular-nums">
                <div className="flex items-baseline gap-5">
                  <span className="text-[15px] font-medium text-[var(--swiss-ink)]">
                    <span className="text-[10px] tracking-[0.14em] text-[var(--swiss-accent)] mr-1.5">
                      ↓
                    </span>
                    {formatBytes(traffic.down)}/s
                  </span>
                  <span className="text-[13px] font-normal text-[var(--swiss-ink-secondary)]">
                    <span className="text-[10px] tracking-[0.14em] text-[var(--swiss-ink-muted)] mr-1.5">
                      ↑
                    </span>
                    {formatBytes(traffic.up)}/s
                  </span>
                </div>
                <span className="text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)]">
                  {isRunning ? `PEAK ${formatBytes(sparkMax)}/s` : "TIDE IDLE"}
                </span>
              </div>

              <EditorialTideLine
                history={trafficHistory}
                maxVal={sparkMax}
                isRunning={isRunning}
              />
            </div>
          </div>

          {/* Right Marginalia Column: Editorial Colophon Specification Table */}
          <aside className="lg:col-span-5 lg:pl-10 py-8 flex flex-col justify-between gap-6 min-w-0">
            <div className="space-y-4 min-w-0">
              <div className="font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                SPECIFICATIONS · 运行参数
              </div>

              <dl className="divide-y divide-[var(--swiss-rule)] border-t border-b border-[var(--swiss-rule)]">
                {/* Route */}
                <div className="py-3 flex items-baseline justify-between gap-4 min-w-0">
                  <dt className="font-mono text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                    ROUTE
                  </dt>
                  <dd className="min-w-0 text-right">
                    <button
                      type="button"
                      onClick={() => navigate("proxies")}
                      className="group inline-flex items-center gap-1 max-w-full font-mono text-[12px] text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)] transition-colors cursor-pointer"
                    >
                      <span className="truncate">{activeRouteTarget}</span>
                      <ArrowUpRight className="w-3 h-3 shrink-0 text-[var(--swiss-ink-muted)] group-hover:text-[var(--swiss-accent)]" />
                    </button>
                  </dd>
                </div>

                {/* Session Totals */}
                <div className="py-3 flex items-baseline justify-between gap-4 min-w-0">
                  <dt className="font-mono text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                    TRAFFIC
                  </dt>
                  <dd className="font-mono text-[12px] tabular-nums text-[var(--swiss-ink-secondary)] text-right truncate">
                    ↓ {formatBytes(traffic.totalDown)} · ↑ {formatBytes(traffic.totalUp)}
                  </dd>
                </div>

                {/* System Proxy Ownership */}
                <div className="py-3 flex items-baseline justify-between gap-4 min-w-0">
                  <dt className="font-mono text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                    SYSTEM PROXY
                  </dt>
                  <dd className="font-mono text-[12px] text-[var(--swiss-ink-secondary)] text-right truncate">
                    {proxyOwnershipLabel}
                  </dd>
                </div>

                {/* Subscription */}
                <div className="py-3 flex items-baseline justify-between gap-4 min-w-0">
                  <dt className="font-mono text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                    SUBSCRIPTION
                  </dt>
                  <dd className="min-w-0 text-right space-y-0.5">
                    <button
                      type="button"
                      onClick={() => navigate("profiles")}
                      className="group inline-flex items-center justify-end gap-1 max-w-full font-mono text-[12px] text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)] transition-colors cursor-pointer"
                    >
                      <span className="truncate">
                        {poolMode
                          ? enabledPoolCount > 0
                            ? `聚合池 · ${enabledPoolCount} 条订阅`
                            : "聚合池 · 未启用订阅"
                          : activeProfile?.name ??
                            controller?.subscriptionHost ??
                            (controller?.hasProfile ? "本地已缓存配置" : "未配置")}
                      </span>
                      <ArrowUpRight className="w-3 h-3 shrink-0 text-[var(--swiss-ink-muted)] group-hover:text-[var(--swiss-accent)]" />
                    </button>
                    <div className="font-mono text-[10.5px] tabular-nums text-[var(--swiss-ink-muted)] truncate">
                      {activeQuotaHint ??
                        `更新于 ${formatUpdatedAt(controller?.subscriptionUpdatedAt)}`}
                    </div>
                  </dd>
                </div>

                {/* Core */}
                <div className="py-3 flex items-baseline justify-between gap-4 min-w-0">
                  <dt className="font-mono text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                    CONCORD CORE
                  </dt>
                  <dd className="font-mono text-[12px] tabular-nums text-right truncate">
                    <span
                      className={
                        coreReady ? "text-[var(--swiss-ink-secondary)]" : "text-[var(--swiss-danger)]"
                      }
                    >
                      {coreReady ? "Ready" : "Missing"}
                    </span>
                    <span className="text-[var(--swiss-ink-muted)] ml-2 text-[11px]">
                      E#{controller?.sessionEpoch ?? 0} · r{controller?.configRevision ?? 0}
                    </span>
                  </dd>
                </div>

                {/* Geo Resources */}
                <div className="py-3 flex items-baseline justify-between gap-4 min-w-0">
                  <dt className="font-mono text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                    GEO ASSETS
                  </dt>
                  <dd className="min-w-0 text-right space-y-0.5">
                    <div className="inline-flex items-center justify-end gap-2 font-mono text-[12px]">
                      <span
                        className={
                          geoAllReady
                            ? "text-[var(--swiss-ink-secondary)]"
                            : "text-[var(--swiss-warning)]"
                        }
                      >
                        {geoAllReady
                          ? "MMDB + GeoSite"
                          : mmdbReady
                            ? "缺 GeoSite"
                            : "未就绪"}
                      </span>
                      {geoPendingRestart && (
                        <span className="text-[10px] text-[var(--swiss-warning)]">
                          (待重启)
                        </span>
                      )}
                      <button
                        type="button"
                        disabled={updatingGeo}
                        onClick={() => void updateGeoAssets()}
                        aria-label="更新离线路由资源"
                        data-tooltip="在线更新 Country.mmdb 与 GeoSite.dat"
                        className="inline-flex items-center gap-1 text-[10.5px] text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] cursor-pointer disabled:opacity-40"
                      >
                        {updatingGeo && <RefreshCw className="w-2.5 h-2.5 animate-spin" />}
                        <span>{updatingGeo ? "更新中" : "更新"}</span>
                      </button>
                    </div>
                    <div className="font-mono text-[10.5px] tabular-nums text-[var(--swiss-ink-muted)] truncate">
                      {latestGeoUpdatedAt
                        ? `更新于 ${formatUpdatedAt(latestGeoUpdatedAt)}`
                        : (runtimeSummary?.dataDir ?? "data/")}
                    </div>
                  </dd>
                </div>
              </dl>
            </div>
          </aside>
        </section>

        {/* Bottom Editorial Index Strip: Frameless Service Connectivity */}
        <section className="pt-6 pb-2 space-y-4">
          <div className="flex items-center justify-between gap-4">
            <div className="flex items-center gap-3 min-w-0">
              <span className="font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                INDEX · SERVICE CONNECTIVITY
              </span>
              {servicesStale && (
                <span className="font-mono text-[10.5px] text-[var(--swiss-warning)]">
                  路由已变更 · 待重测
                </span>
              )}
              {!probingServices && servicesError && (
                <span className="text-[11px] text-[var(--swiss-danger)] truncate">
                  {servicesError}
                </span>
              )}
            </div>

            <button
              type="button"
              disabled={isStarting || probingServices}
              onClick={() => void probeServices()}
              className="inline-flex items-center gap-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
            >
              <RefreshCw className={`w-3 h-3 ${probingServices ? "animate-spin" : ""}`} />
              <span>{probingServices ? "PROBING" : "PROBE ALL"}</span>
            </button>
          </div>

          <div className={`grid ${serviceGridColsClass} gap-x-8 gap-y-2.5`}>
            {displayedServices.map((svc) => {
              const item = services?.items.find((x) => x.id === svc.id) ?? null;
              const style = item ? serviceEditorialStyle(item.status) : null;
              return (
                <div
                  key={svc.id}
                  data-tooltip={item?.detail ?? undefined}
                  className="py-2 border-b border-[var(--swiss-rule)] flex items-baseline justify-between gap-3 min-w-0"
                >
                  <span
                    className={`font-mono text-[12px] truncate ${
                      style ? style.nameCls : "text-[var(--swiss-ink-secondary)]"
                    }`}
                  >
                    {svc.name}
                  </span>
                  <span className="shrink-0 font-mono text-[11.5px] tabular-nums">
                    {probingServices && !item ? (
                      <span className="text-[var(--swiss-ink-muted)]">…</span>
                    ) : item && style ? (
                      <span className={style.valueCls}>
                        {item.status === "available" && item.latencyMs !== null
                          ? `${item.latencyMs}ms`
                          : style.label}
                      </span>
                    ) : (
                      <span className="text-[var(--swiss-ink-muted)]">—</span>
                    )}
                  </span>
                </div>
              );
            })}
          </div>
        </section>
      </div>
    </div>
  );
}
