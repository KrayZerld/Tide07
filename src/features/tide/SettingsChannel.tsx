import { useEffect, useRef, useState } from "react";
import { Check, Copy, RefreshCw } from "lucide-react";
import { APP_META } from "../../app.meta";
import {
  PageHeader,
  ReleaseUpdateRow,
  copyToClipboard,
  formatBytes,
  toUpdateState,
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

export function SettingsChannel() {
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);
  const controller = useAppStore((s) => s.controller);
  const autostart = useAppStore((s) => s.autostart);
  const updatingAutostart = useAppStore((s) => s.updatingAutostart);
  const updatingIpv6 = useAppStore((s) => s.updatingIpv6);
  const savingPersonalRules = useAppStore((s) => s.savingPersonalRules);
  const geoStatus = useAppStore((s) => s.geoStatus);
  const updatingGeo = useAppStore((s) => s.updatingGeo);
  const servicePresets = useAppStore((s) => s.servicePresets);
  const selectedServiceIds = useAppStore((s) => s.selectedServiceIds);
  const savingServiceIds = useAppStore((s) => s.savingServiceIds);
  const updateInfo = useAppStore((s) => s.updateInfo);
  const checkingUpdate = useAppStore((s) => s.checkingUpdate);
  const updateCheckError = useAppStore((s) => s.updateCheckError);

  const refreshAutostart = useAppStore((s) => s.refreshAutostart);
  const setAutostart = useAppStore((s) => s.setAutostart);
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

  const autostartEnabled = autostart?.enabled ?? false;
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
      <div className="page-enter w-full max-w-[1440px] mx-auto px-8 py-7">
        <PageHeader eyebrow="05 · CONFIGS" title="系统配置" />

        {/* Upper Editorial Spread: Startup & Release | Offline Routing Resources */}
        <section className="grid grid-cols-1 lg:grid-cols-12 border-b border-[var(--swiss-rule)]">
          {/* Left Column: Startup & App Version */}
          <div className="lg:col-span-6 lg:pr-10 py-7 lg:border-r lg:border-[var(--swiss-rule)] space-y-6">
            <div className="flex items-center justify-between gap-3 font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
              <span>01 · STARTUP &amp; RELEASE</span>
              <span className="tracking-[0.14em]">HKCU · ZERO UAC</span>
            </div>

            <div className="divide-y divide-[var(--swiss-rule)] border-t border-[var(--swiss-rule)]">
              {/* Zero-UAC Silent Autostart */}
              <div className="py-5 flex items-start justify-between gap-6">
                <div className="min-w-0 space-y-1.5">
                  <div className="flex items-center gap-2.5 flex-wrap">
                    <span className="text-[15px] font-medium text-[var(--swiss-ink)]">
                      开机静默启动
                    </span>
                    {autostart?.pathMismatch && (
                      <span className="font-mono text-[10px] text-[var(--swiss-warning)]">
                        / 旧便携路径待更新
                      </span>
                    )}
                  </div>
                  <p className="text-xs text-[var(--swiss-ink-secondary)] leading-relaxed">
                    仅写入当前用户注册表（无需管理员权限）。开机后驻留托盘，并按上次退出前的连接状态决定是否自动恢复代理。
                  </p>
                </div>

                <button
                  type="button"
                  role="switch"
                  aria-checked={autostartEnabled}
                  aria-label="开机静默启动开关"
                  disabled={updatingAutostart || autostart?.supported === false}
                  onClick={() => void setAutostart(!autostartEnabled)}
                  className="shrink-0 pt-1 inline-flex items-center gap-2 font-mono text-[10.5px] tracking-[0.16em] uppercase transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed"
                >
                  <span
                    className={
                      autostartEnabled
                        ? "text-[var(--swiss-ink)] font-medium"
                        : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                    }
                  >
                    {autostartEnabled ? "ON" : "OFF"}
                  </span>
                  <span
                    className={`w-2 h-2 rounded-full transition-colors ${
                      autostartEnabled
                        ? "bg-[var(--brand-signal)]"
                        : "border border-[var(--swiss-ink-muted)] bg-transparent"
                    }`}
                  />
                </button>
              </div>

              {/* IPv6 Preference */}
              <div className="py-5 flex items-start justify-between gap-6">
                <div className="min-w-0 space-y-1.5">
                  <div className="flex items-center gap-2.5 flex-wrap">
                    <span className="text-[15px] font-medium text-[var(--swiss-ink)]">
                      IPv6 解析与转发
                    </span>
                  </div>
                  <p className="text-xs text-[var(--swiss-ink-secondary)] leading-relaxed">
                    默认关闭以避免半通 IPv6 环境拖慢首包连接；开启后将同步启用 IPv6 解析与双栈转发。
                  </p>
                </div>

                <button
                  type="button"
                  role="switch"
                  aria-checked={ipv6Enabled}
                  aria-label="IPv6 解析与转发开关"
                  disabled={updatingIpv6}
                  onClick={() => void setIpv6Enabled(!ipv6Enabled)}
                  className="shrink-0 pt-1 inline-flex items-center gap-2 font-mono text-[10.5px] tracking-[0.16em] uppercase transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed"
                >
                  <span
                    className={
                      ipv6Enabled
                        ? "text-[var(--swiss-ink)] font-medium"
                        : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                    }
                  >
                    {ipv6Enabled ? "ON" : "OFF"}
                  </span>
                  <span
                    className={`w-2 h-2 rounded-full transition-colors ${
                      ipv6Enabled
                        ? "bg-[var(--brand-signal)]"
                        : "border border-[var(--swiss-ink-muted)] bg-transparent"
                    }`}
                  />
                </button>
              </div>

              {/* Manual GitHub Releases Update Check */}
              <ReleaseUpdateRow
                currentVersion={runtimeSummary?.version ?? APP_META.version}
                repoLabel="KrayZerld/Tide07"
                state={toUpdateState({
                  checking: checkingUpdate,
                  info: updateInfo,
                  error: updateCheckError,
                })}
                onCheck={() => void checkAppUpdate()}
                onOpenRelease={(url) => void openReleaseUrl(url)}
              />
            </div>
          </div>

          {/* Right Column: Offline Routing Resources */}
          <div className="lg:col-span-6 lg:pl-10 py-7 space-y-6">
            <div className="flex items-center justify-between gap-3">
              <span className="font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                02 · ROUTING RESOURCES
              </span>
              <button
                type="button"
                disabled={updatingGeo}
                onClick={() => void updateGeoAssets()}
                className="inline-flex items-center gap-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
              >
                <RefreshCw className={`w-3 h-3 ${updatingGeo ? "animate-spin" : ""}`} />
                <span>{updatingGeo ? "UPDATING" : "UPDATE ALL"}</span>
              </button>
            </div>

            <div className="divide-y divide-[var(--swiss-rule)] border-t border-[var(--swiss-rule)]">
              <div className="py-5 flex items-baseline justify-between gap-4">
                <div className="space-y-1">
                  <div className="font-mono text-[14px] font-medium text-[var(--swiss-ink)]">
                    Country.mmdb
                  </div>
                  <div className="font-mono text-[11px] text-[var(--swiss-ink-muted)]">
                    GeoIP 国家/地区路由库
                  </div>
                </div>
                <div className="text-right font-mono tabular-nums space-y-1">
                  <div className="text-[12.5px] text-[var(--swiss-ink)]">
                    {geoStatus?.mmdb.exists
                      ? formatBytes(geoStatus.mmdb.sizeBytes)
                      : "未就绪"}
                  </div>
                  <div className="text-[10.5px] text-[var(--swiss-ink-muted)]">
                    {geoStatus?.mmdb.exists
                      ? `更新于 ${formatUpdatedAt(geoStatus.mmdb.updatedAtMs)}`
                      : "请点击上方更新"}
                  </div>
                </div>
              </div>

              <div className="py-5 flex items-baseline justify-between gap-4">
                <div className="space-y-1">
                  <div className="font-mono text-[14px] font-medium text-[var(--swiss-ink)] flex items-baseline gap-2.5 flex-wrap">
                    <span>GeoSite.dat</span>
                    {geoStatus?.pendingRestart && (
                      <span className="text-[10.5px] text-[var(--swiss-warning)]">
                        / 已下载 · 重启生效
                      </span>
                    )}
                  </div>
                  <div className="font-mono text-[11px] text-[var(--swiss-ink-muted)]">
                    离线域名分流规则库（CN / Private）
                  </div>
                </div>
                <div className="text-right font-mono tabular-nums space-y-1">
                  <div className="text-[12.5px] text-[var(--swiss-ink)]">
                    {geoStatus?.geosite.exists
                      ? formatBytes(geoStatus.geosite.sizeBytes)
                      : "未就绪"}
                  </div>
                  <div className="text-[10.5px] text-[var(--swiss-ink-muted)]">
                    {geoStatus?.geosite.exists
                      ? `更新于 ${formatUpdatedAt(geoStatus.geosite.updatedAtMs)}`
                      : "请点击上方更新"}
                  </div>
                </div>
              </div>
            </div>
          </div>
        </section>

        {/* Personal Routing Overrides: Minimal Two-Column Hairline Lists */}
        <section className="py-7 border-b border-[var(--swiss-rule)] space-y-5">
          <div className="flex items-center justify-between gap-4">
            <div className="space-y-1">
              <div className="font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
                03 · PERSONAL ROUTING OVERRIDES
              </div>
              <p className="text-xs text-[var(--swiss-ink-secondary)]">
                每行一条：域名后缀（<span className="font-mono">example.com</span>）、精确域名（
                <span className="font-mono">=api.example.com</span>）或 IP/CIDR（
                <span className="font-mono">10.0.0.0/8</span>），优先级仅次于局域网与私网直连。
              </p>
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
                className="text-[var(--swiss-ink)] hover:text-[var(--brand-signal)] underline underline-offset-4 decoration-[var(--brand-signal)] transition-colors cursor-pointer disabled:opacity-35 disabled:no-underline disabled:cursor-not-allowed"
              >
                {savingPersonalRules ? "SAVING" : "SAVE RULES"}
              </button>
            </div>
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-2 border-t border-[var(--swiss-rule)]">
            <div className="pt-4 lg:pr-8 lg:border-r lg:border-[var(--swiss-rule)] space-y-2">
              <div className="flex items-center justify-between font-mono text-[10px] tracking-[0.18em] uppercase text-[var(--swiss-ink-muted)]">
                <span>ALWAYS DIRECT · 始终直连</span>
                <span className="tabular-nums">
                  {(controller?.directRules ?? []).length} SAVED
                </span>
              </div>
              <textarea
                aria-label="始终直连白名单"
                rows={4}
                disabled={savingPersonalRules}
                value={directDraft}
                onChange={(e) => {
                  setDirectDraft(e.target.value);
                  setRulesDirty(true);
                }}
                placeholder={"# 例如：\ncompany.internal\n=sso.example.com\n192.168.50.0/24"}
                className="w-full py-2 bg-transparent border-b border-[var(--swiss-rule)] focus:border-[var(--swiss-ink)] font-mono text-xs leading-relaxed text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)]/60 resize-y outline-none transition-colors disabled:opacity-50"
              />
            </div>

            <div className="pt-4 lg:pl-8 space-y-2">
              <div className="flex items-center justify-between font-mono text-[10px] tracking-[0.18em] uppercase text-[var(--swiss-ink-muted)]">
                <span>ALWAYS PROXY · 始终代理</span>
                <span className="tabular-nums">
                  {(controller?.proxyRules ?? []).length} SAVED
                </span>
              </div>
              <textarea
                aria-label="始终代理白名单"
                rows={4}
                disabled={savingPersonalRules}
                value={proxyDraft}
                onChange={(e) => {
                  setProxyDraft(e.target.value);
                  setRulesDirty(true);
                }}
                placeholder={"# 例如：\nexample.org\n=api.target.dev\n203.0.113.0/24"}
                className="w-full py-2 bg-transparent border-b border-[var(--swiss-rule)] focus:border-[var(--swiss-ink)] font-mono text-xs leading-relaxed text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)]/60 resize-y outline-none transition-colors disabled:opacity-50"
              />
            </div>
          </div>
        </section>

        {/* Middle Section: Editorial Service Connectivity Presets Grid */}
        <section className="py-7 border-b border-[var(--swiss-rule)] space-y-5">
          <div className="flex items-center justify-between gap-4 font-mono text-[10px] tracking-[0.22em] uppercase text-[var(--swiss-ink-muted)]">
            <span>04 · SERVICE CHECK PRESETS</span>
            <span className="tabular-nums tracking-[0.12em]">
              {selectedServiceIds.length} / 8 SELECTED
            </span>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-5 gap-x-8 gap-y-1">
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
                  className={`py-2.5 border-b font-mono text-[12px] flex items-center justify-between gap-2 transition-colors cursor-pointer disabled:opacity-45 ${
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

        {/* Bottom Section: Portable Storage Index */}
        <section className="py-7 space-y-4">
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
                  className="group w-full py-3.5 flex items-baseline justify-between gap-6 text-left hover:bg-[var(--swiss-surface)]/45 transition-colors cursor-pointer"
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
      </div>
    </div>
  );
}
