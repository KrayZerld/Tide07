import { useEffect, useRef, useState } from "react";
import { Check, Copy, FolderOpen } from "lucide-react";
import { PageHeader, copyToClipboard, useToastStore } from "../../shell";
import { useAppStore } from "../../store/useAppStore";

interface PathRow {
  id: string;
  label: string;
  value: string;
}

export function SettingsChannel() {
  const runtimeSummary = useAppStore((s) => s.runtimeSummary);
  const pushToast = useToastStore((s) => s.pushToast);

  const [copiedId, setCopiedId] = useState<string | null>(null);
  const timerRef = useRef<number | null>(null);
  const aliveRef = useRef(true);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
    };
  }, []);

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

  return (
    <div className="h-full overflow-y-auto bg-[var(--swiss-bg)]">
      <div className="page-enter w-full max-w-[1040px] mx-auto px-6 py-6 space-y-5">
        <PageHeader eyebrow="SETTINGS" title="设置" />

        <section className="swiss-darkroom-card overflow-hidden">
          <div className="px-5 py-3.5 border-b border-[var(--swiss-rule)] flex items-center justify-between gap-3">
            <div className="flex items-center gap-2 font-mono text-[11px] tracking-[0.12em] uppercase text-[var(--swiss-ink-muted)]">
              <FolderOpen className="w-3.5 h-3.5 text-[var(--brand-signal)]" />
              PORTABLE STORAGE
            </div>
            <span className="font-mono text-[10.5px] text-[var(--swiss-ink-muted)]">
              点击路径行即可复制
            </span>
          </div>

          <div className="divide-y divide-[var(--swiss-rule)]">
            {rows.map((row) => {
              const copied = copiedId === row.id;
              return (
                <button
                  key={row.id}
                  type="button"
                  onClick={() => void handleCopy(row)}
                  data-tooltip={copied ? "已复制到剪贴板" : "点击复制完整路径"}
                  className="group w-full px-5 py-4 flex items-center justify-between gap-4 text-left hover:bg-[var(--swiss-hover)]/45 transition-colors cursor-pointer"
                >
                  <div className="min-w-0 space-y-1">
                    <div className="font-mono text-[10.5px] tracking-[0.1em] uppercase text-[var(--swiss-ink-muted)]">
                      {row.label}
                    </div>
                    <div className="font-mono text-[12.5px] text-[var(--swiss-ink)] break-all">
                      {row.value}
                    </div>
                  </div>
                  <span
                    className={`w-8 h-8 shrink-0 rounded-[3px] border flex items-center justify-center transition-colors ${
                      copied
                        ? "border-[var(--swiss-accent)] bg-[var(--swiss-accent)] text-[var(--swiss-accent-ink)]"
                        : "border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] group-hover:border-[var(--swiss-rule-strong)] group-hover:text-[var(--swiss-ink)]"
                    }`}
                  >
                    {copied ? (
                      <Check className="w-3.5 h-3.5 stroke-[2.2]" />
                    ) : (
                      <Copy className="w-3.5 h-3.5 stroke-[1.75]" />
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
