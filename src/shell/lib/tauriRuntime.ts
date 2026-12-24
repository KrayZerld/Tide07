import { invoke, type InvokeArgs } from "@tauri-apps/api/core";

export interface BackendErrorPayload {
  code: string;
  message: string;
}

export class TauriCommandError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "TauriCommandError";
    this.code = code;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function detectIsMacOS(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent);
}

export function isTauriCommandError(err: unknown): err is TauriCommandError {
  return err instanceof TauriCommandError;
}

export function isBackendErrorPayload(val: unknown): val is BackendErrorPayload {
  return (
    typeof val === "object" &&
    val !== null &&
    "code" in val &&
    "message" in val &&
    typeof (val as { code: unknown }).code === "string" &&
    typeof (val as { message: unknown }).message === "string"
  );
}

export function formatError(err: unknown, fallback = "操作失败"): BackendErrorPayload {
  if (isTauriCommandError(err)) {
    return { code: err.code, message: err.message.trim() || fallback };
  }
  if (isBackendErrorPayload(err)) {
    return { code: err.code, message: err.message.trim() || fallback };
  }
  if (err instanceof Error && err.message) {
    return { code: "CLIENT_ERROR", message: err.message };
  }
  if (typeof err === "string" && err.trim()) {
    try {
      const parsed: unknown = JSON.parse(err);
      if (isBackendErrorPayload(parsed)) {
        return { code: parsed.code, message: parsed.message.trim() || fallback };
      }
    } catch {
      // Plain text error string
    }
    return { code: "UNKNOWN_ERROR", message: err };
  }
  return { code: "UNKNOWN_ERROR", message: fallback };
}

export async function invokeTyped<T>(command: string, args?: InvokeArgs): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    const formatted = formatError(err, "");
    throw new TauriCommandError(formatted.code, formatted.message);
  }
}
