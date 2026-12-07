import {describe, expect, it} from 'vitest'
import {
  STARTUP_T0_ENV,
  formatStartupMark,
  logStartupMark,
  parseStartupMark,
  resolveStartupT0,
} from './startupTimeline'

describe('startupTimeline', () => {
  it('uses MEDIA_CHIPS_STARTUP_T0 when valid', () => {
    expect(resolveStartupT0({[STARTUP_T0_ENV]: '1000'}, 5000)).toBe(1000)
  })

  it('falls back to now when env is missing or invalid', () => {
    expect(resolveStartupT0({}, 4242)).toBe(4242)
    expect(resolveStartupT0({[STARTUP_T0_ENV]: 'nope'}, 4242)).toBe(4242)
    expect(resolveStartupT0({[STARTUP_T0_ENV]: ''}, 4242)).toBe(4242)
  })

  it('formats and parses marks with optional wait', () => {
    expect(formatStartupMark('API process spawned', 1000, 1125)).toBe(
      '[startup] API process spawned (+125ms)',
    )
    expect(parseStartupMark('[startup] backend ready (+800ms)')).toEqual({
      phase: 'backend ready',
      offsetMs: 800,
      waitMs: null,
    })
    expect(parseStartupMark('[startup] /api/ping ok (+900ms, wait 120ms)')).toEqual({
      phase: '/api/ping ok',
      offsetMs: 900,
      waitMs: 120,
    })
    expect(parseStartupMark('noise')).toBeNull()
  })

  it('logs elapsed ms from t0', () => {
    const lines: string[] = []
    const elapsed = logStartupMark('shell ready', 1000, (message) => lines.push(message), 1500)
    expect(elapsed).toBe(500)
    expect(lines).toEqual(['[startup] shell ready (+500ms)'])
  })
})
