import type { ThemeMode, UiScale } from "../shell";

export type ProxyMode = "rule" | "global" | "direct";
export type SidecarState = "down" | "booting" | "ready";
export type EngineRunState = "stopped" | "starting" | "running" | "stopping" | "error";
export type ProxyOwnershipState = "released" | "applying" | "owned" | "ownershipLost";

export interface AppConfig {
  theme: ThemeMode;
  uiScale?: UiScale;
}

export interface RuntimeSummary {
  appName: string;
  version: string;
  configPath: string;
  dataDir: string;
  concordHome: string;
  concordBinExists: boolean;
  platform: string;
}

export interface ControllerSnapshot {
  sidecarState: SidecarState;
  engineState: EngineRunState;
  proxyState: ProxyOwnershipState;
  sessionEpoch: number;
  configRevision: number;
  desiredRunning: boolean;
  mode: ProxyMode;
  mixedPort: number | null;
  subscriptionUrl: string | null;
  hasProfile: boolean;
  warningCount: number;
  lastError: string | null;
}

export interface TrafficSample {
  up: number;
  down: number;
  totalUp: number;
  totalDown: number;
}

export type DelayRunEvent =
  | { type: "result"; name: string; url: string; value: number }
  | { type: "done" };

export interface GroupInfo {
  name: string;
  type: string;
  now?: string | null;
  all?: string[] | null;
  testUrl: string;
  hidden: boolean;
}

export interface NodeInfo {
  name: string;
  type: string;
  provider?: string | null;
}

export interface ProxyGroupsResponse {
  order: string[];
  groups: GroupInfo[];
  nodes: NodeInfo[];
}
