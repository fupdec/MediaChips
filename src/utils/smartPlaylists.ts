import type {PagePlaylist} from '@/types/playlists'

/** Playlists known to be empty go apart. One that is still being counted stays with the filled ones. */
export function splitEmptyPlaylists(playlists: PagePlaylist[]): {filled: PagePlaylist[]; empty: PagePlaylist[]} {
  const isEmpty = (playlist: PagePlaylist) => !playlist.countLoading && playlist.count === 0
  return {
    filled: playlists.filter((playlist) => !isEmpty(playlist)),
    empty: playlists.filter(isEmpty),
  }
}
