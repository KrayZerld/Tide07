import { describe, expect, it } from "vitest";
import { sortConnectionsActiveFirst } from "../LogsChannel";
import { isPrimaryExitGroupForProbe } from "../../../store/useAppStore";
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

describe("sortConnectionsActiveFirst", () => {
  it("pins live transferring connections above idle connections and sorts idle newest-first", () => {
    const items: ActiveConnectionItem[] = [
      {
        id: "old-heavy-idle",
        download: 50_000_000,
        upload: 1_000_000,
        downSpeed: 0,
        upSpeed: 0,
        start: "2026-12-26T10:00:00Z",
      },
      {
        id: "new-idle",
        download: 1_024,
        upload: 256,
        downSpeed: 0,
        upSpeed: 0,
        start: "2026-12-26T10:10:00Z",
      },
      {
        id: "live-slow",
        download: 2_048,
        upload: 512,
        downSpeed: 500,
        upSpeed: 100,
        start: "2026-12-26T10:05:00Z",
      },
      {
        id: "live-fast",
        download: 10_000,
        upload: 1_000,
        downSpeed: 120_000,
        upSpeed: 4_000,
        start: "2026-12-26T10:02:00Z",
      },
    ];

    const sorted = sortConnectionsActiveFirst(items).map((c) => c.id);
    expect(sorted).toEqual(["live-fast", "live-slow", "new-idle", "old-heavy-idle"]);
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
