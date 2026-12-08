import {describe, expect, it} from 'vitest'
import {canAutoHidePlayerControls, shouldHidePlayerCursor} from './playerControlsVisibility'

const playing = {
  active: true, paused: false, mouseOverControls: false,
  trimMode: false, studioMode: false, markAdding: false,
}

describe('player controls auto-hide', () => {
  it('allows hiding during unattended playback in windowed or fullscreen', () => {
    expect(canAutoHidePlayerControls(playing)).toBe(true)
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
