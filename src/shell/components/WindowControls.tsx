import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { formatError, isTauriRuntime } from "../lib/tauriRuntime";
import { useNativeTrafficLights } from "../lib/useNativeTrafficLights";
import { useToastStore } from "../lib/useToastStore";
import { useWindowMaximized } from "../lib/useWindowMaximized";

export interface WindowControlsProps {
  /** Tooltip shown on the close button (e.g. "关闭窗口（转入系统托盘常驻）" or "关闭") */
  closeTooltip?: string;
  /** Optional custom close handler; defaults to `getCurrentWindow().close()` */
  onClose?: () => void | Promise<void>;
}

/**
 * Full-height flush-right Windows / Linux frameless window controls (`w-[42px] h-full`).
 * Automatically hidden on macOS where native overlay traffic lights are used.
 */
export function WindowControls({
  closeTooltip = "关闭窗口（转入系统托盘常驻）",
  onClose,
}: WindowControlsProps) {
  const hasNativeTrafficLights = useNativeTrafficLights();
  const maximized = useWindowMaximized(!hasNativeTrafficLights);
  const pushToast = useToastStore((s) => s.pushToast);

  if (hasNativeTrafficLights) return null;

  const handleMinimize = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow()
      .minimize()
      .catch((err) => pushToast("error", formatError(err, "最小化窗口失败").message));
  };

  const handleToggleMaximize = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow()
      .toggleMaximize()
      .catch((err) => pushToast("error", formatError(err, "切换窗口尺寸失败").message));
  };

  const handleClose = async () => {
    try {
      if (onClose) {
        await onClose();
        return;
      }
      if (!isTauriRuntime()) return;
      await getCurrentWindow().close();
    } catch (err) {
      pushToast("error", formatError(err, "关闭窗口失败").message);
    }
  };

  return (
    <div className="flex items-center h-full border-l border-[var(--swiss-rule)] shrink-0">
      <button
        type="button"
        onClick={handleMinimize}
        aria-label="最小化"
        data-tooltip="最小化"
        data-tooltip-side="bottom"
        className="w-[42px] h-full flex items-center justify-center text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
      >
        <Minus className="w-3.5 h-3.5 stroke-[1.75]" />
      </button>
      <button
        type="button"
        onClick={handleToggleMaximize}
        aria-label={maximized ? "还原窗口" : "最大化"}
        data-tooltip={maximized ? "还原窗口" : "最大化"}
        data-tooltip-side="bottom"
        className="w-[42px] h-full flex items-center justify-center text-[var(--swiss-ink-secondary)] hover:bg-[var(--swiss-hover)] hover:text-[var(--swiss-ink)] transition-colors cursor-pointer"
      >
        {maximized ? (
          <Copy className="w-3 h-3 stroke-[1.75]" />
        ) : (
          <Square className="w-3 h-3 stroke-[1.75]" />
        )}
      </button>
      <button
        type="button"
        onClick={() => void handleClose()}
        aria-label="关闭窗口"
        data-tooltip={closeTooltip}
        data-tooltip-side="bottom"
        className="w-[42px] h-full flex items-center justify-center text-[var(--swiss-ink-secondary)] hover:bg-[#ff3b1f] hover:text-white transition-colors cursor-pointer"
      >
        <X className="w-3.5 h-3.5 stroke-[1.75]" />
      </button>
    </div>
  );
}
