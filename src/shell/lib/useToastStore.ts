import { create } from "zustand";

export type ToastKind = "info" | "success" | "warning" | "error";

export interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
}

interface ToastState {
  toasts: ToastItem[];
  pushToast: (kind: ToastKind, message: string, durationMs?: number) => number;
  dismissToast: (id: number) => void;
  clearToasts: () => void;
}

const MAX_TOASTS = 4;
const DEFAULT_DURATION_MS = 3200;

let nextToastId = 1;
const toastTimers = new Map<number, ReturnType<typeof setTimeout>>();

function clearToastTimer(id: number): void {
  const timer = toastTimers.get(id);
  if (timer !== undefined) {
    clearTimeout(timer);
    toastTimers.delete(id);
  }
}

export const useToastStore = create<ToastState>((set) => ({
  toasts: [],

  pushToast: (kind, message, durationMs = DEFAULT_DURATION_MS) => {
    const id = nextToastId++;
    set((state) => {
      const trimmed =
        state.toasts.length >= MAX_TOASTS
          ? state.toasts.slice(state.toasts.length - MAX_TOASTS + 1)
          : state.toasts;
      for (const removed of state.toasts) {
        if (!trimmed.some((item) => item.id === removed.id)) {
          clearToastTimer(removed.id);
        }
      }
      return { toasts: [...trimmed, { id, kind, message }] };
    });

    if (durationMs > 0) {
      const timer = setTimeout(() => {
        toastTimers.delete(id);
        set((state) => ({
          toasts: state.toasts.filter((item) => item.id !== id),
        }));
      }, durationMs);
      toastTimers.set(id, timer);
    }

    return id;
  },

  dismissToast: (id) => {
    clearToastTimer(id);
    set((state) => ({
      toasts: state.toasts.filter((item) => item.id !== id),
    }));
  },

  clearToasts: () => {
    for (const id of toastTimers.keys()) {
      clearToastTimer(id);
    }
    set({ toasts: [] });
  },
}));
