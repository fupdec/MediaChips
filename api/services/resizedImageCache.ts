/**
 * Memo for on-the-fly `maxEdge` resizes served by /api/get-file.
 *
 * Each card thumb request otherwise runs sharp: about 1 ms just to learn that a 569x320 video
 * thumb needs no resize, and about 4 ms to re-encode a wide one. The answer only changes with
 * the file, so it is keyed by path + size + mtime + maxEdge: "serve the original" is remembered
 * for every file, resized bytes up to a byte budget. Concurrent requests for the same key
 * (a card and the grid prefetch warm-up) share one resize.
 */

export type ResizedImage = {buffer: Buffer; width: number; height: number}
export type ResizeFn = (filePath: string, maxEdge: number) => Promise<ResizedImage | null>

export type ResizedImageCacheOptions = {
  resize: ResizeFn
  /** Remembered decisions (original or resized), whatever their size. */
  maxEntries?: number
  /** Total bytes of resized images kept in memory. */
  maxBytes?: number
  /** Larger results (viewer-size images) are served but not kept. */
  maxItemBytes?: number
}

export const DEFAULT_RESIZED_CACHE_MAX_ENTRIES = 20_000
export const DEFAULT_RESIZED_CACHE_MAX_BYTES = 32 * 1024 * 1024
export const DEFAULT_RESIZED_CACHE_MAX_ITEM_BYTES = 512 * 1024

export function resizedImageCacheKey(
  filePath: string,
  size: number,
  mtimeMs: number,
  maxEdge: number,
): string {
  return `${maxEdge}|${size}|${Math.trunc(mtimeMs)}|${filePath}`
}

export function createResizedImageCache(options: ResizedImageCacheOptions) {
  const maxEntries = options.maxEntries ?? DEFAULT_RESIZED_CACHE_MAX_ENTRIES
  const maxBytes = options.maxBytes ?? DEFAULT_RESIZED_CACHE_MAX_BYTES
  const maxItemBytes = options.maxItemBytes ?? DEFAULT_RESIZED_CACHE_MAX_ITEM_BYTES

  // null = the original is served as-is.
  const entries = new Map<string, ResizedImage | null>()
  const inFlight = new Map<string, Promise<ResizedImage | null>>()
  let bytes = 0

  const sizeOf = (value: ResizedImage | null) => value?.buffer.length ?? 0

  const remove = (key: string) => {
    if (!entries.has(key)) return
    bytes -= sizeOf(entries.get(key) ?? null)
    entries.delete(key)
  }

  const evict = () => {
    while (entries.size > maxEntries || bytes > maxBytes) {
      const oldest = entries.keys().next().value
      if (oldest === undefined) break
      remove(oldest)
    }
  }

  const store = (key: string, value: ResizedImage | null) => {
    if (sizeOf(value) > maxItemBytes) return
    remove(key)
    entries.set(key, value)
    bytes += sizeOf(value)
    evict()
  }

  async function get(
    filePath: string,
    stats: {size: number; mtimeMs: number},
    maxEdge: number,
  ): Promise<ResizedImage | null> {
    const key = resizedImageCacheKey(filePath, stats.size, stats.mtimeMs, maxEdge)
    if (entries.has(key)) {
      const value = entries.get(key) ?? null
      // Refresh LRU position.
      entries.delete(key)
      entries.set(key, value)
      return value
    }

    const pending = inFlight.get(key)
    if (pending) return pending

    // Errors are not remembered: the caller falls back to the original and may retry later.
    const promise = options.resize(filePath, maxEdge).then((value) => {
      store(key, value)
      return value
    })
    inFlight.set(key, promise)
    try {
      return await promise
    } finally {
      inFlight.delete(key)
    }
  }

  return {
    get,
    clear() {
      entries.clear()
      bytes = 0
    },
    stats() {
      return {entries: entries.size, bytes}
    },
  }
}
