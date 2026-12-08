import {describe, expect, it} from 'vitest'
import {
  canAutoHidePlayerControls,
  isPlayerChromeMenuOpen,
  isPointerOverPlayerControls,
  shouldHidePlayerCursor,
} from './playerControlsVisibility'

const playing = {
  active: true, paused: false, mouseOverControls: false,
  trimMode: false, studioMode: false, markAdding: false,
  fullscreen: false, fragilePointerSurface: false,
}

describe('player controls auto-hide', () => {
  it('allows hiding during unattended windowed playback in the HTML5 dialog', () => {
    expect(canAutoHidePlayerControls(playing)).toBe(true)
  })

  it('allows hiding during unattended fullscreen playback on a fragile surface', () => {
    expect(canAutoHidePlayerControls({
      ...playing, fullscreen: true, fragilePointerSurface: true,
    })).toBe(true)
  })

  it('keeps chrome visible in the windowed separate / native player', () => {
    expect(canAutoHidePlayerControls({
      ...playing, fragilePointerSurface: true,
    })).toBe(false)
  })

  it.each([
    {active: false}, {paused: true}, {mouseOverControls: true},
    {trimMode: true}, {studioMode: true}, {markAdding: true},
  ])('keeps controls visible when state changes before the timer fires: %j', (change) => {
    expect(canAutoHidePlayerControls({...playing, ...change})).toBe(false)
  })
})

describe('player cursor auto-hide', () => {
  it('hides the cursor only over a clean frame', () => {
    expect(shouldHidePlayerCursor({
      controlsVisible: false, hasStatusOverlay: false, hasUpNext: false,
    })).toBe(true)
  })

  it.each([
    {controlsVisible: true},
    {hasStatusOverlay: true},
    {hasUpNext: true},
  ])('keeps the cursor while chrome or overlays are visible: %j', (change) => {
    expect(shouldHidePlayerCursor({
      controlsVisible: false, hasStatusOverlay: false, hasUpNext: false, ...change,
    })).toBe(false)
  })
})

describe('pointer over player controls', () => {
  it('is false without a controls element', () => {
    expect(isPointerOverPlayerControls(10, 10, null)).toBe(false)
  })

  it('uses the full chrome rectangle, including non-interactive gaps', () => {
    const el = document.createElement('div')
    el.getBoundingClientRect = () => ({
      x: 0, y: 400, width: 800, height: 120,
      top: 400, right: 800, bottom: 520, left: 0,
      toJSON: () => ({}),
    })
    expect(isPointerOverPlayerControls(40, 450, el)).toBe(true)
    expect(isPointerOverPlayerControls(40, 100, el)).toBe(false)
    expect(isPointerOverPlayerControls(900, 450, el)).toBe(false)
  })
})

describe('player chrome menu open', () => {
  it('detects an active Vuetify overlay that hosts a player menu card', () => {
    const root = document.createElement('div')
    root.innerHTML = '<div class="v-overlay--active"><div class="player-menu-card"></div></div>'
    expect(isPlayerChromeMenuOpen(root)).toBe(true)
  })

  it('ignores overlays without a player menu card', () => {
    const root = document.createElement('div')
    root.innerHTML = '<div class="v-overlay--active"><div class="other-menu"></div></div>'
    expect(isPlayerChromeMenuOpen(root)).toBe(false)
  })
})
