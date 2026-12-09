import {describe, expect, it} from 'vitest'
import {
  performerBulkScrapeToastType,
  sceneBulkScrapeToastType,
} from './bulkScrapeToastType'

describe('sceneBulkScrapeToastType', () => {
  it('uses info when every item is a soft miss (found 0)', () => {
    expect(sceneBulkScrapeToastType([
      {success: false, error: 'not_found'},
      {success: false, error: 'not_exact_match'},
    ])).toBe('info')
  })

  it('uses success when everything matched', () => {
    expect(sceneBulkScrapeToastType([
      {success: true},
      {success: true},
    ])).toBe('success')
  })

  it('uses warning for a mix of matches and soft misses', () => {
    expect(sceneBulkScrapeToastType([
      {success: true},
      {success: false, error: 'not_found'},
    ])).toBe('warning')
  })

  it('uses error only when every item is a hard failure', () => {
    expect(sceneBulkScrapeToastType([
      {success: false, error: 'api_error'},
      {success: false, error: 'rate_limited'},
    ])).toBe('error')
  })

  it('uses warning when some hard failures remain among soft misses', () => {
    expect(sceneBulkScrapeToastType([
      {success: false, error: 'not_found'},
      {success: false, error: 'api_error'},
    ])).toBe('warning')
  })
})

describe('performerBulkScrapeToastType', () => {
  it('uses info when nobody matched', () => {
    expect(performerBulkScrapeToastType([
      {success: false, error: 'not_found'},
    ])).toBe('info')
  })
})
