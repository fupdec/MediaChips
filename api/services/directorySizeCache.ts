import {getDirectorySize} from './directorySize'

type Entry = {size: Promise<number>; measuredAt: number | null}

/**
 * Library folders hold large generated trees (thumbnails, previews), so `du` on one can take seconds of disk
 * work. The settings page asks for every library at once and again whenever the list changes; parallel walks
 * compete with thumbnail reads for the same disk. Recent results are reused, identical requests share one
 * walk, and only a few walks run at a time.
 */
export function createDirectorySizeCache(options: {
  measure?: (directory: string) => Promise<number>
  ttlMs?: number
  concurrency?: number
  now?: () => number
} = {}) {
  const measure = options.measure ?? getDirectorySize
  const ttlMs = options.ttlMs ?? 30_000
  const concurrency = Math.max(1, options.concurrency ?? 2)
  const now = options.now ?? Date.now
  const entries = new Map<string, Entry>()
  const waiting: Array<() => void> = []
  let running = 0

  const slot = async () => {
    if (running >= concurrency) await new Promise<void>(resolve => waiting.push(resolve))
    running += 1
  }
  const free = () => { running -= 1; waiting.shift()?.() }

  return {
    get(directory: string): Promise<number> {
      const cached = entries.get(directory)
      if (cached && (cached.measuredAt === null || now() - cached.measuredAt < ttlMs)) return cached.size
      const entry: Entry = {measuredAt: null, size: Promise.resolve(0)}
      entry.size = (async () => {
        await slot()
        try { return await measure(directory) } finally { free() }
      })().then(size => {
        entry.measuredAt = now()
        return size
      }, (err: unknown) => {
        if (entries.get(directory) === entry) entries.delete(directory)
        throw err
      })
      entries.set(directory, entry)
      return entry.size
    },
    /** Forget one folder (after it was compacted, merged or deleted) or everything. */
    invalidate(directory?: string) {
      if (directory === undefined) entries.clear()
      else entries.delete(directory)
    },
  }
}
export type DirectorySizeCache = ReturnType<typeof createDirectorySizeCache>
