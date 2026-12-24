export interface VirtualWindowInput {
  itemCount: number;
  rowHeight: number;
  overscan: number;
  visibleTop: number;
  viewportHeight: number;
  threshold: number;
}

export interface VirtualWindowResult {
  virtualized: boolean;
  startIndex: number;
  endIndex: number;
  topPadPx: number;
  bottomPadPx: number;
}

/**
 * Zero-dependency pure virtual list window calculator for long tables, queues, and logs.
 * Safely clamps scroll offsets when `itemCount` shrinks and guards against non-finite / negative inputs.
 */
export function computeVirtualWindow({
  itemCount,
  rowHeight,
  overscan,
  visibleTop,
  viewportHeight,
  threshold,
}: VirtualWindowInput): VirtualWindowResult {
  const safeCount =
    Number.isFinite(itemCount) && itemCount > 0 ? Math.floor(itemCount) : 0;

  if (safeCount === 0) {
    return {
      virtualized: false,
      startIndex: 0,
      endIndex: 0,
      topPadPx: 0,
      bottomPadPx: 0,
    };
  }

  const safeThreshold = Number.isFinite(threshold) ? Math.max(0, Math.floor(threshold)) : 0;
  if (safeCount <= safeThreshold) {
    return {
      virtualized: false,
      startIndex: 0,
      endIndex: safeCount,
      topPadPx: 0,
      bottomPadPx: 0,
    };
  }

  const safeRowHeight =
    Number.isFinite(rowHeight) && rowHeight > 0 ? rowHeight : 1;
  const safeHeight =
    Number.isFinite(viewportHeight) && viewportHeight > 0 ? viewportHeight : 600;
  const safeOverscan = Number.isFinite(overscan) ? Math.max(0, Math.floor(overscan)) : 0;

  const maxTop = Math.max(0, safeCount * safeRowHeight - safeHeight);
  const safeTop = Number.isFinite(visibleTop)
    ? Math.min(maxTop, Math.max(0, visibleTop))
    : 0;

  const startIndex = Math.max(
    0,
    Math.min(safeCount, Math.floor(safeTop / safeRowHeight) - safeOverscan)
  );
  const endIndex = Math.max(
    startIndex,
    Math.min(
      safeCount,
      Math.ceil((safeTop + safeHeight) / safeRowHeight) + safeOverscan
    )
  );

  return {
    virtualized: true,
    startIndex,
    endIndex,
    topPadPx: startIndex * safeRowHeight,
    bottomPadPx: Math.max(0, (safeCount - endIndex) * safeRowHeight),
  };
}
