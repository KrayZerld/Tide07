import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check, Globe, Mail } from "lucide-react";
import { APP_META } from "../../app.meta";
import aboutAvatar from "../assets/about-avatar.webp";
import { copyToClipboard } from "../lib/clipboard";
import { useAppVersion } from "../lib/useAppVersion";
import { useToastStore } from "../lib/useToastStore";
import { PageHeader } from "./PageHeader";

export interface ColophonPageProps {
  /** Optional extra className for the outer container */
  className?: string;
  /** Optional max-width container class (default: "max-w-[1120px]") */
  maxWidthClassName?: string;
  /** Optional right-aligned header slot (defaults to `NAME / XX · vX.Y.Z`) */
  headerRight?: ReactNode;
  /**
   * Set true when rendered inside an app-level scrollable `<main>` container
   * to avoid nested scrollbars and duplicate outer padding.
   */
  embedded?: boolean;
}

/**
 * Standard full-page Swiss Frameless Editorial Colophon view.
 * Shares the same `APP_META` source, runtime version lookup, 4px square avatar, and 2-column hairline copy strip.
 */
export function ColophonPage({
  className = "",
  maxWidthClassName = "max-w-[1120px]",
  headerRight,
  embedded = false,
}: ColophonPageProps) {
  const pushToast = useToastStore((s) => s.pushToast);
  const version = useAppVersion(APP_META.version);
  const [copiedField, setCopiedField] = useState<"homepage" | "email" | null>(null);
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
          ? `w-full ${maxWidthClassName} mx-auto ${className}`
          : `page-enter w-full ${maxWidthClassName} mx-auto px-8 py-7 pb-14`
      }
    >
      <PageHeader
        eyebrow="ABOUT · COLOPHON"
        title="关于"
        right={
          headerRight ?? (
            <div className="font-mono text-[11px] tracking-[0.16em] uppercase text-[var(--swiss-ink-secondary)]">
              {APP_META.brandWord} / {APP_META.code} · v{version}
            </div>
          )
        }
      />

      {/* Frameless Editorial Colophon Spread */}
      <section className="w-full">
        <div className="py-9 flex flex-col sm:flex-row items-start sm:items-center gap-8 border-b border-[var(--swiss-rule)]">
          <div className="w-[108px] h-[108px] shrink-0 rounded-[4px] overflow-hidden border border-[var(--swiss-rule-strong)] bg-[var(--swiss-surface-alt)]">
            <img
              src={aboutAvatar}
              alt={APP_META.authors}
              className="w-full h-full object-cover select-none"
              draggable={false}
            />
          </div>

          <div className="min-w-0 flex-1 space-y-2.5">
            <div className="flex flex-wrap items-baseline gap-3">
              <span className="text-[28px] font-semibold tracking-[-0.03em] text-[var(--swiss-ink)] leading-none">
                {APP_META.name}
              </span>
              <span className="font-mono text-[11.5px] tracking-[0.14em] uppercase text-[var(--swiss-ink-muted)] leading-none">
                / v{version} · {APP_META.license}
              </span>
            </div>

            <div className="text-[14.5px] font-normal text-[var(--swiss-ink-secondary)]">
              {APP_META.authors}
            </div>

            <p className="font-mono text-[11.5px] tracking-[0.06em] text-[var(--swiss-ink-muted)]">
              {APP_META.subtitle}
            </p>
          </div>
        </div>

        {/* 2-Column Hairline Copy Strip */}
        <div className="grid grid-cols-1 md:grid-cols-2 divide-y md:divide-y-0 md:divide-x divide-[var(--swiss-rule)] border-b border-[var(--swiss-rule)]">
          <button
            type="button"
            onClick={() => void copyValue("homepage", APP_META.homepage, "主页地址")}
            aria-label="点击复制主页地址"
            data-tooltip={copiedField === "homepage" ? "已复制到剪贴板" : "点击复制主页地址"}
            className="group px-3 py-6 md:pl-3 md:pr-8 flex items-center justify-between gap-4 text-left hover:bg-[var(--swiss-surface)]/45 transition-colors cursor-pointer"
          >
            <div className="min-w-0 space-y-1">
              <div className="font-mono text-[10px] tracking-[0.2em] uppercase text-[var(--swiss-ink-muted)]">
                HOMEPAGE
              </div>
              <div className="font-mono text-[13px] font-normal text-[var(--swiss-ink)] truncate">
                {APP_META.homepage}
              </div>
            </div>

            <span className="shrink-0 text-[var(--swiss-ink-muted)] group-hover:text-[var(--swiss-ink)] transition-colors">
              {copiedField === "homepage" ? (
                <Check className="w-4 h-4 text-[var(--swiss-success)] stroke-[2]" />
              ) : (
                <Globe className="w-4 h-4 stroke-[1.5]" />
              )}
            </span>
          </button>

          <button
            type="button"
            onClick={() => void copyValue("email", APP_META.email, "邮箱地址")}
            aria-label="点击复制邮箱地址"
            data-tooltip={copiedField === "email" ? "已复制到剪贴板" : "点击复制邮箱地址"}
            className="group px-3 py-6 md:pl-8 md:pr-3 flex items-center justify-between gap-4 text-left hover:bg-[var(--swiss-surface)]/45 transition-colors cursor-pointer"
          >
            <div className="min-w-0 space-y-1">
              <div className="font-mono text-[10px] tracking-[0.2em] uppercase text-[var(--swiss-ink-muted)]">
                EMAIL
              </div>
              <div className="font-mono text-[13px] font-normal text-[var(--swiss-ink)] truncate">
                {APP_META.email}
              </div>
            </div>

            <span className="shrink-0 text-[var(--swiss-ink-muted)] group-hover:text-[var(--swiss-ink)] transition-colors">
              {copiedField === "email" ? (
                <Check className="w-4 h-4 text-[var(--swiss-success)] stroke-[2]" />
              ) : (
                <Mail className="w-4 h-4 stroke-[1.5]" />
              )}
            </span>
          </button>
        </div>
      </section>
    </div>
  );

  if (embedded) return content;

  return (
    <div
      className={`h-full w-full min-h-0 overflow-y-auto bg-[var(--swiss-bg)] text-[var(--swiss-ink)] ${className}`}
    >
      {content}
    </div>
  );
}
