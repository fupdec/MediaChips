import {describe, expect, it} from 'vitest'
import {resolveSphericalVrMode} from './sphericalVideo'

const stream = (projection: string, stereo?: string, bounds = {}) => ({
  codec_type: 'video',
  width: 640,
  side_data_list: [
    ...(stereo ? [{side_data_type: 'Stereo 3D', type: stereo}] : []),
    {side_data_type: 'Spherical Mapping', projection, ...bounds},
  ],
})

describe('resolveSphericalVrMode', () => {
  it.each([
    ['equirectangular', undefined, {}, '360-mono'],
    ['equirectangular', '2D', {}, '360-mono'],
    ['equirectangular', 'top and bottom', {}, '360-tb'],
    ['half equirectangular', 'side by side', {}, '180-sbs'],
    // As ffprobe reports a VR180 camera file.
    ['tiled equirectangular', 'side by side', {bound_left: 320, bound_right: 319}, '180-sbs'],
    ['tiled equirectangular', 'side by side', {bound_left: 0, bound_right: 0}, '360-sbs'],
    ['tiled equirectangular', undefined, {bound_left: 100, bound_right: 100}, null],
    ['tiled equirectangular', undefined, {}, null],
    ['cubemap', undefined, {}, null],
    ['fisheye', 'side by side', {}, null],
  ])('%s, %s, %o -> %s', (projection, stereo, bounds, mode) => {
    expect(resolveSphericalVrMode(stream(projection, stereo, bounds))).toBe(mode)
  })

  it('does not take rotated or 3D flat video for VR', () => {
    expect(resolveSphericalVrMode(undefined)).toBeNull()
    expect(resolveSphericalVrMode({codec_type: 'video', width: 640})).toBeNull()
    expect(resolveSphericalVrMode({width: 640, side_data_list: [{side_data_type: 'Stereo 3D', type: 'side by side'}]})).toBeNull()
  })
})
