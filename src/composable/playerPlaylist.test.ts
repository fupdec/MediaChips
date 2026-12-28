import {describe, it, expect} from 'vitest'
import {
  createShuffledPlaylistIndexes,
  playlistStateAfterRemoval,
  promotePlaylistIndex,
  shouldSkipShuffleReshuffle,
} from '@/composable/playerPlaylist'

describe('playerPlaylist', () => {
  it('reshuffles only when shuffle is switched on', () => {
    expect(shouldSkipShuffleReshuffle(['autoplay', 'shuffle'], ['autoplay'])).toBe(false)
    expect(shouldSkipShuffleReshuffle(['loop'], ['shuffle'])).toBe(true)
    expect(shouldSkipShuffleReshuffle(['shuffle', 'loop'], ['shuffle'])).toBe(true)
    expect(shouldSkipShuffleReshuffle(['autoplay', 'loop'], ['autoplay'])).toBe(true)
  })

  it('moves the current item and the shuffle order down after an earlier item is removed', () => {
    expect(playlistStateAfterRemoval({nowPlaying: 2, playlistShuffle: [3, 1, 0, 2]}, 1))
      .toEqual({nowPlaying: 1, playlistShuffle: [2, 0, 1]})
    expect(playlistStateAfterRemoval({nowPlaying: 0, playlistShuffle: []}, 1))
      .toEqual({nowPlaying: 0, playlistShuffle: []})
  })

  it('creates shuffled playlist indexes', () => {
    const indexes = createShuffledPlaylistIndexes(4)
    expect(indexes).toHaveLength(4)
    expect(indexes.sort()).toEqual([0, 1, 2, 3])
  })

  it('promotes selected index to front of shuffle order', () => {
    expect(promotePlaylistIndex([2, 0, 1], 1)).toEqual([1, 2, 0])
    expect(promotePlaylistIndex([0, 1, 2], 0)).toEqual([0, 1, 2])
  })
})
