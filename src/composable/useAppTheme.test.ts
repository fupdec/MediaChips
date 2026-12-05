import {afterEach, describe, expect, it, vi} from 'vitest'
import {watchSystemColorScheme} from './useAppTheme'

function mockMatchMedia() {
  const listeners = new Set<() => void>()
  const media = {
    matches: false,
    addEventListener: vi.fn((_type: string, cb: () => void) => listeners.add(cb)),
    removeEventListener: vi.fn((_type: string, cb: () => void) => listeners.delete(cb)),
  }
  vi.stubGlobal('matchMedia', vi.fn(() => media))
  return {media, fire: () => listeners.forEach(cb => cb()), listeners}
}

describe('watchSystemColorScheme', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('calls back when the OS color scheme changes and stops after cleanup', () => {
    const {fire, listeners} = mockMatchMedia()
    const onChange = vi.fn()

    const stop = watchSystemColorScheme(onChange)
    fire()
    expect(onChange).toHaveBeenCalledTimes(1)

    stop()
    expect(listeners.size).toBe(0)
    fire()
    expect(onChange).toHaveBeenCalledTimes(1)
  })

  it('is a no-op when matchMedia is unavailable', () => {
    vi.stubGlobal('matchMedia', undefined)
    const stop = watchSystemColorScheme(vi.fn())
    expect(() => stop()).not.toThrow()
  })
})
