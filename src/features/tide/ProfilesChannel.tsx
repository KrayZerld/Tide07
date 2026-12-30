import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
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

  const barColor =
    pct >= 98
      ? "var(--swiss-danger)"
      : pct >= 85
        ? "var(--swiss-warning)"
        : "var(--brand-signal)";

  return (
    <div className="space-y-2">
      {hasTotal && (
        <div className="h-[1.5px] w-full bg-[var(--swiss-rule)] overflow-hidden">
          <div
            className="h-full transition-all duration-300"
            style={{ width: `${Math.max(2, pct)}%`, backgroundColor: barColor }}
          />
        </div>
      )}
      <div className="flex items-baseline justify-between gap-3 font-mono text-[11px] tabular-nums">
        <span className="text-[var(--swiss-ink-secondary)]">
          {hasTotal
            ? `${formatBytes(used)} / ${formatBytes(info.total)} · ${pct}%`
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
  const refreshingProfileIds = useAppStore((s) => s.refreshingProfileIds);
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
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const deleteTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (deleteTimerRef.current !== null) {
        window.clearTimeout(deleteTimerRef.current);
        deleteTimerRef.current = null;
      }
    };
  }, []);

  const requestDelete = (id: string) => {
    if (confirmDeleteId === id) {
      if (deleteTimerRef.current !== null) {
        window.clearTimeout(deleteTimerRef.current);
        deleteTimerRef.current = null;
      }
      setConfirmDeleteId(null);
      void deleteProfile(id);
      return;
    }
    setConfirmDeleteId(id);
    if (deleteTimerRef.current !== null) {
      window.clearTimeout(deleteTimerRef.current);
    }
    deleteTimerRef.current = window.setTimeout(() => {
      setConfirmDeleteId((cur) => (cur === id ? null : cur));
      deleteTimerRef.current = null;
    }, 3000);
  };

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
      <div className="page-enter w-full max-w-[1440px] mx-auto px-4 sm:px-8 py-7">
        <PageHeader
          eyebrow="03 · PROFILES"
          title="订阅配置"
          right={
            <div className="flex items-end gap-6">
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
                className={`relative pb-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase transition-colors cursor-pointer disabled:opacity-40 ${
                  poolMode
                    ? "text-[var(--swiss-ink)] font-medium"
                    : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                }`}
              >
                <span>POOL · 聚合</span>
                {poolMode && (
                  <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                )}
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
                className={`relative pb-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase transition-colors cursor-pointer ${
                  autoRefreshEnabled
                    ? "text-[var(--swiss-ink)] font-medium"
                    : "text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink-secondary)]"
                }`}
              >
                <span>AUTO · {autoRefreshEnabled ? "12H" : "OFF"}</span>
                {autoRefreshEnabled && (
                  <span className="absolute left-0 right-0 bottom-0 h-[1.5px] bg-[var(--brand-signal)]" />
                )}
              </button>

              <button
                type="button"
                aria-label="新增订阅"
                data-tooltip="新增 Clash YAML 订阅"
                onClick={() => setAddModalOpen(true)}
                className="pb-1.5 inline-flex items-center gap-1 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer"
              >
                <Plus className="w-3 h-3 stroke-[2]" />
                <span>ADD</span>
              </button>
            </div>
          }
        />

        {/* Editorial 2-Column Subscription Issues Grid */}
        {profiles.length > 0 ? (
          <section className="grid grid-cols-1 lg:grid-cols-2 gap-x-12 gap-y-2">
            {profiles.map((prof, idx) => {
              const isRefreshing = Boolean(refreshingProfileIds[prof.id]);
              const isSwitching = switchingProfileId === prof.id;
              const isEditing = editingId === prof.id;
              const highlighted = poolMode ? prof.enabledInPool : prof.isActive;
              const idxLabel = String(idx + 1).padStart(2, "0");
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
                <article
                  key={prof.id}
                  className={`group py-6 border-b flex flex-col justify-between gap-5 transition-all ${
                    highlighted
                      ? !poolMode && prof.isActive
                        ? "border-[var(--brand-signal)]"
                        : "border-[var(--swiss-rule)] hover:border-[var(--swiss-rule-strong)]"
                      : "border-[var(--swiss-rule)] opacity-55 hover:opacity-85"
                  }`}
                >
                  {/* Top Meta + Actions */}
                  <div className="space-y-2.5 min-w-0">
                    <div className="flex items-center justify-between gap-3">
                      <div className="flex items-center gap-2.5 font-mono text-[10px] tracking-[0.18em] uppercase text-[var(--swiss-ink-muted)] min-w-0">
                        <span
                          className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                            highlighted
                              ? "bg-[var(--brand-signal)]"
                              : "border border-[var(--swiss-ink-muted)] bg-transparent"
                          }`}
                        />
                        <span className="tabular-nums shrink-0">{idxLabel}</span>
                        <span className="text-[var(--swiss-rule-strong)] shrink-0">/</span>
                        <span className="tabular-nums truncate tracking-[0.08em]">
                          {formatUpdatedAt(prof.updatedAt)}
                        </span>
                        {!poolMode && prof.isActive && (
                          <>
                            <span className="text-[var(--swiss-rule-strong)] shrink-0">/</span>
                            <span className="text-[var(--swiss-ink)] font-medium shrink-0">
                              ACTIVE
                            </span>
                          </>
                        )}
                        {prof.warningCount > 0 && (
                          <span className="inline-flex items-center gap-0.5 text-[var(--swiss-warning)] shrink-0">
                            <AlertTriangle className="w-2.5 h-2.5" />
                            <span>{prof.warningCount}</span>
                          </span>
                        )}
                        {prof.lastRefreshError && (
                          <span
                            data-tooltip={`上次刷新异常：${prof.lastRefreshError}`}
                            className="inline-flex items-center gap-1 text-[var(--swiss-warning)] shrink-0"
                          >
                            <AlertTriangle className="w-2.5 h-2.5" />
                            <span>异常</span>
                          </span>
                        )}
                      </div>

                      <div className="flex items-center gap-1 shrink-0">
                        <button
                          type="button"
                          aria-label="刷新此订阅"
                          disabled={!prof.hasUrl || isRefreshing || isSwitching}
                          data-tooltip="刷新此订阅"
                          onClick={() => void refreshProfile(prof.id)}
                          className="w-6 h-6 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] disabled:opacity-35 transition-colors cursor-pointer"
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
                          className="w-6 h-6 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
                        >
                          <Pencil className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          aria-label={
                            confirmDeleteId === prof.id
                              ? "再次点击确认删除此订阅"
                              : "删除此订阅"
                          }
                          disabled={isRefreshing || isSwitching}
                          data-tooltip={
                            confirmDeleteId === prof.id ? "再次点击确认删除" : "删除此订阅"
                          }
                          onClick={() => requestDelete(prof.id)}
                          className={`h-6 inline-flex items-center justify-center transition-colors cursor-pointer disabled:opacity-35 ${
                            confirmDeleteId === prof.id
                              ? "px-1.5 gap-1 text-[var(--swiss-danger)] font-mono text-[10px] tracking-[0.1em] uppercase underline underline-offset-4"
                              : "w-6 text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-danger)]"
                          }`}
                        >
                          <Trash2 className="w-3.5 h-3.5 shrink-0" />
                          {confirmDeleteId === prof.id && <span>确认</span>}
                        </button>
                      </div>
                    </div>

                    {/* Light Display Profile Title or Inline Rename */}
                    <div className="min-w-0">
                      {isEditing ? (
                        <div className="flex items-center gap-2 border-b border-[var(--swiss-ink)] pb-1">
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
                            className="flex-1 bg-transparent text-[18px] font-medium text-[var(--swiss-ink)]"
                          />
                          <button
                            type="button"
                            aria-label="保存名称"
                            onClick={() => void commitRename(prof.id)}
                            className="w-6 h-6 inline-flex items-center justify-center text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)] cursor-pointer"
                          >
                            <Check className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            aria-label="取消重命名"
                            onClick={() => setEditingId(null)}
                            className="w-6 h-6 inline-flex items-center justify-center text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] cursor-pointer"
                          >
                            <X className="w-3.5 h-3.5" />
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
                          <h2 className="text-[20px] font-medium tracking-[-0.02em] leading-snug text-[var(--swiss-ink)] group-hover:text-[var(--swiss-ink)] truncate">
                            {prof.name}
                          </h2>
                        </button>
                      )}
                    </div>
                  </div>

                  {/* Minimal 1.5px Quota Ruler */}
                  {prof.userInfo ? (
                    <button
                      type="button"
                      disabled={!canToggleCard}
                      onClick={handleCardToggle}
                      className={`w-full text-left disabled:cursor-default ${
                        canToggleCard ? "cursor-pointer" : ""
                      }`}
                    >
                      <UserInfoStrip info={prof.userInfo} />
                    </button>
                  ) : (
                    <div className="font-mono text-[10.5px] text-[var(--swiss-ink-muted)]">
                      {poolMode
                        ? prof.enabledInPool
                          ? "已纳入聚合节点池"
                          : "已暂停 · 点击标题重新纳入"
                        : prof.isActive
                          ? "当前活跃订阅"
                          : "点击标题切换为此订阅"}
                    </div>
                  )}
                </article>
              );
            })}
          </section>
        ) : (
          <section className="h-[320px] flex flex-col items-center justify-center text-center p-6 gap-3">
            <p className="font-mono text-[13px] tracking-[0.06em] text-[var(--swiss-ink)]">
              暂无已保存订阅
            </p>
            <p className="text-xs text-[var(--swiss-ink-muted)] max-w-[320px]">
              添加 Clash YAML 订阅链接后，聚合模式将自动汇入节点池。
            </p>
            <button
              type="button"
              onClick={() => setAddModalOpen(true)}
              className="mt-2 inline-flex items-center gap-1 font-mono text-[11px] tracking-[0.14em] uppercase text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer"
            >
              <Plus className="w-3 h-3" />
              <span>添加 Clash YAML 订阅</span>
            </button>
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
          className="p-5 space-y-4"
        >
          <label
            htmlFor="tide-add-sub-url"
            className="block text-xs text-[var(--swiss-ink-secondary)] leading-relaxed"
          >
            粘贴 Clash YAML 订阅链接（自动识别名称，聚合模式下立即汇入节点池）
          </label>
          <input
            id="tide-add-sub-url"
            type="url"
            value={urlDraft}
            onChange={(e) => setUrlDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing || e.keyCode === 229) return;
              if (e.key === "Escape" && urlDraft) {
                e.preventDefault();
                e.stopPropagation();
                setUrlDraft("");
              }
            }}
            disabled={importing}
            autoFocus
            data-escape-clear="true"
            placeholder="https://example.com/api/v1/client/subscribe?token=..."
            className="w-full h-8 bg-transparent border-b border-[var(--swiss-rule)] focus:border-[var(--swiss-ink)] text-xs font-mono text-[var(--swiss-ink)] placeholder:text-[var(--swiss-ink-muted)] transition-colors"
          />
          <div className="flex justify-end items-center gap-5 pt-2">
            <button
              type="button"
              disabled={importing}
              onClick={() => setAddModalOpen(false)}
              className="font-mono text-[11px] tracking-[0.14em] uppercase text-[var(--swiss-ink-muted)] hover:text-[var(--swiss-ink)] disabled:opacity-50 transition-colors cursor-pointer"
            >
              取消
            </button>
            <button
              type="submit"
              disabled={importing || !urlDraft.trim()}
              className="inline-flex items-center gap-1.5 font-mono text-[11px] tracking-[0.14em] uppercase text-[var(--swiss-ink)] hover:text-[var(--swiss-accent)] underline underline-offset-4 decoration-[var(--brand-signal)] disabled:opacity-35 transition-colors cursor-pointer"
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
