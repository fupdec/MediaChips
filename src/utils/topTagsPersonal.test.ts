import {describe, expect, it} from 'vitest'
import {
  computeCategoryAffinity,
  computePersonalTagScore,
  orderTopTagCategories,
  parseTimestampMs,
  sortTagsByPreset,
} from './topTagsPersonal'

const NOW = Date.UTC(2026, 11, 23, 12, 0, 0)
const DAY = 24 * 60 * 60 * 1000

describe('parseTimestampMs', () => {
  it('parses ms, seconds and ISO strings', () => {
    expect(parseTimestampMs(NOW)).toBe(NOW)
    expect(parseTimestampMs(Math.floor(NOW / 1000))).toBe(Math.floor(NOW / 1000) * 1000)
    expect(parseTimestampMs(new Date(NOW).toISOString())).toBe(NOW)
    expect(parseTimestampMs(null)).toBe(0)
    expect(parseTimestampMs('')).toBe(0)
  })
})

describe('computePersonalTagScore / sortTagsByPreset', () => {
  it('ranks favorite and recently viewed tags above stale low-signal tags', () => {
    const fav = {id: 1, name: 'Fav', favorite: true, views: 2, viewedAt: NOW - 2 * DAY}
    const recent = {id: 2, name: 'Recent', views: 5, viewedAt: NOW - DAY}
    const stale = {id: 3, name: 'Stale', views: 3, viewedAt: NOW - 120 * DAY}
    const untouched = {id: 4, name: 'Untouched', views: 0}

    expect(computePersonalTagScore(fav, NOW)).toBeGreaterThan(computePersonalTagScore(recent, NOW))
    expect(computePersonalTagScore(recent, NOW)).toBeGreaterThan(computePersonalTagScore(stale, NOW))
    expect(computePersonalTagScore(stale, NOW)).toBeGreaterThan(computePersonalTagScore(untouched, NOW))

    const sorted = sortTagsByPreset([untouched, stale, recent, fav], 'personal', undefined, NOW)
    expect(sorted.map((t) => t.id)).toEqual([1, 2, 3, 4])
  })

  it('falls back to category sort when user has no personal signals yet', () => {
    const tags = [
      {id: 1, name: 'Beta', createdAt: 100},
      {id: 2, name: 'Alpha', createdAt: 200},
    ]
    const sorted = sortTagsByPreset(tags, 'personal', {sortBy: 'name', sortDir: 'asc'}, NOW)
    expect(sorted.map((t) => t.name)).toEqual(['Alpha', 'Beta'])
  })

  it('sorts by favorites, recent, views and mediaCount presets', () => {
    const tags = [
      {id: 1, name: 'A', favorite: false, views: 30, viewedAt: NOW - 5 * DAY, mediaCount: 3},
      {id: 2, name: 'B', favorite: true, views: 5, viewedAt: NOW - 10 * DAY, mediaCount: 15},
      {id: 3, name: 'C', favorite: false, views: 10, viewedAt: NOW - DAY, mediaCount: 8},
    ]

    expect(sortTagsByPreset(tags, 'favorites', undefined, NOW).map((t) => t.id)).toEqual([2, 1, 3])
    expect(sortTagsByPreset(tags, 'recent', undefined, NOW).map((t) => t.id)).toEqual([3, 1, 2])
    expect(sortTagsByPreset(tags, 'views', undefined, NOW).map((t) => t.id)).toEqual([1, 3, 2])
    expect(sortTagsByPreset(tags, 'mediaCount', undefined, NOW).map((t) => t.id)).toEqual([2, 3, 1])
  })
})

describe('orderTopTagCategories', () => {
  it('places pinned first, excludes hidden, and ranks remaining by personal affinity', () => {
    const metas = [
      {id: 1, name: 'Actors', order: 0},
      {id: 2, name: 'Genres', order: 1},
      {id: 3, name: 'Studios', order: 2},
      {id: 4, name: 'Hidden', order: 3},
    ]
    const tagsByMetaId = {
      '1': [{id: 11, name: 'A1', views: 1}],
      '2': [{id: 21, name: 'G1', favorite: true, views: 20, viewedAt: NOW - DAY}],
      '3': [{id: 31, name: 'S1', views: 0}],
      '4': [{id: 41, name: 'H1', favorite: true, views: 100}],
    }

    expect(computeCategoryAffinity(tagsByMetaId['2'], NOW)).toBeGreaterThan(
      computeCategoryAffinity(tagsByMetaId['1'], NOW),
    )

    const ordered = orderTopTagCategories(
      metas,
      tagsByMetaId,
      {pinnedMetaIds: [3], hiddenMetaIds: [4]},
      NOW,
    )
    expect(ordered.map((m) => m.id)).toEqual([3, 2, 1])
  })
})
