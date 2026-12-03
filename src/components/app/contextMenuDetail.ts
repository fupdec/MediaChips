import type {ContextMenuAnchorRect, MediaItem, Tag} from '@/types/stores'

/** What the context-menu detail card describes. */
export type TagDetailSource = {kind: 'tag', tagId: number, metaId: number, item?: Tag | null, label?: string | null}
export type ContextMenuDetailSource =
  | {kind: 'media', item: MediaItem}
  | TagDetailSource

/** Width of the tag card shown for tag chips: wide pictures get the full width, tall ones a
 * narrower card so the picture stays within TAG_CHIP_PREVIEW_MAX_HEIGHT. */
export const TAG_CHIP_DETAIL_WIDTH = 340
export const TAG_CHIP_DETAIL_MIN_WIDTH = 240
const TAG_CHIP_PREVIEW_MAX_HEIGHT = 360
/** A lifted grid card stops growing once its picture is this tall (same cap as the chip card). */
export const CARD_PREVIEW_MAX_HEIGHT = TAG_CHIP_PREVIEW_MAX_HEIGHT

export function tagChipDetailWidth(imageAspectRatio: number | null | undefined): number {
  const ratio = Number(imageAspectRatio) > 0 ? Number(imageAspectRatio) : 1
  return Math.round(Math.min(TAG_CHIP_DETAIL_WIDTH, Math.max(TAG_CHIP_DETAIL_MIN_WIDTH, TAG_CHIP_PREVIEW_MAX_HEIGHT * ratio)))
}

/**
 * Turns the `tagMeta` a chip passes with its context menu into a tag source. Chips pass the tag
 * row itself (id, metaId, name); anything else is ignored.
 */
export function tagDetailSourceFromMenu(tagMeta: unknown, tagId: number | null): TagDetailSource | null {
  if (tagId == null || !tagMeta || typeof tagMeta !== 'object') return null
  const row = tagMeta as {id?: unknown, metaId?: unknown, name?: unknown}
  const metaId = Number(row.metaId)
  if (!Number.isFinite(metaId) || metaId <= 0 || Number(row.id) !== tagId) return null
  return {kind: 'tag', tagId, metaId, label: typeof row.name === 'string' ? row.name : null}
}

/** Screen box of the element a context-menu event came from (the chip itself). */
export function anchorRectFromEvent(event: Event): ContextMenuAnchorRect | null {
  const el = event.currentTarget
  if (!(el instanceof Element)) return null
  const box = el.getBoundingClientRect()
  if (!(box.width > 0) || !(box.height > 0)) return null
  return {left: box.left, top: box.top, width: box.width, height: box.height}
}

const THEME_SURFACE = 'rgb(var(--v-theme-surface))'

/**
 * An opaque background for a card shown over the dimmed page. Some grid views draw the card
 * transparent (the page shows through) and coloured tags use a faint tint; on stage both would let
 * the blurred backdrop through, so the tint goes over the theme surface instead.
 */
export function opaqueCardBackground(computedColor: string | null | undefined): string {
  const match = /^rgba?\(([^)]+)\)$/.exec(String(computedColor ?? '').trim())
  if (!match) return THEME_SURFACE
  const parts = match[1].split(/[\s,/]+/).filter(Boolean)
  const alpha = parts.length >= 4 ? Number.parseFloat(parts[3]) * (parts[3].endsWith('%') ? 0.01 : 1) : 1
  if (!Number.isFinite(alpha) || alpha <= 0) return THEME_SURFACE
  if (alpha >= 1) return String(computedColor).trim()
  return `linear-gradient(${computedColor}, ${computedColor}), ${THEME_SURFACE}`
}

/**
 * Context-menu payload fields that make the menu show a tag's card grown out of the clicked element
 * (search results, home widgets, tabs). Empty when the tag or its category is unknown. Call it while
 * the event is being dispatched: the element is read from `currentTarget`.
 */
export function tagCardMenuFields(
  event: Event,
  tag: {id?: unknown, metaId?: unknown, name?: unknown},
  fallbackMetaId?: unknown,
): {tagMeta: {id: number, metaId: number, name: string}, targetNestedTagId: number, anchorRect: ContextMenuAnchorRect | null} | Record<string, never> {
  const tagId = Number(tag.id)
  const metaId = Number(tag.metaId ?? fallbackMetaId)
  if (!(tagId > 0) || !(metaId > 0)) return {}
  return {
    tagMeta: {id: tagId, metaId, name: typeof tag.name === 'string' ? tag.name : ''},
    targetNestedTagId: tagId,
    anchorRect: anchorRectFromEvent(event),
  }
}
