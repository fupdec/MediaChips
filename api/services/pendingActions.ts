import {randomUUID} from 'node:crypto'
import type {ApiDb} from '../types/db'

const PENDING_TTL_MS = 30 * 60_000

/**
 * Prepared changes wait on the server for the user. The client confirms by id only,
 * so what gets applied is exactly what the preview showed.
 */
export function createPendingActions<T>(max = 100) {
  const pending = new Map<string, {library: string; expiresAt: number; action: T}>()
  return {
    store(db: ApiDb, action: T): string {
      const now = Date.now()
      for (const [id, entry] of pending) if (entry.expiresAt <= now) pending.delete(id)
      while (pending.size >= max) pending.delete(pending.keys().next().value!)
      const id = randomUUID()
      pending.set(id, {library: db.sqlite.name, expiresAt: now + PENDING_TTL_MS, action})
      return id
    },
    /** Works once. Card ids mean something else in another library. */
    take(db: ApiDb, id: string): T | null {
      const entry = pending.get(id)
      if (!entry || entry.expiresAt <= Date.now() || entry.library !== db.sqlite.name) return null
      pending.delete(id)
      return entry.action
    },
  }
}
