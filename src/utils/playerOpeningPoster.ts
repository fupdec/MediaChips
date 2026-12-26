import {isThumbUnavailable} from '@/utils/thumbSource'

export type PlayerOpeningPosterReveal = {
  src: string
  readyState: number
  seeking: boolean
  webVideoLoading: boolean
  playbackError: boolean
}

/** Current source URL. HTML `src` after `removeAttribute` can fall back to the page URL. */
export function readPlayerOpeningSrc(el: {
  src?: string
  isMpv?: boolean
  getAttribute?: (name: string) => string | null
} | null | undefined): string {
  if (!el) return ''
  if (el.isMpv) return el.src || ''
  return el.getAttribute?.('src') || ''
}

/** Playlist / library thumb of the file that is opening, never a leftover URL from the previous item. */
export function resolvePlayerOpeningPosterUrl(input: {
  audio: boolean
  playlistThumb?: string | null
  mediaId?: number | null
  resolveThumb?: (mediaId: number) => string | null | undefined
}): string | undefined {
  if (input.audio) return undefined
  if (input.playlistThumb && !isThumbUnavailable(input.playlistThumb)) return input.playlistThumb
  const mediaId = Number(input.mediaId)
  if (!Number.isFinite(mediaId) || mediaId <= 0) return undefined
  return input.resolveThumb?.(mediaId) || undefined
}

/**
 * Tracks one open: the previous file may still emit `playing` / `loadeddata`, and a
 * stream can take longer than a few seconds to attach. Reveal only after this open
 * has dropped or replaced the old `src` and the new source has a frame.
 */
export function createPlayerOpeningPosterGate() {
  let srcAtOpen = ''
  let sourceReset = true

  return {
    begin(src: string) {
      srcAtOpen = src || ''
      sourceReset = !srcAtOpen
    },
    noteSrc(src: string) {
      if (!src || src !== srcAtOpen) sourceReset = true
    },
    canReveal(input: PlayerOpeningPosterReveal) {
      if (input.playbackError) return true
      if (!sourceReset || !input.src || input.webVideoLoading || input.seeking) return false
      return input.readyState >= 2
    },
  }
}
