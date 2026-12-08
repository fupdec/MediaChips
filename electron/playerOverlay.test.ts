import {describe, expect, it} from 'vitest'
import {isPlayerOverlayWindow, registerPlayerOverlay} from './playerOverlay'

describe('playerOverlay registry', () => {
  it('recognizes registered player windows', () => {
    const win = {id: 1}
    expect(isPlayerOverlayWindow(win as never)).toBe(false)
    registerPlayerOverlay(win)
    expect(isPlayerOverlayWindow(win as never)).toBe(true)
  })

  it('treats a missing window as not a player overlay', () => {
    expect(isPlayerOverlayWindow(null)).toBe(false)
    expect(isPlayerOverlayWindow(undefined)).toBe(false)
  })
})
