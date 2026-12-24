import type { ReactNode } from "react";

export interface PageHeaderProps {
  /** Uppercase mono eyebrow text (e.g. "ABOUT · COLOPHON" or "SETTINGS · SYSTEM") */
  eyebrow: string;
  /** Primary page heading */
  title: string;
  /** Optional right-aligned mono metadata or action controls */
  right?: ReactNode;
  /** Optional extra className for the header container */
  className?: string;
}

/**
 * Swiss editorial channel header: signal dot + mono eyebrow + display heading + 1px bottom hairline.
 */
export function PageHeader({ eyebrow, title, right, className = "" }: PageHeaderProps) {
  return (
    <header
      className={`pb-6 border-b border-[var(--swiss-rule)] flex flex-wrap items-end justify-between gap-4 ${className}`}
    >
      <div>
        <div className="flex items-center gap-2 font-mono text-[11px] tracking-[0.14em] uppercase text-[var(--swiss-ink-muted)]">
          <span className="w-1.5 h-1.5 rounded-full bg-[var(--brand-signal)]" />
          <span>{eyebrow}</span>
        </div>
        <h1 className="mt-1.5 text-[42px] font-semibold tracking-[-0.035em] leading-none text-[var(--swiss-ink)]">
          {title}
        </h1>
      </div>
      {right && <div className="shrink-0">{right}</div>}
    </header>
  );
}
