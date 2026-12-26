export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  publishedAt: string | null;
}

export type UpdateState =
  | { status: "idle" }
  | { status: "checking" }
  | { status: "success"; info: AppUpdateInfo }
  | { status: "error"; message: string };

/**
 * Helper to derive a discriminated `UpdateState` from legacy three-field store shapes
 * (`checkingUpdate`, `updateInfo`, `updateCheckError`) without rewriting existing stores.
 */
export function toUpdateState(params: {
  checking: boolean;
  info: AppUpdateInfo | null;
  error: string | null;
}): UpdateState {
  if (params.checking) return { status: "checking" };
  if (params.error) return { status: "error", message: params.error };
  if (params.info) return { status: "success", info: params.info };
  return { status: "idle" };
}
