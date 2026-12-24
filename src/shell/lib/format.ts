/**
 * Format a byte count into a human-readable tabular string (B / KB / MB / GB).
 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  const decimals = idx === 0 ? 0 : value >= 100 ? 0 : 1;
  return `${value.toFixed(decimals)} ${units[idx]}`;
}

/**
 * Calculate clamped integer usage percentage (`0..100`) from used and max bytes.
 */
export function calcUsagePct(usedBytes: number, maxBytes: number): number {
  if (!Number.isFinite(usedBytes) || !Number.isFinite(maxBytes)) return 0;
  if (maxBytes <= 0 || usedBytes <= 0) return 0;
  return Math.min(100, Math.round((usedBytes / maxBytes) * 100));
}
