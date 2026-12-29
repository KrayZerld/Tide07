export const BASE_OVERLAY_Z_INDEX = 50;
export const MAX_OVERLAY_Z_INDEX = 109;

interface OverlayEntry {
  id: symbol;
  zIndex: number;
  getContainer: () => HTMLElement | null;
}

const overlayEntries: OverlayEntry[] = [];
const overlayEmptyListeners = new Set<() => void>();
let overlayLayerSeq = 0;
let returnFocusTarget: HTMLElement | null = null;
let lastOutsideFocusTargetRef: WeakRef<HTMLElement> | null = null;
let pendingFocusRestoreToken = 0;
let focusTrackerInstalled = false;

function handleDocumentFocusIn(e: FocusEvent): void {
  if (overlayEntries.length > 0) return;
  if (e.target instanceof HTMLElement && e.target !== document.body) {
    lastOutsideFocusTargetRef = new WeakRef(e.target);
  }
}

/**
 * Installs a lightweight document-level `focusin` tracker once so modals with
 * auto-focused children can still recover the pre-modal focus target without
 * touching refs or DOM state during React render.
 */
export function ensureOverlayFocusTracker(): void {
  if (focusTrackerInstalled || typeof document === "undefined") return;
  focusTrackerInstalled = true;
  document.addEventListener("focusin", handleDocumentFocusIn, true);
}

function captureReturnFocus(newContainer: HTMLElement | null): HTMLElement | null {
  if (typeof document === "undefined") return null;
  const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  if (
    active &&
    active !== document.body &&
    active.isConnected &&
    (!newContainer || !newContainer.contains(active))
  ) {
    return active;
  }
  const lastOutside = lastOutsideFocusTargetRef?.deref() ?? null;
  if (
    lastOutside &&
    lastOutside.isConnected &&
    (!newContainer || !newContainer.contains(lastOutside))
  ) {
    return lastOutside;
  }
  return null;
}

/**
 * Registers an overlay (ModalShell, CommandPalette, etc.) onto the shared z-index
 * and keyboard stack. Returns its assigned z-index.
 */
export function pushOverlay(
  id: symbol,
  getContainer: () => HTMLElement | null = () => null
): number {
  ensureOverlayFocusTracker();
  pendingFocusRestoreToken += 1;

  const existing = overlayEntries.find((entry) => entry.id === id);
  if (existing) {
    existing.getContainer = getContainer;
    return existing.zIndex;
  }

  if (overlayEntries.length === 0 && returnFocusTarget === null) {
    returnFocusTarget = captureReturnFocus(getContainer());
  }

  overlayLayerSeq += 1;
  const zIndex = Math.min(MAX_OVERLAY_Z_INDEX, BASE_OVERLAY_Z_INDEX + overlayLayerSeq);
  overlayEntries.push({ id, zIndex, getContainer });
  return zIndex;
}

/**
 * Removes an overlay from the shared stack. When another overlay remains underneath,
 * hands focus back to it if needed; when the stack empties, defers focus restoration
 * to a microtask so same-commit overlay handoffs (e.g. CommandPalette -> ModalShell)
 * and React StrictMode remounts preserve the original return focus target.
 */
export function popOverlay(id: symbol, closedContainer: HTMLElement | null = null): void {
  const idx = overlayEntries.findIndex((entry) => entry.id === id);
  if (idx !== -1) {
    overlayEntries.splice(idx, 1);
  }

  if (overlayEntries.length > 0) {
    if (typeof document !== "undefined") {
      const top = overlayEntries[overlayEntries.length - 1];
      const topContainer = top.getContainer();
      const active = document.activeElement;
      if (
        topContainer &&
        topContainer.isConnected &&
        (active === null ||
          active === document.body ||
          (closedContainer !== null && closedContainer.contains(active)))
      ) {
        topContainer.focus();
      }
    }
    return;
  }

  overlayLayerSeq = 0;
  const restoreToken = ++pendingFocusRestoreToken;
  queueMicrotask(() => {
    if (overlayEntries.length === 0) {
      for (const listener of overlayEmptyListeners) {
        listener();
      }
    }
    if (restoreToken !== pendingFocusRestoreToken || overlayEntries.length > 0) {
      return;
    }
    const target = returnFocusTarget;
    returnFocusTarget = null;
    if (typeof document === "undefined" || !target || !target.isConnected) {
      return;
    }
    const active = document.activeElement;
    if (
      active === null ||
      active === document.body ||
      (closedContainer !== null && closedContainer.contains(active))
    ) {
      target.focus();
    }
  });
}

export function isTopOverlay(id: symbol): boolean {
  return overlayEntries.length > 0 && overlayEntries[overlayEntries.length - 1].id === id;
}

export function getOverlayCount(): number {
  return overlayEntries.length;
}

export function subscribeOverlayEmpty(listener: () => void): () => void {
  overlayEmptyListeners.add(listener);
  return () => {
    overlayEmptyListeners.delete(listener);
  };
}

/** Test-only reset helper to isolate overlay stack state between test cases. */
export function resetOverlayStackForTest(): void {
  overlayEntries.length = 0;
  overlayEmptyListeners.clear();
  overlayLayerSeq = 0;
  returnFocusTarget = null;
  lastOutsideFocusTargetRef = null;
  pendingFocusRestoreToken += 1;
  if (focusTrackerInstalled && typeof document !== "undefined") {
    document.removeEventListener("focusin", handleDocumentFocusIn, true);
  }
  focusTrackerInstalled = false;
}
