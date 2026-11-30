import {afterEach, describe, expect, it} from 'vitest'
import {
  beginNasForegroundWork, isNasForegroundBusy, resetNasForegroundForTests, setNasForegroundClockForTests,
  waitForNasForegroundIdle, NAS_FOREGROUND_GRACE_MS,
} from './foregroundActivity'

afterEach(() => resetNasForegroundForTests())

describe('nas foreground activity gate', () => {
  it('is busy while a stream is open and for a grace period after', () => {
    let t = 1_000_000
    setNasForegroundClockForTests(() => t)
    expect(isNasForegroundBusy()).toBe(false)
    const end = beginNasForegroundWork()
    t += 60_000
    expect(isNasForegroundBusy()).toBe(true)
    end(); end()
    expect(isNasForegroundBusy()).toBe(true)
    t += NAS_FOREGROUND_GRACE_MS + 1
    expect(isNasForegroundBusy()).toBe(false)
  })

  it('resolves immediately when idle and rejects when aborted while busy', async () => {
    await expect(waitForNasForegroundIdle()).resolves.toBeUndefined()
    beginNasForegroundWork()
    const controller = new AbortController()
    const waiting = waitForNasForegroundIdle(controller.signal)
    controller.abort()
    await expect(waiting).rejects.toBeTruthy()
  })
})

describe('generic foreground aliases', () => {
  it('share one gate with the NAS names', async () => {
    const {beginForegroundWork, isForegroundBusy} = await import('./foregroundActivity')
    let t = 2_000_000
    setNasForegroundClockForTests(() => t)
    const end = beginForegroundWork()
    expect(isNasForegroundBusy()).toBe(true)
    end()
    t += NAS_FOREGROUND_GRACE_MS + 1
    expect(isForegroundBusy()).toBe(false)
  })
})
