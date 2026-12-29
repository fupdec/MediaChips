import {metadataNumber} from './playerPlaybackResolve'

/** Browsers and probes may round the width of anamorphic video differently. */
const SIZE_TOLERANCE = 2

/**
 * What to correct in a NAS card after its file was opened: the probe may have stored a missing
 * or wrong duration (e.g. 1 s) or frame size. The size is unknown (0) until the first frame.
 */
export function resolveNasMetadataPatch(
  stored: Record<string, unknown>,
  opened: {duration: number; width: number; height: number},
): {duration?: number; width?: number; height?: number} | null {
  if (!Number.isFinite(opened.duration) || opened.duration <= 0) return null
  const patch: {duration?: number; width?: number; height?: number} = {}
  const duration = metadataNumber(stored, 'duration')
  if (!duration || Math.abs(duration - opened.duration) > 1) patch.duration = opened.duration
  if (opened.width > 0 && opened.height > 0
    && (Math.abs((metadataNumber(stored, 'width') || 0) - opened.width) > SIZE_TOLERANCE
      || Math.abs((metadataNumber(stored, 'height') || 0) - opened.height) > SIZE_TOLERANCE)) {
    patch.width = opened.width
    patch.height = opened.height
  }
  return Object.keys(patch).length ? patch : null
}
