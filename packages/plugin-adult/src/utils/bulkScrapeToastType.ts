/** Soft outcomes of a lookup: nothing matched, but the check itself worked. */
const SOFT_SCENE_ERRORS = new Set([
  'not_found',
  'not_exact_match',
  'needs_review',
])

const SOFT_PERFORMER_ERRORS = new Set([
  'not_found',
])

export type BulkScrapeToastType = 'success' | 'info' | 'warning' | 'error'

/**
 * Toast severity for a finished bulk scrape.
 * "Found 0" / all soft misses is informational, not an error — red is reserved for
 * real failures (API, mapping, save).
 */
export function bulkScrapeToastType(
  results: Array<{ success: boolean; error?: string | null }>,
  {
    softErrors = SOFT_SCENE_ERRORS,
    posterFailed = false,
  }: {
    softErrors?: Set<string>
    posterFailed?: boolean
  } = {},
): BulkScrapeToastType {
  if (!results.length) return 'info'

  const successCount = results.filter((item) => item.success).length
  const hardFailures = results.filter((item) => (
    !item.success && !softErrors.has(String(item.error || ''))
  ))
  const softMisses = results.length - successCount - hardFailures.length

  if (hardFailures.length === results.length) return 'error'
  if (hardFailures.length > 0 || posterFailed) return 'warning'
  if (successCount > 0 && softMisses > 0) return 'warning'
  if (successCount > 0) return 'success'
  // Every item was a soft miss (e.g. not found on ThePornDB).
  return 'info'
}

export function sceneBulkScrapeToastType(
  results: Array<{ success: boolean; error?: string | null; posterFailed?: boolean }>,
): BulkScrapeToastType {
  const posterFailed = results.some((item) => item.success && item.posterFailed)
  return bulkScrapeToastType(results, {softErrors: SOFT_SCENE_ERRORS, posterFailed})
}

export function performerBulkScrapeToastType(
  results: Array<{ success: boolean; error?: string | null }>,
): BulkScrapeToastType {
  return bulkScrapeToastType(results, {softErrors: SOFT_PERFORMER_ERRORS})
}

/** Studios use the same soft-miss rules as performers (not_found is not an error). */
export function studioBulkScrapeToastType(
  results: Array<{ success: boolean; error?: string | null }>,
): BulkScrapeToastType {
  return performerBulkScrapeToastType(results)
}
