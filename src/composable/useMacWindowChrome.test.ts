import {describe, it, expect} from 'vitest'
import {macVibrancyWanted} from '@/composable/useMacWindowChrome'

const macChrome = {sidebarChrome: true, isMac: true, isElectron: true, winElectronUi: false, playerActive: false}

describe('macVibrancyWanted', () => {
  it('uses the sidebar material for the sidebar chrome in the macOS app', () => {
    expect(macVibrancyWanted(macChrome)).toBe(true)
  })

  it('drops it while the player shows native video under the page', () => {
    expect(macVibrancyWanted({...macChrome, playerActive: true})).toBe(false)
  })

  it('keeps the classic app bar opaque', () => {
    expect(macVibrancyWanted({...macChrome, sidebarChrome: false})).toBe(false)
  })

  it('never applies outside the macOS app or with forced Windows chrome', () => {
    expect(macVibrancyWanted({...macChrome, isElectron: false})).toBe(false)
    expect(macVibrancyWanted({...macChrome, isMac: false})).toBe(false)
    expect(macVibrancyWanted({...macChrome, winElectronUi: true})).toBe(false)
  })
})
