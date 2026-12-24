import { useEffect, useMemo } from "react";
import { Info, Link2, Monitor, Moon, Sun } from "lucide-react";
import { APP_META } from "./app.meta";
import { TideTitleBar } from "./features/tide/TideTitleBar";
import { TideWorkspace } from "./features/tide/TideWorkspace";
import {
  ColophonModal,
  CommandPalette,
  ToastViewport,
  TooltipLayer,
  useThemeSync,
  type CommandPaletteItem,
} from "./shell";
import { useAppStore } from "./store/useAppStore";

export function App() {
  const themeMode = useAppStore((s) => s.themeMode);
  const resolvedTheme = useAppStore((s) => s.resolvedTheme);
  const commandPaletteOpen = useAppStore((s) => s.commandPaletteOpen);
  const aboutOpen = useAppStore((s) => s.aboutOpen);

  const bootstrap = useAppStore((s) => s.bootstrap);
  const bindBackendEvents = useAppStore((s) => s.bindBackendEvents);
  const setResolvedTheme = useAppStore((s) => s.setResolvedTheme);
  const setThemeMode = useAppStore((s) => s.setThemeMode);
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const setAboutOpen = useAppStore((s) => s.setAboutOpen);
  const setImportModalOpen = useAppStore((s) => s.setImportModalOpen);

  useThemeSync(themeMode, setResolvedTheme);

  useEffect(() => {
    void bootstrap();
    let cleanup: (() => void) | undefined;
    let active = true;
    void bindBackendEvents().then((unlisten) => {
      if (active) {
        cleanup = unlisten;
      } else {
        unlisten();
      }
    });
    return () => {
      active = false;
      cleanup?.();
    };
  }, [bootstrap, bindBackendEvents]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (
        mod &&
        !e.altKey &&
        !e.shiftKey &&
        !e.repeat &&
        !e.isComposing &&
        e.key.toLowerCase() === "k"
      ) {
        e.preventDefault();
        setCommandPaletteOpen(!useAppStore.getState().commandPaletteOpen);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setCommandPaletteOpen]);

  const commandItems = useMemo<CommandPaletteItem[]>(() => {
    const list: CommandPaletteItem[] = [
      {
        id: "import-sub",
        group: "订阅",
        label: "导入或更换订阅链接",
        keywords: "subscription import yaml 订阅",
        icon: <Link2 className="w-3.5 h-3.5" />,
        run: () => setImportModalOpen(true),
      },
      {
        id: "theme-system",
        group: "外观与窗口",
        label: "主题：跟随系统",
        sublabel:
          themeMode === "system"
            ? `当前启用（解析为${resolvedTheme === "dark" ? "深色" : "浅色"}）`
            : "自动同步操作系统浅色 / 深色偏好",
        keywords: "theme system auto 跟随系统",
        icon: <Monitor className="w-3.5 h-3.5" />,
        run: () => setThemeMode("system"),
      },
      {
        id: "theme-light",
        group: "外观与窗口",
        label: "主题：浅色模式",
        sublabel: themeMode === "light" ? "当前启用" : "固定中性纸白浅色画布",
        keywords: "theme light 浅色",
        icon: <Sun className="w-3.5 h-3.5" />,
        run: () => setThemeMode("light"),
      },
      {
        id: "theme-dark",
        group: "外观与窗口",
        label: "主题：深色模式",
        sublabel: themeMode === "dark" ? "当前启用" : "固定工业深炭暗色画布",
        keywords: "theme dark 深色 暗色",
        icon: <Moon className="w-3.5 h-3.5" />,
        run: () => setThemeMode("dark"),
      },
      {
        id: "open-about",
        group: "关于",
        label: `关于 ${APP_META.name}（Colophon）`,
        keywords: "about colophon version",
        icon: <Info className="w-3.5 h-3.5" />,
        run: () => setAboutOpen(true),
      },
    ];
    return list;
  }, [resolvedTheme, setAboutOpen, setImportModalOpen, setThemeMode, themeMode]);

  return (
    <div className="w-screen h-screen flex flex-col overflow-hidden bg-[var(--swiss-bg)] text-[var(--swiss-ink)] border border-[var(--swiss-rule)]">
      <TideTitleBar />
      <TideWorkspace />

      <CommandPalette
        open={commandPaletteOpen}
        onClose={() => setCommandPaletteOpen(false)}
        items={commandItems}
      />
      <ColophonModal open={aboutOpen} onClose={() => setAboutOpen(false)} />
      <ToastViewport bottomClassName="bottom-4" />
      <TooltipLayer />
    </div>
  );
}

export default App;
