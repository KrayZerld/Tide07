import { useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Check, Globe, Mail } from "lucide-react";
import { APP_META } from "../../app.meta";
import aboutAvatar from "../assets/about-avatar.webp";
import { copyToClipboard } from "../lib/clipboard";
import { isTauriRuntime } from "../lib/tauriRuntime";
import { useToastStore } from "../lib/useToastStore";
import { PageHeader } from "./PageHeader";

export interface ColophonPageProps {
  /** Optional extra className for the outer container */
  className?: string;
  /**
   * Set true when rendered inside an app-level scrollable `<main>` container (like Aria01)
   * to avoid nested scrollbars and duplicate outer padding.
   */
  embedded?: boolean;
}

/**
 * Standalone full-page Swiss Colophon view for multi-channel gallery/darkroom apps (like Aria01 / Lumi33).
 * Shares the same `APP_META` source, runtime version lookup, and 2-column hairline copy strip as `ColophonModal`.
 */
export function ColophonPage({ className = "", embedded = false }: ColophonPageProps) {
  const pushToast = useToastStore((s) => s.pushToast);
  const [version, setVersion] = useState(APP_META.version);
  const [copiedField, setCopiedField] = useState<"homepage" | "email" | null>(null);
  const timerRef = useRef<number | null>(null);
  const aliveRef = useRef(true);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let alive = true;
    void getVersion()
      .then((v) => {
        if (alive && v) setVersion(v);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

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

  const copyValue = async (field: "homepage" | "email", value: string, label: string) => {
    const copied = await copyToClipboard(value);
    if (!aliveRef.current) return;

    if (!copied) {
      pushToast("error", "复制失败，请手动选中复制");
      return;
    }

    setCopiedField(field);
    pushToast("success", `已复制${label}`);
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
    }
    timerRef.current = window.setTimeout(() => {
      setCopiedField(null);
      timerRef.current = null;
    }, 1800);
  };

  const content = (
    <div
      className={
        embedded
          ? `w-full max-w-[1120px] mx-auto space-y-8 ${className}`
          : "page-enter w-full max-w-[1120px] mx-auto px-6 sm:px-10 py-8 sm:py-10 space-y-8"
      }
    >
      <PageHeader
        eyebrow="ABOUT · COLOPHON"
        title="关于"
        right={
          <div className="font-mono text-[11.5px] tracking-[0.12em] uppercase text-[var(--swiss-ink-secondary)]">
            {APP_META.brandWord} / {APP_META.code} · v{version}
          </div>
        }
      />

      {/* Main Identity Block */}
      <section className="w-full rounded-[4px] bg-[var(--swiss-surface)] border border-[var(--swiss-rule)] overflow-hidden">
        <div className="p-7 sm:p-9 flex flex-col sm:flex-row items-start sm:items-center gap-7 border-b border-[var(--swiss-rule)]">
          <div className="w-[116px] h-[116px] shrink-0 rounded-[4px] overflow-hidden swiss-cover-frame bg-[var(--swiss-surface-alt)]">
            <img
              src={aboutAvatar}
              alt={APP_META.authors}
              className="w-full h-full object-cover select-none"
              draggable={false}
            />
          </div>

          <div className="min-w-0 flex-1 space-y-2.5">
            <div className="flex flex-wrap items-center gap-2.5">
              <span className="text-[28px] font-semibold tracking-[-0.03em] text-[var(--swiss-ink)] leading-none">
                {APP_META.name}
              </span>
              <span className="px-2 py-0.5 rounded-[3px] border border-[var(--swiss-rule-strong)] font-mono text-[11.5px] text-[var(--swiss-ink)] leading-none">
                v{version}
              </span>
              <span className="px-2 py-0.5 rounded-[3px] border border-[var(--swiss-rule)] font-mono text-[11px] tracking-[0.06em] text-[var(--swiss-ink-secondary)] leading-none">
                {APP_META.license}
              </span>
            </div>

            <div className="text-[15px] font-medium text-[var(--swiss-ink-secondary)]">
              {APP_META.authors}
            </div>

            <p className="font-mono text-[12px] tracking-[0.04em] text-[var(--swiss-ink-muted)]">
              {APP_META.subtitle}
            </p>
          </div>
        </div>

        {/* Metadata & Contact Action Strip */}
        <div className="grid grid-cols-1 md:grid-cols-2 divide-y md:divide-y-0 md:divide-x divide-[var(--swiss-rule)]">
          <button
            type="button"
            onClick={() => void copyValue("homepage", APP_META.homepage, "主页地址")}
            aria-label="点击复制主页地址"
            data-tooltip={copiedField === "homepage" ? "已复制到剪贴板" : "点击复制主页地址"}
            className="group p-5 sm:px-7 flex items-center justify-between gap-4 text-left hover:bg-[var(--swiss-hover)]/50 transition-colors cursor-pointer"
          >
            <div className="min-w-0 space-y-1">
              <div className="font-mono text-[11px] tracking-[0.12em] uppercase text-[var(--swiss-ink-muted)]">
                HOMEPAGE
              </div>
              <div className="font-mono text-[13.5px] text-[var(--swiss-ink)] truncate">
                {APP_META.homepage}
              </div>
            </div>

            <span
              className={`w-9 h-9 shrink-0 rounded-[3px] border flex items-center justify-center transition-colors ${
                copiedField === "homepage"
                  ? "border-[var(--swiss-ink)] bg-[var(--swiss-ink)] text-[var(--swiss-bg)]"
                  : "border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] group-hover:border-[var(--swiss-rule-strong)] group-hover:text-[var(--swiss-ink)]"
              }`}
            >
              {copiedField === "homepage" ? (
                <Check className="w-4 h-4 stroke-[2.2]" />
              ) : (
                <Globe className="w-4 h-4 stroke-[1.75]" />
              )}
            </span>
          </button>

          <button
            type="button"
            onClick={() => void copyValue("email", APP_META.email, "邮箱地址")}
            aria-label="点击复制邮箱地址"
            data-tooltip={copiedField === "email" ? "已复制到剪贴板" : "点击复制邮箱地址"}
            className="group p-5 sm:px-7 flex items-center justify-between gap-4 text-left hover:bg-[var(--swiss-hover)]/50 transition-colors cursor-pointer"
          >
            <div className="min-w-0 space-y-1">
              <div className="font-mono text-[11px] tracking-[0.12em] uppercase text-[var(--swiss-ink-muted)]">
                EMAIL
              </div>
              <div className="font-mono text-[13.5px] text-[var(--swiss-ink)] truncate">
                {APP_META.email}
              </div>
            </div>

            <span
              className={`w-9 h-9 shrink-0 rounded-[3px] border flex items-center justify-center transition-colors ${
                copiedField === "email"
                  ? "border-[var(--swiss-ink)] bg-[var(--swiss-ink)] text-[var(--swiss-bg)]"
                  : "border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] group-hover:border-[var(--swiss-rule-strong)] group-hover:text-[var(--swiss-ink)]"
              }`}
            >
              {copiedField === "email" ? (
                <Check className="w-4 h-4 stroke-[2.2]" />
              ) : (
                <Mail className="w-4 h-4 stroke-[1.75]" />
              )}
            </span>
          </button>
        </div>
      </section>
    </div>
  );

  if (embedded) return content;

  return <div className={`h-full overflow-y-auto bg-[var(--swiss-bg)] ${className}`}>{content}</div>;
}
