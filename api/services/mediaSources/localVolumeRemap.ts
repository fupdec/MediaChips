import fs from 'fs'
import path from 'path'
import type {ApiDb} from '../../types/db'
import {
  isLocalFsPath, isVolumePath, joinMount, matchVolumeForPath, pathIsInside, productionLocalVolumeRuntime,
  relativeToMount, remapUnderMount, type LocalVolumeObservation, type LocalVolumeRuntime,
} from './localVolumeIdentity'

type VolumeRow = {id: string; mountPath: string; label: string | null; observedAt: number | null}

const LOCAL_PATH_TABLES: Array<{table: string; column: string; unique?: boolean}> = [
  {table: 'media', column: 'path', unique: true},
  {table: 'media', column: 'trashOriginalPath'},
  {table: 'verifiedMediaCopies', column: 'path'},
  {table: 'watchedFolders', column: 'path'},
  {table: 'folderPaths', column: 'path', unique: true},
  {table: 'galleries', column: 'path'},
  {table: 'copyDiscoveryAutoRoots', column: 'key'},
  {table: 'copyDiscoveryIgnored', column: 'path'},
  {table: 'copyDiscoveryItems', column: 'path'},
  {table: 'storageSourceAliases', column: 'rootKey'},
]

function tableExists(db: ApiDb, table: string) {
  try {
    if (!db.sqlite.open) return false
    return !!db.sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(table)
  } catch {
    return false
  }
}

function columnExists(db: ApiDb, table: string, column: string) {
  if (!tableExists(db, table)) return false
  return (db.sqlite.prepare(`PRAGMA table_info("${table}")`).all() as Array<{name: string}>).some(entry => entry.name === column)
}

export function rememberLocalVolume(db: ApiDb, volume: LocalVolumeObservation, observedAt = Date.now()) {
  if (!tableExists(db, 'localVolumes')) return
  const previous = db.sqlite.prepare('SELECT mountPath, label FROM localVolumes WHERE id = ?').get(volume.id) as VolumeRow | undefined
  if (!previous) {
    db.sqlite.prepare('INSERT INTO localVolumes (id, mountPath, previousMountPath, label, observedAt) VALUES (?, ?, NULL, ?, ?)')
      .run(volume.id, volume.mountPath, volume.label || null, observedAt)
    return
  }
  // Keep the last mount until reconcile remaps stored paths; otherwise the old prefix is lost.
  if (volume.label && previous.label !== volume.label && path.normalize(previous.mountPath) === path.normalize(volume.mountPath)) {
    db.sqlite.prepare('UPDATE localVolumes SET label = COALESCE(?, label), observedAt = ? WHERE id = ?')
      .run(volume.label || null, observedAt, volume.id)
  }
}

function bindPath(db: ApiDb, table: string, pathColumn: string, storedPath: string, volume: LocalVolumeObservation) {
  if (!columnExists(db, table, 'volumeId') || !columnExists(db, table, table === 'copyDiscoveryAutoRoots' ? 'relativeKey' : 'relativePath')) return
  const relative = relativeToMount(storedPath, volume.mountPath)
  if (table === 'copyDiscoveryAutoRoots') {
    db.sqlite.prepare('UPDATE copyDiscoveryAutoRoots SET volumeId = ?, relativeKey = ? WHERE key = ? AND connectionId IS NULL AND (volumeId IS NOT ? OR relativeKey IS NOT ?)')
      .run(volume.id, relative, storedPath, volume.id, relative)
    return
  }
  db.sqlite.prepare(`UPDATE "${table}" SET volumeId = ?, relativePath = ? WHERE "${pathColumn}" = ? AND (volumeId IS NOT ? OR relativePath IS NOT ?)`)
    .run(volume.id, relative, storedPath, volume.id, relative)
}

export async function observeLocalPath(db: ApiDb, storedPath: string, runtime: LocalVolumeRuntime = productionLocalVolumeRuntime) {
  if (!isVolumePath(storedPath)) return null
  const volume = await runtime.read(storedPath)
  if (!volume) return null
  rememberLocalVolume(db, volume)
  if (tableExists(db, 'media')) bindPath(db, 'media', 'path', storedPath, volume)
  if (tableExists(db, 'verifiedMediaCopies')) bindPath(db, 'verifiedMediaCopies', 'path', storedPath, volume)
  if (tableExists(db, 'copyDiscoveryAutoRoots')) bindPath(db, 'copyDiscoveryAutoRoots', 'key', storedPath, volume)
  return volume
}

function rewriteJsonPaths(raw: string | null, oldMount: string, newMount: string) {
  if (!raw) return raw
  try {
    const parsed = JSON.parse(raw) as unknown
    if (Array.isArray(parsed)) {
      return JSON.stringify(parsed.map(entry => {
        if (typeof entry === 'string') return remapUnderMount(entry, oldMount, newMount)
        if (entry && typeof entry === 'object' && 'key' in entry && typeof (entry as {key: unknown}).key === 'string'
          && !(entry as {connectionId?: string}).connectionId) {
          return {...entry, key: remapUnderMount((entry as {key: string}).key, oldMount, newMount)}
        }
        return entry
      }))
    }
  } catch { /* Keep the stored value if it is not JSON. */ }
  return raw
}

function rewriteColumn(db: ApiDb, table: string, column: string, oldMount: string, newMount: string, unique = false) {
  if (!columnExists(db, table, column)) return
  const rows = db.sqlite.prepare(`SELECT rowid AS rid, "${column}" AS value FROM "${table}" WHERE "${column}" IS NOT NULL`).all() as Array<{rid: number; value: string}>
  const update = db.sqlite.prepare(`UPDATE "${table}" SET "${column}" = ? WHERE rowid = ?`)
  for (const row of rows) {
    if (!isLocalFsPath(row.value) || !pathIsInside(row.value, oldMount)) continue
    const next = remapUnderMount(row.value, oldMount, newMount)
    if (next === row.value) continue
    if (unique) {
      const taken = db.sqlite.prepare(`SELECT 1 FROM "${table}" WHERE "${column}" = ? AND rowid != ?`).get(next, row.rid)
      if (taken) continue
    }
    update.run(next, row.rid)
  }
}

function rewriteBoundRows(db: ApiDb, volumeId: string, newMount: string) {
  if (columnExists(db, 'media', 'relativePath')) {
    const rows = db.sqlite.prepare('SELECT id, path, relativePath FROM media WHERE volumeId = ? AND relativePath IS NOT NULL').all(volumeId) as Array<{id: number; path: string; relativePath: string}>
    for (const row of rows) {
      if (!isLocalFsPath(row.path)) continue
      const next = joinMount(newMount, row.relativePath)
      if (next === row.path) continue
      const taken = db.sqlite.prepare('SELECT 1 FROM media WHERE path = ? AND id != ?').get(next, row.id)
      if (taken) continue
      db.sqlite.prepare('UPDATE media SET path = ? WHERE id = ?').run(next, row.id)
    }
  }
  if (columnExists(db, 'verifiedMediaCopies', 'relativePath')) {
    const rows = db.sqlite.prepare('SELECT id, mediaId, path, relativePath FROM verifiedMediaCopies WHERE volumeId = ? AND relativePath IS NOT NULL')
      .all(volumeId) as Array<{id: string; mediaId: number; path: string; relativePath: string}>
    for (const row of rows) {
      if (!isLocalFsPath(row.path)) continue
      const next = joinMount(newMount, row.relativePath)
      if (next === row.path) continue
      const taken = db.sqlite.prepare('SELECT 1 FROM verifiedMediaCopies WHERE mediaId = ? AND path = ? AND id != ?').get(row.mediaId, next, row.id)
      if (taken) continue
      db.sqlite.prepare('UPDATE verifiedMediaCopies SET path = ? WHERE id = ?').run(next, row.id)
    }
  }
  if (columnExists(db, 'copyDiscoveryAutoRoots', 'relativeKey')) {
    const rows = db.sqlite.prepare('SELECT id, key, relativeKey FROM copyDiscoveryAutoRoots WHERE volumeId = ? AND relativeKey IS NOT NULL AND connectionId IS NULL')
      .all(volumeId) as Array<{id: string; key: string; relativeKey: string}>
    for (const row of rows) {
      const next = joinMount(newMount, row.relativeKey)
      if (next !== row.key) db.sqlite.prepare('UPDATE copyDiscoveryAutoRoots SET key = ? WHERE id = ?').run(next, row.id)
    }
  }
}

export function remapLocalVolumeMount(db: ApiDb, volumeId: string, oldMount: string, newMount: string) {
  if (path.normalize(oldMount) === path.normalize(newMount)) return false
  db.sqlite.transaction(() => {
    rewriteBoundRows(db, volumeId, newMount)
    for (const spec of LOCAL_PATH_TABLES) rewriteColumn(db, spec.table, spec.column, oldMount, newMount, spec.unique)
    if (columnExists(db, 'watchedFolders', 'excludedPaths')) {
      const rows = db.sqlite.prepare('SELECT id, excludedPaths FROM watchedFolders WHERE excludedPaths IS NOT NULL').all() as Array<{id: number; excludedPaths: string}>
      for (const row of rows) {
        const next = rewriteJsonPaths(row.excludedPaths, oldMount, newMount)
        if (next !== row.excludedPaths) db.sqlite.prepare('UPDATE watchedFolders SET excludedPaths = ? WHERE id = ?').run(next, row.id)
      }
    }
    if (columnExists(db, 'copyDiscoveryAutoRoots', 'excluded')) {
      const rows = db.sqlite.prepare('SELECT id, excluded FROM copyDiscoveryAutoRoots WHERE connectionId IS NULL').all() as Array<{id: string; excluded: string}>
      for (const row of rows) {
        const next = rewriteJsonPaths(row.excluded, oldMount, newMount)
        if (next !== row.excluded) db.sqlite.prepare('UPDATE copyDiscoveryAutoRoots SET excluded = ? WHERE id = ?').run(next, row.id)
      }
    }
    if (columnExists(db, 'copyDiscoveryJobs', 'roots')) {
      const rows = db.sqlite.prepare('SELECT id, roots FROM copyDiscoveryJobs').all() as Array<{id: string; roots: string}>
      for (const row of rows) {
        const next = rewriteJsonPaths(row.roots, oldMount, newMount)
        if (next !== row.roots) db.sqlite.prepare('UPDATE copyDiscoveryJobs SET roots = ? WHERE id = ?').run(next, row.id)
      }
    }
    if (tableExists(db, 'localVolumes')) {
      db.sqlite.prepare('UPDATE localVolumes SET previousMountPath = mountPath, mountPath = ?, observedAt = ? WHERE id = ?')
        .run(newMount, Date.now(), volumeId)
    }
  })()
  return true
}

function mountsFor(volumes: LocalVolumeObservation[], volumeId: string) {
  return volumes.filter(volume => volume.id === volumeId)
}

function mountStillPresent(mountPath: string, volumes: LocalVolumeObservation[], volumeId: string) {
  return volumes.some(volume => volume.id === volumeId && path.normalize(volume.mountPath) === path.normalize(mountPath))
}

async function exists(filename: string) {
  try { await fs.promises.access(filename); return true } catch { return false }
}

function candidateQueries(db: ApiDb) {
  const queries: string[] = []
  if (tableExists(db, 'copyDiscoveryAutoRoots')) queries.push('SELECT rowid AS cursor, key AS path FROM copyDiscoveryAutoRoots WHERE connectionId IS NULL AND volumeId IS NULL')
  if (tableExists(db, 'watchedFolders')) queries.push('SELECT rowid AS cursor, path FROM watchedFolders WHERE watch = 1 AND path IS NOT NULL')
  if (tableExists(db, 'verifiedMediaCopies')) queries.push('SELECT rowid AS cursor, path FROM verifiedMediaCopies WHERE volumeId IS NULL')
  const pattern = process.platform === 'win32' ? '[A-Za-z]:[\\/]*' : '/*'
  return queries.map(query => `SELECT * FROM (${query}) WHERE path GLOB '${pattern}' AND path NOT GLOB '//*'`)
}

export function needsVolumeCheck(db: ApiDb) {
  if (!tableExists(db, 'localVolumes')) return false
  if (db.sqlite.prepare('SELECT 1 FROM localVolumes LIMIT 1').get()) return true
  return candidateQueries(db).some(query => db.sqlite.prepare(query + ' LIMIT 1').get())
}

async function observeKnownPaths(db: ApiDb, listed: LocalVolumeObservation[]) {
  if (!listed.length) return
  for (const query of candidateQueries(db)) {
    // Page by rowid so binding a batch cannot shift the remaining rows under an OFFSET.
    const select = db.sqlite.prepare(query + ' AND cursor > ? ORDER BY cursor LIMIT 64')
    let cursor = 0
    for (;;) {
      const rows = select.all(cursor) as Array<{cursor: number; path: string}>
      if (!rows.length) break
      cursor = rows[rows.length - 1].cursor
      for (const {path: storedPath} of rows) {
        if (!isVolumePath(storedPath)) continue
        const volume = matchVolumeForPath(storedPath, listed)
        if (!volume || mountsFor(listed, volume.id).length !== 1 || !await exists(storedPath)) continue
        rememberLocalVolume(db, volume)
        bindPath(db, 'media', 'path', storedPath, volume)
        bindPath(db, 'verifiedMediaCopies', 'path', storedPath, volume)
        bindPath(db, 'copyDiscoveryAutoRoots', 'key', storedPath, volume)
      }
      if (rows.length < 64) break
      await new Promise<void>(resolve => setImmediate(resolve))
    }
  }
}

/** Find known volumes at a new mount and rewrite stored local paths. Never moves files. */
export async function reconcileLocalVolumes(db: ApiDb, runtime: LocalVolumeRuntime = productionLocalVolumeRuntime) {
  if (!tableExists(db, 'localVolumes')) return {remapped: [] as Array<{id: string; from: string; to: string}>, missing: [] as string[]}
  const listed = await runtime.list()
  await observeKnownPaths(db, listed)
  const remapped: Array<{id: string; from: string; to: string}> = []
  const missing: string[] = []
  const known = db.sqlite.prepare('SELECT * FROM localVolumes').all() as VolumeRow[]
  for (const volume of known) {
    const current = mountsFor(listed, volume.id)
    if (current.length > 1) continue
    if (!current.length) {
      missing.push(volume.id)
      continue
    }
    const next = current[0]
    if (mountStillPresent(volume.mountPath, listed, volume.id)) {
      rememberLocalVolume(db, next)
      continue
    }
    if (remapLocalVolumeMount(db, volume.id, volume.mountPath, next.mountPath)) {
      remapped.push({id: volume.id, from: volume.mountPath, to: next.mountPath})
    }
  }
  return {remapped, missing}
}

async function alternativeLocalPath(db: ApiDb, storedPath: string) {
  if (!tableExists(db, 'localVolumes')) return storedPath
  const volumes = db.sqlite.prepare('SELECT id, mountPath, previousMountPath FROM localVolumes').all() as Array<{id: string; mountPath: string; previousMountPath: string | null}>
  const previous = volumes
    .filter(volume => volume.previousMountPath && pathIsInside(storedPath, volume.previousMountPath))
    .sort((a, b) => (b.previousMountPath?.length || 0) - (a.previousMountPath?.length || 0))[0]
  if (previous?.previousMountPath) {
    const next = remapUnderMount(storedPath, previous.previousMountPath, previous.mountPath)
    if (await exists(next)) return next
  }
  if (columnExists(db, 'verifiedMediaCopies', 'relativePath')) {
    const copy = db.sqlite.prepare('SELECT volumeId, relativePath FROM verifiedMediaCopies WHERE path = ? AND volumeId IS NOT NULL').get(storedPath) as {volumeId: string; relativePath: string} | undefined
    const media = !copy && columnExists(db, 'media', 'relativePath')
      ? db.sqlite.prepare('SELECT volumeId, relativePath FROM media WHERE path = ? AND volumeId IS NOT NULL').get(storedPath) as {volumeId: string; relativePath: string} | undefined
      : undefined
    const bound = copy || media
    if (bound?.relativePath != null) {
      const volume = db.sqlite.prepare('SELECT mountPath FROM localVolumes WHERE id = ?').get(bound.volumeId) as {mountPath: string} | undefined
      if (volume) {
        const next = joinMount(volume.mountPath, bound.relativePath)
        if (await exists(next)) return next
      }
    }
  }
  return storedPath
}

export async function resolveLocalPath(db: ApiDb, storedPath: string, runtime: LocalVolumeRuntime = productionLocalVolumeRuntime) {
  if (!isVolumePath(storedPath) || await exists(storedPath)) return storedPath
  const current = await alternativeLocalPath(db, storedPath)
  if (current !== storedPath) return current
  await reconcileLocalVolumes(db, runtime)
  return alternativeLocalPath(db, storedPath)
}
