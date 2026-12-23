import orderBy from 'lodash/orderBy'
import {sortTagsByCategoryPreference} from '@/utils/metaSort'
import type {TopTagsSortPreset, TopTagsWidgetConfig} from '@/utils/homeWidgets'

export interface PersonalTagCandidate {
  id?: number
  name?: string
  favorite?: boolean | number
  views?: number
  viewedAt?: string | number
  rating?: number
  mediaCount?: number
  numberOfMedia?: number
  assignmentCount?: number
  createdAt?: string | number
  updatedAt?: string | number
  [key: string]: unknown
}

export interface PersonalMetaCandidate {
  id: number | string
  name?: string
  order?: number
  [key: string]: unknown
}

const DAY_MS = 24 * 60 * 60 * 1000
const RECENCY_HALF_LIFE_DAYS = 14

export function parseTimestampMs(value: unknown): number {
  if (value == null || value === '') return 0
  if (typeof value === 'number') {
    if (!Number.isFinite(value) || value <= 0) return 0
    // Treat 10-digit epoch timestamps as seconds.
    return value < 1e12 ? value * 1000 : value
  }
  const asNum = Number(value)
  if (Number.isFinite(asNum) && asNum > 0) {
    return asNum < 1e12 ? asNum * 1000 : asNum
  }
  const parsed = Date.parse(String(value))
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 0
}

export function getTagMediaCount(tag: PersonalTagCandidate): number {
  return Number(tag.mediaCount ?? tag.numberOfMedia ?? tag.assignmentCount) || 0
}

/**
 * Personal affinity score for a tag based on the user's own signals:
 * favorites, recency of views, view frequency (log-dampened), and rating.
 */
export function computePersonalTagScore(
  tag: PersonalTagCandidate,
  nowMs: number = Date.now(),
): number {
  let score = 0

  if (tag.favorite) {
    score += 40
  }

  const views = Math.max(0, Number(tag.views) || 0)
  if (views > 0) {
    score += Math.log1p(views) * 10
  }

  const viewedMs = parseTimestampMs(tag.viewedAt)
  if (viewedMs > 0) {
    const ageDays = Math.max(0, (nowMs - viewedMs) / DAY_MS)
    score += 35 * Math.exp(-ageDays / RECENCY_HALF_LIFE_DAYS)
  }

  const rating = Math.max(0, Number(tag.rating) || 0)
  if (rating > 0) {
    score += Math.min(rating, 10) * 3
  }

  return score
}

export function hasPersonalTagSignals(tags: PersonalTagCandidate[]): boolean {
  return tags.some((tag) => (
    Boolean(tag.favorite)
    || (Number(tag.views) || 0) > 0
    || parseTimestampMs(tag.viewedAt) > 0
    || (Number(tag.rating) || 0) > 0
  ))
}

export function sortTagsByPreset<T extends PersonalTagCandidate>(
  tags: T[],
  preset: TopTagsSortPreset,
  categorySort?: {sortBy?: string | null; sortDir?: string | null},
  nowMs: number = Date.now(),
): T[] {
  switch (preset) {
    case 'personal': {
      if (!hasPersonalTagSignals(tags)) {
        return sortTagsByCategoryPreference(
          tags,
          categorySort?.sortBy || 'createdAt',
          categorySort?.sortDir || 'asc',
        )
      }
      return orderBy(
        tags,
        [
          (tag) => computePersonalTagScore(tag, nowMs),
          (tag) => Number(tag.views) || 0,
          (tag) => String(tag.name || '').toLowerCase(),
        ],
        ['desc', 'desc', 'asc'],
      )
    }
    case 'favorites':
      return orderBy(
        tags,
        [
          (tag) => (tag.favorite ? 1 : 0),
          (tag) => computePersonalTagScore(tag, nowMs),
          (tag) => String(tag.name || '').toLowerCase(),
        ],
        ['desc', 'desc', 'asc'],
      )
    case 'recent':
      return orderBy(
        tags,
        [
          (tag) => parseTimestampMs(tag.viewedAt),
          (tag) => Number(tag.views) || 0,
          (tag) => String(tag.name || '').toLowerCase(),
        ],
        ['desc', 'desc', 'asc'],
      )
    case 'views':
      return orderBy(
        tags,
        [
          (tag) => Number(tag.views) || 0,
          (tag) => String(tag.name || '').toLowerCase(),
        ],
        ['desc', 'asc'],
      )
    case 'mediaCount':
      return orderBy(
        tags,
        [
          (tag) => getTagMediaCount(tag),
          (tag) => String(tag.name || '').toLowerCase(),
        ],
        ['desc', 'asc'],
      )
    case 'category':
    default:
      return sortTagsByCategoryPreference(
        tags,
        categorySort?.sortBy || 'createdAt',
        categorySort?.sortDir || 'asc',
      )
  }
}

/** Sum of top-5 personal tag scores in a category: measures how active the user is in it. */
export function computeCategoryAffinity(
  tags: PersonalTagCandidate[],
  nowMs: number = Date.now(),
): number {
  if (!tags.length) return 0
  const scores = tags
    .map((tag) => computePersonalTagScore(tag, nowMs))
    .filter((score) => score > 0)
    .sort((a, b) => b - a)
    .slice(0, 5)
  return scores.reduce((sum, score) => sum + score, 0)
}

/**
 * Orders visible categories for the Home top-tags widget:
 * 1. Excludes hidden categories
 * 2. Pinned categories first (in the user's pinned order)
 * 3. Remaining categories ranked by the user's personal affinity, falling back to menu order
 */
export function orderTopTagCategories<M extends PersonalMetaCandidate>(
  metas: M[],
  tagsByMetaId: Record<string, PersonalTagCandidate[]>,
  config: Pick<TopTagsWidgetConfig, 'pinnedMetaIds' | 'hiddenMetaIds'>,
  nowMs: number = Date.now(),
): M[] {
  const hiddenSet = new Set(config.hiddenMetaIds.map((id) => Number(id)))
  const visible = metas.filter((meta) => !hiddenSet.has(Number(meta.id)))

  const pinnedRank = new Map<number, number>()
  config.pinnedMetaIds.forEach((id, index) => {
    pinnedRank.set(Number(id), index)
  })

  const pinned: M[] = []
  const unpinned: M[] = []
  for (const meta of visible) {
    if (pinnedRank.has(Number(meta.id))) {
      pinned.push(meta)
    } else {
      unpinned.push(meta)
    }
  }

  pinned.sort((a, b) => (pinnedRank.get(Number(a.id)) ?? 0) - (pinnedRank.get(Number(b.id)) ?? 0))

  const affinityById = new Map<number, number>()
  for (const meta of unpinned) {
    const id = Number(meta.id)
    affinityById.set(id, computeCategoryAffinity(tagsByMetaId[String(meta.id)] || [], nowMs))
  }

  const orderedUnpinned = orderBy(
    unpinned,
    [
      (meta) => affinityById.get(Number(meta.id)) ?? 0,
      (meta) => meta.order ?? 0,
      (meta) => String(meta.name || '').toLowerCase(),
    ],
    ['desc', 'asc', 'asc'],
  )

  return [...pinned, ...orderedUnpinned]
}
