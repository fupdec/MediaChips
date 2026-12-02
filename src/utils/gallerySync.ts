import {typedApi} from '@/services/typedApi'

let pending: Promise<void> | null = null
let lastRun = 0

/** Re-scan at most once a minute; concurrent callers share one scan. Failures are not fatal. */
export function ensureGalleriesSynced(maxAgeMs = 60_000): Promise<void> {
  if (pending) return pending
  if (Date.now() - lastRun < maxAgeMs) return Promise.resolve()
  pending = typedApi.syncGalleries()
    .then(() => {
      lastRun = Date.now()
    })
    .catch(() => {})
    .finally(() => {
      pending = null
    })
  return pending
}
