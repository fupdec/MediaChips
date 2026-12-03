import {describe, expect, it} from 'vitest'
import {isLinuxUiPreview, toLinuxUserAgent} from './linuxUiPreview'

describe('isLinuxUiPreview', () => {
  it('is on only with the env flag on a non-Linux host', () => {
    expect(isLinuxUiPreview({MEDIA_CHIPS_LINUX_UI: '1'}, 'darwin')).toBe(true)
    expect(isLinuxUiPreview({MEDIA_CHIPS_LINUX_UI: '1'}, 'win32')).toBe(true)
    expect(isLinuxUiPreview({MEDIA_CHIPS_LINUX_UI: '1'}, 'linux')).toBe(false)
    expect(isLinuxUiPreview({}, 'darwin')).toBe(false)
  })

  it('yields to the Windows UI preview', () => {
    expect(isLinuxUiPreview({MEDIA_CHIPS_LINUX_UI: '1', MEDIA_CHIPS_WIN_UI: '1'}, 'darwin')).toBe(false)
  })
})

describe('toLinuxUserAgent', () => {
  it('swaps the macOS platform token', () => {
    const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) MediaChips/1.0 Chrome/140.0.0.0 Electron/42.5.0 Safari/537.36'
    expect(toLinuxUserAgent(mac)).toBe(
      'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) MediaChips/1.0 Chrome/140.0.0.0 Electron/42.5.0 Safari/537.36',
    )
  })

  it('swaps the Windows platform token', () => {
    const win = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Electron/42.5.0 Safari/537.36'
    expect(toLinuxUserAgent(win)).toContain('(X11; Linux x86_64) AppleWebKit')
    expect(toLinuxUserAgent(win)).not.toContain('Windows')
  })
})
