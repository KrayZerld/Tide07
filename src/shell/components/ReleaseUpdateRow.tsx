import { ArrowUpRight, RefreshCw } from "lucide-react";
import type { UpdateState } from "../lib/updateCheck";

export interface ReleaseUpdateRowProps {
  /** Current app version string without leading `v` (e.g. `"0.3.3"`) */
  currentVersion: string;
  /** Repository display label shown in idle hint (e.g. `"KrayZerld/Demo00"`) */
  repoLabel: string;
  state: UpdateState;
  onCheck: () => void;
  onOpenRelease: (releaseUrl: string) => void;
  className?: string;
}

/**
 * Standardized Swiss manual GitHub Releases update check row for Settings pages.
 * Pure controlled presentation component; never triggers background network requests.
 */
export function ReleaseUpdateRow({
  currentVersion,
  repoLabel,
  state,
  onCheck,
  onOpenRelease,
  className = "",
}: ReleaseUpdateRowProps) {
  const checking = state.status === "checking";
  const info = state.status === "success" ? state.info : null;
  const displayVersion = info?.currentVersion ?? currentVersion;

  let statusText: string | null = null;
  if (state.status === "error") {
    statusText = state.message;
  } else if (state.status === "checking") {
    statusText = `正在检查 ${repoLabel} 最新发行版…`;
  } else if (info) {
    statusText = info.hasUpdate
      ? "GitHub Releases 已有新版本可下载"
      : "当前已是最新版本";
  }

  return (
    <div className={`py-5 flex items-center justify-between gap-4 ${className}`}>
      <div className="min-w-0 space-y-1">
        <div className="flex items-baseline gap-2.5 flex-wrap font-mono">
          <span className="text-[14px] font-medium text-[var(--swiss-ink)] tabular-nums">
            v{displayVersion}
          </span>
          {info?.hasUpdate && (
            <span className="text-[11px] text-[var(--swiss-accent)] tabular-nums">
              / 发现 v{info.latestVersion}
            </span>
          )}
        </div>
        {statusText && (
          <div
            role="status"
            aria-live="polite"
            className={`font-mono text-[11px] truncate ${
              state.status === "error"
                ? "text-[var(--swiss-danger)]"
                : "text-[var(--swiss-ink-muted)]"
            }`}
            title={statusText}
          >
            {statusText}
          </div>
        )}
      </div>

      <div className="shrink-0 flex items-center gap-4">
        {info?.hasUpdate && (
          <button
            type="button"
            onClick={() => onOpenRelease(info.releaseUrl)}
            className="inline-flex items-center gap-1 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-accent)] underline underline-offset-4 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--swiss-focus-ring)] rounded-[2px]"
          >
            <span>DOWNLOAD</span>
            <ArrowUpRight className="w-3 h-3" />
          </button>
        )}
        <button
          type="button"
          disabled={checking}
          aria-busy={checking || undefined}
          onClick={onCheck}
          className="inline-flex items-center gap-1.5 font-mono text-[10.5px] tracking-[0.14em] uppercase text-[var(--swiss-ink-secondary)] hover:text-[var(--swiss-ink)] underline underline-offset-4 decoration-[var(--swiss-rule-strong)] transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--swiss-focus-ring)] rounded-[2px]"
        >
          <RefreshCw className={`w-3 h-3 ${checking ? "animate-spin" : ""}`} />
          <span>{checking ? "CHECKING" : "CHECK"}</span>
        </button>
      </div>
    </div>
  );
}
