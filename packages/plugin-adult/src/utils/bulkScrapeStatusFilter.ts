import type { BulkScrapeStatusCounts } from './bulkScrapeStatusCounts'

export type BulkScrapeStatusFilter =
  | 'all'
  | 'pending'
  | 'searching'
  | 'done'
  | 'not_found'
  | 'review'
  | 'error'
  | 'cancelled'

export function bulkScrapeItemFilterKey(item: {
  status?: string
  error?: string
}): Exclude<BulkScrapeStatusFilter, 'all'> {
  if (item.error === 'cancelled') return 'cancelled'
  switch (item.status) {
    case 'searching':
      return 'searching'
    case 'done':
      return 'done'
    case 'not_found':
      return 'not_found'
    case 'review':
      return 'review'
    case 'error':
      return 'error'
    default:
      return 'pending'
  }
}

export function filterBulkScrapeItems<T extends {status?: string; error?: string}>(
  items: T[],
  filter: BulkScrapeStatusFilter,
): T[] {
  if (filter === 'all') return items
  return items.filter((item) => bulkScrapeItemFilterKey(item) === filter)
}

export function bulkScrapeFilterCount(
  counts: BulkScrapeStatusCounts,
  filter: BulkScrapeStatusFilter,
): number {
  switch (filter) {
    case 'all':
      return counts.total
    case 'pending':
      return counts.pending
    case 'searching':
      return counts.searching
    case 'done':
      return counts.done
    case 'not_found':
      return counts.notFound
    case 'review':
      return counts.review
    case 'error':
      return counts.error
    case 'cancelled':
      return counts.cancelled
    default:
      return 0
  }
}
