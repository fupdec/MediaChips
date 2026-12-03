import {describe, it, expect} from 'vitest'
import {detectAppPlatform, detectOs, platformClasses} from '@/composable/useAppPlatform'

const UA = {
  electronWin: 'mozilla/5.0 (windows nt 10.0; win64; x64) applewebkit/537.36 electron/28.0.0',
  electronMac: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Electron/28.0.0 Safari/537.36',
  electronLinux: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Electron/28.0.0 Safari/537.36',
  chromeMac: 'mozilla/5.0 (macintosh; intel mac os x 10_15_7) applewebkit/537.36 chrome/120.0.0.0',
  iphone: 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1',
  ipadDesktopMode: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15',
  android: 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Mobile Safari/537.36',
}

describe('detectAppPlatform', () => {
  it('detects electron on windows', () => {
    expect(detectAppPlatform(UA.electronWin, 0, false)).toMatchObject({
      os: 'win',
      env: 'electron',
      isElectron: true,
      isMac: false,
      isWin: true,
    })
  })

  it('detects browser on mac', () => {
    expect(detectAppPlatform(UA.chromeMac, 0, false)).toMatchObject({
      os: 'mac',
      env: 'browser',
      isElectron: false,
      isMac: true,
      isWin: false,
    })
  })

  it('detects electron on linux', () => {
    expect(detectAppPlatform(UA.electronLinux, 0, false)).toMatchObject({os: 'linux', env: 'electron', isLinux: true})
  })

  it('does not treat an iPhone as macOS', () => {
    expect(detectAppPlatform(UA.iphone, 5, false)).toMatchObject({os: 'ios', isMac: false, isIos: true})
  })

  it('recognises iPadOS asking for the desktop site by its touch points', () => {
    expect(detectAppPlatform(UA.ipadDesktopMode, 5, false)).toMatchObject({os: 'ios', isMac: false})
    expect(detectAppPlatform(UA.ipadDesktopMode, 0, false)).toMatchObject({os: 'mac', isMac: true})
  })

  it('keeps a touch-screen Mac in Electron as macOS', () => {
    expect(detectAppPlatform(UA.electronMac, 5, false)).toMatchObject({os: 'mac', env: 'electron'})
  })

  it('does not treat Android as Linux', () => {
    expect(detectAppPlatform(UA.android, 5, false)).toMatchObject({os: 'android', isLinux: false, isAndroid: true})
  })

  it('reports an installed PWA, but never for Electron', () => {
    expect(detectAppPlatform(UA.chromeMac, 0, true).env).toBe('pwa')
    expect(detectAppPlatform(UA.electronMac, 0, true).env).toBe('electron')
  })
})

describe('detectOs', () => {
  it('falls back to other for unknown agents', () => {
    expect(detectOs('curl/8.0')).toBe('other')
  })
})

describe('platformClasses', () => {
  it('builds separate os and env classes', () => {
    expect(platformClasses({os: 'win', env: 'electron'})).toEqual(['os-win', 'env-electron'])
  })
})
