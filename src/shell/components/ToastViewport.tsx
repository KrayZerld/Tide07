import { createPortal } from "react-dom";
import { X } from "lucide-react";
import { useToastStore, type ToastKind } from "../lib/useToastStore";

export interface ToastViewportProps {
  /** Tailwind bottom offset class to clear any bottom status/console bar (default: "bottom-4") */
  bottomClassName?: string;
}

function dotColor(kind: ToastKind): string {
  switch (kind) {
    case "error":
      return "var(--swiss-danger)";
    case "success":
      return "var(--swiss-success)";
    case "warning":
      return "var(--swiss-warning)";
    case "info":
      return "var(--brand-signal)";
  }
}

/**
 * Bottom-right Swiss toast viewport (`rounded-[4px]`, hairline border, circular status dot).
 */
export function ToastViewport({ bottomClassName = "bottom-4" }: ToastViewportProps) {
  const toasts = useToastStore((s) => s.toasts);
  const dismissToast = useToastStore((s) => s.dismissToast);

  if (toasts.length === 0 || typeof document === "undefined") return null;

  return createPortal(
    <div className={`fixed right-4 z-[110] space-y-2 max-w-[min(420px,90vw)] ${bottomClassName}`}>
      {toasts.map((t) => {
        const isError = t.kind === "error";
        return (
          <div
            key={t.id}
            role="status"
            aria-live="polite"
            className="toast-enter flex items-start justify-between gap-2.5 pl-3 pr-2 py-2 rounded-[4px] border text-[12.5px] swiss-float"
            style={{
              backgroundColor: isError ? "var(--swiss-danger-soft)" : "var(--swiss-float-bg)",
              color: isError ? "var(--swiss-danger-ink)" : "var(--swiss-ink)",
              borderColor: isError
                ? "color-mix(in srgb, var(--swiss-danger) 42%, transparent)"
                : "var(--swiss-float-border)",
              backdropFilter: "blur(var(--swiss-float-blur))",
              WebkitBackdropFilter: "blur(var(--swiss-float-blur))",
            }}
          >
            <span
              className="w-1.5 h-1.5 rounded-full shrink-0 mt-1.5"
              style={{ backgroundColor: dotColor(t.kind) }}
            />
            <span className="min-w-0 flex-1 leading-relaxed break-words whitespace-pre-wrap select-text">
              {t.message}
            </span>
            <button
              type="button"
              onClick={() => dismissToast(t.id)}
              aria-label="关闭提示"
              className="w-5 h-5 shrink-0 flex items-center justify-center rounded-[3px] opacity-65 hover:opacity-100 hover:bg-[var(--swiss-hover)] transition-colors cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          </div>
        );
      })}
    </div>,
    document.body
  );
}
