import {describe, expect, it} from 'vitest'
import {isMpvNativeChromeActive, shouldPreferNativePlayer} from './mpvNativeChrome'

describe('isMpvNativeChromeActive', () => {
  it('never turns on in the main window', () => {
    expect(isMpvNativeChromeActive({
      nativeEngine: true,
      playerActive: true,
      standaloneWindow: false,
    })).toBe(false)
    expect(isMpvNativeChromeActive({
      nativeEngine: true,
      playerActive: false,
      standaloneWindow: false,
    })).toBe(false)
  })

  it('is on for the standalone window while native is in use', () => {
    expect(isMpvNativeChromeActive({
      nativeEngine: true,
      playerActive: false,
      standaloneWindow: true,
    })).toBe(true)
    expect(isMpvNativeChromeActive({
      nativeEngine: true,
      playerActive: true,
      standaloneWindow: true,
    })).toBe(true)
  })

  it('is off without the native engine', () => {
    expect(isMpvNativeChromeActive({
      nativeEngine: false,
      playerActive: true,
      standaloneWindow: true,
    })).toBe(false)
  })
})

describe('shouldPreferNativePlayer', () => {
  it('is only for the separate player window and non-audio', () => {
    expect(shouldPreferNativePlayer({standaloneWindow: true, isAudio: false, isVr: false})).toBe(true)
    expect(shouldPreferNativePlayer({standaloneWindow: true, isAudio: true, isVr: false})).toBe(false)
    expect(shouldPreferNativePlayer({standaloneWindow: false, isAudio: false, isVr: false})).toBe(false)
    expect(shouldPreferNativePlayer({standaloneWindow: true, isAudio: false, isVr: true})).toBe(false)
  })
})
