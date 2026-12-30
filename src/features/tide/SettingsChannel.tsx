import { useEffect, useRef, useState } from "react";
import { ArrowUpRight, Check, Copy, RefreshCw } from "lucide-react";
import {
  PageHeader,
  copyToClipboard,
  formatBytes,
  useToastStore,
} from "../../shell";
import { useAppStore } from "../../store/useAppStore";

interface PathRow {
  id: string;
  label: string;
  value: string;
}

function formatUpdatedAt(ms: number | null | undefined): string {
  if (!ms) return "未知";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function InlineSwitch({
  checked,
  disabled,
  ariaLabel,
  onToggle,
}: {
  checked: boolean;
  disabled?: boolean;
  ariaLabel: string;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={onToggle}
      className="shrink-0 inline-flex items-center gap-2 font-mono text-[10.5px] tracking-[0.16em] uppercase transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed"
    >
      <span
        className={
          checked
            ? "text-[var(--swiss-ink)] font-medium"
            : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
        }
      >
        {checked ? "ON" : "OFF"}
      </span>
      <span
        className={`w-2 h-2 rounded-full transition-colors ${
          checked
            ? "bg-[var(--brand-signal)]"
            : "border border-[var(--swiss-ink-muted)] bg-transparent"
        }`}
      />
    </button>
  );
}

export function SettingsChannel() {
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);
  const controller = useAppStore((s) => s.controller);
  const autostart = useAppStore((s) => s.autostart);
  const updatingAutostart = useAppStore((s) => s.updatingAutostart);
  const updatingSilentStart = useAppStore((s) => s.updatingSilentStart);
  const updatingIpv6 = useAppStore((s) => s.updatingIpv6);
  const savingPersonalRules = useAppStore((s) => s.savingPersonalRules);
  const geoStatus = useAppStore((s) => s.geoStatus);
  const updatingGeo = useAppStore((s) => s.updatingGeo);
  const servicePresets = useAppStore((s) => s.servicePresets);
  const selectedServiceIds = useAppStore((s) => s.selectedServiceIds);
  const savingServiceIds = useAppStore((s) => s.savingServiceIds);
  const updateInfo = useAppStore((s) => s.updateInfo);
  const checkingUpdate = useAppStore((s) => s.checkingUpdate);

  const refreshAutostart = useAppStore((s) => s.refreshAutostart);
  const setAutostart = useAppStore((s) => s.setAutostart);
  const setSilentStart = useAppStore((s) => s.setSilentStart);
  const setIpv6Enabled = useAppStore((s) => s.setIpv6Enabled);
  const setPersonalRules = useAppStore((s) => s.setPersonalRules);
  const refreshGeoStatus = useAppStore((s) => s.refreshGeoStatus);
  const updateGeoAssets = useAppStore((s) => s.updateGeoAssets);
  const refreshServicePresets = useAppStore((s) => s.refreshServicePresets);
  const setServiceCheckIds = useAppStore((s) => s.setServiceCheckIds);
  const checkAppUpdate = useAppStore((s) => s.checkAppUpdate);
  const openReleaseUrl = useAppStore((s) => s.openReleaseUrl);
  const pushToast = useToastStore((s) => s.pushToast);

  const [copiedId, setCopiedId] = useState<string | null>(null);
  const savedDirectText = (controller?.directRules ?? []).join("\n");
  const savedProxyText = (controller?.proxyRules ?? []).join("\n");
  const [directDraft, setDirectDraft] = useState(savedDirectText);
  const [proxyDraft, setProxyDraft] = useState(savedProxyText);
  const [rulesDirty, setRulesDirty] = useState(false);
  const timerRef = useRef<number | null>(null);
  const aliveRef = useRef(true);

  useEffect(() => {
    if (!rulesDirty) {
      setDirectDraft(savedDirectText);
      setProxyDraft(savedProxyText);
    }
  }, [savedDirectText, savedProxyText, rulesDirty]);

  useEffect(() => {
    aliveRef.current = true;
    void refreshAutostart();
    void refreshGeoStatus();
    void refreshServicePresets();
    return () => {
      aliveRef.current = false;
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
    };
  }, [refreshAutostart, refreshGeoStatus, refreshServicePresets]);

  const handleToggleServicePreset = (id: string) => {
    const exists = selectedServiceIds.includes(id);
    if (exists) {
      if (selectedServiceIds.length <= 1) {
        pushToast("info", "至少保留 1 项服务连通性检测目标");
        return;
      }
      void setServiceCheckIds(selectedServiceIds.filter((x) => x !== id));
    } else {
      if (selectedServiceIds.length >= 8) {
        pushToast("info", "最多同时勾选 8 项服务检测预设");
        return;
      }
      void setServiceCheckIds([...selectedServiceIds, id]);
    }
  };

  const rows: PathRow[] = [
    {
      id: "dataDir",
      label: "DATA DIRECTORY",
      value: runtimeSummary?.dataDir ?? "data/",
    },
    {
      id: "configPath",
      label: "HOST CONFIG",
      value: runtimeSummary?.configPath ?? "data/config.json",
    },
    {
      id: "concordHome",
      label: "CONCORD HOME",
      value: runtimeSummary?.concordHome ?? "data/concord-home",
    },
    {
      id: "logFile",
      label: "LOG FILE",
      value: runtimeSummary?.logFile ?? "data/logs/tide07.log",
    },
  ];

  const handleCopy = async (row: PathRow) => {
    const ok = await copyToClipboard(row.value);
    if (!aliveRef.current) return;
    if (!ok) {
      pushToast("error", "复制失败，请手动选中复制");
      return;
    }
    setCopiedId(row.id);
    pushToast("success", `已复制 ${row.label}`);
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
    }
    timerRef.current = window.setTimeout(() => {
      setCopiedId(null);
      timerRef.current = null;
    }, 1800);
  };

  const platform = runtimeSummary?.platform;
  const isWindows = platform === "windows";
  const isDesktop =
    platform != null && platform !== "android" && platform !== "ios";
  const autostartEnabled = autostart?.enabled ?? false;
  const silentStartEnabled = controller?.silentStart ?? false;
  const ipv6Enabled = controller?.ipv6Enabled ?? false;

  const handleSavePersonalRules = async () => {
    const directList = directDraft.split(/\r?\n/);
    const proxyList = proxyDraft.split(/\r?\n/);
    const ok = await setPersonalRules(directList, proxyList);
    if (ok && aliveRef.current) {
      setRulesDirty(false);
    }
  };

  const handleResetPersonalRules = () => {
    setDirectDraft(savedDirectText);
    setProxyDraft(savedProxyText);
    setRulesDirty(false);
  };

  return (
    <div className="h-full overflow-y-auto bg-[var(--swiss-bg)]">
      <div className="page-enter w-full max-w-[1440px] mx-auto px-4 sm:px-8 py-7">
        <PageHeader eyebrow="05 · CONFIGS" title="系统配置" />

        {/* Upper Editorial Spread: Startup & Release | Offline Routing Resources */}
        <section className="grid grid-cols-1 lg:grid-cols-12 border-b border-[var(--swiss-rule)]">
          {/* Left Column: Startup & App Version */}
          <div className="lg:col-span-6 lg:pr-10 py-5 lg:border-r lg:border-[var(--swiss-rule)] space-y-3.5">
            <div className="flex items-center justify-between gap-3 font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
              <span>01 · STARTUP &amp; RELEASE</span>
              {isWindows && <span className="tracking-[0.14em]">HKCU · ZERO UAC</span>}
            </div>

            <div className="divide-y divide-[var(--swiss-rule)] border-t border-[var(--swiss-rule)]">
              {isDesktop && (
                <>
                  {/* Zero-UAC Autostart */}
                  <div className="min-h-[52px] py-2 flex items-center justify-between gap-6">
                    <div className="min-w-0 flex items-center gap-2.5 flex-wrap">
                      <span className="text-[14.5px] font-medium text-[var(--swiss-ink)]">
                        开机自启动
                      </span>
                      {autostart?.pathMismatch && (
                        <span className="font-mono text-[10px] text-[var(--swiss-warning)]">
                          / 旧便携路径待更新
                        </span>
                      )}
                    </div>

                    <InlineSwitch
                      checked={autostartEnabled}
                      disabled={updatingAutostart || autostart?.supported === false}
                      ariaLabel="开机自启动开关"
                      onToggle={() => void setAutostart(!autostartEnabled)}
                    />
                  </div>

                  {/* Silent Start (Headless Tray + Auto-Connect Proxy) */}
                  <div className="min-h-[52px] py-2 flex items-center justify-between gap-6">
                    <div className="min-w-0 flex items-center gap-2.5 flex-wrap">
                      <span className="text-[14.5px] font-medium text-[var(--swiss-ink)]">
                        静默启动
                      </span>
                      <span className="font-mono text-[10px] text-[var(--swiss-ink-muted)]">
                        / 启动时驻留托盘并静默开启代理
                      </span>
                    </div>

                    <InlineSwitch
                      checked={silentStartEnabled}
                      disabled={updatingSilentStart || controller === null}
                      ariaLabel="静默启动开关"
                      onToggle={() => void setSilentStart(!silentStartEnabled)}
                    />
                  </div>
                </>
              )}

              {/* IPv6 Preference */}
              <div className="min-h-[52px] py-2 flex items-center justify-between gap-6">
                <div className="min-w-0 flex items-center gap-2.5 flex-wrap">
                  <span className="text-[14.5px] font-medium text-[var(--swiss-ink)]">
                    IPv6 解析与转发
                  </span>
                </div>

                <InlineSwitch
                  checked={ipv6Enabled}
                  disabled={updatingIpv6 || controller === null}
                  ariaLabel="IPv6 解析与转发开关"
                  onToggle={() => void setIpv6Enabled(!ipv6Enabled)}
                />
              </div>

              {/* Manual GitHub Releases Update Check (Popup-only result; button swaps to DOWNLOAD) */}
              <div className="min-h-[52px] py-2 flex items-center justify-between gap-6">
                <span className="text-[14.5px] font-medium text-[var(--swiss-ink)]">
                  检查更新
                </span>
                {updateInfo?.hasUpdate ? (
                  <button
                    type="button"
                    onClick={() => void openReleaseUrl(updateInfo.releaseUrl)}
                    className="shrink-0 inline-flex items-center gap-1 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-accent)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--brand-signal)] transition-colors cursor-pointer"
                  >
                    <span>DOWNLOAD</span>
                    <ArrowUpRight className="w-3 h-3" />
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={checkingUpdate}
                    aria-busy={checkingUpdate || undefined}
                    onClick={() => void checkAppUpdate()}
                    className="shrink-0 inline-flex items-center gap-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                  >
                    <RefreshCw className={`w-3 h-3 ${checkingUpdate ? "animate-spin" : ""}`} />
                    <span>{checkingUpdate ? "CHECKING" : "CHECK"}</span>
                  </button>
                )}
              </div>
            </div>
          </div>

          {/* Right Column: Offline Routing Resources */}
          <div className="lg:col-span-6 lg:pl-10 py-5 space-y-3.5">
            <div className="flex items-center justify-between gap-3">
              <div className="min-w-0 flex items-baseline gap-2.5 flex-wrap font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                <span>02 · ROUTING RESOURCES</span>
                {geoStatus?.pendingRestart && (
                  <span className="tracking-normal normal-case text-[var(--swiss-warning)]">
                    / 已下载 · 重启生效
                  </span>
                )}
              </div>
              <button
                type="button"
                disabled={updatingGeo}
                onClick={() => void updateGeoAssets()}
                className="shrink-0 inline-flex items-center gap-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
              >
                <RefreshCw className={`w-3 h-3 ${updatingGeo ? "animate-spin" : ""}`} />
                <span>{updatingGeo ? "UPDATING" : "UPDATE ALL"}</span>
              </button>
            </div>

            <div className="divide-y divide-[var(--swiss-rule)] border-t border-[var(--swiss-rule)]">
              <div className="min-h-[52px] py-2 flex items-center justify-between gap-4">
                <div className="font-mono text-[13.5px] font-medium text-[var(--swiss-ink)]">
                  Country.mmdb
                </div>
                <div className="flex items-baseline gap-2.5 font-mono tabular-nums text-[12px]">
                  <span className="text-[var(--swiss-ink)]">
                    {geoStatus?.mmdb.exists
                      ? formatBytes(geoStatus.mmdb.sizeBytes)
                      : "未就绪"}
                  </span>
                  {geoStatus?.mmdb.exists && (
                    <>
                      <span className="text-[var(--swiss-rule-strong)]">·</span>
                      <span className="text-[11px] text-[var(--swiss-ink-muted)]">
                        {formatUpdatedAt(geoStatus.mmdb.updatedAtMs)}
                      </span>
                    </>
                  )}
                </div>
              </div>

              <div className="min-h-[52px] py-2 flex items-center justify-between gap-4">
                <div className="font-mono text-[13.5px] font-medium text-[var(--swiss-ink)]">
                  GeoSite.dat
                </div>
                <div className="flex items-baseline gap-2.5 font-mono tabular-nums text-[12px]">
                  <span className="text-[var(--swiss-ink)]">
                    {geoStatus?.geosite.exists
                      ? formatBytes(geoStatus.geosite.sizeBytes)
                      : "未就绪"}
                  </span>
                  {geoStatus?.geosite.exists && (
                    <>
                      <span className="text-[var(--swiss-rule-strong)]">·</span>
                      <span className="text-[11px] text-[var(--swiss-ink-muted)]">
                        {formatUpdatedAt(geoStatus.geosite.updatedAtMs)}
                      </span>
                    </>
                  )}
                </div>
              </div>

              <div className="min-h-[52px] py-2 flex items-center justify-between gap-4">
                <div className="font-mono text-[13.5px] font-medium text-[var(--swiss-ink)] flex items-baseline gap-2.5 flex-wrap">
                  <span>ruleset.yaml</span>
                  {geoStatus?.ruleset.exists && geoStatus.rulesetRevision != null && (
                    <span className="text-[10.5px] text-[var(--swiss-ink-muted)]">
                      / r{geoStatus.rulesetRevision}
                      {geoStatus.rulesetRuleCount != null
                        ? ` · ${geoStatus.rulesetRuleCount} 条`
                        : ""}
                    </span>
                  )}
                  {geoStatus?.ruleset.exists && geoStatus.rulesetRevision == null && (
                    <span className="text-[10.5px] text-[var(--swiss-warning)]">
                      / 规则异常 · 已回退内置
                    </span>
                  )}
                </div>
                <div className="flex items-baseline gap-2.5 font-mono tabular-nums text-[12px]">
                  <span className="text-[var(--swiss-ink)]">
                    {geoStatus === null
                      ? "读取中"
                      : geoStatus.ruleset.exists
                        ? formatBytes(geoStatus.ruleset.sizeBytes)
                        : "内置默认"}
                  </span>
                  {geoStatus?.ruleset.exists && (
                    <>
                      <span className="text-[var(--swiss-rule-strong)]">·</span>
                      <span className="text-[11px] text-[var(--swiss-ink-muted)]">
                        {formatUpdatedAt(geoStatus.ruleset.updatedAtMs)}
                      </span>
                    </>
                  )}
                </div>
              </div>
            </div>
          </div>
        </section>

        {/* Personal Routing Overrides: Minimal Two-Column Hairline Lists */}
        <section className="py-5 border-b border-[var(--swiss-rule)] space-y-3.5">
          <div className="flex items-center justify-between gap-4">
            <div className="font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
              03 · PERSONAL ROUTING OVERRIDES
            </div>
            <div className="shrink-0 flex items-center gap-4 font-mono text-[10.5px] tracking-[0.14em] uppercase">
              {rulesDirty && (
                <button
                  type="button"
                  disabled={savingPersonalRules}
                  onClick={handleResetPersonalRules}
                  className="text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer disabled:opacity-40"
                >
                  RESET
                </button>
              )}
              <button
                type="button"
                disabled={!rulesDirty || savingPersonalRules}
                onClick={() => void handleSavePersonalRules()}
                className="text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)] underline underline-offset-4 decoration-[var(--brand-signal)] transition-colors cursor-pointer disabled:opacity-35 disabled:no-underline disabled:cursor-not-allowed"
              >
                {savingPersonalRules ? "SAVING" : "SAVE RULES"}
              </button>
            </div>
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-2 border-t border-[var(--swiss-rule)]">
            <div className="pt-3.5 lg:pr-8 lg:border-r lg:border-[var(--swiss-rule)] space-y-1.5">
              <div className="flex items-center justify-between font-mono text-[10px] tracking-[0.18em] uppercase text-[var(--swiss-ink-muted)]">
                <span>ALWAYS DIRECT · 始终直连</span>
                <span className="tabular-nums">
                  {(controller?.directRules ?? []).length} SAVED
                </span>
              </div>
              <textarea
                aria-label="始终直连白名单"
                rows={3}
                disabled={savingPersonalRules}
                value={directDraft}
                onChange={(e) => {
                  setDirectDraft(e.target.value);
                  setRulesDirty(true);
                }}
                placeholder={"company.internal\n=sso.example.com\n192.168.50.0/24"}
                className="w-full py-1.5 bg-transparent border-b border-[var(--swiss-rule)] focus:border-[var(--swiss-ink)] font-mono text-xs leading-relaxed text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)]/60 resize-y outline-none transition-colors disabled:opacity-50"
              />
            </div>

            <div className="pt-3.5 lg:pl-8 space-y-1.5">
              <div className="flex items-center justify-between font-mono text-[10px] tracking-[0.18em] uppercase text-[var(--swiss-ink-muted)]">
                <span>ALWAYS PROXY · 始终代理</span>
                <span className="tabular-nums">
                  {(controller?.proxyRules ?? []).length} SAVED
                </span>
              </div>
              <textarea
                aria-label="始终代理白名单"
                rows={3}
                disabled={savingPersonalRules}
                value={proxyDraft}
                onChange={(e) => {
                  setProxyDraft(e.target.value);
                  setRulesDirty(true);
                }}
                placeholder={"example.org\n=api.target.dev\n203.0.113.0/24"}
                className="w-full py-1.5 bg-transparent border-b border-[var(--swiss-rule)] focus:border-[var(--swiss-ink)] font-mono text-xs leading-relaxed text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)]/60 resize-y outline-none transition-colors disabled:opacity-50"
              />
            </div>
          </div>
        </section>

        {/* Middle Section: Editorial Service Connectivity Presets Grid */}
        <section className="py-5 border-b border-[var(--swiss-rule)] space-y-3.5">
          <div className="flex items-center justify-between gap-4 font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
            <span>04 · SERVICE CHECK PRESETS</span>
            <span className="tabular-nums tracking-[0.12em]">
              {selectedServiceIds.length} / 8 SELECTED
            </span>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-5 gap-x-8 gap-y-0.5">
            {servicePresets.map((preset) => {
              const checked = selectedServiceIds.includes(preset.id);
              return (
                <button
                  key={preset.id}
                  type="button"
                  role="checkbox"
                  aria-checked={checked}
                  disabled={savingServiceIds}
                  onClick={() => handleToggleServicePreset(preset.id)}
                  className={`py-2 border-b font-mono text-[12px] flex items-center justify-between gap-2 transition-colors cursor-pointer disabled:opacity-45 ${
                    checked
                      ? "border-[var(--brand-signal)] text-[var(--swiss-ink)] font-medium"
                      : "border-[var(--swiss-rule)] text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)] hover:border-[var(--swiss-rule-strong)]"
                  }`}
                >
                  <span className="truncate">{preset.name}</span>
                  <span
                    className={`w-1.5 h-1.5 rounded-full shrink-0 transition-colors ${
                      checked
                        ? "bg-[var(--brand-signal)]"
                        : "border border-[var(--swiss-ink-muted)]/60 bg-transparent"
                    }`}
                  />
                </button>
              );
            })}
          </div>
        </section>

        {/* Bottom Section: Portable Storage Index (Desktop Only) */}
        {isDesktop && (
          <section className="py-5 space-y-3">
            <div className="flex items-center justify-between gap-4 font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
              <span>05 · PORTABLE STORAGE</span>
              <span className="tracking-[0.12em]">CLICK ROW TO COPY</span>
            </div>

            <div className="divide-y divide-[var(--swiss-rule)] border-t border-b border-[var(--swiss-rule)]">
              {rows.map((row) => {
                const copied = copiedId === row.id;
                return (
                  <button
                    key={row.id}
                    type="button"
                    onClick={() => void handleCopy(row)}
                    data-tooltip={copied ? "已复制到剪贴板" : "点击复制完整路径"}
                    className="group w-[calc(100%+1rem)] -mx-2 px-2 py-2.5 rounded-[3px] flex items-baseline justify-between gap-6 text-left hover:bg-[var(--swiss-surface)]/45 transition-colors cursor-pointer"
                  >
                    <span className="font-mono text-[10px] tracking-[0.16em] uppercase text-[var(--swiss-ink-muted)] w-36 shrink-0">
                      {row.label}
                    </span>
                    <span className="flex-1 min-w-0 font-mono text-[12px] font-normal text-[var(--swiss-ink)] break-all">
                      {row.value}
                    </span>
                    <span className="shrink-0 text-[var(--swiss-ink-muted)] group-hover:text-[var(--swiss-ink)] transition-colors">
                      {copied ? (
                        <Check className="w-3.5 h-3.5 text-[var(--swiss-success)]" />
                      ) : (
                        <Copy className="w-3.5 h-3.5" />
                      )}
                    </span>
                  </button>
                );
              })}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
