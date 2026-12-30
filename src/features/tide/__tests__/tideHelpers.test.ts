import { describe, expect, it } from "vitest";
import {
  isConnectionInActiveWindow,
  partitionLiveConnections,
  sortConnectionsActiveFirst,
} from "../LogsChannel";
import {
  CONNECTION_ACTIVE_COOLDOWN_MS,
  MAX_CONNECTION_HISTORY,
  isPrimaryExitGroupForProbe,
  reconcileConnectionSnapshot,
  resolveDisconnectToast,
} from "../../../store/useAppStore";
import type { ActiveConnectionItem, ControllerSnapshot, GroupInfo } from "../../../types";

function makeController(overrides: Partial<ControllerSnapshot> = {}): ControllerSnapshot {
  return {
    sidecarState: "ready",
    engineState: "running",
    proxyState: "owned",
    sessionEpoch: 1,
    routeGeneration: 1,
    configRevision: 1,
    desiredRunning: true,
    mode: "rule",
    mixedPort: 7890,
    activeNodeLabel: "[Sub] HK 01",
    activeProfileId: "p-1",
    poolMode: true,
    poolBaseProfileId: "p-1",
    profiles: [],
    favoriteNodes: [],
    autoRefresh: { intervalHours: 12, scope: "activeOnly" },
    silentStart: false,
    ipv6Enabled: false,
    directRules: [],
    proxyRules: [],
    subscriptionHost: "sub.example.com",
    hasSubscriptionUrl: true,
    subscriptionUpdatedAt: null,
    hasProfile: true,
    warningCount: 0,
    lastError: null,
    ...overrides,
  };
}

describe("sortConnectionsActiveFirst & cooldown partitioning", () => {
  it("pins transferring and cooldown connections above idle and keeps stable start-time order", () => {
    const nowMs = 1_800_000_000_000;
    const items: ActiveConnectionItem[] = [
      {
        id: "old-heavy-idle",
        download: 50_000_000,
        upload: 1_000_000,
        downSpeed: 0,
        upSpeed: 0,
        lastActiveAt: nowMs - CONNECTION_ACTIVE_COOLDOWN_MS - 1_000,
        start: "2026-12-26T10:00:00Z",
      },
      {
        id: "new-idle",
        download: 1_024,
        upload: 256,
        downSpeed: 0,
        upSpeed: 0,
        lastActiveAt: 0,
        start: "2026-12-26T10:10:00Z",
      },
      {
        id: "cooldown-active",
        download: 4_096,
        upload: 512,
        downSpeed: 0,
        upSpeed: 0,
        lastActiveAt: nowMs - 2_000,
        start: "2026-12-26T10:06:00Z",
      },
      {
        id: "live-slow-newer",
        download: 2_048,
        upload: 512,
        downSpeed: 500,
        upSpeed: 100,
        lastActiveAt: nowMs,
        start: "2026-12-26T10:05:00Z",
      },
      {
        id: "live-fast-older",
        download: 10_000,
        upload: 1_000,
        downSpeed: 120_000,
        upSpeed: 4_000,
        lastActiveAt: nowMs,
        start: "2026-12-26T10:02:00Z",
      },
    ];

    expect(isConnectionInActiveWindow(items[2], nowMs)).toBe(true);
    expect(isConnectionInActiveWindow(items[0], nowMs)).toBe(false);

    // Within active tier, order stays stable by start time (does not shuffle on speed spikes).
    const sorted = sortConnectionsActiveFirst(items, nowMs).map((c) => c.id);
    expect(sorted).toEqual([
      "cooldown-active",
      "live-slow-newer",
      "live-fast-older",
      "new-idle",
      "old-heavy-idle",
    ]);

    const { active, idle } = partitionLiveConnections(items, nowMs);
    expect(active.map((c) => c.id)).toEqual([
      "cooldown-active",
      "live-slow-newer",
      "live-fast-older",
    ]);
    expect(idle.map((c) => c.id)).toEqual(["new-idle", "old-heavy-idle"]);
  });
});

describe("reconcileConnectionSnapshot", () => {
  it("tracks active cooldown timestamps, moves closed connections into history, and caps at 200", () => {
    const t0 = 1_800_000_000_000;
    const frame0 = reconcileConnectionSnapshot(
      new Map(),
      [],
      [
        { id: "c1", download: 1000, upload: 100 },
        { id: "c2", download: 500, upload: 0 },
      ],
      t0,
      true
    );
    expect(frame0.active.map((c) => c.lastActiveAt)).toEqual([0, 0]);
    expect(frame0.history).toHaveLength(0);

    // Frame 1: c1 receives bytes, c2 closes, c3 opens with initial bytes.
    const t1 = t0 + 1000;
    const frame1 = reconcileConnectionSnapshot(
      frame0.nextMap,
      frame0.history,
      [
        { id: "c1", download: 3000, upload: 100 },
        { id: "c3", download: 256, upload: 64 },
      ],
      t1,
      false
    );
    const c1 = frame1.active.find((c) => c.id === "c1")!;
    const c3 = frame1.active.find((c) => c.id === "c3")!;
    expect(c1.downSpeed).toBe(2000);
    expect(c1.lastActiveAt).toBe(t1);
    expect(c3.lastActiveAt).toBe(t1);
    expect(frame1.history.map((h) => h.id)).toEqual(["c2"]);
    expect(frame1.history[0].closedAt).toBe(t1);

    // Frame 2: c1 pauses for 1s — speed drops to 0, but lastActiveAt stays t1 (within cooldown).
    const t2 = t1 + 1000;
    const frame2 = reconcileConnectionSnapshot(
      frame1.nextMap,
      frame1.history,
      [{ id: "c1", download: 3000, upload: 100 }],
      t2,
      false
    );
    expect(frame2.active[0].downSpeed).toBe(0);
    expect(frame2.active[0].lastActiveAt).toBe(t1);
    expect(frame2.history.map((h) => h.id)).toEqual(["c3", "c2"]);

    // Verify 200-item cap on history buffer.
    const bigHistory: ActiveConnectionItem[] = Array.from(
      { length: MAX_CONNECTION_HISTORY },
      (_, idx) => ({ id: `old-${idx}`, closedAt: t0 - idx })
    );
    const capped = reconcileConnectionSnapshot(
      frame2.nextMap,
      bigHistory,
      [],
      t2 + 1000,
      false
    );
    expect(capped.history).toHaveLength(MAX_CONNECTION_HISTORY);
    expect(capped.history[0].id).toBe("c1");
  });

  it("keeps idle connections idle on baseline reset and avoids false close history when truncated", () => {
    const t0 = 1_800_000_000_000;
    const base = reconcileConnectionSnapshot(
      new Map(),
      [],
      [
        { id: "c1", download: 10_000, upload: 500 },
        { id: "c2", download: 20_000, upload: 800 },
      ],
      t0,
      true
    );
    expect(base.active.map((c) => c.lastActiveAt)).toEqual([0, 0]);
    expect(base.history).toHaveLength(0);

    // Truncated window drops c2 without closing it: suppressMissingClose prevents false history entry.
    const t1 = t0 + 1000;
    const truncatedFrame = reconcileConnectionSnapshot(
      base.nextMap,
      base.history,
      [{ id: "c1", download: 12_000, upload: 500 }],
      t1,
      false,
      true
    );
    expect(truncatedFrame.active[0].downSpeed).toBe(2000);
    expect(truncatedFrame.active[0].lastActiveAt).toBe(t1);
    expect(truncatedFrame.history).toHaveLength(0);

    // Pause-resume baseline reset keeps existing cumulative-byte connections idle (lastActiveAt = 0).
    const t2 = t1 + 5000;
    const resumedFrame = reconcileConnectionSnapshot(
      new Map(),
      truncatedFrame.history,
      [{ id: "c1", download: 12_000, upload: 500 }],
      t2,
      true
    );
    expect(resumedFrame.active[0].downSpeed).toBe(0);
    expect(resumedFrame.active[0].lastActiveAt).toBe(0);
    expect(resumedFrame.history).toHaveLength(0);

    // Transition: truncated -> normal (still protected for 1 transition frame) -> normal (archives closed again).
    const t3 = t2 + 1000;
    const normalAfterTruncated = reconcileConnectionSnapshot(
      truncatedFrame.nextMap,
      truncatedFrame.history,
      [{ id: "c1", download: 13_000, upload: 500 }],
      t3,
      false,
      true
    );
    expect(normalAfterTruncated.history).toHaveLength(0);

    const t4 = t3 + 1000;
    const steadyNormal = reconcileConnectionSnapshot(
      normalAfterTruncated.nextMap,
      normalAfterTruncated.history,
      [],
      t4,
      false,
      false
    );
    expect(steadyNormal.history.map((h) => h.id)).toEqual(["c1"]);
  });
});

describe("resolveDisconnectToast", () => {
  it("reports info on released and warning on ownershipLost or unconfirmed owned state", () => {
    expect(
      resolveDisconnectToast(
        { proxyState: "released", lastError: null },
        "已断开代理并恢复系统设置"
      )
    ).toEqual({ kind: "info", message: "已断开代理并恢复系统设置" });

    expect(
      resolveDisconnectToast(
        { proxyState: "ownershipLost", lastError: "外部已修改系统代理" },
        "已断开代理并恢复系统设置"
      )
    ).toEqual({ kind: "warning", message: "外部已修改系统代理" });

    expect(
      resolveDisconnectToast(
        { proxyState: "owned", lastError: "恢复记录缺失" },
        "已断开代理并恢复系统设置"
      )
    ).toEqual({ kind: "warning", message: "恢复记录缺失" });
  });
});

describe("isPrimaryExitGroupForProbe", () => {
  const poolGroups: GroupInfo[] = [
    { name: "PROXY", type: "select", now: "[Sub] HK 01", testUrl: "", hidden: false },
    { name: "AI", type: "select", now: "PROXY", testUrl: "", hidden: false },
    { name: "STEAM", type: "select", now: "PROXY", testUrl: "", hidden: false },
    { name: "AUTO", type: "smart", now: "[Sub] HK 01", testUrl: "", hidden: false },
  ];

  it("triggers for PROXY and for AUTO when PROXY points to AUTO, ignoring AI and STEAM", () => {
    const ctrl = makeController({ poolMode: true, mode: "rule" });
    expect(isPrimaryExitGroupForProbe("PROXY", ctrl, poolGroups)).toBe(true);
    expect(isPrimaryExitGroupForProbe("AUTO", ctrl, poolGroups)).toBe(false);
    expect(isPrimaryExitGroupForProbe("AI", ctrl, poolGroups)).toBe(false);
    expect(isPrimaryExitGroupForProbe("STEAM", ctrl, poolGroups)).toBe(false);

    const autoPinnedGroups: GroupInfo[] = poolGroups.map((g) =>
      g.name === "PROXY" ? { ...g, now: "AUTO" } : g
    );
    expect(isPrimaryExitGroupForProbe("AUTO", ctrl, autoPinnedGroups)).toBe(true);
  });

  it("never triggers in standby or direct mode", () => {
    expect(
      isPrimaryExitGroupForProbe("PROXY", makeController({ engineState: "stopped" }), poolGroups)
    ).toBe(false);
    expect(
      isPrimaryExitGroupForProbe("PROXY", makeController({ proxyState: "released" }), poolGroups)
    ).toBe(false);
    expect(
      isPrimaryExitGroupForProbe("PROXY", makeController({ mode: "direct" }), poolGroups)
    ).toBe(false);
  });

  it("triggers for the primary visible group in single-profile mode", () => {
    const singleGroups: GroupInfo[] = [
      { name: "MainGroup", type: "select", now: "Node A", testUrl: "", hidden: false },
      { name: "SubGroup", type: "select", now: "Node B", testUrl: "", hidden: false },
    ];
    const ctrl = makeController({ poolMode: false, mode: "rule" });
    expect(isPrimaryExitGroupForProbe("MainGroup", ctrl, singleGroups)).toBe(true);
    expect(isPrimaryExitGroupForProbe("SubGroup", ctrl, singleGroups)).toBe(false);
  });
});
