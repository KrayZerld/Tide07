import { describe, expect, it } from "vitest";
import {
  filterCommandItems,
  groupCommandItems,
  type CommandPaletteItem,
} from "../../components/CommandPalette";
import {
  findNextEnabledRadioIndex,
  resolveRadioTabbableIndex,
} from "../../components/SwissRadioGroup";
import { toUpdateState } from "../updateCheck";
import {
  canGoChannelBack,
  canGoChannelForward,
  createChannelHistory,
  currentChannel,
  goChannelBack,
  goChannelForward,
  pushChannel,
} from "../channelHistory";
import { copyToClipboard } from "../clipboard";
import { calcUsagePct, formatBytes } from "../format";
import { sanitizeUiScale } from "../uiScale";
import { computeVirtualWindow } from "../virtualWindow";
import {
  BASE_OVERLAY_Z_INDEX,
  ensureOverlayFocusTracker,
  getOverlayCount,
  isTopOverlay,
  popOverlay,
  pushOverlay,
  resetOverlayStackForTest,
  subscribeOverlayEmpty,
} from "../overlayStack";
import { TauriCommandError, formatError } from "../tauriRuntime";
import {
  formatThemeLabel,
  nextThemeMode,
  readCachedThemeMode,
  resolveTheme,
  writeCachedThemeMode,
} from "../useTheme";
import { useToastStore } from "../useToastStore";

describe("shell/tauriRuntime formatError", () => {
  it("parses structured backend error objects", () => {
    expect(formatError({ code: "INVALID_INPUT", message: "输入不能为空" })).toEqual({
      code: "INVALID_INPUT",
      message: "输入不能为空",
    });
  });

  it("parses JSON-stringified backend error payloads", () => {
    const raw = JSON.stringify({ code: "IO_ERROR", message: "无法写入配置" });
    expect(formatError(raw)).toEqual({
      code: "IO_ERROR",
      message: "无法写入配置",
    });
  });

  it("preserves TauriCommandError instances", () => {
    const err = new TauriCommandError("NOT_FOUND", "目标不存在");
    expect(formatError(err)).toEqual({
      code: "NOT_FOUND",
      message: "目标不存在",
    });
  });

  it("falls back to caller message when error message is empty", () => {
    const emptyCmdErr = new TauriCommandError("UNKNOWN_ERROR", "");
    expect(formatError(emptyCmdErr, "初始化配置失败")).toEqual({
      code: "UNKNOWN_ERROR",
      message: "初始化配置失败",
    });

    expect(formatError({ code: "INTERNAL_ERROR", message: "   " }, "保存主题设置失败")).toEqual({
      code: "INTERNAL_ERROR",
      message: "保存主题设置失败",
    });

    expect(
      formatError(JSON.stringify({ code: "INTERNAL_ERROR", message: "   " }), "保存主题设置失败")
    ).toEqual({
      code: "INTERNAL_ERROR",
      message: "保存主题设置失败",
    });
  });
});

describe("shell/useTheme resolveTheme & cycle", () => {
  it("forces dark when surfacePreset is darkroom", () => {
    expect(resolveTheme("light", "darkroom")).toBe("dark");
    expect(resolveTheme("system", "darkroom")).toBe("dark");
  });

  it("respects explicit light/dark in dual preset", () => {
    expect(resolveTheme("light", "dual")).toBe("light");
    expect(resolveTheme("dark", "dual")).toBe("dark");
  });

  it("cycles system -> light -> dark -> system", () => {
    expect(nextThemeMode("system")).toBe("light");
    expect(nextThemeMode("light")).toBe("dark");
    expect(nextThemeMode("dark")).toBe("system");
  });

  it("formats readable Chinese theme labels", () => {
    expect(formatThemeLabel("system", "dark")).toBe("跟随系统（深色）");
    expect(formatThemeLabel("system", "light")).toBe("跟随系统（浅色）");
    expect(formatThemeLabel("light", "light")).toBe("浅色模式");
    expect(formatThemeLabel("dark", "dark")).toBe("深色模式");
  });

  it("reads and writes cached theme mode safely", () => {
    const backing = new Map<string, string>();
    const prevDescriptor = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: {
        getItem: (key: string) => backing.get(key) ?? null,
        setItem: (key: string, value: string) => {
          backing.set(key, value);
        },
        removeItem: (key: string) => {
          backing.delete(key);
        },
        clear: () => {
          backing.clear();
        },
      },
    });
    try {
      expect(readCachedThemeMode()).toBe("system");
      writeCachedThemeMode("dark");
      expect(readCachedThemeMode()).toBe("dark");
      writeCachedThemeMode("light");
      expect(readCachedThemeMode()).toBe("light");

      // Invalid values fall back safely to "system".
      for (const key of backing.keys()) {
        backing.set(key, "invalid-mode");
      }
      expect(readCachedThemeMode()).toBe("system");
    } finally {
      if (prevDescriptor) {
        Object.defineProperty(globalThis, "localStorage", prevDescriptor);
      } else {
        delete (globalThis as { localStorage?: unknown }).localStorage;
      }
    }
  });
});

describe("shell/CommandPalette filterCommandItems", () => {
  const items: CommandPaletteItem[] = [
    { id: "1", group: "外观", label: "切换主题", keywords: "dark light", run: () => {} },
    { id: "2", group: "关于", label: "Colophon", sublabel: "查看版本信息", run: () => {} },
  ];

  it("matches by label, sublabel, group, or keywords", () => {
    expect(filterCommandItems(items, "dark").map((i) => i.id)).toEqual(["1"]);
    expect(filterCommandItems(items, "版本").map((i) => i.id)).toEqual(["2"]);
    expect(filterCommandItems(items, "").length).toBe(2);
  });

  it("aligns linear navigation indices with grouped visual order", () => {
    const interleaved: CommandPaletteItem[] = [
      { id: "a1", group: "文件", label: "最近文件", run: () => {} },
      { id: "b1", group: "操作", label: "新建项目", run: () => {} },
      { id: "a2", group: "文件", label: "打开配置", run: () => {} },
    ];
    const { grouped, orderedItems } = groupCommandItems(interleaved);
    expect(orderedItems.map((i) => i.id)).toEqual(["a1", "a2", "b1"]);
    expect(
      grouped.map(([group, entries]) => [group, entries.map((e) => [e.item.id, e.index])])
    ).toEqual([
      [
        "文件",
        [
          ["a1", 0],
          ["a2", 1],
        ],
      ],
      ["操作", [["b1", 2]]],
    ]);
  });
});

describe("shell/useToastStore", () => {
  it("caps visible toasts and supports dismiss", () => {
    const store = useToastStore.getState();
    store.clearToasts();

    const id1 = store.pushToast("info", "msg-1", 0);
    store.pushToast("success", "msg-2", 0);
    store.pushToast("warning", "msg-3", 0);
    store.pushToast("error", "msg-4", 0);
    store.pushToast("info", "msg-5", 0);

    expect(useToastStore.getState().toasts.map((t) => t.message)).toEqual([
      "msg-2",
      "msg-3",
      "msg-4",
      "msg-5",
    ]);

    store.dismissToast(id1);
    store.clearToasts();
    expect(useToastStore.getState().toasts).toEqual([]);
  });
});

describe("shell/overlayStack", () => {
  class FakeElement {
    isConnected = true;
    focusCount = 0;
    private children = new Set<FakeElement>();
    constructor(
      readonly name: string,
      private readonly onFocus: (el: FakeElement) => void
    ) {}
    addChild(child: FakeElement): void {
      this.children.add(child);
    }
    contains(node: unknown): boolean {
      if (node === this) return true;
      for (const child of this.children) {
        if (child.contains(node)) return true;
      }
      return false;
    }
    focus(): void {
      this.focusCount += 1;
      this.onFocus(this);
    }
  }

  function withFakeDom(
    fn: (env: {
      makeEl: (name: string) => FakeElement;
      body: FakeElement;
      setActive: (el: FakeElement | null) => void;
      dispatchFocusIn: (target: FakeElement) => void;
    }) => Promise<void> | void
  ): Promise<void> {
    const prevHtmlEl = Object.getOwnPropertyDescriptor(globalThis, "HTMLElement");
    const prevDoc = Object.getOwnPropertyDescriptor(globalThis, "document");
    const listeners = new Map<string, Set<(ev: { target: unknown }) => void>>();
    let active: FakeElement | null = null;
    const setActive = (el: FakeElement | null) => {
      active = el;
    };
    const makeEl = (name: string) => new FakeElement(name, setActive);
    const body = makeEl("body");
    active = body;

    Object.defineProperty(globalThis, "HTMLElement", {
      configurable: true,
      value: FakeElement,
    });
    Object.defineProperty(globalThis, "document", {
      configurable: true,
      value: {
        body,
        get activeElement() {
          return active;
        },
        addEventListener: (type: string, cb: (ev: { target: unknown }) => void) => {
          const set = listeners.get(type) ?? new Set();
          set.add(cb);
          listeners.set(type, set);
        },
        removeEventListener: (type: string, cb: (ev: { target: unknown }) => void) => {
          listeners.get(type)?.delete(cb);
        },
      },
    });

    const dispatchFocusIn = (target: FakeElement) => {
      setActive(target);
      for (const cb of listeners.get("focusin") ?? []) {
        cb({ target });
      }
    };

    return Promise.resolve()
      .then(() => {
        resetOverlayStackForTest();
        return fn({ makeEl, body, setActive, dispatchFocusIn });
      })
      .finally(() => {
        resetOverlayStackForTest();
        if (prevHtmlEl) {
          Object.defineProperty(globalThis, "HTMLElement", prevHtmlEl);
        } else {
          delete (globalThis as { HTMLElement?: unknown }).HTMLElement;
        }
        if (prevDoc) {
          Object.defineProperty(globalThis, "document", prevDoc);
        } else {
          delete (globalThis as { document?: unknown }).document;
        }
      });
  }

  it("assigns strictly increasing z-index, tracks top overlay, and resets when empty", () => {
    resetOverlayStackForTest();
    const first = Symbol("modal-1");
    const second = Symbol("palette-1");

    const z1 = pushOverlay(first);
    const z2 = pushOverlay(second);
    expect(z1).toBe(BASE_OVERLAY_Z_INDEX + 1);
    expect(z2).toBe(BASE_OVERLAY_Z_INDEX + 2);
    expect(isTopOverlay(first)).toBe(false);
    expect(isTopOverlay(second)).toBe(true);
    expect(getOverlayCount()).toBe(2);

    popOverlay(second);
    expect(isTopOverlay(first)).toBe(true);
    popOverlay(first);
    expect(getOverlayCount()).toBe(0);

    const third = Symbol("modal-2");
    expect(pushOverlay(third)).toBe(BASE_OVERLAY_Z_INDEX + 1);
    popOverlay(third);
    resetOverlayStackForTest();
  });

  it("preserves return focus across same-commit handoff (CommandPalette -> ModalShell)", async () => {
    await withFakeDom(async ({ makeEl, body, setActive }) => {
      const triggerBtn = makeEl("trigger-btn");
      const paletteDialog = makeEl("palette-dialog");
      const paletteInput = makeEl("palette-input");
      paletteDialog.addChild(paletteInput);
      const modalDialog = makeEl("modal-dialog");

      setActive(triggerBtn);
      const paletteId = Symbol("palette");
      pushOverlay(paletteId, () => paletteInput as unknown as HTMLElement);
      paletteInput.focus();

      // Same-commit handoff: CommandPalette unmounts, ModalShell mounts immediately.
      popOverlay(paletteId, paletteDialog as unknown as HTMLElement);
      paletteInput.isConnected = false;
      const modalId = Symbol("modal");
      pushOverlay(modalId, () => modalDialog as unknown as HTMLElement);
      modalDialog.focus();

      // Flush microtask scheduled by CommandPalette pop; must NOT steal focus from modal.
      await Promise.resolve();
      expect(triggerBtn.focusCount).toBe(0);

      // Closing final modal restores focus back to original trigger button.
      setActive(body);
      popOverlay(modalId, modalDialog as unknown as HTMLElement);
      await Promise.resolve();
      expect(triggerBtn.focusCount).toBe(1);
    });
  });

  it("hands focus back to underlying overlay on nested pop and recovers pre-autoFocus target", async () => {
    await withFakeDom(async ({ makeEl, body, setActive, dispatchFocusIn }) => {
      ensureOverlayFocusTracker();
      const outsideInput = makeEl("outside-input");
      const modalA = makeEl("modal-a");
      const autoFocusedField = makeEl("modal-a-autofocus");
      modalA.addChild(autoFocusedField);
      const paletteDialog = makeEl("palette-dialog");
      const paletteInput = makeEl("palette-input");
      paletteDialog.addChild(paletteInput);

      // User focused outsideInput before opening modalA, whose child auto-focuses during commit.
      dispatchFocusIn(outsideInput);
      setActive(autoFocusedField);

      const modalAId = Symbol("modal-a");
      pushOverlay(modalAId, () => modalA as unknown as HTMLElement);

      // Open CommandPalette on top of modalA.
      const paletteId = Symbol("palette");
      pushOverlay(paletteId, () => paletteInput as unknown as HTMLElement);
      paletteInput.focus();

      // Closing CommandPalette hands focus back to modalA (not outsideInput yet).
      popOverlay(paletteId, paletteDialog as unknown as HTMLElement);
      expect(modalA.focusCount).toBe(1);
      expect(outsideInput.focusCount).toBe(0);

      // Closing modalA restores focus to outsideInput captured via focusin tracker.
      setActive(body);
      popOverlay(modalAId, modalA as unknown as HTMLElement);
      await Promise.resolve();
      expect(outsideInput.focusCount).toBe(1);
    });
  });

  it("notifies subscribeOverlayEmpty listeners only when the last overlay closes", async () => {
    await withFakeDom(async () => {
      let emptyCount = 0;
      const unsubscribe = subscribeOverlayEmpty(() => {
        emptyCount += 1;
      });

      const firstId = Symbol("first");
      const secondId = Symbol("second");
      pushOverlay(firstId);
      pushOverlay(secondId);

      popOverlay(secondId);
      await Promise.resolve();
      expect(emptyCount).toBe(0);

      popOverlay(firstId);
      await Promise.resolve();
      expect(emptyCount).toBe(1);

      unsubscribe();
      const thirdId = Symbol("third");
      pushOverlay(thirdId);
      popOverlay(thirdId);
      await Promise.resolve();
      expect(emptyCount).toBe(1);
    });
  });
});

describe("shell/clipboard", () => {
  it("restores previous focus and sets readOnly on legacy textarea fallback", async () => {
    const prevNavigator = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    const prevHtmlEl = Object.getOwnPropertyDescriptor(globalThis, "HTMLElement");
    const prevDoc = Object.getOwnPropertyDescriptor(globalThis, "document");

    class FakeControl {
      isConnected = true;
      focusCalls: Array<{ preventScroll?: boolean } | undefined> = [];
      focus(options?: { preventScroll?: boolean }): void {
        this.focusCalls.push(options);
      }
    }

    const activeBtn = new FakeControl();
    let createdTextarea: {
      value: string;
      readOnly: boolean;
      style: Record<string, string>;
      selected: boolean;
      removed: boolean;
      select: () => void;
      remove: () => void;
    } | null = null;

    Object.defineProperty(globalThis, "navigator", {
      configurable: true,
      value: {},
    });
    Object.defineProperty(globalThis, "HTMLElement", {
      configurable: true,
      value: FakeControl,
    });
    Object.defineProperty(globalThis, "document", {
      configurable: true,
      value: {
        activeElement: activeBtn,
        body: {
          appendChild: () => {},
        },
        createElement: () => {
          createdTextarea = {
            value: "",
            readOnly: false,
            style: {},
            selected: false,
            removed: false,
            select() {
              this.selected = true;
            },
            remove() {
              this.removed = true;
            },
          };
          return createdTextarea;
        },
        execCommand: (cmd: string) => cmd === "copy",
      },
    });

    try {
      const ok = await copyToClipboard("hello-swiss");
      expect(ok).toBe(true);
      expect(createdTextarea).toMatchObject({
        value: "hello-swiss",
        readOnly: true,
        selected: true,
        removed: true,
      });
      expect(activeBtn.focusCalls).toEqual([{ preventScroll: true }]);
    } finally {
      if (prevNavigator) {
        Object.defineProperty(globalThis, "navigator", prevNavigator);
      } else {
        delete (globalThis as { navigator?: unknown }).navigator;
      }
      if (prevHtmlEl) {
        Object.defineProperty(globalThis, "HTMLElement", prevHtmlEl);
      } else {
        delete (globalThis as { HTMLElement?: unknown }).HTMLElement;
      }
      if (prevDoc) {
        Object.defineProperty(globalThis, "document", prevDoc);
      } else {
        delete (globalThis as { document?: unknown }).document;
      }
    }
  });
});

describe("shell/format", () => {
  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-10)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(150 * 1024 * 1024)).toBe("150 MB");
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe("2.5 GB");
  });

  it("clamps usage percentage safely", () => {
    expect(calcUsagePct(0, 100)).toBe(0);
    expect(calcUsagePct(50, 0)).toBe(0);
    expect(calcUsagePct(75, 100)).toBe(75);
    expect(calcUsagePct(250, 100)).toBe(100);
  });
});

describe("shell/channelHistory", () => {
  it("tracks back/forward navigation, deduplicates consecutive pushes, and truncates forward stack", () => {
    let h = createChannelHistory("calendar");
    expect(currentChannel(h)).toBe("calendar");
    expect(canGoChannelBack(h)).toBe(false);
    expect(canGoChannelForward(h)).toBe(false);

    // Consecutive duplicate is a no-op
    const same = pushChannel(h, "calendar");
    expect(same).toBe(h);

    h = pushChannel(h, "completion");
    h = pushChannel(h, "idle");
    expect(currentChannel(h)).toBe("idle");
    expect(canGoChannelBack(h)).toBe(true);
    expect(canGoChannelForward(h)).toBe(false);

    h = goChannelBack(h);
    expect(currentChannel(h)).toBe("completion");
    expect(canGoChannelForward(h)).toBe(true);

    // Pushing from middle truncates forward history
    h = pushChannel(h, "settings");
    expect(currentChannel(h)).toBe("settings");
    expect(canGoChannelForward(h)).toBe(false);

    h = goChannelBack(h);
    expect(currentChannel(h)).toBe("completion");
    h = goChannelForward(h);
    expect(currentChannel(h)).toBe("settings");
  });

  it("respects maxEntries cap", () => {
    let h = createChannelHistory("a");
    h = pushChannel(h, "b", Object.is, 3);
    h = pushChannel(h, "c", Object.is, 3);
    h = pushChannel(h, "d", Object.is, 3);
    expect(h.entries).toEqual(["b", "c", "d"]);
    expect(currentChannel(h)).toBe("d");
  });
});

describe("shell/virtualWindow", () => {
  it("disables virtualization below threshold or when empty", () => {
    expect(
      computeVirtualWindow({
        itemCount: 0,
        rowHeight: 40,
        overscan: 4,
        visibleTop: 0,
        viewportHeight: 400,
        threshold: 50,
      })
    ).toEqual({
      virtualized: false,
      startIndex: 0,
      endIndex: 0,
      topPadPx: 0,
      bottomPadPx: 0,
    });

    expect(
      computeVirtualWindow({
        itemCount: 30,
        rowHeight: 40,
        overscan: 4,
        visibleTop: 200,
        viewportHeight: 400,
        threshold: 50,
      })
    ).toEqual({
      virtualized: false,
      startIndex: 0,
      endIndex: 30,
      topPadPx: 0,
      bottomPadPx: 0,
    });
  });

  it("computes clamped window indices and padding above threshold", () => {
    const res = computeVirtualWindow({
      itemCount: 200,
      rowHeight: 40,
      overscan: 3,
      visibleTop: 800,
      viewportHeight: 400,
      threshold: 50,
    });
    expect(res).toEqual({
      virtualized: true,
      startIndex: 17,
      endIndex: 33,
      topPadPx: 680,
      bottomPadPx: 6680,
    });
  });

  it("clamps stale scrollTop after list shrinks and sanitizes NaN / negative overscan", () => {
    const shrunk = computeVirtualWindow({
      itemCount: 100,
      rowHeight: 40,
      overscan: -5,
      visibleTop: 10000,
      viewportHeight: 400,
      threshold: 50,
    });
    expect(shrunk.virtualized).toBe(true);
    expect(shrunk.startIndex).toBe(90);
    expect(shrunk.endIndex).toBe(100);
    expect(shrunk.bottomPadPx).toBe(0);

    const nanInput = computeVirtualWindow({
      itemCount: 100,
      rowHeight: 40,
      overscan: Number.NaN,
      visibleTop: Number.NaN,
      viewportHeight: Number.NaN,
      threshold: 50,
    });
    expect(nanInput.virtualized).toBe(true);
    expect(nanInput.startIndex).toBe(0);
    expect(nanInput.endIndex).toBe(15);
  });
});

describe("shell/uiScale", () => {
  it("snaps arbitrary numbers to supported presets", () => {
    expect(sanitizeUiScale(undefined)).toBe(1);
    expect(sanitizeUiScale(Number.NaN)).toBe(1);
    expect(sanitizeUiScale(0.5)).toBe(1);
    expect(sanitizeUiScale(1)).toBe(1);
    expect(sanitizeUiScale(1.08)).toBe(1.1);
    expect(sanitizeUiScale(1.18)).toBe(1.2);
    expect(sanitizeUiScale(2.5)).toBe(1.2);
  });
});

describe("shell/SwissRadioGroup helpers", () => {
  const opts = [
    { value: "a", label: "A", disabled: true },
    { value: "b", label: "B" },
    { value: "c", label: "C", disabled: true },
    { value: "d", label: "D" },
  ] as const;

  it("skips disabled options when stepping forward or backward", () => {
    expect(findNextEnabledRadioIndex(opts, 0, 1)).toBe(1);
    expect(findNextEnabledRadioIndex(opts, 2, 1)).toBe(3);
    expect(findNextEnabledRadioIndex(opts, 2, -1)).toBe(1);
    expect(findNextEnabledRadioIndex(opts, 0, -1)).toBe(3);
    expect(
      findNextEnabledRadioIndex(
        [
          { value: "x", label: "X", disabled: true },
          { value: "y", label: "Y", disabled: true },
        ],
        0,
        1
      )
    ).toBe(-1);
  });

  it("falls back to first enabled option when selected value is missing or disabled", () => {
    expect(resolveRadioTabbableIndex(opts, "d")).toBe(3);
    expect(resolveRadioTabbableIndex(opts, "a")).toBe(1);
    expect(resolveRadioTabbableIndex(opts, "missing")).toBe(1);
    expect(resolveRadioTabbableIndex(opts, "d", true)).toBe(-1);
  });
});

describe("shell/updateCheck toUpdateState", () => {
  const sampleInfo = {
    currentVersion: "0.1.0",
    latestVersion: "0.2.0",
    hasUpdate: true,
    releaseUrl: "https://github.com/KrayZerld/Demo00/releases/tag/v0.2.0",
    publishedAt: null,
  };

  it("prioritizes checking > error > success > idle", () => {
    expect(toUpdateState({ checking: true, info: sampleInfo, error: "err" })).toEqual({
      status: "checking",
    });
    expect(toUpdateState({ checking: false, info: sampleInfo, error: "网络超时" })).toEqual({
      status: "error",
      message: "网络超时",
    });
    expect(toUpdateState({ checking: false, info: sampleInfo, error: null })).toEqual({
      status: "success",
      info: sampleInfo,
    });
    expect(toUpdateState({ checking: false, info: null, error: null })).toEqual({
      status: "idle",
    });
  });
});
