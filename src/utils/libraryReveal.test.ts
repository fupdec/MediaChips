import {describe, expect, it} from 'vitest'
import {
  beginLibraryReveal,
  cancelLibraryReveal,
  indexOfMediaId,
  isLibraryRevealCurrent,
  libraryRevealRequest,
  mediaRowIsGone,
  pageForMediaIndex,
  snapshotLibraryView,
} from './libraryReveal'

describe('libraryReveal', () => {
  it('finds a card by id without treating a missing id as the first row', () => {
    expect(indexOfMediaId([4, 8, 12], 8)).toBe(1)
    expect(indexOfMediaId([4, 8, 12], 9)).toBe(-1)
    expect(pageForMediaIndex(0, 20)).toBe(1)
    expect(pageForMediaIndex(20, 20)).toBe(2)
  })

  it('treats a deleted or missing row as gone and keeps a stale jump from winning', () => {
    expect(mediaRowIsGone(null)).toBe(true)
    expect(mediaRowIsGone({id: 3, deletedAt: '2026-01-01'})).toBe(true)
    expect(mediaRowIsGone({id: 3, deletedAt: null})).toBe(false)

    const first = beginLibraryReveal(12, 1)
    const second = beginLibraryReveal(15, 2)
    expect(isLibraryRevealCurrent(first)).toBe(false)
    expect(isLibraryRevealCurrent(second)).toBe(true)
    cancelLibraryReveal(first)
    expect(libraryRevealRequest.value?.mediaId).toBe(15)
    cancelLibraryReveal(second)
    expect(libraryRevealRequest.value).toBeNull()
  })

  it('snapshots filters so an unfiltered open can return', () => {
    const snap = snapshotLibraryView({
      filters: [{param: 'favorite', cond: '=', val: true, active: true} as never],
      filtersJoin: 'or',
      quick: {favorite: true, addedDays: 30},
      listScopeIds: [1, 2],
      find_duplicates: true,
    })
    expect(snap.filtersJoin).toBe('or')
    expect(snap.quick.favorite).toBe(true)
    expect(snap.quick.addedDays).toBe(30)
    expect(snap.listScopeIds).toEqual([1, 2])
    expect(snap.findDuplicates).toBe(true)
  })
})
