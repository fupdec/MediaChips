import {describe, expect, it} from 'vitest'
import {canAutoHidePlayerControls} from './playerControlsVisibility'

const playing = {
  active: true, fullscreen: true, paused: false, mouseOverControls: false,
  trimMode: false, studioMode: false, markAdding: false,
}

describe('player controls auto-hide', () => {
  it('allows hiding during unattended fullscreen playback', () => {
    expect(canAutoHidePlayerControls(playing)).toBe(true)
  })

  it.each([
    {active: false}, {fullscreen: false}, {paused: true}, {mouseOverControls: true},
    {trimMode: true}, {studioMode: true}, {markAdding: true},
  ])('keeps controls visible when state changes before the timer fires: %j', (change) => {
    expect(canAutoHidePlayerControls({...playing, ...change})).toBe(false)
  })
})
