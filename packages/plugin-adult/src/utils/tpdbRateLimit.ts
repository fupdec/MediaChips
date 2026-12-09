/** Client-side helpers for ThePornDB rate-limit pauses during bulk scrape. */

export function isTpdbRateLimitMessage(message: string | undefined | null): boolean {
  return /too many attempts|rate limit(?:ed)?|status code 429/i.test(String(message || ''))
}

export function isTpdbRateLimitError(error: unknown): boolean {
  if (!error) return false
  if (typeof error === 'object' && error !== null) {
    const code = (error as {code?: string; response?: {status?: number; data?: {code?: string}}}).code
      || (error as {response?: {data?: {code?: string}}}).response?.data?.code
    if (code === 'rate_limited') return true
    const status = (error as {response?: {status?: number}}).response?.status
    if (status === 429) return true
  }
  const message = error instanceof Error ? error.message : String(error)
  return isTpdbRateLimitMessage(message)
}

export async function sleepMs(ms: number): Promise<void> {
  if (ms <= 0) return
  await new Promise((resolve) => setTimeout(resolve, ms))
}

/** Gap between bulk items so text-search fan-out stays under TPDB's per-minute cap. */
export function tpdbBulkItemGapMs(): number {
  return process.env.VITEST ? 0 : 1500
}

/** How long a bulk loop should wait before retrying the same item after a 429. */
export function tpdbBatchRetryDelayMs(attempt: number): number {
  if (process.env.VITEST) return 0
  return Math.min(65_000 + attempt * 20_000, 120_000)
}
