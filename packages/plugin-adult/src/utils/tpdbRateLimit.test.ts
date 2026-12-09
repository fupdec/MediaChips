import {describe, expect, it} from 'vitest'
import {
  isTpdbRateLimitError,
  isTpdbRateLimitMessage,
  tpdbBatchRetryDelayMs,
  tpdbBulkItemGapMs,
} from './tpdbRateLimit'

describe('tpdbRateLimit helpers', () => {
  it('detects rate-limit wording and codes', () => {
    expect(isTpdbRateLimitMessage('ThePornDB rate limit reached. Wait a moment and retry.')).toBe(true)
    expect(isTpdbRateLimitMessage('Too Many Attempts.')).toBe(true)
    expect(isTpdbRateLimitMessage('network down')).toBe(false)
    expect(isTpdbRateLimitError({code: 'rate_limited'})).toBe(true)
    expect(isTpdbRateLimitError({response: {status: 429}})).toBe(true)
    expect(isTpdbRateLimitError(new Error('ok'))).toBe(false)
  })

  it('uses zero delay under vitest', () => {
    expect(tpdbBatchRetryDelayMs(0)).toBe(0)
    expect(tpdbBulkItemGapMs()).toBe(0)
  })
})
