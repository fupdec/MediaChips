/** Portrait (and near-portrait) thumbs letterbox better than a crushing center-crop. */
export const PLAYLIST_COLLAGE_PORTRAIT_ASPECT = 0.95

export type PlaylistCollageFit = 'cover' | 'contain'

/**
 * How a playlist collage cell should paint a thumb.
 * Landscape / near-square: crop to fill. Portrait: show the full frame (blur behind).
 */
export function playlistCollageFit(aspectRatio: number): PlaylistCollageFit {
  if (!Number.isFinite(aspectRatio) || aspectRatio <= 0) return 'cover'
  return aspectRatio < PLAYLIST_COLLAGE_PORTRAIT_ASPECT ? 'contain' : 'cover'
}
