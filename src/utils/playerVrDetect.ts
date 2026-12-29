import type {PlayerVrLayout, PlayerVrMode} from './playerVr'

/** What is known about a video before it opens. */
export interface VrDetectMedia {
  id: number
  name?: string
  path?: string
  width?: number | null
  height?: number | null
}

/** Projection read from the file itself, see `resolveSphericalVrMode` on the server. */
export interface DetectedVrMode {
  id: number
  mode: PlayerVrMode
}

const LAYOUTS: Record<string, PlayerVrLayout> = {
  sbs: 'sbs', hsbs: 'sbs', fsbs: 'sbs', lr: 'sbs', '3dh': 'sbs',
  tb: 'tb', ou: 'tb', htb: 'tb', hou: 'tb', '3dv': 'tb',
  mono: 'mono',
}
const LAYOUT = Object.keys(LAYOUTS).join('|')
/** Say "stereo" on their own; the others are also ordinary words or initials ("ou", "lr"). */
const CLEAR_LAYOUTS = new Set(['sbs', 'hsbs', 'fsbs', '3dh', '3dv'])
/** The player draws only the equirectangular projection. */
const FISHEYE = /^(fisheye\d*|mkx\d+|vrca\d+|rf52)$/
const ANGLE_WITH_LAYOUT = new RegExp(`^(?:(180|360)(${LAYOUT})|(${LAYOUT})(180|360))$`)
/** How far a layout may stand from the angle: "180_LR", "LR_180", "180_8K_LR". */
const LAYOUT_DISTANCE = 2
/** Below this a 2:1 frame is hardly a VR video. */
const MIN_VR_WIDTH = 2800

function fileName(path: string | undefined): string {
  const name = String(path || '').split(/[\\/]/).pop() || ''
  let decoded = name
  // Paths of remote sources are URL-encoded.
  try { decoded = decodeURIComponent(name) } catch { /* a local name with a plain "%" */ }
  return decoded.replace(/\.[a-z0-9]{2,5}$/i, '')
}

const isVrShaped = ({width, height}: Pick<VrDetectMedia, 'width' | 'height'>) =>
  Number(width) >= MIN_VR_WIDTH && Math.abs(Number(width) / Number(height) - 2) < 0.04

/**
 * VR projection by the marks used in file names. "180" or "360" alone proves nothing (360p, dates, ids),
 * so an angle needs a layout next to it or a "VR" in the name.
 */
export function detectVrModeFromName(name: string, frame: Pick<VrDetectMedia, 'width' | 'height'> = {}): PlayerVrMode | null {
  const tokens = name.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean)
  if (tokens.some(token => FISHEYE.test(token))) return null

  let angle: '180' | '360' | null = null
  let angleIndex = -1
  let layout: PlayerVrLayout | null = null
  let certain = false
  let hasVr = false
  tokens.forEach((token, index) => {
    const combined = ANGLE_WITH_LAYOUT.exec(token)
    // The first number of "180x180" and "360x180" is the horizontal angle.
    const own = /^(?:vr(180|360)|(180|360)vr|(180|360)x180)$/.exec(token)
    const found = combined ? combined[1] || combined[4] : own ? own[1] || own[2] || own[3] : null
    if (found) {
      if (!certain) {
        angle = found as '180' | '360'
        angleIndex = index
      }
      certain = true
      if (combined) layout ??= LAYOUTS[combined[2] || combined[3]]
    } else if (token === 'vr') {
      hasVr = true
    }
  })

  const isLayoutNear = (index: number) => tokens
    .some((token, at) => token in LAYOUTS && Math.abs(at - index) <= LAYOUT_DISTANCE)
  if (!angle) {
    const plain = tokens.flatMap((token, index) => token === '180' || token === '360' ? [index] : [])
    // "VR 360 … 180 LR": prefer the number that has the layout next to it.
    const index = plain.find(isLayoutNear) ?? (hasVr ? plain[0] : undefined)
    if (index !== undefined) {
      angle = tokens[index] as '180' | '360'
      angleIndex = index
    }
  }
  if (!layout) {
    const near = angleIndex >= 0 ? angleIndex : tokens.indexOf('vr')
    const token = tokens.find((item, at) => item in LAYOUTS
      && (CLEAR_LAYOUTS.has(item) || (near >= 0 && Math.abs(at - near) <= LAYOUT_DISTANCE)))
    layout = token ? LAYOUTS[token] : null
  }

  if (angle) return `${angle}-${layout ?? (angle === '180' ? 'sbs' : 'mono')}`
  if (hasVr && layout === 'sbs') return '180-sbs'
  if (hasVr && layout === 'tb') return '360-tb'
  // Studios put VR into their names ("WankzVR"); the frame of two square eyes confirms it.
  if (tokens.some(token => token.startsWith('vr') || token.endsWith('vr')) && isVrShaped(frame)) return '180-sbs'
  return null
}

/** Projection to start with when the user has not chosen one: the file's own metadata, then its name. */
export function automaticVrMode(media: VrDetectMedia | null | undefined, detected: DetectedVrMode | null): PlayerVrMode {
  if (!media) return 'off'
  if (detected?.id === media.id) return detected.mode
  return detectVrModeFromName(fileName(media.path), media)
    ?? detectVrModeFromName(media.name || '', media)
    ?? 'off'
}
