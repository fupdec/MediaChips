import shuffle from 'lodash/shuffle'

/** Only switching shuffle on starts a new order; loop and autoplay must not interrupt the current video. */
export function shouldSkipShuffleReshuffle(newMode: string[], oldMode: string[]) {
  return !newMode.includes('shuffle') || oldMode.includes('shuffle')
}

export function createShuffledPlaylistIndexes(length: number) {
  return shuffle(Array.from({ length }, (_, index) => index))
}

export function promotePlaylistIndex(shuffle: number[], index: number) {
  const next = [...shuffle]
  const position = next.indexOf(index)

  if (position === -1) {
    return next
  }

  next.splice(position, 1)
  next.unshift(index)
  return next
}

/** Indexes after the item at `removed` left the playlist: later items move down by one. */
export function playlistStateAfterRemoval(
  state: {nowPlaying: number; playlistShuffle: number[]},
  removed: number,
) {
  const shift = (index: number) => index > removed ? index - 1 : index
  return {
    nowPlaying: shift(state.nowPlaying),
    playlistShuffle: state.playlistShuffle.filter((index) => index !== removed).map(shift),
  }
}
