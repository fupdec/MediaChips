import {describe, expect, it, vi} from 'vitest'
import {
  createDelayedClose,
  createOutsideDoubleClickCloser,
  PLAYER_CLICK_SHAKE_MS,
  PLAYER_OUTSIDE_DOUBLE_CLICK_MS,
  shouldCloseHtmlPlayerOnOutsideClick,
} from '@/utils/playerOutsideClose'

describe('createOutsideDoubleClickCloser', () => {
  it('closes on the second click inside the window', () => {
    let now = 1000
    const closer = createOutsideDoubleClickCloser({now: () => now})
    expect(closer.registerClick()).toBe(false)
    now += PLAYER_OUTSIDE_DOUBLE_CLICK_MS
    expect(closer.registerClick()).toBe(true)
  })

  it('treats a late second click as a new first click', () => {
    let now = 1000
    const closer = createOutsideDoubleClickCloser({now: () => now})
    expect(closer.registerClick()).toBe(false)
    now += PLAYER_OUTSIDE_DOUBLE_CLICK_MS + 1
    expect(closer.registerClick()).toBe(false)
    now += 50
    expect(closer.registerClick()).toBe(true)
  })

  it('forgets a pending first click after reset', () => {
    let now = 1000
    const closer = createOutsideDoubleClickCloser({now: () => now})
    expect(closer.registerClick()).toBe(false)
    closer.reset()
    now += 50
    expect(closer.registerClick()).toBe(false)
  })
})

describe('createDelayedClose', () => {
  it('waits for the shake before closing', () => {
    const scheduled: Array<{fn: () => void; ms: number}> = []
    const close = vi.fn()
    const delayed = createDelayedClose({
      delayMs: PLAYER_CLICK_SHAKE_MS,
      close,
      schedule: (fn, ms) => {
        scheduled.push({fn, ms})
        return 1 as unknown as ReturnType<typeof setTimeout>
      },
      cancelSchedule: () => {},
    })

    delayed.request()
    delayed.request()
    expect(close).not.toHaveBeenCalled()
    expect(scheduled).toHaveLength(1)
    expect(scheduled[0].ms).toBe(PLAYER_CLICK_SHAKE_MS)
    scheduled[0].fn()
    expect(close).toHaveBeenCalledTimes(1)
  })

  it('drops a pending close when cancelled', () => {
    const close = vi.fn()
    let pending: (() => void) | null = null
    const delayed = createDelayedClose({
      delayMs: PLAYER_CLICK_SHAKE_MS,
      close,
      schedule: (fn) => {
        pending = fn
        return 1 as unknown as ReturnType<typeof setTimeout>
      },
      cancelSchedule: () => {
        pending = null
      },
    })

    delayed.request()
    delayed.cancel()
    pending?.()
    expect(close).not.toHaveBeenCalled()
  })
})

describe('shouldCloseHtmlPlayerOnOutsideClick', () => {
  it('closes a playing windowed player on a double-click', () => {
    expect(shouldCloseHtmlPlayerOnOutsideClick({
      paused: false,
      fullscreen: false,
      isDoubleClick: true,
    })).toBe(true)
  })

  it('keeps playing after a single scrim click', () => {
    expect(shouldCloseHtmlPlayerOnOutsideClick({
      paused: false,
      fullscreen: false,
      isDoubleClick: false,
    })).toBe(false)
  })

  it('leaves paused and fullscreen closes to the existing overlay rules', () => {
    expect(shouldCloseHtmlPlayerOnOutsideClick({
      paused: true,
      fullscreen: false,
      isDoubleClick: true,
    })).toBe(false)
    expect(shouldCloseHtmlPlayerOnOutsideClick({
      paused: false,
      fullscreen: true,
      isDoubleClick: true,
    })).toBe(false)
  })
})
