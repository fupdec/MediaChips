import {describe, it, expect} from 'vitest'
import {macTrafficLightsVisible} from '@/composable/useMacTrafficLights'

const macElectron = {isMac: true, macDesktopShell: true, winElectronUi: false, fullscreen: false}

describe('macTrafficLightsVisible', () => {
  it('reserves room for the traffic lights in the macOS app window', () => {
    expect(macTrafficLightsVisible(macElectron)).toBe(true)
  })

  it('frees the corner in fullscreen, where macOS hides the lights', () => {
    expect(macTrafficLightsVisible({...macElectron, fullscreen: true})).toBe(false)
  })

  it('leaves forced Windows chrome on a Mac to its own system bar', () => {
    expect(macTrafficLightsVisible({...macElectron, winElectronUi: true})).toBe(false)
  })

  it('never applies in a browser or on other systems', () => {
    expect(macTrafficLightsVisible({...macElectron, macDesktopShell: false})).toBe(false)
    expect(macTrafficLightsVisible({...macElectron, isMac: false})).toBe(false)
  })
})
