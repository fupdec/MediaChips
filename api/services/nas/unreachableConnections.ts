import {NasError, normalizeNasError} from './errors'

/**
 * Remembers NAS connections that just failed to connect with a network error (host offline, DNS not answering,
 * server timing out). Opening such a connection waits for the network to give up (about 5 s for a DNS lookup,
 * up to 15 s for a timeout) every time, so a batch of merges, copy checks or poster jobs over files of an offline
 * NAS spent most of its time waiting. After `threshold` failures in a row, opens fail at once for `ttlMs`; then one
 * real attempt is made again. A single failure is still retried for real, so a brief network blip is not cached.
 * `key` carries the settings fingerprint, so editing the connection gives it a fresh start.
 */
export function createUnreachableConnections(options: {ttlMs?: number; threshold?: number; now?: () => number} = {}) {
  const ttlMs = options.ttlMs ?? 30_000
  const threshold = options.threshold ?? 2
  const now = options.now ?? Date.now
  const failures = new Map<string, {key: string; count: number; at: number; error: NasError}>()

  return {
    /** Throws a copy of the last network error when the connection failed `threshold` times in a row within `ttlMs`. */
    assertReachable(id: string, key: string): void {
      const entry = failures.get(id)
      if (!entry) return
      if (entry.key !== key) { failures.delete(id); return }
      if (entry.count >= threshold && now() - entry.at < ttlMs) {
        throw new NasError(entry.error.code, entry.error.message, entry.error.status)
      }
    },
    /** Records a failed connect. Only network errors count; cancellations and other errors are not remembered. */
    noteFailure(id: string, key: string, error: unknown, signal?: AbortSignal): void {
      if (signal?.aborted) return
      const normalized = normalizeNasError(error)
      if (normalized.code !== 'network_error') return
      const entry = failures.get(id)
      const count = entry && entry.key === key ? entry.count + 1 : 1
      failures.set(id, {key, count, at: now(), error: normalized})
      while (failures.size > 64) failures.delete(failures.keys().next().value!)
    },
    noteSuccess(id: string): void { failures.delete(id) },
    forget(id: string): void { failures.delete(id) },
    clear(): void { failures.clear() },
  }
}
export type UnreachableConnections = ReturnType<typeof createUnreachableConnections>

/** One per API process, shared by every caller of `openSource`. */
export const sharedUnreachableConnections = createUnreachableConnections()
