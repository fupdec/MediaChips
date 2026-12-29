/** How many cards sit behind the front card in a selection pile. */
export const SELECTION_PILE_BEHIND_LIMIT = 3

export interface SelectionPilePose {
  /** Clockwise rotation in degrees. */
  rotate: number
  /** Horizontal shift as a percent of the card width. */
  x: number
  /** Vertical shift as a percent of the card height. */
  y: number
  brightness: number
}

/** Base fan used by the context-menu pile, from the nearest card behind to the farthest. */
const BASE_BEHIND_POSES: SelectionPilePose[] = [
  {rotate: -4, x: -3, y: -2, brightness: 0.9},
  {rotate: 4, x: 3, y: -3, brightness: 0.8},
  {rotate: -8, x: -6, y: -4, brightness: 0.7},
]

/** Stable seed for a selection, so the same cards keep the same pile. */
export function selectionPileSeed(ids: Array<number | string>): number {
  let hash = 2166136261
  for (const id of ids) {
    hash ^= Number(id) || 0
    hash = Math.imul(hash, 16777619)
  }
  return hash >>> 0
}

/** Seeded 0..1 generator, so the same selection keeps the same pile. */
export function selectionPileRandom(seed: number): () => number {
  let state = seed >>> 0
  return () => {
    state |= 0
    state = state + 0x6D2B79F5 | 0
    let t = Math.imul(state ^ state >>> 15, 1 | state)
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t
    return ((t ^ t >>> 14) >>> 0) / 4294967296
  }
}

function jitter(random: () => number, span: number): number {
  return (random() * 2 - 1) * span
}

/**
 * Poses for the cards behind the front one, farthest first.
 * The seed varies the fan a little so two selections do not look identical.
 */
export function selectionPileBehindPoses(
  behindCount: number,
  seed = 1,
): SelectionPilePose[] {
  const count = Math.max(0, Math.min(SELECTION_PILE_BEHIND_LIMIT, Math.floor(behindCount) || 0))
  const random = selectionPileRandom(seed || 1)
  const poses: SelectionPilePose[] = []
  for (let depth = count; depth >= 1; depth--) {
    const base = BASE_BEHIND_POSES[depth - 1] ?? BASE_BEHIND_POSES[BASE_BEHIND_POSES.length - 1]
    poses.push({
      rotate: base.rotate + jitter(random, 1.6),
      x: base.x + jitter(random, 1.1),
      y: base.y + jitter(random, 0.8),
      brightness: base.brightness,
    })
  }
  return poses
}

export function selectionPileTransform(pose: SelectionPilePose): string {
  return `rotate(${pose.rotate}deg) translate(${pose.x}%, ${pose.y}%)`
}
