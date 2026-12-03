import {describe, expect, it} from 'vitest'
import {createPlaybackProgressWatch} from './playbackProgressWatch'

const at = (currentTime: number, extra: Partial<{paused: boolean, seeking: boolean, src: string}> = {}) => ({
  currentTime, paused: false, seeking: false, src: 'a', ...extra,
})

describe('createPlaybackProgressWatch', () => {
  it('reports progress once the position moves during playback', () => {
    const watch = createPlaybackProgressWatch()
    expect(watch.sample(at(10))).toBe(false)
    expect(watch.sample(at(10.02))).toBe(false)
    expect(watch.sample(at(10.3))).toBe(true)
  })

  it('ignores a standing position (real stall)', () => {
    const watch = createPlaybackProgressWatch()
    watch.sample(at(5))
    expect(watch.sample(at(5))).toBe(false)
    expect(watch.sample(at(5.05))).toBe(false)
  })

  it('does not count the jump of a seek as playback', () => {
    const watch = createPlaybackProgressWatch()
    watch.sample(at(5))
    expect(watch.sample(at(60, {seeking: true}))).toBe(false)
    expect(watch.sample(at(60))).toBe(false)
    expect(watch.sample(at(60.4))).toBe(true)
  })

  it('does not count a jump after reset', () => {
    const watch = createPlaybackProgressWatch()
    watch.sample(at(5))
    watch.reset()
    expect(watch.sample(at(90))).toBe(false)
    expect(watch.sample(at(90.5))).toBe(true)
  })

  it('ignores paused samples and a backwards move', () => {
    const watch = createPlaybackProgressWatch()
    watch.sample(at(5))
    expect(watch.sample(at(8, {paused: true}))).toBe(false)
    expect(watch.sample(at(8))).toBe(false)
    expect(watch.sample(at(3))).toBe(false)
    expect(watch.sample(at(3.5))).toBe(true)
  })

  it('starts over on a new source (live chunk switch)', () => {
    const watch = createPlaybackProgressWatch()
    watch.sample(at(5))
    expect(watch.sample(at(5.5, {src: 'b'}))).toBe(false)
    expect(watch.sample(at(6, {src: 'b'}))).toBe(true)
  })
})
