import {describe, expect, it} from 'vitest'
import {
  PLAYER_VR_MODES,
  dragVrView,
  isVrActive,
  parseVrMode,
  vrDirectionToUv,
  vrFov,
  vrModeForCoverage,
  vrViewMatrix,
  wheelVrZoom,
  type PlayerVrProjection,
} from './playerVr'

const mono180: PlayerVrProjection = {coverage: 180, layout: 'mono'}
const mono360: PlayerVrProjection = {coverage: 360, layout: 'mono'}
/** Frame point in the middle of the screen for a view. */
const centre = (yaw: number, pitch: number, projection: PlayerVrProjection) =>
  vrDirectionToUv(vrViewMatrix({yaw, pitch}).slice(6).map(value => -value), projection)

function expectUv(actual: [number, number] | null, expected: [number, number]) {
  expect(actual).not.toBeNull()
  expect(actual![0]).toBeCloseTo(expected[0], 9)
  expect(actual![1]).toBeCloseTo(expected[1], 9)
}

describe('playerVr', () => {
  it('maps the view direction to the matching point of the frame', () => {
    expectUv(centre(0, 0, mono180), [0.5, 0.5])
    expectUv(centre(45, 0, mono180), [0.75, 0.5])
    expectUv(centre(90, 0, mono360), [0.75, 0.5])
    expectUv(centre(0, 45, mono180), [0.5, 0.25])
    expectUv(centre(30, 45, mono180), [0.5 + 30 / 180, 0.25])
  })

  it('has no picture behind a 180 degree video', () => {
    expect(centre(120, 0, mono180)).toBeNull()
    expect(centre(120, 0, mono360)).not.toBeNull()
  })

  it('shows one eye of a stereo frame', () => {
    expectUv(centre(0, 0, {coverage: 180, layout: 'sbs'}), [0.25, 0.5])
    expectUv(centre(0, 0, {coverage: 360, layout: 'tb'}), [0.5, 0.25])
  })

  it('parses every mode', () => {
    expect(PLAYER_VR_MODES.map(parseVrMode).filter(Boolean)).toHaveLength(6)
    expect(parseVrMode('off')).toBeNull()
    expect(parseVrMode(vrModeForCoverage(180))).toEqual({coverage: 180, layout: 'sbs'})
    expect(parseVrMode(vrModeForCoverage(360))).toEqual({coverage: 360, layout: 'mono'})
  })

  it('is active only over HTML5 video', () => {
    expect(isVrActive({vrMode: '180-sbs'})).toBe(true)
    expect(isVrActive({vrMode: 'off'})).toBe(false)
    expect(isVrActive({})).toBe(false)
    expect(isVrActive({vrMode: '180-sbs', nativeEngine: true})).toBe(false)
    expect(isVrActive({vrMode: '180-sbs', isAudioMode: true})).toBe(false)
  })

  it('drags the picture with the pointer and stops at the edges', () => {
    const start = {yaw: 0, pitch: 0}
    const moved = dragVrView(start, 100, 50, 900, 1, 180)
    expect(moved.yaw).toBeCloseTo(-10)
    expect(moved.pitch).toBeCloseTo(5)
    expect(dragVrView(start, -9000, 9000, 900, 1, 180)).toEqual({yaw: 90, pitch: 90})
    expect(dragVrView({yaw: 175, pitch: 0}, -100, 0, 900, 1, 360).yaw).toBeCloseTo(-175)
    expect(Math.abs(dragVrView(start, 100, 0, 900, 4, 180).yaw)).toBeLessThan(10)
  })

  it('keeps small wheel steps and the zoom limits', () => {
    expect(vrFov(1)).toBeCloseTo(90)
    expect(vrFov(2)).toBeLessThan(60)
    expect(wheelVrZoom(2, {deltaY: -1, deltaMode: 0})).toBeGreaterThan(2)
    expect(wheelVrZoom(1, {deltaY: 100, deltaMode: 0})).toBe(1)
    expect(wheelVrZoom(4, {deltaY: -100, deltaMode: 0})).toBe(4)
    expect(wheelVrZoom(2, {deltaY: -3, deltaMode: 1})).toBeCloseTo(wheelVrZoom(2, {deltaY: -48, deltaMode: 0}))
  })
})
