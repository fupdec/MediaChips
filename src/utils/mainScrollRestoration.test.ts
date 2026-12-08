import {afterEach, describe, expect, it, vi} from 'vitest'
import {
  clearMainScrollPositions,
  historyScrollKey,
  peekMainScrollPosition,
  saveMainScrollPosition,
  settleMainScrollTop,
} from './mainScrollRestoration'

afterEach(() => {
  clearMainScrollPositions()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('mainScrollRestoration', () => {
  it('keys positions by history position and path', () => {
    vi.stubGlobal('history', {state: {position: 4}})
    expect(historyScrollKey('/media')).toBe('4:/media')
  })

  it('saves and peeks the current history entry', () => {
    vi.stubGlobal('history', {state: {position: 2}})
    saveMainScrollPosition('/media?mediaTypeId=1', 640)
    expect(peekMainScrollPosition('/media?mediaTypeId=1')).toBe(640)
    expect(peekMainScrollPosition('/tag')).toBeUndefined()
  })

  it('keeps re-applying until the target is reachable', () => {
    vi.useFakeTimers()
    let now = 0
    let top = 0
    let heightReady = false
    const applyTop = vi.fn((value: number) => { top = value })

    settleMainScrollTop(900, {
      timeoutMs: 200,
      intervalMs: 50,
      now: () => now,
      readTop: () => top,
      applyTop,
      canScrollTo: () => heightReady,
    })

    expect(applyTop).toHaveBeenCalledWith(900)

    now = 50
    vi.advanceTimersByTime(50)
    expect(applyTop.mock.calls.length).toBeGreaterThan(1)

    heightReady = true
    top = 900
    now = 100
    vi.advanceTimersByTime(50)
    const callsWhenSettled = applyTop.mock.calls.length
    now = 150
    vi.advanceTimersByTime(50)
    expect(applyTop.mock.calls.length).toBe(callsWhenSettled)
  })

  it('stops settling when the user scrolls away', () => {
    vi.useFakeTimers()
    let now = 0
    let top = 0
    const applyTop = vi.fn((value: number) => { top = value })

    settleMainScrollTop(500, {
      timeoutMs: 1000,
      intervalMs: 50,
      now: () => now,
      readTop: () => top,
      applyTop,
      canScrollTo: () => false,
    })

    expect(applyTop).toHaveBeenCalledTimes(1)
    top = 120
    now = 50
    vi.advanceTimersByTime(50)
    const callsAfterUserScroll = applyTop.mock.calls.length
    now = 100
    vi.advanceTimersByTime(50)
    expect(applyTop.mock.calls.length).toBe(callsAfterUserScroll)
  })
})
