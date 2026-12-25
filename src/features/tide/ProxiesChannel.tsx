import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDownUp,
  ChevronDown,
  Gauge,
  Layers,
  Loader2,
  Search,
  Square,
} from "lucide-react";
import { PageHeader } from "../../shell";
import { useAppStore } from "../../store/useAppStore";

const PREFERRED_COUNTRY_ORDER = [
  "HK",
  "TW",
  "JP",
  "SG",
  "US",
  "UK",
  "KR",
  "DE",
  "FR",
  "NL",
  "CA",
  "AU",
  "MO",
];

const MAX_PINNED_COUNTRIES = 7;

function parseNormalizedNode(name: string): {
  subName: string;
  country: string;
  codeSeq: string;
} | null {
  const m = /^\[([^\]]+)\]\s+(([A-Z]{2})\s+\d+)$/.exec(name.trim());
  if (!m) return null;
  return { subName: m[1], codeSeq: m[2], country: m[3] };
}

function extractNormalizedCountry(name: string): string | null {
  return parseNormalizedNode(name)?.country ?? null;
}

function shortProtocolLabel(rawType: string | undefined): string {
  if (!rawType) return "NODE";
  const lower = rawType.trim().toLowerCase();
  switch (lower) {
    case "shadowsocks":
      return "SS";
    case "shadowsocksr":
      return "SSR";
    case "hysteria2":
      return "HY2";
    case "hysteria":
      return "HY";
    case "wireguard":
      return "WG";
    case "socks5":
      return "SOCKS";
    case "selector":
      return "SELECT";
    case "urltest":
      return "AUTO";
    default:
      return rawType.toUpperCase();
  }
}

function delayTone(ms: number | undefined): string {
  if (ms === undefined) return "text-[var(--swiss-ink-muted)]";
  if (ms <= 0) return "text-[var(--swiss-danger)]";
  if (ms < 180) return "text-[var(--swiss-success)]";
  if (ms < 400) return "text-[var(--swiss-warning)]";
  return "text-[var(--swiss-danger)]";
}

function formatDelay(ms: number | undefined): string {
  if (ms === undefined) return "—";
  if (ms === -2) return "FAIL";
  if (ms <= 0) return "TIMEOUT";
  return `${ms} ms`;
}

export function ProxiesChannel() {
  const controller = useAppStore((s) => s.controller);
  const groups = useAppStore((s) => s.groups);
  const nodesByName = useAppStore((s) => s.nodesByName);
  const nodeOriginalNames = useAppStore((s) => s.nodeOriginalNames);
  const activeGroup = useAppStore((s) => s.activeGroup);
  const delays = useAppStore((s) => s.delays);
  const testingDelay = useAppStore((s) => s.testingDelay);
  const testingNodeName = useAppStore((s) => s.testingNodeName);
  const delayProgress = useAppStore((s) => s.delayProgress);

  const setActiveGroup = useAppStore((s) => s.setActiveGroup);
  const selectNode = useAppStore((s) => s.selectNode);
  const toggleDelayTest = useAppStore((s) => s.toggleDelayTest);
  const testSingleNode = useAppStore((s) => s.testSingleNode);
  const navigate = useAppStore((s) => s.navigate);

  const [nodeFilter, setNodeFilter] = useState("");
  const [countryFilter, setCountryFilter] = useState<string | null>(null);
  const [moreOpen, setMoreOpen] = useState(false);
  const [sortByDelay, setSortByDelay] = useState(false);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);
  const nodeCardRefs = useRef<Map<string, HTMLDivElement>>(new Map());

  const groupNameSet = useMemo(() => new Set(groups.map((g) => g.name)), [groups]);

  const currentGroup = useMemo(
    () => groups.find((g) => g.name === activeGroup) ?? groups[0] ?? null,
    [groups, activeGroup]
  );

  // Extract distinct country codes present in the current group's normalized nodes.
  const availableCountries = useMemo(() => {
    const members = (currentGroup?.all ?? []).filter(
      (name) => name !== currentGroup?.name && !groupNameSet.has(name)
    );
    const set = new Set<string>();
    for (const name of members) {
      const code = extractNormalizedCountry(name);
      if (code) set.add(code);
    }
    return Array.from(set).sort((a, b) => {
      const ia = PREFERRED_COUNTRY_ORDER.indexOf(a);
      const ib = PREFERRED_COUNTRY_ORDER.indexOf(b);
      if (ia !== -1 && ib !== -1) return ia - ib;
      if (ia !== -1) return -1;
      if (ib !== -1) return 1;
      return a.localeCompare(b);
    });
  }, [currentGroup, groupNameSet]);

  const pinnedCountries = useMemo(
    () => availableCountries.slice(0, MAX_PINNED_COUNTRIES),
    [availableCountries]
  );

  const overflowCountries = useMemo(
    () => availableCountries.slice(MAX_PINNED_COUNTRIES),
    [availableCountries]
  );

  const selectedOverflowCountry = useMemo(
    () =>
      countryFilter && overflowCountries.includes(countryFilter) ? countryFilter : null,
    [countryFilter, overflowCountries]
  );

  useEffect(() => {
    if (countryFilter && !availableCountries.includes(countryFilter)) {
      setCountryFilter(null);
    }
  }, [availableCountries, countryFilter]);

  useEffect(() => {
    if (!moreOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (moreMenuRef.current && !moreMenuRef.current.contains(e.target as Node)) {
        setMoreOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setMoreOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [moreOpen]);

  // Separate non-self proxy groups (pinned first) and regular proxy nodes.
  const filteredMembers = useMemo(() => {
    const members = (currentGroup?.all ?? []).filter((name) => name !== currentGroup?.name);
    const q = nodeFilter.trim().toLowerCase();

    const subGroups = members.filter((name) => {
      if (!groupNameSet.has(name)) return false;
      if (countryFilter) return false;
      return !q || name.toLowerCase().includes(q);
    });

    const regularNodes = members.filter((name) => {
      if (groupNameSet.has(name)) return false;
      if (countryFilter && extractNormalizedCountry(name) !== countryFilter) {
        return false;
      }
      if (!q) return true;
      const orig = nodeOriginalNames[name]?.toLowerCase() ?? "";
      return name.toLowerCase().includes(q) || orig.includes(q);
    });

    if (sortByDelay) {
      const score = (v: number | undefined) => {
        if (v === undefined) return Number.MAX_SAFE_INTEGER - 1;
        if (v <= 0) return Number.MAX_SAFE_INTEGER;
        return v;
      };
      regularNodes.sort((a, b) => score(delays[a]) - score(delays[b]));
    }

    return [...subGroups, ...regularNodes];
  }, [
    currentGroup,
    nodeFilter,
    countryFilter,
    sortByDelay,
    delays,
    groupNameSet,
    nodeOriginalNames,
  ]);

  const totalRegularCount = useMemo(
    () =>
      (currentGroup?.all ?? []).filter(
        (name) => name !== currentGroup?.name && !groupNameSet.has(name)
      ).length,
    [currentGroup, groupNameSet]
  );

  const visibleRegularNodes = useMemo(
    () => filteredMembers.filter((name) => !groupNameSet.has(name)),
    [filteredMembers, groupNameSet]
  );

  const scrollToSelectedNode = (nodeName: string | null | undefined) => {
    if (!nodeName) return;
    const el = nodeCardRefs.current.get(nodeName);
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
  };

  return (
    <div className="h-full flex flex-col overflow-hidden bg-[var(--swiss-bg)]">
      <div className="shrink-0 w-full max-w-[1040px] mx-auto px-6 pt-5 pb-3.5">
        <PageHeader
          eyebrow="02 · PROXIES"
          title="代理节点"
          right={
            <div className="flex items-center gap-2">
              <div className="relative w-48">
                <Search className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)] absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="text"
                  value={nodeFilter}
                  onChange={(e) => setNodeFilter(e.target.value)}
                  placeholder={`筛选节点 (${filteredMembers.length})`}
                  className="w-full h-7 pl-8 pr-2.5 text-xs swiss-field"
                />
              </div>

              <button
                type="button"
                aria-pressed={sortByDelay}
                data-tooltip={sortByDelay ? "按配置原始顺序排列" : "按测速延迟升序排列"}
                onClick={() => setSortByDelay((v) => !v)}
                className="h-7 px-2.5 inline-flex items-center gap-1.5 text-[11.5px] font-mono border border-[var(--swiss-rule)] swiss-toggle-btn cursor-pointer"
              >
                <ArrowDownUp className="w-3 h-3" />
                <span>{sortByDelay ? "延迟升序" : "原序"}</span>
              </button>

              <button
                type="button"
                disabled={visibleRegularNodes.length === 0}
                aria-label={testingDelay ? "停止测速" : "测速当前可见节点"}
                data-tooltip={
                  testingDelay
                    ? delayProgress
                      ? `测速中 ${delayProgress.current}/${delayProgress.total} · 点击停止`
                      : "测速中 · 点击停止"
                    : `测速当前可见节点（${visibleRegularNodes.length} 个，3 路微并发）`
                }
                onClick={() => void toggleDelayTest(visibleRegularNodes)}
                className={`w-7 h-7 inline-flex items-center justify-center rounded-[3px] border transition-colors cursor-pointer disabled:opacity-40 ${
                  testingDelay
                    ? "border-[var(--swiss-danger)]/50 bg-[var(--swiss-danger-soft)] text-[var(--swiss-danger)]"
                    : "swiss-btn-primary border-transparent"
                }`}
              >
                {testingDelay ? (
                  <Square className="w-3 h-3 fill-current" />
                ) : (
                  <Gauge className="w-3.5 h-3.5" />
                )}
              </button>
            </div>
          }
        />
      </div>

      {/* Split 2-Module Workspace: Left Proxy Groups (184px) + Right 3-Column Node Grid */}
      <div className="flex-1 min-h-0 px-6 pb-5 overflow-hidden">
        <div className="h-full w-full max-w-[1040px] mx-auto">
          {groups.length > 0 && currentGroup ? (
            <div className="page-enter h-full flex gap-3.5 overflow-hidden">
              {/* Module 1: Compact Proxy Groups Sidebar (200px) */}
              <aside className="w-[200px] shrink-0 h-full rounded-[4px] border border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex flex-col overflow-hidden">
                <div className="shrink-0 px-3 py-2 border-b border-[var(--swiss-rule)] flex items-center justify-between">
                  <span className="font-mono text-[10px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                    GROUPS ({groups.length})
                  </span>
                </div>
                <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-[var(--swiss-rule)]">
                  {groups.map((g) => {
                    const active = g.name === currentGroup.name;
                    return (
                      <button
                        key={g.name}
                        type="button"
                        data-tooltip={
                          active && g.now
                            ? `点击定位当前节点：${g.now}`
                            : undefined
                        }
                        onClick={() => {
                          if (active) {
                            scrollToSelectedNode(g.now);
                          } else {
                            setActiveGroup(g.name);
                          }
                        }}
                        className={`w-full px-3 py-2.5 text-left transition-colors cursor-pointer space-y-1 ${
                          active
                            ? "bg-[var(--swiss-accent-soft)]"
                            : "hover:bg-[var(--swiss-hover)]"
                        }`}
                        style={{
                          boxShadow: active
                            ? "inset 2.5px 0 0 0 var(--brand-signal)"
                            : undefined,
                        }}
                      >
                        <div className="flex items-center justify-between gap-1.5">
                          <span
                            className={`text-xs truncate ${
                              active
                                ? "font-semibold text-[var(--swiss-ink)]"
                                : "font-medium text-[var(--swiss-ink-secondary)]"
                            }`}
                          >
                            {g.name}
                          </span>
                          <span className="px-1 py-0.5 text-[9px] font-mono uppercase rounded-[3px] border border-[var(--swiss-rule)] bg-[var(--swiss-bg)] text-[var(--swiss-ink-muted)] shrink-0">
                            {shortProtocolLabel(g.type)}
                          </span>
                        </div>
                        <div className="font-mono text-[10.5px] text-[var(--swiss-ink-muted)] truncate">
                          {g.now ?? "—"}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </aside>

              {/* Module 2: Available Nodes & Non-Self Proxy Groups (3-Col Compact Grid) */}
              <section className="flex-1 min-w-0 h-full flex flex-col overflow-hidden">
                {/* Compact Header + Pinned Country Quick-Filter + MORE Popover */}
                <div className="shrink-0 pb-2.5 flex items-center justify-between gap-2">
                  {availableCountries.length > 0 ? (
                    <div className="flex items-center gap-1 min-w-0">
                      <button
                        type="button"
                        onClick={() => {
                          setCountryFilter(null);
                          setMoreOpen(false);
                        }}
                        className={`h-6 px-2 text-[10.5px] font-mono rounded-[3px] border whitespace-nowrap transition-colors cursor-pointer ${
                          countryFilter === null
                            ? "border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)] text-[var(--swiss-accent)] font-semibold"
                            : "border-[var(--swiss-rule)] bg-[var(--swiss-surface)] text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] hover:bg-[var(--swiss-hover)]"
                        }`}
                      >
                        ALL
                      </button>

                      {pinnedCountries.map((code) => {
                        const active = countryFilter === code;
                        return (
                          <button
                            key={code}
                            type="button"
                            onClick={() => {
                              setCountryFilter(active ? null : code);
                              setMoreOpen(false);
                            }}
                            className={`h-6 px-2 text-[10.5px] font-mono rounded-[3px] border whitespace-nowrap transition-colors cursor-pointer ${
                              active
                                ? "border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)] text-[var(--swiss-accent)] font-semibold"
                                : "border-[var(--swiss-rule)] bg-[var(--swiss-surface)] text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] hover:bg-[var(--swiss-hover)]"
                            }`}
                          >
                            {code}
                          </button>
                        );
                      })}

                      {overflowCountries.length > 0 && (
                        <div ref={moreMenuRef} className="relative">
                          <button
                            type="button"
                            aria-expanded={moreOpen}
                            data-tooltip="更多国家地区筛选"
                            onClick={() => setMoreOpen((v) => !v)}
                            className={`h-6 px-2 inline-flex items-center gap-1 text-[10.5px] font-mono rounded-[3px] border whitespace-nowrap transition-colors cursor-pointer ${
                              selectedOverflowCountry || moreOpen
                                ? "border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)] text-[var(--swiss-accent)] font-semibold"
                                : "border-[var(--swiss-rule)] bg-[var(--swiss-surface)] text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] hover:bg-[var(--swiss-hover)]"
                            }`}
                          >
                            <span>{selectedOverflowCountry ?? "MORE"}</span>
                            <ChevronDown
                              className={`w-3 h-3 transition-transform ${moreOpen ? "rotate-180" : ""}`}
                            />
                          </button>

                          {moreOpen && (
                            <div className="absolute left-0 top-7 z-50 w-[212px] p-2 swiss-popover modal-enter">
                              <div className="grid grid-cols-4 gap-1">
                                {overflowCountries.map((code) => {
                                  const active = countryFilter === code;
                                  return (
                                    <button
                                      key={code}
                                      type="button"
                                      onClick={() => {
                                        setCountryFilter(active ? null : code);
                                        setMoreOpen(false);
                                      }}
                                      className={`h-6 text-[10.5px] font-mono rounded-[3px] border transition-colors cursor-pointer ${
                                        active
                                          ? "border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)] text-[var(--swiss-accent)] font-semibold"
                                          : "border-[var(--swiss-rule)] bg-[var(--swiss-surface)] text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] hover:bg-[var(--swiss-hover)]"
                                      }`}
                                    >
                                      {code}
                                    </button>
                                  );
                                })}
                              </div>
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  ) : (
                    <span className="font-mono text-[10.5px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                      AVAILABLE NODES · {currentGroup.name} ({filteredMembers.length})
                    </span>
                  )}

                  <span className="font-mono text-[10.5px] tabular-nums text-[var(--swiss-ink-muted)] shrink-0">
                    {countryFilter || nodeFilter.trim()
                      ? `${visibleRegularNodes.length} / ${totalRegularCount}`
                      : `${totalRegularCount}`}
                  </span>
                </div>

                {filteredMembers.length > 0 ? (
                  <div className="flex-1 min-h-0 overflow-y-auto pr-0.5">
                    <div className="grid grid-cols-2 xl:grid-cols-3 gap-2.5">
                      {filteredMembers.map((name) => {
                        const selected = currentGroup.now === name;
                        const isSubGroup = groupNameSet.has(name);
                        const parsed = isSubGroup ? null : parseNormalizedNode(name);
                        const protoLabel = isSubGroup
                          ? "GROUP"
                          : shortProtocolLabel(nodesByName[name]?.type);
                        const delay = delays[name];
                        const isThisTesting = testingDelay && testingNodeName === name;
                        return (
                          <div
                            key={name}
                            ref={(el) => {
                              if (el) {
                                nodeCardRefs.current.set(name, el);
                              } else {
                                nodeCardRefs.current.delete(name);
                              }
                            }}
                            className={`group rounded-[4px] border flex flex-col justify-between transition-colors ${
                              selected
                                ? "border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)]"
                                : "border-[var(--swiss-rule)] bg-[var(--swiss-surface)] hover:bg-[var(--swiss-hover)] hover:border-[var(--swiss-rule-strong)]"
                            }`}
                            style={{
                              boxShadow: selected
                                ? "inset 2.5px 0 0 0 var(--brand-signal)"
                                : undefined,
                            }}
                          >
                            <button
                              type="button"
                              data-tooltip={
                                nodeOriginalNames[name]
                                  ? `原名：${nodeOriginalNames[name]}`
                                  : undefined
                              }
                              onClick={() => void selectNode(currentGroup.name, name)}
                              className="w-full px-3 pt-2.5 pb-1.5 text-left flex items-center gap-1.5 cursor-pointer"
                            >
                              {isSubGroup && (
                                <Layers className="w-3.5 h-3.5 text-[var(--brand-signal)] shrink-0" />
                              )}
                              <span
                                className={`font-mono text-[13px] tracking-[0.02em] leading-snug truncate ${
                                  selected
                                    ? "font-semibold text-[var(--swiss-ink)]"
                                    : "font-medium text-[var(--swiss-ink)]/90 group-hover:text-[var(--swiss-ink)]"
                                }`}
                              >
                                {parsed ? parsed.codeSeq : name}
                              </span>
                            </button>

                            <div className="px-3 pb-2.5 pt-0.5 flex items-center justify-between gap-2">
                              <div className="min-w-0 flex items-center gap-1.5">
                                <span
                                  className={`px-1.5 py-0.5 text-[9px] font-mono uppercase rounded-[3px] border shrink-0 ${
                                    isSubGroup
                                      ? "border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)] text-[var(--swiss-accent)]"
                                      : "border-[var(--swiss-rule)] bg-[var(--swiss-bg)] text-[var(--swiss-ink-muted)]"
                                  }`}
                                >
                                  {protoLabel}
                                </span>
                                {parsed && (
                                  <span className="font-mono text-[10.5px] text-[var(--swiss-ink-muted)] truncate">
                                    {parsed.subName}
                                  </span>
                                )}
                              </div>
                              {isSubGroup ? (
                                <span
                                  className={`font-mono text-[10.5px] tabular-nums font-medium shrink-0 ${delayTone(delay)}`}
                                >
                                  {formatDelay(delay)}
                                </span>
                              ) : (
                                <button
                                  type="button"
                                  data-tooltip="点击单独测速此节点"
                                  onClick={() => void testSingleNode(name)}
                                  className={`px-1.5 py-0.5 -mr-1.5 rounded-[3px] font-mono text-[10.5px] tabular-nums font-medium inline-flex items-center gap-1 shrink-0 hover:bg-white/[0.06] transition-colors cursor-pointer ${delayTone(delay)}`}
                                >
                                  {isThisTesting ? (
                                    <Loader2 className="w-3 h-3 animate-spin text-[var(--brand-signal)]" />
                                  ) : (
                                    formatDelay(delay)
                                  )}
                                </button>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                ) : (
                  <div className="flex-1 rounded-[4px] border border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex items-center justify-center text-xs text-[var(--swiss-ink-muted)]">
                    未匹配到符合筛选条件的节点
                  </div>
                )}
              </section>
            </div>
          ) : (
            <div className="h-[320px] rounded-[4px] border border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex flex-col items-center justify-center text-center p-6 gap-3">
              <p className="text-sm font-medium text-[var(--swiss-ink)]">
                {!controller?.hasProfile ? "尚未导入有效订阅" : "正在加载代理组与节点…"}
              </p>
              <p className="text-xs text-[var(--swiss-ink-muted)] max-w-[340px]">
                {!controller?.hasProfile
                  ? "请先前往 03 PROFILES 添加 Clash YAML 订阅链接。"
                  : "已检测到有效订阅，内核正在后台预热节点列表。"}
              </p>
              {!controller?.hasProfile && (
                <button
                  type="button"
                  onClick={() => navigate("profiles")}
                  className="mt-1 h-8 px-3.5 text-xs font-mono swiss-btn-primary cursor-pointer"
                >
                  前往 03 PROFILES
                </button>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
