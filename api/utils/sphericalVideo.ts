import type {VrMode} from '../../shared/vrMode'
import type {FfprobeStream} from './ffprobeMath'

type SideData = Record<string, unknown>

const STEREO_LAYOUTS: Record<string, 'sbs' | 'tb'> = {
  'side by side': 'sbs',
  'top and bottom': 'tb',
}

/** Share of the full 360° covered by the frame, from the cropping ffprobe reports in pixels. */
function horizontalCoverage(stream: FfprobeStream, spherical: SideData): number {
  const width = Number(stream.width)
  const cropped = Number(spherical.bound_left) + Number(spherical.bound_right)
  return width > 0 && cropped >= 0 ? width / (width + cropped) : 0
}

/**
 * VR projection written into the file (Spherical Video V1/V2, Matroska Projection). Null when there is none
 * or the player cannot draw it (cubemap, fisheye, partial panoramas).
 */
export function resolveSphericalVrMode(stream: FfprobeStream | undefined): VrMode | null {
  const sideData = Array.isArray(stream?.side_data_list) ? stream.side_data_list as SideData[] : []
  const spherical = sideData.find(item => item?.side_data_type === 'Spherical Mapping')
  if (!stream || !spherical) return null
  const stereo = sideData.find(item => item?.side_data_type === 'Stereo 3D')
  const layout = STEREO_LAYOUTS[String(stereo?.type)] ?? 'mono'

  if (spherical.projection === 'equirectangular') return `360-${layout}`
  if (spherical.projection === 'half equirectangular') return `180-${layout}`
  if (spherical.projection !== 'tiled equirectangular') return null
  const coverage = horizontalCoverage(stream, spherical)
  if (Math.abs(coverage - 0.5) < 0.02) return `180-${layout}`
  return coverage > 0.98 ? `360-${layout}` : null
}
