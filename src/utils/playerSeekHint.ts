/** How long the skip / volume chip stays after the last change. */
export const PLAYER_HINT_MS = 1000

/**
 * Rapid seeks in the same direction add up, like the skip chip on a timeline.
 * A reverse or a new burst after the chip hid starts from this step alone.
 */
export function accumulateSkipSeconds(current: number | null, delta: number): number {
  if (!Number.isFinite(delta) || delta === 0) return current ?? 0
  if (current == null || current === 0 || Math.sign(current) !== Math.sign(delta)) return delta
  return current + delta
}

export function formatSkipHint(seconds: number): string {
  const rounded = Math.round(seconds)
  if (rounded > 0) return `+${rounded}`
  if (rounded < 0) return `−${Math.abs(rounded)}`
  return '0'
}

export function volumeHintPercent(volume: number, muted: boolean): number {
  if (muted) return 0
  if (!Number.isFinite(volume)) return 0
  return Math.round(Math.min(1, Math.max(0, volume)) * 100)
}
