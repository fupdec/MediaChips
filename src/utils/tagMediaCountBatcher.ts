import {typedApi} from '@/services/typedApi'

/**
 * Tag grid cards showing "number of media" used to send one request each. Forty cards made
 * forty requests competing with thumbnail downloads for the browser's few connections to the
 * server, and each one listed the tag's media on the server's main thread. Cards now queue
 * their tag id and one request per animation-frame-sized window answers all of them.
 */

type Pending = {
  resolve: (count: number) => void
  reject: (error: unknown) => void
}

export type TagMediaCountsFetcher = (tagIds: number[]) => Promise<Record<string, {count: number}>>

const FLUSH_DELAY_MS = 16
/** Must match MediaTagsCountPayloadSchema.max on the server. */
export const TAG_MEDIA_COUNT_BATCH_SIZE = 100

const defaultFetcher: TagMediaCountsFetcher = async (tagIds) =>
  (await typedApi.getMediaCountsWithTags(tagIds)).data.counts

let fetcher = defaultFetcher
let pending = new Map<number, Pending[]>()
let flushTimer: ReturnType<typeof setTimeout> | null = null

export function setTagMediaCountsFetcher(next: TagMediaCountsFetcher): void {
  fetcher = next
}

export function resetTagMediaCountBatcher(): void {
  fetcher = defaultFetcher
  pending = new Map()
  if (flushTimer) clearTimeout(flushTimer)
  flushTimer = null
}

async function flush(): Promise<void> {
  flushTimer = null
  const batch = pending
  pending = new Map()
  const ids = [...batch.keys()]

  for (let start = 0; start < ids.length; start += TAG_MEDIA_COUNT_BATCH_SIZE) {
    const chunk = ids.slice(start, start + TAG_MEDIA_COUNT_BATCH_SIZE)
    try {
      const counts = await fetcher(chunk)
      for (const id of chunk) {
        const count = Number(counts[String(id)]?.count ?? 0)
        for (const entry of batch.get(id) ?? []) entry.resolve(count)
      }
    } catch (error) {
      for (const id of chunk) {
        for (const entry of batch.get(id) ?? []) entry.reject(error)
      }
    }
  }
}

export function queueTagMediaCount(tagId: number): Promise<number> {
  return new Promise<number>((resolve, reject) => {
    const entries = pending.get(tagId) ?? []
    entries.push({resolve, reject})
    pending.set(tagId, entries)
    if (!flushTimer) flushTimer = setTimeout(() => void flush(), FLUSH_DELAY_MS)
  })
}
