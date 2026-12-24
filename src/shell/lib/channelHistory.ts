export interface ChannelHistoryState<T> {
  entries: T[];
  index: number;
}

const DEFAULT_MAX_HISTORY = 64;

/**
 * Create a new immutable channel history stack initialized at `initial`.
 */
export function createChannelHistory<T>(initial: T): ChannelHistoryState<T> {
  return { entries: [initial], index: 0 };
}

export function currentChannel<T>(state: ChannelHistoryState<T>): T {
  return state.entries[state.index];
}

export function canGoChannelBack<T>(state: ChannelHistoryState<T>): boolean {
  return state.index > 0;
}

export function canGoChannelForward<T>(state: ChannelHistoryState<T>): boolean {
  return state.index < state.entries.length - 1;
}

/**
 * Navigate to `next`, truncating any forward entries and skipping consecutive duplicates.
 */
export function pushChannel<T>(
  state: ChannelHistoryState<T>,
  next: T,
  equals: (a: T, b: T) => boolean = Object.is,
  maxEntries = DEFAULT_MAX_HISTORY
): ChannelHistoryState<T> {
  if (equals(state.entries[state.index], next)) {
    return state;
  }
  const truncated = state.entries.slice(0, state.index + 1);
  truncated.push(next);
  const limit = Math.max(1, maxEntries);
  const trimmed =
    truncated.length > limit ? truncated.slice(truncated.length - limit) : truncated;
  return {
    entries: trimmed,
    index: trimmed.length - 1,
  };
}

export function goChannelBack<T>(state: ChannelHistoryState<T>): ChannelHistoryState<T> {
  if (!canGoChannelBack(state)) return state;
  return { ...state, index: state.index - 1 };
}

export function goChannelForward<T>(state: ChannelHistoryState<T>): ChannelHistoryState<T> {
  if (!canGoChannelForward(state)) return state;
  return { ...state, index: state.index + 1 };
}
