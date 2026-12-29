import {selectionPileRandom, selectionPileSeed} from '@/utils/selectionPile'

/** Top stickers that still show the card picture. */
export const INSPECTOR_SELECTION_PICTURE_LIMIT = 10
/** Extra stickers under those pictures, filled with a muted colour. */
export const INSPECTOR_SELECTION_FILL_LIMIT = 50
/** How many stickers the inspector pile draws, including the card on top. */
export const INSPECTOR_SELECTION_STACK_LIMIT =
  INSPECTOR_SELECTION_PICTURE_LIMIT + INSPECTOR_SELECTION_FILL_LIMIT

export interface InspectorSelectionStack {
  /** Cards to render, capped at the stack limit. */
  visible: number
  /** Selected items hidden behind the pile. */
  extra: number
}

/** How many sticker cards to pile in the inspector for a multi-selection. */
export function inspectorSelectionStack(count: number): InspectorSelectionStack {
  const total = Number.isFinite(count) ? Math.max(0, Math.floor(count)) : 0
  const visible = Math.min(total, INSPECTOR_SELECTION_STACK_LIMIT)
  return {visible, extra: Math.max(0, total - visible)}
}

/**
 * Cards for the inspector pile, farthest first.
 * The last selected item stays on top; older extras drop off the bottom.
 */
export function inspectorSelectionPileIds(
  selection: Array<number | string>,
  selectedLast?: number | string | null,
  limit = INSPECTOR_SELECTION_STACK_LIMIT,
  trail?: Array<number | string> | null,
): number[] {
  const selected = uniqueIds(selection)
  const seen = new Set(selected)
  const ids = trail?.length
    ? uniqueIds(trail).filter(id => seen.has(id))
    : [...selected]
  for (const id of selected) {
    if (!ids.includes(id)) ids.push(id)
  }

  // The cursor may sit on a card that is no longer selected; only a selected card can be on top.
  const last = Number(selectedLast)
  if (!trail?.length && Number.isFinite(last) && seen.has(last) && ids[ids.length - 1] !== last) {
    ids.splice(ids.indexOf(last), 1)
    ids.push(last)
  }

  const cap = Number.isFinite(limit) ? Math.max(0, Math.floor(limit)) : 0
  return ids.slice(Math.max(0, ids.length - cap))
}

/** Stickers that were not in the pile yet and should fade in. */
export function inspectorStickerAppearIds(previousIds: number[], nextIds: number[]): number[] {
  const seen = new Set(previousIds)
  return nextIds.filter(id => !seen.has(id))
}

/** Farthest-first index: only the top picture cards keep their thumbnail. */
export function inspectorSelectionStickerHasPicture(index: number, total: number): boolean {
  const count = Number.isFinite(total) ? Math.max(0, Math.floor(total)) : 0
  const at = Number.isFinite(index) ? Math.floor(index) : -1
  return at >= Math.max(0, count - INSPECTOR_SELECTION_PICTURE_LIMIT) && at < count
}

function stickerHsl(random: () => number, hue: number, baseLightness: number): string {
  const saturation = 14 + random() * 12
  const lightness = baseLightness + random() * 8
  return `hsl(${Math.round(hue) % 360} ${saturation.toFixed(1)}% ${lightness.toFixed(1)}%)`
}

/** Stable gradient for a sticker that no longer shows its picture. */
export function inspectorStickerFillGradient(id: number): string {
  const random = selectionPileRandom(selectionPileSeed([id]))
  const angle = Math.floor(random() * 360)
  const hue = random() * 360
  const shift = 35 + random() * 85
  const midpoint = 35 + Math.floor(random() * 31)
  const start = stickerHsl(random, hue, 60)
  const middle = stickerHsl(random, hue + shift / 2, 48)
  const end = stickerHsl(random, hue + shift, 36)
  return `linear-gradient(${angle}deg, ${start}, ${middle} ${midpoint}%, ${end})`
}

function uniqueIds(values: Array<number | string>): number[] {
  const ids: number[] = []
  const seen = new Set<number>()
  for (const raw of values) {
    const id = Number(raw)
    if (!Number.isFinite(id) || seen.has(id)) continue
    seen.add(id)
    ids.push(id)
  }
  return ids
}
