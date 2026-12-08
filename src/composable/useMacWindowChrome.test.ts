import {describe, it, expect} from 'vitest'
import {macVibrancyWanted, sidebarVibrancyWanted} from '@/composable/useMacWindowChrome'

const macChrome = {
  sidebarChrome: true,
  isMac: true,
  isWin: false,
  isElectron: true,
  winUiPreview: false,
}

const winChrome = {
  sidebarChrome: true,
  isMac: false,
  isWin: true,
  isElectron: true,
  winUiPreview: false,
}

describe('sidebarVibrancyWanted', () => {
  it('keeps the sidebar opaque (no live vibrancy / Acrylic)', () => {
    expect(sidebarVibrancyWanted(macChrome)).toBe(false)
    expect(sidebarVibrancyWanted(winChrome)).toBe(false)
    expect(macVibrancyWanted(macChrome)).toBe(false)
    expect(sidebarVibrancyWanted({...macChrome, playerActive: true})).toBe(false)
    expect(sidebarVibrancyWanted({...macChrome, sidebarChrome: false})).toBe(false)
    expect(sidebarVibrancyWanted({...macChrome, isElectron: false})).toBe(false)
  })
})
