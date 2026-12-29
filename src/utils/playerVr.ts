import {VR_MODES, type VrMode} from '@shared/vrMode'
import {PLAYER_ZOOM_MAX, PLAYER_ZOOM_MIN} from './playerZoom'

export const PLAYER_VR_MODES = VR_MODES
export type PlayerVrMode = VrMode
export const PLAYER_VR_COVERAGES = [180, 360] as const
export type PlayerVrCoverage = typeof PLAYER_VR_COVERAGES[number]
export const PLAYER_VR_LAYOUTS = ['mono', 'sbs', 'tb'] as const
export type PlayerVrLayout = typeof PLAYER_VR_LAYOUTS[number]

export interface PlayerVrProjection {
  coverage: PlayerVrCoverage
  layout: PlayerVrLayout
}

/** Where the viewer looks, in degrees: positive yaw is right, positive pitch is up. */
export interface PlayerVrView {
  yaw: number
  pitch: number
}

/** Vertical angle on screen at zoom 1. */
export const PLAYER_VR_FOV = 90
const RAD = Math.PI / 180

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value))

export function parseVrMode(mode: PlayerVrMode): PlayerVrProjection | null {
  if (mode === 'off') return null
  const [coverage, layout] = mode.split('-')
  return {coverage: Number(coverage) as PlayerVrCoverage, layout: layout as PlayerVrLayout}
}

/** Picking an angle first starts from the layout most such files use. */
export function vrModeForCoverage(coverage: PlayerVrCoverage): PlayerVrMode {
  return coverage === 180 ? '180-sbs' : '360-mono'
}

/** VR is drawn over the HTML5 video only: mpv renders outside the page. */
export function isVrActive(store: {vrMode?: PlayerVrMode; nativeEngine?: boolean; isAudioMode?: boolean}): boolean {
  return Boolean(store.vrMode) && store.vrMode !== 'off' && !store.nativeEngine && !store.isAudioMode
}

/** Vertical field of view for the player's ordinary zoom, so 200% makes things twice as big. */
export function vrFov(zoom: number): number {
  return 2 * Math.atan(Math.tan(PLAYER_VR_FOV * RAD / 2) / Math.max(PLAYER_ZOOM_MIN, zoom)) / RAD
}

/** View after dragging by dx/dy CSS pixels: the picture follows the pointer. */
export function dragVrView(
  view: PlayerVrView, dx: number, dy: number, height: number, zoom: number, coverage: PlayerVrCoverage,
): PlayerVrView {
  const degreesPerPixel = vrFov(zoom) / Math.max(1, height)
  const yaw = view.yaw - dx * degreesPerPixel
  return {
    // A 180° video has nothing behind the viewer; a 360° one turns endlessly.
    yaw: coverage === 180 ? clamp(yaw, -90, 90) : ((yaw + 180) % 360 + 360) % 360 - 180,
    pitch: clamp(view.pitch + dy * degreesPerPixel, -90, 90),
  }
}

/** Not rounded, unlike clampZoom: a trackpad sends many steps smaller than one percent. */
export function wheelVrZoom(zoom: number, event: Pick<WheelEvent, 'deltaY' | 'deltaMode'>): number {
  // Firefox reports lines instead of pixels.
  const pixels = event.deltaMode === 1 ? event.deltaY * 16 : event.deltaY
  return clamp(zoom * Math.exp(-clamp(pixels, -200, 200) * 0.002), PLAYER_ZOOM_MIN, PLAYER_ZOOM_MAX)
}

/** Column-major 3x3 matrix (WebGL order). The camera looks along -Z, +X is right, +Y is up. */
export function vrViewMatrix({yaw, pitch}: PlayerVrView): number[] {
  const cy = Math.cos(yaw * RAD), sy = Math.sin(yaw * RAD)
  const cp = Math.cos(pitch * RAD), sp = Math.sin(pitch * RAD)
  return [
    cy, 0, sy,
    -sy * sp, cp, cy * sp,
    -sy * cp, -sp, cy * cp,
  ]
}

/** Part of the frame shown to the viewer (the left eye): [x, y, width, height], 0..1 from the top left. */
export function vrEyeRect(layout: PlayerVrLayout): [number, number, number, number] {
  if (layout === 'sbs') return [0, 0, 0.5, 1]
  if (layout === 'tb') return [0, 0, 1, 0.5]
  return [0, 0, 1, 1]
}

/** TypeScript twin of the shader's direction -> frame lookup, for tests. Null means outside the picture. */
export function vrDirectionToUv(
  [x, y, z]: readonly number[], {coverage, layout}: PlayerVrProjection,
): [number, number] | null {
  const u = Math.atan2(x, -z) / (coverage * RAD) + 0.5
  const v = 0.5 - Math.asin(clamp(y, -1, 1)) / Math.PI
  if (u < 0 || u > 1) return null
  const rect = vrEyeRect(layout)
  return [rect[0] + u * rect[2], rect[1] + v * rect[3]]
}
