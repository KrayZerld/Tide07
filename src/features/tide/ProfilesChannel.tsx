import { useState } from "react";
import {
  AlertTriangle,
  Check,
  Clock,
  Layers,
  Loader2,
  Pencil,
  Plus,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { ModalShell, PageHeader, formatBytes } from "../../shell";
import { useAppStore } from "../../store/useAppStore";
import type { ProfileSummary, SubscriptionUserInfo } from "../../types";

function formatUpdatedAt(ms: number | null | undefined): string {
  if (!ms) return "尚未同步";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function formatExpireInfo(expireSec: number | null | undefined): {
  label: string;
  exactDate?: string;
  expired: boolean;
  soon: boolean;
} {
  if (!expireSec || expireSec <= 0) {
    return { label: "无限期", expired: false, soon: false };
  }
  const expireMs = expireSec * 1000;
  const d = new Date(expireMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  const exactDate = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  const diffDays = Math.ceil((expireMs - Date.now()) / 86_400_000);
  if (diffDays <= 0) {
    return { label: "已到期", exactDate, expired: true, soon: false };
  }
  return {
    label: `剩余 ${diffDays} 天`,
    exactDate,
    expired: false,
    soon: diffDays <= 7,
  };
}

function UserInfoStrip({ info }: { info: SubscriptionUserInfo }) {
  const used = info.upload + info.download;
  const hasTotal = info.total > 0;
  const pct = hasTotal ? Math.min(100, Math.round((used / info.total) * 100)) : 0;
  const expire = formatExpireInfo(info.expire);

  // Progress bar reflects traffic usage only; expiration warning is shown on the date label.
  const barColor =
    pct >= 98
      ? "var(--swiss-danger)"
      : pct >= 85
        ? "var(--swiss-warning)"
        : "var(--brand-signal)";

  return (
    <div className="pt-2.5 border-t border-[var(--swiss-rule)] space-y-1.5">
      {hasTotal && (
        <div className="h-[2px] w-full bg-white/[0.08] rounded-full overflow-hidden">
          <div
            className="h-full transition-all duration-300"
            style={{ width: `${Math.max(2, pct)}%`, backgroundColor: barColor }}
          />
        </div>
      )}
      <div className="flex items-center justify-between gap-2 font-mono text-[11px] tabular-nums">
        <span className="text-[var(--swiss-ink-secondary)]">
          {hasTotal
            ? `${formatBytes(used)} / ${formatBytes(info.total)} (${pct}%)`
            : `已用 ${formatBytes(used)}`}
        </span>
        <span
          data-tooltip={expire.exactDate ? `到期日：${expire.exactDate}` : undefined}
          className={
            expire.expired
              ? "text-[var(--swiss-danger)]"
              : expire.soon
                ? "text-[var(--swiss-warning)]"
                : "text-[var(--swiss-ink-muted)]"
          }
        >
          {expire.label}
        </span>
      </div>
    </div>
  );
}

export function ProfilesChannel() {
  const controller = useAppStore((s) => s.controller);
  const importing = useAppStore((s) => s.importing);
  const refreshingProfileId = useAppStore((s) => s.refreshingProfileId);
  const switchingProfileId = useAppStore((s) => s.switchingProfileId);

  const importSubscription = useAppStore((s) => s.importSubscription);
  const refreshProfile = useAppStore((s) => s.refreshProfile);
  const switchProfile = useAppStore((s) => s.switchProfile);
  const renameProfile = useAppStore((s) => s.renameProfile);
  const deleteProfile = useAppStore((s) => s.deleteProfile);
  const setPoolMode = useAppStore((s) => s.setPoolMode);
  const setProfilePoolEnabled = useAppStore((s) => s.setProfilePoolEnabled);
  const setAutoRefresh = useAppStore((s) => s.setAutoRefresh);

  const [addModalOpen, setAddModalOpen] = useState(false);
  const [urlDraft, setUrlDraft] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState("");

  const profiles: ProfileSummary[] = controller?.profiles ?? [];
  const poolMode = controller?.poolMode ?? true;
  const autoRefreshEnabled = (controller?.autoRefresh?.intervalHours ?? 0) > 0;
  const poolSwitching = switchingProfileId === "__pool__";

  const handleToggleAutoRefresh = () => {
    void setAutoRefresh(
      autoRefreshEnabled
        ? { intervalHours: 0, scope: "all" }
        : { intervalHours: 12, scope: "all" }
    );
  };

  const handleImport = async () => {
    const ok = await importSubscription(urlDraft);
    if (ok) {
      setUrlDraft("");
      setAddModalOpen(false);
    }
  };

  const commitRename = async (id: string) => {
    const trimmed = editingName.trim();
    if (!trimmed) {
      setEditingId(null);
      return;
    }
    const ok = await renameProfile(id, trimmed);
    if (ok) {
      setEditingId(null);
    }
  };

  return (
    <div className="h-full overflow-y-auto bg-[var(--swiss-bg)]">
      <div className="page-enter w-full max-w-[1040px] mx-auto px-6 py-6 space-y-5">
        <PageHeader
          eyebrow="03 · PROFILES"
          title="订阅配置"
          right={
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={poolSwitching}
                aria-pressed={poolMode}
                data-tooltip={
                  poolMode
                    ? "聚合模式（POOL）已开启：汇聚全部已启用订阅节点并统一规则，DNS 跟随选中节点原订阅（点击关闭）"
                    : "聚合模式已关闭：当前使用单订阅原生配置（点击开启多订阅聚合模式）"
                }
                onClick={() => void setPoolMode(!poolMode)}
                className="h-7 px-2.5 inline-flex items-center gap-1.5 text-[11px] font-mono border border-[var(--swiss-rule)] swiss-toggle-btn disabled:opacity-45 cursor-pointer"
              >
                <Layers className="w-3.5 h-3.5" />
                <span>聚合</span>
              </button>

              <button
                type="button"
                aria-pressed={autoRefreshEnabled}
                data-tooltip={
                  autoRefreshEnabled
                    ? "静默刷新已开启：每 12 小时自动刷新全部订阅（点击关闭）"
                    : "静默刷新已关闭（点击开启每 12 小时自动刷新全部订阅）"
                }
                onClick={handleToggleAutoRefresh}
                className="h-7 px-2.5 inline-flex items-center gap-1.5 text-[11px] font-mono border border-[var(--swiss-rule)] swiss-toggle-btn cursor-pointer"
              >
                <Clock className="w-3.5 h-3.5" />
                <span>{autoRefreshEnabled ? "12H" : "关闭"}</span>
              </button>

              <button
                type="button"
                aria-label="新增订阅"
                data-tooltip="新增 Clash YAML 订阅"
                onClick={() => setAddModalOpen(true)}
                className="w-7 h-7 inline-flex items-center justify-center swiss-btn-primary cursor-pointer"
              >
                <Plus className="w-4 h-4 stroke-[2]" />
              </button>
            </div>
          }
        />

        {/* Pure Multi-Profile Cards Grid */}
        {profiles.length > 0 ? (
          <section className="grid grid-cols-1 md:grid-cols-2 gap-3">
            {profiles.map((prof) => {
              const isRefreshing = refreshingProfileId === prof.id;
              const isSwitching = switchingProfileId === prof.id;
              const isEditing = editingId === prof.id;
              const highlighted = poolMode ? prof.enabledInPool : prof.isActive;
              const canToggleCard =
                !isEditing &&
                !isSwitching &&
                !isRefreshing &&
                !poolSwitching &&
                (poolMode || !prof.isActive);

              const handleCardToggle = () => {
                if (!canToggleCard) return;
                if (poolMode) {
                  void setProfilePoolEnabled(prof.id, !prof.enabledInPool);
                } else if (!prof.isActive) {
                  void switchProfile(prof.id);
                }
              };

              return (
                <div
                  key={prof.id}
                  className={`rounded-[4px] border flex flex-col justify-between transition-all ${
                    highlighted
                      ? poolMode
                        ? "border-[var(--swiss-rule)] bg-[var(--swiss-surface)] hover:border-[var(--swiss-rule-strong)]"
                        : "border-[var(--swiss-accent-border)] bg-[var(--swiss-accent-soft)]"
                      : "border-[var(--swiss-rule)] bg-[var(--swiss-surface)] opacity-55 hover:opacity-85 hover:border-[var(--swiss-rule-strong)]"
                  }`}
                  style={{
                    boxShadow: highlighted
                      ? "inset 2.5px 0 0 0 var(--brand-signal)"
                      : undefined,
                  }}
                >
                  <div className="p-4 pb-0 flex items-start justify-between gap-2">
                    <div className="min-w-0 flex-1">
                      {isEditing ? (
                        <div className="flex items-center gap-1.5">
                          <input
                            type="text"
                            aria-label="编辑订阅名称"
                            value={editingName}
                            onChange={(e) => setEditingName(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                              if (e.key === "Enter") void commitRename(prof.id);
                              if (e.key === "Escape") setEditingId(null);
                            }}
                            autoFocus
                            className="flex-1 h-6 px-2 text-xs swiss-field"
                          />
                          <button
                            type="button"
                            aria-label="保存名称"
                            onClick={() => void commitRename(prof.id)}
                            className="w-6 h-6 inline-flex items-center justify-center rounded-[3px] swiss-btn-primary cursor-pointer"
                          >
                            <Check className="w-3 h-3" />
                          </button>
                          <button
                            type="button"
                            aria-label="取消重命名"
                            onClick={() => setEditingId(null)}
                            className="w-6 h-6 inline-flex items-center justify-center rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] cursor-pointer"
                          >
                            <X className="w-3 h-3" />
                          </button>
                        </div>
                      ) : (
                        <button
                          type="button"
                          disabled={!canToggleCard}
                          data-tooltip={
                            poolMode
                              ? prof.enabledInPool
                                ? "点击停用此订阅（移出聚合节点池）"
                                : "点击启用此订阅（加入聚合节点池）"
                              : prof.isActive
                                ? undefined
                                : "点击切换并启用此订阅"
                          }
                          onClick={handleCardToggle}
                          className={`w-full text-left disabled:cursor-default ${
                            canToggleCard ? "cursor-pointer" : ""
                          }`}
                        >
                          <div className="flex items-center gap-2 min-w-0">
                            <span
                              className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                                highlighted
                                  ? "bg-[var(--brand-signal)]"
                                  : "bg-[var(--swiss-ink-muted)]"
                              }`}
                            />
                            <span className="text-[13.5px] font-semibold text-[var(--swiss-ink)] truncate">
                              {prof.name}
                            </span>
                            {!poolMode && prof.isActive && (
                              <span className="px-1.5 py-0.5 text-[9.5px] font-mono uppercase rounded-[3px] bg-[var(--swiss-accent)] text-[var(--swiss-accent-ink)] font-semibold shrink-0">
                                ACTIVE
                              </span>
                            )}
                            {prof.lastRefreshError && (
                              <span
                                data-tooltip={`上次刷新异常：${prof.lastRefreshError}`}
                                className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[3px] text-[10px] font-mono border border-[var(--swiss-warning)]/40 text-[var(--swiss-warning)] shrink-0"
                              >
                                <AlertTriangle className="w-2.5 h-2.5" />
                                <span>异常</span>
                              </span>
                            )}
                          </div>

                          <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-0.5 font-mono text-[11px] text-[var(--swiss-ink-muted)]">
                            <span className="tabular-nums">
                              {formatUpdatedAt(prof.updatedAt)}
                            </span>
                            {prof.warningCount > 0 && (
                              <span className="inline-flex items-center gap-0.5 text-[var(--swiss-warning)]">
                                <AlertTriangle className="w-2.5 h-2.5" />
                                {prof.warningCount}
                              </span>
                            )}
                          </div>
                        </button>
                      )}
                    </div>

                    <div className="flex items-center gap-0.5 shrink-0">
                      <button
                        type="button"
                        aria-label="刷新此订阅"
                        disabled={!prof.hasUrl || isRefreshing || isSwitching}
                        data-tooltip="刷新此订阅"
                        onClick={() => void refreshProfile(prof.id)}
                        className="w-6 h-6 inline-flex items-center justify-center rounded-[3px] text-[var(--swiss-ink-muted)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] disabled:opacity-35 transition-colors cursor-pointer"
                      >
                        <RefreshCw
                          className={`w-3.5 h-3.5 ${isRefreshing ? "animate-spin" : ""}`}
                        />
                      </button>
                      <button
                        type="button"
                        aria-label="重命名订阅"
                        data-tooltip="重命名"
                        onClick={() => {
                          setEditingId(prof.id);
                          setEditingName(prof.name);
                        }}
                        className="w-6 h-6 inline-flex items-center justify-center rounded-[3px] text-[var(--swiss-ink-muted)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
                      >
                        <Pencil className="w-3.5 h-3.5" />
                      </button>
                      <button
                        type="button"
                        aria-label="删除此订阅"
                        disabled={isRefreshing || isSwitching}
                        data-tooltip="删除此订阅"
                        onClick={() => void deleteProfile(prof.id)}
                        className="w-6 h-6 inline-flex items-center justify-center rounded-[3px] text-[var(--swiss-ink-muted)] hover:bg-[var(--swiss-danger-soft)] hover:text-[var(--swiss-danger)] disabled:opacity-35 transition-colors cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {prof.userInfo ? (
                    <button
                      type="button"
                      disabled={!canToggleCard}
                      onClick={handleCardToggle}
                      className={`w-full px-4 pb-4 pt-3 text-left disabled:cursor-default ${
                        canToggleCard ? "cursor-pointer" : ""
                      }`}
                    >
                      <UserInfoStrip info={prof.userInfo} />
                    </button>
                  ) : (
                    <div className="h-4" />
                  )}
                </div>
              );
            })}
          </section>
        ) : (
          <section className="h-[320px] rounded-[4px] border border-[var(--swiss-rule)] bg-[var(--swiss-surface)] flex flex-col items-center justify-center text-center p-6 gap-2">
            <p className="text-sm font-medium text-[var(--swiss-ink)]">暂无已保存订阅</p>
            <p className="text-xs text-[var(--swiss-ink-muted)] max-w-[320px]">
              点击右上角 <span className="font-mono text-[var(--swiss-ink-secondary)]">+</span> 添加 Clash YAML 订阅链接。
            </p>
          </section>
        )}
      </div>

      {/* Minimal Single-Input Add Subscription Modal */}
      <ModalShell
        open={addModalOpen}
        onClose={() => {
          if (!importing) setAddModalOpen(false);
        }}
        eyebrow="ADD PROFILE"
        maxWidthClassName="max-w-[440px]"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleImport();
          }}
          className="p-5 space-y-3.5"
        >
          <label
            htmlFor="tide-add-sub-url"
            className="block text-xs text-[var(--swiss-ink-secondary)]"
          >
            粘贴 Clash YAML 订阅链接（自动识别名称，聚合模式下立即汇入节点池）
          </label>
          <input
            id="tide-add-sub-url"
            type="url"
            value={urlDraft}
            onChange={(e) => setUrlDraft(e.target.value)}
            disabled={importing}
            autoFocus
            data-escape-clear="true"
            placeholder="https://example.com/api/v1/client/subscribe?token=..."
            className="w-full h-8 px-3 text-xs font-mono swiss-field"
          />
          <div className="flex justify-end gap-2 pt-1">
            <button
              type="button"
              disabled={importing}
              onClick={() => setAddModalOpen(false)}
              className="h-7 px-3 text-xs rounded-[3px] border border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] disabled:opacity-50 cursor-pointer"
            >
              取消
            </button>
            <button
              type="submit"
              disabled={importing || !urlDraft.trim()}
              className="h-7 px-3.5 inline-flex items-center gap-1.5 text-xs font-mono font-medium swiss-btn-primary disabled:opacity-45 cursor-pointer"
            >
              {importing && <Loader2 className="w-3 h-3 animate-spin" />}
              <span>{importing ? "校验中…" : "验证并添加"}</span>
            </button>
          </div>
        </form>
      </ModalShell>
    </div>
  );
}
