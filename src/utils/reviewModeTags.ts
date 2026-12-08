import orderBy from 'lodash/orderBy'
import {
  REVIEW_TAG_KEY_LABELS,
  REVIEW_TAG_KEYS,
  type ReviewTagSlot,
  type ReviewTagSlotSource,
} from '@/stores/reviewMode'

type TagLike = {
  id?: number | string | null
  metaId?: number | string | null
  name?: string | null
  favorite?: boolean | number | string | null
  views?: number | null
  color?: string | null
}

export type ReviewTagSuggestion = {
  tagId?: number | string | null
  metaId?: number | string | null
  name?: string | null
  color?: string | null
  count?: number | null
}

export type ReviewTagCandidate = {
  tagId: number
  metaId: number
  name: string
  color?: string | null
  source?: ReviewTagSlotSource
}

function isTruthyFavorite(value: unknown): boolean {
  return value === true || value === 1 || value === '1'
}

function toCandidate(
  tag: ReviewTagSuggestion,
  source?: ReviewTagSlotSource,
  colorByTagId?: Map<number, string | null | undefined>,
): ReviewTagCandidate | null {
  const tagId = Number(tag.tagId)
  const metaId = Number(tag.metaId)
  const name = String(tag.name || '').trim()
  if (!Number.isFinite(tagId) || tagId <= 0) return null
  if (!Number.isFinite(metaId) || metaId <= 0) return null
  if (!name) return null
  return {
    tagId,
    metaId,
    name,
    color: tag.color ?? colorByTagId?.get(tagId) ?? null,
    source,
  }
}

function toReviewTagSlot(tag: ReviewTagCandidate, index: number): ReviewTagSlot {
  const key = REVIEW_TAG_KEYS[index]
  return {
    key,
    label: REVIEW_TAG_KEY_LABELS[key],
    tagId: tag.tagId,
    metaId: tag.metaId,
    name: tag.name,
    color: tag.color ?? null,
    source: tag.source,
  }
}

/**
 * Build up to 9 quick-tag slots from candidates (dedupe by tagId, preserve order).
 * Keys: Q W E R T Y U I O.
 */
export function buildReviewTagSlotsFromCandidates(
  candidates: ReviewTagCandidate[] = [],
): ReviewTagSlot[] {
  const seen = new Set<number>()
  const slots: ReviewTagSlot[] = []
  for (const candidate of candidates) {
    if (seen.has(candidate.tagId)) continue
    if (!candidate.name.trim()) continue
    seen.add(candidate.tagId)
    slots.push(toReviewTagSlot(candidate, slots.length))
    if (slots.length >= REVIEW_TAG_KEYS.length) break
  }
  return slots
}

/**
 * Compose Q–O slots: session-focus tags first, then fill from similar/top.
 */
export function composeReviewTagSlots(options: {
  focus?: ReviewTagCandidate[]
  fill?: ReviewTagCandidate[]
} = {}): ReviewTagSlot[] {
  return buildReviewTagSlotsFromCandidates([
    ...(options.focus || []),
    ...(options.fill || []),
  ])
}

/**
 * Build up to 9 quick-tag slots from similar-media tag suggestions.
 * Keys: Q W E R T Y U I O. Input order is preserved (caller ranks by count).
 */
export function buildReviewTagSlotsFromSuggestions(
  suggestions: ReviewTagSuggestion[] = [],
  options: {
    colorByTagId?: Map<number, string | null | undefined>
    source?: ReviewTagSlotSource
  } = {},
): ReviewTagSlot[] {
  const source = options.source ?? 'similar'
  const candidates = suggestions
    .map((suggestion) => toCandidate(suggestion, source, options.colorByTagId))
    .filter((entry): entry is ReviewTagCandidate => Boolean(entry))
  return buildReviewTagSlotsFromCandidates(candidates)
}

export function suggestionsToCandidates(
  suggestions: ReviewTagSuggestion[] = [],
  options: {
    colorByTagId?: Map<number, string | null | undefined>
    source?: ReviewTagSlotSource
  } = {},
): ReviewTagCandidate[] {
  const source = options.source ?? 'similar'
  return suggestions
    .map((suggestion) => toCandidate(suggestion, source, options.colorByTagId))
    .filter((entry): entry is ReviewTagCandidate => Boolean(entry))
}

/**
 * Build up to 9 quick-tag slots from favorite tags (views desc, then name).
 * Keys: Q W E R T Y U I O.
 */
export function buildReviewTagSlots(tags: TagLike[] = []): ReviewTagSlot[] {
  return buildReviewTagSlotsFromCandidates(favoriteTagCandidates(tags))
}

export function favoriteTagCandidates(tags: TagLike[] = []): ReviewTagCandidate[] {
  const favorites = tags.filter((tag) => {
    const id = Number(tag.id)
    const metaId = Number(tag.metaId)
    return isTruthyFavorite(tag.favorite)
      && Number.isFinite(id) && id > 0
      && Number.isFinite(metaId) && metaId > 0
      && String(tag.name || '').trim()
  })

  const sorted = orderBy(
    favorites,
    [
      (tag) => Number(tag.views) || 0,
      (tag) => String(tag.name || '').toLowerCase(),
    ],
    ['desc', 'asc'],
  )

  return sorted.map((tag) => ({
    tagId: Number(tag.id),
    metaId: Number(tag.metaId),
    name: String(tag.name || '').trim(),
    color: tag.color ?? null,
    source: 'top' as const,
  }))
}

export function findReviewTagSlot(
  slots: ReviewTagSlot[],
  code: string,
): ReviewTagSlot | null {
  return slots.find((slot) => slot.key === code) ?? null
}
