import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowUpRight,
  ChevronDown,
  Layers,
  Loader2,
  Search,
  Star,
  X,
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
  seq: string;
  codeSeq: string;
} | null {
  const m = /^\[([^\]]+)\]\s+(([A-Z]{2})\s+(\d+))$/.exec(name.trim());
  if (!m) return null;
  return { subName: m[1], codeSeq: m[2], country: m[3], seq: m[4] };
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
  if (ms <= 0) {
    return "text-[var(--swiss-ink-muted)] line-through decoration-[var(--swiss-ink-muted)]/60";
  }
  if (ms < 180) return "text-[var(--swiss-ink)]";
  if (ms < 400) return "text-[var(--swiss-warning)]";
  return "text-[var(--swiss-danger)]";
}

function formatDelay(ms: number | undefined): string {
  if (ms === undefined) return "—";
  if (ms === -2) return "FAIL";
  if (ms <= 0) return "TIMEOUT";
  return `${ms}ms`;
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
  const toggleFavoriteNode = useAppStore((s) => s.toggleFavoriteNode);
  const toggleDelayTest = useAppStore((s) => s.toggleDelayTest);
  const testSingleNode = useAppStore((s) => s.testSingleNode);
  const navigate = useAppStore((s) => s.navigate);

  const [nodeFilter, setNodeFilter] = useState("");
  const [countryFilter, setCountryFilter] = useState<string | null>(null);
  const [onlyFavorites, setOnlyFavorites] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const [sortByDelay, setSortByDelay] = useState(false);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);
  const nodeCardRefs = useRef<Map<string, HTMLDivElement>>(new Map());

  const favoriteSet = useMemo(
    () => new Set(controller?.favoriteNodes ?? []),
    [controller?.favoriteNodes]
  );

  const groupNameSet = useMemo(() => new Set(groups.map((g) => g.name)), [groups]);

  const currentGroup = useMemo(
    () => groups.find((g) => g.name === activeGroup) ?? groups[0] ?? null,
    [groups, activeGroup]
  );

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

  const filteredMembers = useMemo(() => {
    const members = (currentGroup?.all ?? []).filter((name) => name !== currentGroup?.name);
    const q = nodeFilter.trim().toLowerCase();

    const subGroups = members.filter((name) => {
      if (!groupNameSet.has(name)) return false;
      if (countryFilter || onlyFavorites) return false;
      return !q || name.toLowerCase().includes(q);
    });

    const regularNodes = members.filter((name) => {
      if (groupNameSet.has(name)) return false;
      if (onlyFavorites && !favoriteSet.has(name)) return false;
      if (countryFilter && extractNormalizedCountry(name) !== countryFilter) {
        return false;
      }
      if (!q) return true;
      const orig = nodeOriginalNames[name]?.toLowerCase() ?? "";
      return name.toLowerCase().includes(q) || orig.includes(q);
    });

    const favNodes = regularNodes.filter((name) => favoriteSet.has(name));
    const otherNodes = regularNodes.filter((name) => !favoriteSet.has(name));

    if (sortByDelay) {
      const score = (v: number | undefined) => {
        if (v === undefined) return Number.MAX_SAFE_INTEGER - 1;
        if (v <= 0) return Number.MAX_SAFE_INTEGER;
        return v;
      };
      favNodes.sort((a, b) => score(delays[a]) - score(delays[b]));
      otherNodes.sort((a, b) => score(delays[a]) - score(delays[b]));
    }

    return [...subGroups, ...favNodes, ...otherNodes];
  }, [
    currentGroup,
    nodeFilter,
    countryFilter,
    onlyFavorites,
    favoriteSet,
    sortByDelay,
    delays,
    groupNameSet,
    nodeOriginalNames,
  ]);

  const favoriteCountInGroup = useMemo(
    () =>
      (currentGroup?.all ?? []).filter(
        (name) => name !== currentGroup?.name && !groupNameSet.has(name) && favoriteSet.has(name)
      ).length,
    [currentGroup, groupNameSet, favoriteSet]
  );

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
      <div className="shrink-0 w-full max-w-[1440px] mx-auto px-4 sm:px-8 pt-7 pb-4">
        <PageHeader
          eyebrow="02 · PROXIES"
          title="代理节点"
          right={
            <div className="flex items-end gap-6">
              {/* Frameless Bottom-Rule Search Input */}
              <div className="relative w-44 border-b border-[var(--swiss-rule)] focus-within:border-[var(--swiss-ink)] transition-colors">
                <Search className="w-3 h-3 text-[var(--swiss-ink-muted)] absolute left-0 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="text"
                  value={nodeFilter}
                  onChange={(e) => setNodeFilter(e.target.value)}
                  placeholder={`筛选节点 (${filteredMembers.length})`}
                  className={`w-full h-7 pl-5 bg-transparent text-xs font-mono text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)] ${
                    nodeFilter ? "pr-5" : "pr-1"
                  }`}
                />
                {nodeFilter && (
                  <button
                    type="button"
                    aria-label="清空节点筛选"
                    onClick={() => setNodeFilter("")}
                    className="w-4 h-4 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] absolute right-0 top-1/2 -translate-y-1/2 cursor-pointer"
                  >
                    <X className="w-3 h-3" />
                  </button>
                )}
              </div>

              {/* Editorial Text Trigger: Sort */}
              <button
                type="button"
                aria-pressed={sortByDelay}
                data-tooltip={sortByDelay ? "按配置原始顺序排列" : "按测速延迟升序排列"}
                onClick={() => setSortByDelay((v) => !v)}
                className={`relative pb-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                  sortByDelay
                    ? "text-[var(--swiss-ink)] font-medium"
                    : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                }`}
              >
                <span>{sortByDelay ? "BY DELAY" : "ORDER"}</span>
                {sortByDelay && (
                  <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                )}
              </button>

              {/* Editorial Text Trigger: Batch Delay Test */}
              <button
                type="button"
                disabled={!testingDelay && visibleRegularNodes.length === 0}
                aria-label={testingDelay ? "停止测速" : "测速当前可见节点"}
                data-tooltip={
                  testingDelay
                    ? delayProgress
                      ? `测速中 ${delayProgress.current}/${delayProgress.total} · 点击停止`
                      : "测速中 · 点击停止"
                    : `测速当前可见节点（${visibleRegularNodes.length} 个，3 路微并发）`
                }
                onClick={() => void toggleDelayTest(visibleRegularNodes)}
                className={`pb-1.5 inline-flex items-center gap-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase underline underline-offset-4 transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed ${
                  testingDelay
                    ? "text-[var(--swiss-danger)] decoration-[var(--swiss-danger)]/60"
                    : "text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] decoration-[var(--swiss-rule-strong)]"
                }`}
              >
                {testingDelay && (
                  <span className="w-1.5 h-1.5 rounded-full bg-[var(--swiss-danger)] signal-pulse" />
                )}
                <span>
                  {testingDelay
                    ? delayProgress
                      ? `STOP ${delayProgress.current}/${delayProgress.total}`
                      : "STOP"
                    : "TEST ALL"}
                </span>
              </button>
            </div>
          }
        />
      </div>

      {/* Split 2-Module Swedish Editorial Catalog */}
      <div className="flex-1 min-h-0 px-4 sm:px-8 pb-6 overflow-hidden">
        <div className="h-full w-full max-w-[1440px] mx-auto">
          {groups.length > 0 && currentGroup ? (
            <div className="page-enter h-full flex gap-9 overflow-hidden">
              {/* Left Column: Table of Contents (Proxy Groups) */}
              <aside className="w-[216px] shrink-0 h-full border-r border-[var(--swiss-rule)] pr-6 flex flex-col overflow-hidden">
                <div className="shrink-0 px-2 pb-2.5 border-b border-[var(--swiss-rule)] flex items-center justify-between">
                  <span className="font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                    INDEX · GROUPS
                  </span>
                  <span className="font-mono text-[10px] tabular-nums text-[var(--swiss-ink-muted)]">
                    {String(groups.length).padStart(2, "0")}
                  </span>
                </div>
                <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-[var(--swiss-rule)]">
                  {groups.map((g, idx) => {
                    const active = g.name === currentGroup.name;
                    const idxLabel = String(idx + 1).padStart(2, "0");
                    return (
                      <button
                        key={g.name}
                        type="button"
                        data-tooltip={
                          active && g.now ? `点击定位当前节点：${g.now}` : undefined
                        }
                        onClick={() => {
                          if (active) {
                            scrollToSelectedNode(g.now);
                          } else {
                            setActiveGroup(g.name);
                          }
                        }}
                        className="group w-full px-2 py-3.5 rounded-[3px] text-left transition-colors cursor-pointer space-y-1 hover:bg-[var(--swiss-surface)]/45"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <div className="min-w-0 flex items-center gap-2">
                            {active ? (
                              <span className="w-1.5 h-1.5 rounded-full bg-[var(--brand-signal)] shrink-0" />
                            ) : (
                              <span className="font-mono text-[10px] tabular-nums text-[var(--swiss-ink-muted)] shrink-0">
                                {idxLabel}
                              </span>
                            )}
                            <span
                              className={`text-[12.5px] truncate transition-colors ${
                                active
                                  ? "font-medium text-[var(--swiss-ink)]"
                                  : "font-normal text-[var(--swiss-ink-secondary)] group-hover:text-[var(--swiss-ink)]"
                              }`}
                            >
                              {g.name}
                            </span>
                          </div>
                          <span className="font-mono text-[9.5px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)] shrink-0">
                            {shortProtocolLabel(g.type)}
                          </span>
                        </div>
                        <div className="pl-3.5 font-mono text-[10.5px] text-[var(--swiss-ink-muted)] truncate">
                          {g.now ?? "—"}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </aside>

              {/* Right Column: Editorial Index Tabs + Hairline Node Catalog */}
              <section className="flex-1 min-w-0 h-full flex flex-col overflow-hidden">
                {/* Frameless Editorial Country Index Tabs */}
                <div className="shrink-0 pb-2.5 border-b border-[var(--swiss-rule)] flex items-end justify-between gap-4">
                  {availableCountries.length > 0 ? (
                    <div className="flex items-center gap-4 min-w-0">
                      <button
                        type="button"
                        onClick={() => {
                          setCountryFilter(null);
                          setOnlyFavorites(false);
                          setMoreOpen(false);
                        }}
                        className={`relative pb-2.5 -mb-[11px] font-mono text-[11px] tracking-[0.14em] uppercase whitespace-nowrap transition-colors cursor-pointer ${
                          countryFilter === null && !onlyFavorites
                            ? "text-[var(--swiss-ink)] font-medium"
                            : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                        }`}
                      >
                        <span>ALL</span>
                        {countryFilter === null && !onlyFavorites && (
                          <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                        )}
                      </button>

                      <button
                        type="button"
                        aria-pressed={onlyFavorites}
                        data-tooltip={
                          onlyFavorites
                            ? "显示全部节点"
                            : `仅看已收藏节点（当前组 ${favoriteCountInGroup} 个）`
                        }
                        onClick={() => {
                          setOnlyFavorites((v) => !v);
                          setMoreOpen(false);
                        }}
                        className={`relative pb-2.5 -mb-[11px] inline-flex items-center gap-1 font-mono text-[11px] tracking-[0.1em] whitespace-nowrap transition-colors cursor-pointer ${
                          onlyFavorites
                            ? "text-[var(--swiss-ink)] font-medium"
                            : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                        }`}
                      >
                        <Star
                          className={`w-2.5 h-2.5 ${onlyFavorites ? "fill-[var(--brand-signal)] text-[var(--brand-signal)]" : favoriteCountInGroup > 0 ? "fill-current" : ""}`}
                        />
                        {favoriteCountInGroup > 0 && (
                          <span className="tabular-nums">{favoriteCountInGroup}</span>
                        )}
                        {onlyFavorites && (
                          <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                        )}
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
                            className={`relative pb-2.5 -mb-[11px] font-mono text-[11px] tracking-[0.14em] uppercase whitespace-nowrap transition-colors cursor-pointer ${
                              active
                                ? "text-[var(--swiss-ink)] font-medium"
                                : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                            }`}
                          >
                            <span>{code}</span>
                            {active && (
                              <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                            )}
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
                            className={`relative pb-2.5 -mb-[11px] inline-flex items-center gap-1 font-mono text-[11px] tracking-[0.14em] uppercase whitespace-nowrap transition-colors cursor-pointer ${
                              selectedOverflowCountry || moreOpen
                                ? "text-[var(--swiss-ink)] font-medium"
                                : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                            }`}
                          >
                            <span>{selectedOverflowCountry ?? "MORE"}</span>
                            <ChevronDown
                              className={`w-3 h-3 transition-transform ${moreOpen ? "rotate-180" : ""}`}
                            />
                            {selectedOverflowCountry && (
                              <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                            )}
                          </button>

                          {moreOpen && (
                            <div className="absolute left-0 top-7 z-50 w-[212px] p-2.5 swiss-popover modal-enter">
                              <div className="grid grid-cols-4 gap-1.5">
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
                                      className={`h-6 text-[10.5px] font-mono tracking-[0.1em] transition-colors cursor-pointer border-b ${
                                        active
                                          ? "border-[var(--brand-signal)] text-[var(--swiss-ink)] font-medium"
                                          : "border-transparent text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)]"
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
                    <span className="font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                      CATALOG · {currentGroup.name}
                    </span>
                  )}

                  <span className="font-mono text-[10px] tracking-[0.14em] tabular-nums text-[var(--swiss-ink-muted)] shrink-0 inline-flex items-center gap-1.5">
                    {testingDelay && delayProgress ? (
                      <>
                        <Loader2 className="w-3 h-3 animate-spin text-[var(--swiss-accent)]" />
                        <span className="text-[var(--swiss-ink-secondary)]">
                          {delayProgress.current} / {delayProgress.total}
                        </span>
                      </>
                    ) : countryFilter || onlyFavorites || nodeFilter.trim() ? (
                      `${visibleRegularNodes.length} / ${totalRegularCount}`
                    ) : (
                      `${totalRegularCount} NODES`
                    )}
                  </span>
                </div>

                {/* Hairline Editorial Node Catalog */}
                {filteredMembers.length > 0 ? (
                  <div className="flex-1 min-h-0 overflow-y-auto pt-3 pr-1">
                    <div className="grid grid-cols-[repeat(auto-fill,minmax(256px,1fr))] gap-x-8 gap-y-1">
                      {filteredMembers.map((name) => {
                        const selected = currentGroup.now === name;
                        const isSubGroup = groupNameSet.has(name);
                        const isBuiltinDirect = name === "DIRECT";
                        const isFavorited = !isSubGroup && !isBuiltinDirect && favoriteSet.has(name);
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
                            className={`group py-3 border-b flex flex-col justify-between gap-1.5 transition-colors ${
                              selected
                                ? "border-[var(--brand-signal)]"
                                : "border-[var(--swiss-rule)] hover:border-[var(--swiss-rule-strong)]"
                            }`}
                          >
                            {/* Top Row: Catalog Entry Title + Subtle Star */}
                            <div className="flex items-center justify-between gap-2 min-w-0">
                              <button
                                type="button"
                                data-tooltip={
                                  nodeOriginalNames[name]
                                    ? `原名：${nodeOriginalNames[name]}`
                                    : undefined
                                }
                                onClick={() => void selectNode(currentGroup.name, name)}
                                className="flex-1 min-w-0 text-left flex items-center gap-2 cursor-pointer"
                              >
                                {isSubGroup ? (
                                  <Layers className="w-3.5 h-3.5 text-[var(--swiss-ink-muted)] shrink-0" />
                                ) : selected ? (
                                  <span className="w-1.5 h-1.5 rounded-full bg-[var(--brand-signal)] shrink-0" />
                                ) : null}

                                {parsed ? (
                                  <span className="inline-flex items-baseline gap-2 min-w-0 font-mono leading-none">
                                    <span
                                      className={`text-[15px] tracking-[0.1em] shrink-0 transition-colors ${
                                        selected
                                          ? "font-semibold text-[var(--swiss-ink)]"
                                          : "font-medium text-[var(--swiss-ink)] group-hover:text-[var(--swiss-ink)]"
                                      }`}
                                    >
                                      {parsed.country}
                                    </span>
                                    <span
                                      className={`text-[13px] font-normal tabular-nums tracking-[0.04em] truncate ${
                                        selected
                                          ? "text-[var(--swiss-ink-secondary)]"
                                          : "text-[var(--swiss-ink-muted)] group-hover:text-[var(--swiss-ink-secondary)]"
                                      }`}
                                    >
                                      {parsed.seq}
                                    </span>
                                  </span>
                                ) : (
                                  <span
                                    className={`font-mono text-[13.5px] tracking-[0.03em] leading-none truncate ${
                                      selected
                                        ? "font-semibold text-[var(--swiss-ink)]"
                                        : "font-medium text-[var(--swiss-ink)]/90 group-hover:text-[var(--swiss-ink)]"
                                    }`}
                                  >
                                    {name}
                                  </span>
                                )}
                              </button>

                              {!isSubGroup && !isBuiltinDirect && (
                                <button
                                  type="button"
                                  aria-label={isFavorited ? "取消收藏节点" : "收藏置顶此节点"}
                                  aria-pressed={isFavorited}
                                  data-tooltip={isFavorited ? "取消收藏" : "收藏置顶"}
                                  onClick={() => void toggleFavoriteNode(name)}
                                  className={`w-5 h-5 shrink-0 inline-flex items-center justify-center transition-opacity cursor-pointer ${
                                    isFavorited
                                      ? "text-[var(--brand-signal)] opacity-100"
                                      : "text-[var(--swiss-ink-muted)] opacity-0 group-hover:opacity-75 focus-visible:opacity-100 hover:text-[var(--swiss-ink)]"
                                  }`}
                                >
                                  <Star
                                    className={`w-3 h-3 ${isFavorited ? "fill-current" : ""}`}
                                  />
                                </button>
                              )}
                            </div>

                            {/* Bottom Row: Frameless Caption (Protocol · Subscription) + Delay */}
                            <div className="flex items-baseline justify-between gap-2 font-mono text-[10.5px]">
                              <div className="min-w-0 flex items-center gap-1.5 text-[var(--swiss-ink-muted)] truncate">
                                <span className="tracking-[0.1em] uppercase shrink-0">
                                  {protoLabel}
                                </span>
                                {parsed && (
                                  <>
                                    <span className="text-[var(--swiss-rule-strong)]">·</span>
                                    <span className="truncate">{parsed.subName}</span>
                                  </>
                                )}
                              </div>

                              {isSubGroup ? (
                                <span
                                  className={`tabular-nums shrink-0 ${delayTone(delay)}`}
                                >
                                  {formatDelay(delay)}
                                </span>
                              ) : (
                                <button
                                  type="button"
                                  data-tooltip="点击单独测速此节点"
                                  onClick={() => void testSingleNode(name)}
                                  className={`tabular-nums inline-flex items-center gap-1 shrink-0 hover:text-[var(--swiss-ink)] transition-colors cursor-pointer ${delayTone(delay)}`}
                                >
                                  {isThisTesting ? (
                                    <Loader2 className="w-3 h-3 animate-spin text-[var(--swiss-accent)]" />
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
                  <div className="flex-1 flex items-center justify-center font-mono text-[11.5px] tracking-[0.06em] text-[var(--swiss-ink-muted)]">
                    未匹配到符合筛选条件的节点
                  </div>
                )}
              </section>
            </div>
          ) : (
            <div className="h-[320px] flex flex-col items-center justify-center text-center p-6 gap-3">
              <p className="font-mono text-[13px] tracking-[0.06em] text-[var(--swiss-ink)]">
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
                  className="mt-2 inline-flex items-center gap-1 font-mono text-[11px] tracking-[0.14em] uppercase text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer"
                >
                  <span>前往 03 PROFILES</span>
                  <ArrowUpRight className="w-3.5 h-3.5" />
                </button>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
