import type {ApiDb} from '../types/db'
import {getActiveConnection, getSqliteProxy} from '../db/connectionHolder'
import {HttpError} from '../types/errors'
import {runVisualDuplicateWorker, terminateVisualDuplicateWorker} from './visualDuplicateWorkerRunner'
import {DEFAULT_VISUAL_SIMILARITY, type VisualDuplicateCluster, type VisualHashRow, type VisualSimilarityOptions} from './visualHashSimilarity'
import {onLibraryRestoreStart, runLibraryOperation} from './libraryMaintenance'

type Entry = {
  promise: Promise<VisualDuplicateCluster[]>
  controller: AbortController
  users: number
  settled: boolean
  weight: number
}
type LibraryCache = {revision: string; entries: Map<string, Entry>}
const actualConnection = (db: ApiDb) => db.sqlite === getSqliteProxy() ? getActiveConnection()?.sqlite : db.sqlite
const changed = () => new HttpError(409, 'The library changed during visual duplicate search. Retry the search.', {code: 'library_changed'})

const installed = new WeakMap<object, number>()

/** TEMP triggers never alter the library schema or migrations. External commits use data_version. */
function revision(db: ApiDb): string {
  const schema = Number(db.sqlite.pragma('schema_version', {simple: true}))
  if (db.sqlite.inTransaction) {
    const changes = db.sqlite.prepare('SELECT total_changes() AS n').get() as {n: number}
    return `transaction:${schema}:${changes.n}:${db.sqlite.pragma('data_version', {simple: true})}`
  }
  if (installed.get(db.sqlite) !== schema) {
    db.sqlite.exec(`
      DROP TRIGGER IF EXISTS temp.mc_visual_insert;
      DROP TRIGGER IF EXISTS temp.mc_visual_delete;
      DROP TRIGGER IF EXISTS temp.mc_visual_update;
      DROP TRIGGER IF EXISTS temp.mc_visual_type_update;
      DROP TRIGGER IF EXISTS temp.mc_visual_type_insert;
      DROP TRIGGER IF EXISTS temp.mc_visual_type_delete;
      CREATE TEMP TABLE IF NOT EXISTS mc_visual_duplicate_revision (value INTEGER NOT NULL);
      INSERT INTO mc_visual_duplicate_revision SELECT 0 WHERE NOT EXISTS (SELECT 1 FROM mc_visual_duplicate_revision);
      CREATE TEMP TRIGGER IF NOT EXISTS mc_visual_insert AFTER INSERT ON main.media BEGIN
        UPDATE mc_visual_duplicate_revision SET value = value + 1;
      END;
      CREATE TEMP TRIGGER IF NOT EXISTS mc_visual_delete AFTER DELETE ON main.media BEGIN
        UPDATE mc_visual_duplicate_revision SET value = value + 1;
      END;
      CREATE TEMP TRIGGER IF NOT EXISTS mc_visual_update
      AFTER UPDATE OF id, visualHash, visualHashTiles, visualHashThumbnail, mediaTypeId, deletedAt ON main.media
      WHEN NEW.id IS NOT OLD.id OR NEW.visualHash IS NOT OLD.visualHash OR NEW.visualHashTiles IS NOT OLD.visualHashTiles
        OR NEW.visualHashThumbnail IS NOT OLD.visualHashThumbnail OR NEW.mediaTypeId IS NOT OLD.mediaTypeId
        OR NEW.deletedAt IS NOT OLD.deletedAt
      BEGIN UPDATE mc_visual_duplicate_revision SET value = value + 1; END;
      CREATE TEMP TRIGGER IF NOT EXISTS mc_visual_type_update AFTER UPDATE OF id, type ON main.mediaTypes
      WHEN NEW.id IS NOT OLD.id OR NEW.type IS NOT OLD.type BEGIN UPDATE mc_visual_duplicate_revision SET value = value + 1; END;
      CREATE TEMP TRIGGER IF NOT EXISTS mc_visual_type_insert AFTER INSERT ON main.mediaTypes BEGIN
        UPDATE mc_visual_duplicate_revision SET value = value + 1;
      END;
      CREATE TEMP TRIGGER IF NOT EXISTS mc_visual_type_delete AFTER DELETE ON main.mediaTypes BEGIN
        UPDATE mc_visual_duplicate_revision SET value = value + 1;
      END;
    `)
    installed.set(db.sqlite, schema)
  }
  const row = db.sqlite.prepare('SELECT value FROM temp.mc_visual_duplicate_revision').get() as {value: number}
  return `${schema}:${row.value}:${db.sqlite.pragma('data_version', {simple: true})}:${db.sqlite.inTransaction}`
}

export function createVisualDuplicateCache(run = runVisualDuplicateWorker, limits = {entries: 8, weight: 100_000}) {
  let libraries = new WeakMap<object, LibraryCache>()
  let generation = 0
  const pending = new Set<AbortController>()
  return {
    clear() {
      libraries = new WeakMap()
      generation += 1
      for (const controller of pending) controller.abort(changed())
      pending.clear()
    },
    async get(db: ApiDb, scope: string, options: VisualSimilarityOptions, loadRows: () => VisualHashRow[], signal?: AbortSignal): Promise<VisualDuplicateCluster[]> {
      signal?.throwIfAborted()
      const connection = actualConnection(db)
      if (!connection) throw changed()
      const pinned = {...db, sqlite: connection}
      const libraryPath = db.path
      const currentGeneration = generation
      const stamp = revision(pinned)
      // Transaction-local fingerprints must not replace a committed snapshot, including after rollback.
      const transactional = connection.inTransaction
      let library = libraries.get(connection)
      if (library && library.revision !== stamp && !transactional) {
        for (const entry of library.entries.values()) if (!entry.settled) entry.controller.abort(changed())
      }
      if (!library || library.revision !== stamp || transactional) {
        library = {revision: stamp, entries: new Map()}
        if (!transactional) libraries.set(connection, library)
      }
      const normalized = {...DEFAULT_VISUAL_SIMILARITY, ...options}
      const key = JSON.stringify([scope, normalized.maxGridDistance, normalized.maxTileDistance, normalized.minTileMatches])
      let entry = library.entries.get(key)
      if (!entry) {
        if (library.entries.size >= limits.entries) {
          const oldest = [...library.entries].find(([, value]) => value.settled)
          if (oldest) library.entries.delete(oldest[0])
          else throw new HttpError(503, 'Visual duplicate search is busy. Try again shortly.')
        }
        const controller = new AbortController()
        const rows = loadRows()
        pending.add(controller)
        entry = {controller, users: 0, settled: false, weight: rows.length, promise: Promise.resolve([])}
        const current = entry
        const entries = library.entries
        let work: Promise<VisualDuplicateCluster[]>
        try { work = rows.length < 2 ? Promise.resolve([]) : run({rows, options: normalized}, controller.signal) }
        catch (error) { work = Promise.reject(error) }
        current.promise = work
          .then(clusters => {
            if (generation !== currentGeneration || actualConnection(db) !== connection || db.path !== libraryPath || revision(pinned) !== stamp) throw changed()
            current.weight += clusters.reduce((sum, cluster) => sum + cluster.ids.length + (cluster.matches?.length ?? 0), 0)
            current.settled = true
            // Bound retained results as well as pending request scopes. Large results are returned but not retained.
            let weight = [...entries.values()].reduce((sum, item) => sum + item.weight, 0)
            for (const [oldKey, old] of entries) {
              if (entries.size <= limits.entries && weight <= limits.weight) break
              if (!old.settled) continue
              entries.delete(oldKey)
              weight -= old.weight
            }
            return clusters
          }).catch(error => {
            current.settled = true
            if (entries.get(key) === current) entries.delete(key)
            throw error
          }).finally(() => pending.delete(controller))
        library.entries.set(key, current)
      } else {
        library.entries.delete(key)
        library.entries.set(key, entry)
      }
      const current = entry
      current.users += 1
      try {
        return await new Promise<VisualDuplicateCluster[]>((resolve, reject) => {
          const abort = () => reject(signal?.reason ?? new DOMException('Search cancelled', 'AbortError'))
          signal?.addEventListener('abort', abort, {once: true})
          current.promise.then(value => {
            if (generation !== currentGeneration || actualConnection(db) !== connection || db.path !== libraryPath || revision(pinned) !== stamp) throw changed()
            // Callers annotate groups and sort IDs; cached results must remain private.
            resolve(structuredClone(value))
          }).catch(reject).finally(() => signal?.removeEventListener('abort', abort))
        })
      } finally {
        current.users -= 1
        if (!current.users && !current.settled) {
          if (library.entries.get(key) === current) library.entries.delete(key)
          current.controller.abort(new DOMException('Search cancelled', 'AbortError'))
        }
      }
    },
  }
}

export const visualDuplicateCache = createVisualDuplicateCache()
export function clearVisualDuplicateCache() {
  visualDuplicateCache.clear()
  terminateVisualDuplicateWorker(changed())
}
onLibraryRestoreStart(clearVisualDuplicateCache)

export function cachedVisualDuplicates(db: ApiDb, scope: string, options: VisualSimilarityOptions, loadRows: () => VisualHashRow[], signal?: AbortSignal) {
  return runLibraryOperation(() => visualDuplicateCache.get(db, scope, options, loadRows, signal))
}
