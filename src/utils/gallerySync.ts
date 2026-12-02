import {typedApi} from '@/services/typedApi'

/** What a scan changed; `null` when no scan ran (a recent one is still fresh) or it failed. */
export type GallerySyncChanges = {created: number; updated: number; removed: number; linked: number} | null

let pending: Promise<GallerySyncChanges> | null = null
let lastRun = 0

/** Re-scan at most once a minute; concurrent callers share one scan. Failures are not fatal. */
export function ensureGalleriesSynced(maxAgeMs = 60_000): Promise<GallerySyncChanges> {
  if (pending) return pending
  if (Date.now() - lastRun < maxAgeMs) return Promise.resolve(null)
  pending = typedApi.syncGalleries()
    .then((res) => {
      lastRun = Date.now()
      return res.data
    })
    .catch(() => null)
    .finally(() => {
      pending = null
    })
  return pending
}

/** True when a scan changed anything a list of galleries shows. */
export const gallerySyncChangedList = (changes: GallerySyncChanges): boolean =>
  Boolean(changes && (changes.created || changes.updated || changes.removed || changes.linked))
