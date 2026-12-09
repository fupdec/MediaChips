import {describe, expect, it} from 'vitest'
import {bulkScrapeItemFilterKey, filterBulkScrapeItems} from './bulkScrapeStatusFilter'

describe('bulkScrapeStatusFilter', () => {
  const items = [
    {status: 'done', name: 'a'},
    {status: 'not_found', name: 'b'},
    {status: 'error', name: 'c'},
    {status: 'error', error: 'cancelled', name: 'd'},
  ]

  it('maps cancelled separately from other errors', () => {
    expect(bulkScrapeItemFilterKey({status: 'error', error: 'cancelled'})).toBe('cancelled')
    expect(bulkScrapeItemFilterKey({status: 'error', error: 'rate_limited'})).toBe('error')
  })

  it('filters the list by chip key', () => {
    expect(filterBulkScrapeItems(items, 'all')).toHaveLength(4)
    expect(filterBulkScrapeItems(items, 'error').map((item) => item.name)).toEqual(['c'])
    expect(filterBulkScrapeItems(items, 'not_found').map((item) => item.name)).toEqual(['b'])
    expect(filterBulkScrapeItems(items, 'cancelled').map((item) => item.name)).toEqual(['d'])
  })
})
