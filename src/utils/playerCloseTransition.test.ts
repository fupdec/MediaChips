import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createPlayerCloseTransition, PLAYER_CLOSE_FALLBACK_MS} from './playerCloseTransition'

describe('createPlayerCloseTransition', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  it('keeps the dialog hidden from the start until the player is reset', async () => {
    const transition = createPlayerCloseTransition()
    const left = transition.start()
    expect(transition.closing.value).toBe(true)
    transition.finish()
    await expect(left).resolves.toBe(true)
    expect(transition.closing.value).toBe(true)
    transition.reset()
    expect(transition.closing.value).toBe(false)
  })

  it('does not wait forever for an animation that never ends', async () => {
    const left = createPlayerCloseTransition().start()
    vi.advanceTimersByTime(PLAYER_CLOSE_FALLBACK_MS)
    await expect(left).resolves.toBe(true)
  })

  it('shows the dialog again when a video is opened while closing', async () => {
    const transition = createPlayerCloseTransition()
    const left = transition.start()
    transition.cancel()
    expect(transition.closing.value).toBe(false)
    await expect(left).resolves.toBe(false)
    // The timer of the cancelled close must not end the next one.
    vi.advanceTimersByTime(PLAYER_CLOSE_FALLBACK_MS - 1)
    let ended = false
    void transition.start().then(() => { ended = true })
    await vi.advanceTimersByTimeAsync(1)
    expect(ended).toBe(false)
  })

  it('shares one wait between repeated closes', () => {
    const transition = createPlayerCloseTransition()
    expect(transition.start()).toBe(transition.start())
  })
})
