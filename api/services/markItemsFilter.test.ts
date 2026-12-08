import {describe, expect, it} from 'vitest'
import {
  compareMarksForSort,
  matchesMarkSearch,
  matchesMarkTypeFilter,
  sortMarksList,
} from './markItemsFilter'

describe('markItemsFilter', () => {
  it('filters by type and search', () => {
    expect(matchesMarkTypeFilter({type: 'favorite'} as never, ['favorite'])).toBe(true)
    expect(matchesMarkTypeFilter({
      type: 'meta',
      tag: {metaId: 3},
    } as never, [3])).toBe(true)
    expect(matchesMarkTypeFilter({type: 'bookmark'} as never, [])).toBe(false)
    expect(matchesMarkTypeFilter({
      type: 'bookmark',
      icon: 'bookmark',
    } as never, ['bookmark'])).toBe(true)
    expect(matchesMarkTypeFilter({
      type: 'bookmark',
      icon: 'movie-open-outline',
    } as never, ['bookmark'])).toBe(false)
    expect(matchesMarkTypeFilter({
      type: 'bookmark',
      icon: 'movie-open-outline',
    } as never, ['chapter'])).toBe(true)

    expect(matchesMarkSearch({
      text: 'Hello',
      media: {name: 'Clip'},
    } as never, 'clip')).toBe(true)
    expect(matchesMarkSearch({text: 'Hello'} as never, 'zzz')).toBe(false)
  })

  it('searches and sorts by the API media relation', () => {
    const items = [
      {id: 1, media: {name: 'Zulu'}},
      {id: 2, media: {basename: 'Alpha.mp4'}},
      {id: 3, media: null},
    ]
    expect(matchesMarkSearch(items[1], 'alpha')).toBe(true)
    expect(matchesMarkSearch(items[2], 'alpha')).toBe(false)
    expect(sortMarksList(items, 'videoName', 'asc').map((item) => item.id)).toEqual([3, 2, 1])
  })

  it('sorts by time and supports shuffle callback', () => {
    const items = [
      {id: 2, time: 10},
      {id: 1, time: 5},
    ] as never[]
    expect(sortMarksList(items, 'time', 'asc').map((m) => m.id)).toEqual([1, 2])
    expect(compareMarksForSort(items[0], items[1], 'time', 'desc')).toBeLessThan(0)
    expect(sortMarksList(items, 'shuffle', 'asc', (list) => [...list].reverse()).map((m) => m.id))
      .toEqual([1, 2])
  })
})
