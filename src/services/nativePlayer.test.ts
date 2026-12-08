import {afterEach, describe, expect, it, vi} from 'vitest'
import type {MpvBridgeAPI} from '@shared/electron/window'

vi.mock('@/services/mpvMediaElement', () => ({
  createMpvMediaElement: () => document.createElement('video'),
  isMpvMediaElement: () => false,
}))

describe('native player chrome compositing', () => {
  const original = window.mpvAPI
  afterEach(() => {
    window.mpvAPI = original
    document.documentElement.classList.remove('mpv-native-blur')
    vi.resetModules()
  })

  it('clears native blur even when the addon supports it and stale chrome enabled it', async () => {
    const setBlurRegions = vi.fn()
    window.mpvAPI = {
      init: vi.fn().mockResolvedValue({ok: true, blurSupported: true}),
      setBlurRegions,
      destroy: vi.fn().mockResolvedValue(undefined),
    } as unknown as MpvBridgeAPI
    document.documentElement.classList.add('mpv-native-blur')
    const {acquireNativeElement, releaseNativeElement} = await import('./nativePlayer')
    expect(await acquireNativeElement()).toBeInstanceOf(HTMLVideoElement)
    expect(setBlurRegions).toHaveBeenCalledExactlyOnceWith([])
    expect(document.documentElement.classList.contains('mpv-native-blur')).toBe(false)
    releaseNativeElement()
  })
})
