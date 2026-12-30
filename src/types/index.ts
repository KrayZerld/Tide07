import type { ThemeMode, UiScale } from "../shell";

export type ProxyMode = "rule" | "global" | "direct";
export type PersonalRuleAction = "direct" | "proxy";
export type SidecarState = "down" | "booting" | "ready";
export type EngineRunState = "stopped" | "starting" | "running" | "stopping" | "error";
export type ProxyOwnershipState = "released" | "applying" | "owned" | "ownershipLost";

export type TideChannel = "console" | "proxies" | "profiles" | "logs" | "settings" | "about";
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
  silentStart?: boolean;
  ipv6Enabled?: boolean;
  directRules?: string[];
  proxyRules?: string[];
}

export interface RuntimeSummary {
  appName: string;
  version: string;
  configPath: string;
  dataDir: string;
  logFile: string;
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
  routeGeneration: number;
  configRevision: number;
  desiredRunning: boolean;
  mode: ProxyMode;
  mixedPort: number | null;
  activeNodeLabel: string | null;
  activeProfileId: string | null;
  poolMode: boolean;
  poolBaseProfileId: string | null;
  profiles: ProfileSummary[];
  favoriteNodes: string[];
  autoRefresh: AutoRefreshConfig;
  silentStart: boolean;
  ipv6Enabled: boolean;
  directRules: string[];
  proxyRules: string[];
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

export interface AutostartStatus {
  enabled: boolean;
  pathMismatch: boolean;
  supported: boolean;
}

export interface GeoAssetInfo {
  exists: boolean;
  sizeBytes: number;
  updatedAtMs: number | null;
}

export interface GeoAssetsStatus {
  mmdb: GeoAssetInfo;
  geosite: GeoAssetInfo;
  ruleset: GeoAssetInfo;
  rulesetRevision: number | null;
  rulesetRuleCount: number | null;
  pendingRestart: boolean;
}

export interface GeoUpdateResult {
  appliedImmediately: boolean;
  pendingRestart: boolean;
  usedProxy: boolean;
  message: string;
  status: GeoAssetsStatus;
}

export interface ProbeIdentity {
  sessionEpoch: number;
  routeGeneration: number;
  runId: number;
  viaProxy: boolean;
}

export type IpPurityLevel = "clean" | "good" | "normal" | "risky" | "insufficient";
export type IpNetworkType = "residential" | "datacenter" | "vpn" | "proxy" | "unknown";

export interface ExitIpReport {
  identity: ProbeIdentity;
  ip: string;
  countryCode: string | null;
  location: string | null;
  asnOrg: string | null;
  ipType: IpNetworkType;
  purityLevel: IpPurityLevel;
  source: string;
  checkedAtMs: number;
}

export type ServiceReachStatus = "available" | "restricted" | "unreachable";

export interface ServiceProbeItem {
  id: string;
  name: string;
  status: ServiceReachStatus;
  latencyMs: number | null;
  detail: string | null;
}

export interface ServiceConnectivityReport {
  identity: ProbeIdentity;
  items: ServiceProbeItem[];
  checkedAtMs: number;
}

export interface ServicePresetMeta {
  id: string;
  name: string;
}

export interface ServicePresetsResponse {
  presets: ServicePresetMeta[];
  selectedIds: string[];
}

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  publishedAt: string | null;
}

export interface ActiveConnectionMetadata {
  network?: string;
  type?: string;
  sourceIP?: string;
  destinationIP?: string;
  sourcePort?: string | number;
  destinationPort?: string | number;
  host?: string;
  process?: string;
  processPath?: string;
}

export interface ActiveConnectionItem {
  id: string | number;
  metadata?: ActiveConnectionMetadata;
  network?: string;
  host?: string;
  sniffHost?: string;
  destinationIp?: string;
  destinationIP?: string;
  destinationPort?: string | number;
  sourceIp?: string;
  sourcePort?: string | number;
  process?: string;
  processPath?: string;
  upload?: number;
  download?: number;
  /** Instantaneous bytes/sec computed between consecutive connection snapshots. */
  upSpeed?: number;
  downSpeed?: number;
  /** Last timestamp (ms) when byte counters increased, used for active cooldown hysteresis. */
  lastActiveAt?: number;
  /** Timestamp (ms) when the connection was closed (present only on historical records). */
  closedAt?: number;
  start?: string | number;
  chains?: string[];
  rule?: string;
  rulePayload?: string;
}

export interface ConnectionsSnapshotPayload {
  watchGen?: number;
  truncated?: boolean;
  totalCount?: number;
  disconnected?: boolean;
  baselineReset?: boolean;
  downloadTotal?: number;
  uploadTotal?: number;
  connections?: ActiveConnectionItem[];
}
