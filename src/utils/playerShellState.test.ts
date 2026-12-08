import {beforeEach, describe, expect, it} from 'vitest'
import {
  clearStashedPlayVideo,
  ensurePlayerMounted,
  shouldMountPlayer,
  stashPlayVideo,
  takeStashedPlayVideo,
} from './playerShellState'

describe('playerShellState', () => {
  beforeEach(() => {
    shouldMountPlayer.value = false
    clearStashedPlayVideo()
  })

  it('mounts on stash and returns the pending play once', () => {
    const payload = {video: {id: 1}}
    stashPlayVideo(payload)
    expect(shouldMountPlayer.value).toBe(true)
    expect(takeStashedPlayVideo()).toBe(payload)
    expect(takeStashedPlayVideo()).toBeNull()
  })

  it('ensurePlayerMounted flips the mount flag without a stash', () => {
    ensurePlayerMounted()
    expect(shouldMountPlayer.value).toBe(true)
    expect(takeStashedPlayVideo()).toBeNull()
  })
})
