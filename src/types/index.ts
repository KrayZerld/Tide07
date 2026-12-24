import type { ThemeMode, UiScale } from "../shell";

export type ProxyMode = "rule" | "global" | "direct";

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
