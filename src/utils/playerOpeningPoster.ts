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

/** Identifies the video behind a playlist item: clips and marks of one file share its picture. */
export function playerPictureKey(item: {id?: number | null; path?: string | null} | null | undefined): string {
  if (!item) return ''
  const id = Number(item.id)
  return id > 0 ? `id:${id}` : item.path ? `path:${item.path}` : ''
}

const HELD_FRAME_MAX_SIDE = 1920

/** Copy the frame on screen; false when the element has none. The canvas is only shown, never read back. */
export function drawHeldFrame(canvas: HTMLCanvasElement | null, video: HTMLVideoElement | null | undefined): boolean {
  if (!canvas || !video || video.readyState < 2 || !video.videoWidth || !video.videoHeight) return false
  const scale = Math.min(1, HELD_FRAME_MAX_SIDE / Math.max(video.videoWidth, video.videoHeight))
  try {
    canvas.width = Math.max(1, Math.round(video.videoWidth * scale))
    canvas.height = Math.max(1, Math.round(video.videoHeight * scale))
    const context = canvas.getContext('2d')
    if (!context) return false
    context.drawImage(video, 0, 0, canvas.width, canvas.height)
    return true
  } catch {
    return false
  }
}
