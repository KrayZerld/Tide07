import { create } from "zustand";
import { api, isTauriRuntime } from "../api/tauri";
import {
  formatError,
  nextThemeMode,
  readCachedThemeMode,
  resolveTheme,
  useToastStore,
  writeCachedThemeMode,
  type ResolvedTheme,
  type ThemeMode,
} from "../shell";
import type { ProxyMode, RuntimeSummary } from "../types";

interface AppState {
  ready: boolean;
  themeMode: ThemeMode;
  resolvedTheme: ResolvedTheme;
  commandPaletteOpen: boolean;
  aboutOpen: boolean;
  importModalOpen: boolean;
  proxyMode: ProxyMode;
  runtimeSummary: RuntimeSummary | null;

  bootstrap: () => Promise<void>;
  setThemeMode: (mode: ThemeMode) => Promise<void>;
  cycleTheme: () => Promise<void>;
  setResolvedTheme: (resolved: ResolvedTheme) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setAboutOpen: (open: boolean) => void;
  setImportModalOpen: (open: boolean) => void;
  setProxyMode: (mode: ProxyMode) => void;
}

let themeReqSeq = 0;
let themeSaveChain: Promise<void> = Promise.resolve();
let persistedTheme: ThemeMode = readCachedThemeMode();
let hasPersistedThemeWrite = false;
let lastThemeWriteFailed = false;
let bootstrapInFlight: Promise<void> | null = null;

export const useAppStore = create<AppState>((set, get) => ({
  ready: false,
  themeMode: persistedTheme,
  resolvedTheme: resolveTheme(persistedTheme),
  commandPaletteOpen: false,
  aboutOpen: false,
  importModalOpen: false,
  proxyMode: "rule",
  runtimeSummary: null,

  bootstrap: async () => {
    if (!isTauriRuntime()) {
      set({ ready: true });
      return;
    }
    if (bootstrapInFlight) {
      return bootstrapInFlight;
    }
    const run = (async () => {
      const seqAtStart = themeReqSeq;
      try {
        const [cfg, summary] = await Promise.all([
          api.getConfig(),
          api.getRuntimeSummary(),
        ]);
        if (seqAtStart === themeReqSeq) {
          persistedTheme = cfg.theme;
          writeCachedThemeMode(cfg.theme);
          lastThemeWriteFailed = false;
          set({
            ready: true,
            themeMode: cfg.theme,
            resolvedTheme: resolveTheme(cfg.theme),
            runtimeSummary: summary,
          });
        } else {
          if (!hasPersistedThemeWrite) {
            persistedTheme = cfg.theme;
            writeCachedThemeMode(cfg.theme);
          }
          if (!hasPersistedThemeWrite && lastThemeWriteFailed) {
            lastThemeWriteFailed = false;
            set({
              ready: true,
              themeMode: cfg.theme,
              resolvedTheme: resolveTheme(cfg.theme),
              runtimeSummary: summary,
            });
          } else {
            set({
              ready: true,
              runtimeSummary: summary,
            });
          }
        }
      } catch (err) {
        set({ ready: true });
        useToastStore
          .getState()
          .pushToast("error", formatError(err, "初始化配置失败").message);
      }
    })().finally(() => {
      bootstrapInFlight = null;
    });
    bootstrapInFlight = run;
    return run;
  },

  setThemeMode: async (mode) => {
    const reqSeq = ++themeReqSeq;
    lastThemeWriteFailed = false;
    set({ themeMode: mode, resolvedTheme: resolveTheme(mode) });
    if (!isTauriRuntime()) {
      persistedTheme = mode;
      writeCachedThemeMode(mode);
      return;
    }

    const task = themeSaveChain.then(async () => {
      if (reqSeq !== themeReqSeq) return;
      try {
        await api.setTheme(mode);
        persistedTheme = mode;
        writeCachedThemeMode(mode);
        hasPersistedThemeWrite = true;
        lastThemeWriteFailed = false;
      } catch (err) {
        if (reqSeq === themeReqSeq) {
          lastThemeWriteFailed = true;
          set({
            themeMode: persistedTheme,
            resolvedTheme: resolveTheme(persistedTheme),
          });
          useToastStore
            .getState()
            .pushToast("error", formatError(err, "保存主题设置失败").message);
        }
      }
    });
    themeSaveChain = task.catch(() => {});
    await task;
  },

  cycleTheme: async () => {
    const next = nextThemeMode(get().themeMode);
    await get().setThemeMode(next);
  },

  setResolvedTheme: (resolved) => set({ resolvedTheme: resolved }),
  setCommandPaletteOpen: (open) => set({ commandPaletteOpen: open }),
  setAboutOpen: (open) => set({ aboutOpen: open }),
  setImportModalOpen: (open) => set({ importModalOpen: open }),
  setProxyMode: (mode) => set({ proxyMode: mode }),
}));
