import {describe, expect, it} from 'vitest'
import {resolveConnectionBannerChrome} from './connectionBannerChrome'

describe('resolveConnectionBannerChrome', () => {
  it('leaves room for the Windows caption buttons', () => {
    expect(resolveConnectionBannerChrome({macTrafficLightsVisible: false, winElectronUi: true, fullscreen: false}))
      .toBe('win-caption')
  })

  it('leaves room for the macOS traffic lights', () => {
    expect(resolveConnectionBannerChrome({macTrafficLightsVisible: true, winElectronUi: false, fullscreen: false}))
      .toBe('mac-traffic-lights')
  })

  it('prefers the Windows chrome when it is forced on a Mac', () => {
    expect(resolveConnectionBannerChrome({macTrafficLightsVisible: true, winElectronUi: true, fullscreen: false}))
      .toBe('win-caption')
  })

  it('needs no room in fullscreen or in a browser', () => {
    expect(resolveConnectionBannerChrome({macTrafficLightsVisible: false, winElectronUi: true, fullscreen: true}))
      .toBe('none')
    expect(resolveConnectionBannerChrome({macTrafficLightsVisible: false, winElectronUi: false, fullscreen: false}))
      .toBe('none')
  })
})
