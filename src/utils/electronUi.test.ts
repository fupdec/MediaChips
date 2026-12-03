import {afterEach, describe, expect, it} from 'vitest'
import {isRealWinElectron, isWinElectronUi, resolveWindowsCaptionStyle} from '@/utils/electronUi'

describe('electronUi', () => {
  const originalUserAgent = navigator.userAgent
  const originalAppInfo = window.appInfo

  afterEach(() => {
    Object.defineProperty(navigator, 'userAgent', {
      configurable: true,
      value: originalUserAgent,
    })
    if (originalAppInfo === undefined) delete window.appInfo
    else window.appInfo = originalAppInfo
  })

  function setUserAgent(ua: string) {
    Object.defineProperty(navigator, 'userAgent', {
      configurable: true,
      value: ua,
    })
  }

  it('detects real Windows Electron', () => {
    setUserAgent('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Electron/42.0.0')
    expect(isRealWinElectron()).toBe(true)
    expect(isWinElectronUi()).toBe(true)
  })

  it('does not treat mac Electron as Windows UI by default', () => {
    setUserAgent('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Electron/42.0.0')
    delete window.appInfo
    expect(isRealWinElectron()).toBe(false)
    expect(isWinElectronUi()).toBe(false)
  })

  it('forces Windows UI on mac Electron when appInfo.forceWinUi is set', () => {
    setUserAgent('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Electron/42.0.0')
    window.appInfo = {
      version: '42',
      node: '22',
      chrome: '120',
      forceWinUi: true,
    }
    expect(isRealWinElectron()).toBe(false)
    expect(isWinElectronUi()).toBe(true)
  })

  describe('resolveWindowsCaptionStyle', () => {
    it('uses the Windows 10 look below build 22000', () => {
      expect(resolveWindowsCaptionStyle('win32', '10.0.19045')).toBe('win10')
    })

    it('uses the Windows 11 look from build 22000', () => {
      expect(resolveWindowsCaptionStyle('win32', '10.0.22000')).toBe('win11')
      expect(resolveWindowsCaptionStyle('win32', '10.0.26100')).toBe('win11')
    })

    it('falls back to the Windows 11 look when the version is unknown or not Windows', () => {
      expect(resolveWindowsCaptionStyle('win32', undefined)).toBe('win11')
      expect(resolveWindowsCaptionStyle('win32', '10.0')).toBe('win11')
      expect(resolveWindowsCaptionStyle('darwin', '15.1.0')).toBe('win11')
      expect(resolveWindowsCaptionStyle(undefined, undefined)).toBe('win11')
    })
  })
})
