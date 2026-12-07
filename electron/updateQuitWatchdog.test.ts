/**
 * @vitest-environment node
 */
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createUpdateQuitWatchdog} from './updateQuitWatchdog'

function makeWatchdog() {
  const quit = vi.fn()
  const log = vi.fn()
  const watchdog = createUpdateQuitWatchdog({
    quit,
    log,
    setTimer: (callback, ms) => setTimeout(callback, ms),
    clearTimer: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
    timeoutMs: 1000,
  })
  return {watchdog, quit, log}
}

describe('update quit watchdog', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('forces app.quit when quitAndInstall did not terminate the app', () => {
    const {watchdog, quit, log} = makeWatchdog()
    watchdog.arm()
    vi.advanceTimersByTime(999)
    expect(quit).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(quit).toHaveBeenCalledTimes(1)
    expect(log).toHaveBeenCalledTimes(1)
  })

  it('does nothing once the app is really exiting', () => {
    const {watchdog, quit} = makeWatchdog()
    watchdog.arm()
    watchdog.markExiting()
    vi.advanceTimersByTime(5000)
    expect(quit).not.toHaveBeenCalled()
    watchdog.arm()
    expect(watchdog.isArmed()).toBe(false)
  })

  it('arms only one timer for repeated quitAndInstall attempts', () => {
    const {watchdog, quit} = makeWatchdog()
    watchdog.arm()
    watchdog.arm()
    vi.advanceTimersByTime(1000)
    expect(quit).toHaveBeenCalledTimes(1)
  })
})
