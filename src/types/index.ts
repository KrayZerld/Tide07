import type { ThemeMode, UiScale } from "../shell";

export type ProxyMode = "rule" | "global" | "direct";
export type SidecarState = "down" | "booting" | "ready";
export type EngineRunState = "stopped" | "starting" | "running" | "stopping" | "error";
export type ProxyOwnershipState = "released" | "applying" | "owned" | "ownershipLost";

export type TideChannel = "console" | "proxies" | "profiles" | "logs" | "settings" | "about";
export type TideLogLevel = "debug" | "info" | "warning" | "error";
export type AutoRefreshScope = "activeOnly" | "all";

export interface AutoRefreshConfig {
  intervalHours: number;
  scope: AutoRefreshScope;
}

export interface SubscriptionUserInfo {
  upload: number;
  download: number;
  total: number;
  /** Unix timestamp in seconds (undefined means unlimited). */
  expire?: number | null;
}

export interface ProfileSummary {
  id: string;
  name: string;
  host: string | null;
  hasUrl: boolean;
  updatedAt: number | null;
  warningCount: number;
  userInfo: SubscriptionUserInfo | null;
  lastRefreshError: string | null;
  enabledInPool: boolean;
  isActive: boolean;
}

export interface AppConfig {
  theme: ThemeMode;
  uiScale?: UiScale;
  proxyMode?: ProxyMode | null;
}

export interface RuntimeSummary {
  appName: string;
  version: string;
  configPath: string;
  dataDir: string;
  concordHome: string;
  concordBinExists: boolean;
  mmdbExists: boolean;
  geositeExists: boolean;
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
  activeProfileId: string | null;
  poolMode: boolean;
  poolBaseProfileId: string | null;
  profiles: ProfileSummary[];
  autoRefresh: AutoRefreshConfig;
  subscriptionHost: string | null;
  hasSubscriptionUrl: boolean;
  subscriptionUpdatedAt: number | null;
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

export interface TrafficPoint {
  up: number;
  down: number;
}

export type DelayRunEvent =
  | { type: "testing"; name: string; index: number; total: number; runId?: number }
  | { type: "result"; name: string; url: string; value: number; runId?: number }
  | { type: "done"; runId?: number };

export interface RawCoreLogEntry {
  level: string;
  time: number;
  text: string;
}

export interface LogEntry {
  id: number;
  source: "core" | "host";
  level: TideLogLevel;
  timeMs: number;
  text: string;
}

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
  nodeOriginalNames?: Record<string, string>;
}
