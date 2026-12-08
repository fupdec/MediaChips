import {describe, expect, it} from 'vitest'
import {movePlaylistItem} from './playlistOrder'

describe('movePlaylistItem', () => {
  it('moves an item to either end while preserving the other items and source array', () => {
    const items = [1, 2, 3, 4]
    expect(movePlaylistItem(items, 2, 'first')).toEqual([3, 1, 2, 4])
    expect(movePlaylistItem(items, 1, 'last')).toEqual([1, 3, 4, 2])
    expect(items).toEqual([1, 2, 3, 4])
  })

  it('handles endpoints, empty playlists and missing items', () => {
    expect(movePlaylistItem([1, 2], 0, 'first')).toEqual([1, 2])
    expect(movePlaylistItem([1, 2], 1, 'last')).toEqual([1, 2])
    expect(movePlaylistItem([], 0, 'first')).toEqual([])
    expect(movePlaylistItem([1], -1, 'last')).toEqual([1])
  })
})
