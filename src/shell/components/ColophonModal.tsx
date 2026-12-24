import { useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Check, Globe, Mail } from "lucide-react";
import { APP_META } from "../../app.meta";
import aboutAvatar from "../assets/about-avatar.webp";
import { copyToClipboard } from "../lib/clipboard";
import { isTauriRuntime } from "../lib/tauriRuntime";
import { useToastStore } from "../lib/useToastStore";
import { ModalShell } from "./ModalShell";

export interface ColophonModalProps {
  open: boolean;
  onClose: () => void;
}

/**
 * Unified KrayZerld & Geminyan & Whispyrm Colophon dialog.
 * Automatically reads metadata from `APP_META` and runtime version from Tauri when available.
 */
export function ColophonModal({ open, onClose }: ColophonModalProps) {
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

  const handleCopy = async (field: "homepage" | "email", value: string, label: string) => {
    const ok = await copyToClipboard(value);
    if (!aliveRef.current) return;
    if (!ok) {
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

  return (
    <ModalShell
      open={open}
      onClose={onClose}
      eyebrow="ABOUT · COLOPHON"
      closeAriaLabel="关闭关于弹窗"
    >
      {/* Identity Block */}
      <div className="p-6 flex flex-col sm:flex-row items-start sm:items-center gap-5 border-b border-[var(--swiss-rule)]">
        <div className="w-[88px] h-[88px] shrink-0 rounded-[4px] overflow-hidden border border-[var(--swiss-rule)] bg-[var(--swiss-surface)]">
          <img
            src={aboutAvatar}
            alt={APP_META.authors}
            className="w-full h-full object-cover select-none"
            draggable={false}
          />
        </div>

        <div className="min-w-0 flex-1 space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[22px] font-semibold tracking-[-0.03em] leading-none text-[var(--swiss-ink)]">
              {APP_META.name}
            </span>
            <span className="px-2 py-0.5 rounded-[3px] border border-[var(--swiss-rule-strong)] font-mono text-[11px] font-medium leading-none text-[var(--swiss-ink)]">
              v{version}
            </span>
            <span className="px-2 py-0.5 rounded-[3px] border border-[var(--swiss-rule)] font-mono text-[10.5px] tracking-[0.06em] leading-none text-[var(--swiss-ink-secondary)]">
              {APP_META.license}
            </span>
          </div>

          <div className="text-[13.5px] font-medium text-[var(--swiss-ink-secondary)]">
            {APP_META.authors}
          </div>

          <p className="font-mono text-[11.5px] tracking-[0.02em] text-[var(--swiss-ink-muted)]">
            {APP_META.subtitle}
          </p>
        </div>
      </div>

      {/* 2-Column Hairline Copy Strip */}
      <div className="grid grid-cols-1 sm:grid-cols-2 divide-y sm:divide-y-0 sm:divide-x divide-[var(--swiss-rule)]">
        <button
          type="button"
          onClick={() => void handleCopy("homepage", APP_META.homepage, "主页地址")}
          data-tooltip={copiedField === "homepage" ? "已复制到剪贴板" : "点击复制主页地址"}
          data-tooltip-side="top"
          className="group px-5 py-4 flex items-center justify-between gap-3 text-left hover:bg-[var(--swiss-surface)] transition-colors cursor-pointer"
        >
          <div className="min-w-0 space-y-0.5">
            <div className="swiss-mono-label">HOMEPAGE</div>
            <div className="font-mono text-xs text-[var(--swiss-ink)] truncate">
              {APP_META.homepage}
            </div>
          </div>
          <span
            className={`w-8 h-8 shrink-0 rounded-[3px] border flex items-center justify-center transition-colors ${
              copiedField === "homepage"
                ? "border-[var(--swiss-ink)] bg-[var(--swiss-ink)] text-[var(--swiss-bg)]"
                : "border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] group-hover:border-[var(--swiss-rule-strong)] group-hover:text-[var(--swiss-ink)]"
            }`}
          >
            {copiedField === "homepage" ? (
              <Check className="w-3.5 h-3.5 stroke-[2.2]" />
            ) : (
              <Globe className="w-3.5 h-3.5 stroke-[1.75]" />
            )}
          </span>
        </button>

        <button
          type="button"
          onClick={() => void handleCopy("email", APP_META.email, "邮箱地址")}
          data-tooltip={copiedField === "email" ? "已复制到剪贴板" : "点击复制邮箱地址"}
          data-tooltip-side="top"
          className="group px-5 py-4 flex items-center justify-between gap-3 text-left hover:bg-[var(--swiss-surface)] transition-colors cursor-pointer"
        >
          <div className="min-w-0 space-y-0.5">
            <div className="swiss-mono-label">EMAIL</div>
            <div className="font-mono text-xs text-[var(--swiss-ink)] truncate">
              {APP_META.email}
            </div>
          </div>
          <span
            className={`w-8 h-8 shrink-0 rounded-[3px] border flex items-center justify-center transition-colors ${
              copiedField === "email"
                ? "border-[var(--swiss-ink)] bg-[var(--swiss-ink)] text-[var(--swiss-bg)]"
                : "border-[var(--swiss-rule)] text-[var(--swiss-ink-secondary)] group-hover:border-[var(--swiss-rule-strong)] group-hover:text-[var(--swiss-ink)]"
            }`}
          >
            {copiedField === "email" ? (
              <Check className="w-3.5 h-3.5 stroke-[2.2]" />
            ) : (
              <Mail className="w-3.5 h-3.5 stroke-[1.75]" />
            )}
          </span>
        </button>
      </div>
    </ModalShell>
  );
}
