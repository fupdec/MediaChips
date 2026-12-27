import fs from 'fs'
import path from 'path'
import {randomUUID} from 'crypto'
import {eq} from 'drizzle-orm'
import type {ApiDb} from '../../types/db'
import {storageSourceSuggestions} from '../../db/schema/storageSources'
import type {SourceRootSuggestion, StorageAliasInput} from '../../../shared/sourceRootMapping'
import {mediaFileKind} from '../../../shared/mediaFormats'
import {listSourceProfiles} from '../sourceProfiles'
import {openSource} from './context'
import {createLocalOriginalAdapter} from './localAdapter'
import {isLocalFsPath, pathIsInside} from './localVolumeIdentity'
import {findAlias, listStorageSources, shouldReverseSourceMapping} from './sourceRootMapping'
import {relativeUnderAlias} from './sourceRootPaths'
import {scoreRootOverlap, SOURCE_SUGGEST_MIN_MATCHES, type SizedPath} from './sourceRootSuggestMath'
import type {SourceReadAdapter} from './adapter'
import {parseNasMediaPath} from '../../../shared/remoteMedia'
import {parseCloudMediaPath} from '../../../shared/cloudAccounts'
import {parseDriveMediaPath} from '../../../shared/cloudDrive'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../../shared/mediaSources'
import type {CopyDiscoveryInput} from '../../../shared/copyDiscovery'

const LIST_CAP = 4000

function tableExists(db: ApiDb, table: string) {
  try {
    return !!db.sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(table)
  } catch {
    return false
  }
}

function aliasFromSuggestion(row: typeof storageSourceSuggestions.$inferSelect, side: 'left' | 'right'): StorageAliasInput {
  const kind = side === 'left' ? row.leftKind : row.rightKind
  const connectionId = side === 'left' ? row.leftConnectionId : row.rightConnectionId
  const rootKey = side === 'left' ? row.leftRootKey : row.rightRootKey
  return {kind, connectionId: connectionId || null, rootKey}
}

export function listSourceRootSuggestions(db: ApiDb): SourceRootSuggestion[] {
  if (!tableExists(db, 'storageSourceSuggestions')) return []
  return db.drizzle.select().from(storageSourceSuggestions).all()
    .filter(row => row.state === 'pending')
    .map(row => {
      const left = aliasFromSuggestion(row, 'left')
      const right = aliasFromSuggestion(row, 'right')
      return {
        id: row.id, left, right,
        matchCount: row.matchCount, localCount: row.localCount, remoteCount: row.remoteCount,
        overlap: row.overlap / 100, state: row.state,
        ...(shouldReverseSourceMapping(db, left, right) ? {reversed: true} : {}),
      }
    })
}

export function dismissSourceRootSuggestion(db: ApiDb, id: string) {
  db.drizzle.update(storageSourceSuggestions).set({state: 'dismissed'}).where(eq(storageSourceSuggestions.id, id)).run()
  return listSourceRootSuggestions(db)
}

export function acceptSourceRootSuggestion(db: ApiDb, id: string) {
  db.drizzle.update(storageSourceSuggestions).set({state: 'accepted'}).where(eq(storageSourceSuggestions.id, id)).run()
}

function localRootCandidates(db: ApiDb) {
  const roots = new Set<string>()
  if (tableExists(db, 'watchedFolders')) {
    for (const row of db.sqlite.prepare('SELECT path FROM watchedFolders WHERE path IS NOT NULL').all() as Array<{path: string}>) {
      if (isLocalFsPath(row.path)) roots.add(path.normalize(row.path))
    }
  }
  if (tableExists(db, 'localVolumes')) {
    for (const row of db.sqlite.prepare('SELECT mountPath FROM localVolumes').all() as Array<{mountPath: string}>) {
      if (isLocalFsPath(row.mountPath)) roots.add(path.normalize(row.mountPath))
    }
  }
  const counts = new Map<string, number>()
  for (const row of db.sqlite.prepare("SELECT path FROM media WHERE deletedAt IS NULL").all() as Array<{path: string}>) {
    if (!isLocalFsPath(row.path)) continue
    const parent = path.dirname(row.path)
    counts.set(parent, (counts.get(parent) || 0) + 1)
    const grand = path.dirname(parent)
    if (grand !== parent) counts.set(grand, (counts.get(grand) || 0) + 1)
  }
  for (const [folder, count] of counts) if (count >= 8) roots.add(folder)
  return [...roots]
}

function libraryFilesUnder(db: ApiDb, root: string): SizedPath[] {
  const files: SizedPath[] = []
  const rows = db.sqlite.prepare(`SELECT m.path AS path, m.filesize AS size FROM media m WHERE m.deletedAt IS NULL
    UNION ALL SELECT c.path, c.size FROM verifiedMediaCopies c JOIN media m ON m.id = c.mediaId WHERE m.deletedAt IS NULL`)
    .all() as Array<{path: string; size: number}>
  for (const row of rows) {
    if (!isLocalFsPath(row.path) || !pathIsInside(row.path, root) || path.normalize(row.path) === path.normalize(root)) continue
    files.push({relativePath: path.relative(root, row.path).split(path.sep).join('/'), size: Number(row.size) || 0})
  }
  return files
}

async function listSourceFiles(adapter: SourceReadAdapter, rootKey: string, signal: AbortSignal): Promise<SizedPath[]> {
  const files: SizedPath[] = []
  const pending = [rootKey]
  const seen = new Set<string>()
  while (pending.length && files.length < LIST_CAP) {
    signal.throwIfAborted()
    const key = pending.pop()!
    if (seen.has(key)) continue
    seen.add(key)
    let token: string | undefined
    do {
      const page = await adapter.list(key, token, signal)
      for (const entry of page.entries) {
        if (entry.isDirectory) pending.push(entry.resourceKey)
        else if (mediaFileKind(entry.name) && entry.size > 0) {
          const relative = path.isAbsolute(entry.resourceKey)
            ? path.relative(rootKey, entry.resourceKey).split(path.sep).join('/')
            : rootKey && entry.resourceKey.startsWith(`${rootKey}/`)
              ? entry.resourceKey.slice(rootKey.length + 1)
              : entry.resourceKey
          if (!relative || relative.startsWith('..')) continue
          files.push({relativePath: relative, size: entry.size})
          if (files.length >= LIST_CAP) break
        }
      }
      token = page.nextPageToken
    } while (token && files.length < LIST_CAP)
  }
  return files
}

function alreadyMapped(db: ApiDb, left: StorageAliasInput, right: StorageAliasInput) {
  const leftAlias = findAlias(db, left)
  const rightAlias = findAlias(db, right)
  return Boolean(leftAlias && rightAlias && leftAlias.sourceId === rightAlias.sourceId)
}

function rememberSuggestion(db: ApiDb, left: StorageAliasInput, right: StorageAliasInput, score: ReturnType<typeof scoreRootOverlap>) {
  const existing = db.drizzle.select().from(storageSourceSuggestions).all().find(row =>
    row.leftKind === left.kind && row.leftConnectionId === (left.connectionId || '') && row.leftRootKey === left.rootKey
    && row.rightKind === right.kind && row.rightConnectionId === (right.connectionId || '') && row.rightRootKey === right.rootKey)
  if (existing?.state === 'dismissed' || existing?.state === 'accepted') return
  const values = {
    matchCount: score.matchCount, localCount: score.localCount, remoteCount: score.remoteCount,
    overlap: Math.round(score.overlap * 100), state: 'pending' as const,
  }
  if (existing) {
    db.drizzle.update(storageSourceSuggestions).set(values).where(eq(storageSourceSuggestions.id, existing.id)).run()
    return
  }
  db.drizzle.insert(storageSourceSuggestions).values({
    id: randomUUID(),
    leftKind: left.kind, leftConnectionId: left.connectionId || '', leftRootKey: left.rootKey,
    rightKind: right.kind, rightConnectionId: right.connectionId || '', rightRootKey: right.rootKey,
    createdAt: new Date().toISOString(), ...values,
  }).run()
}

export async function refreshSourceRootSuggestions(db: ApiDb, signal: AbortSignal, options: {
  connectionId?: string
  openRemote?: (db: ApiDb, connectionId: string, signal: AbortSignal) => Promise<SourceReadAdapter>
} = {}) {
  if (!tableExists(db, 'storageSourceSuggestions')) return listSourceRootSuggestions(db)
  const localRoots = localRootCandidates(db)
  const nasLibraryFiles = new Map<string, SizedPath[]>()
  const stored = db.sqlite.prepare(`SELECT m.path AS path, m.filesize AS size FROM media m WHERE m.deletedAt IS NULL AND m.path LIKE 'nas://%'
    UNION ALL SELECT c.path, c.size FROM verifiedMediaCopies c JOIN media m ON m.id = c.mediaId
    WHERE m.deletedAt IS NULL AND c.path LIKE 'nas://%'`).all() as Array<{path: string; size: number}>
  for (const row of stored) {
    const nas = parseNasMediaPath(row.path)
    if (!nas) continue
    const files = nasLibraryFiles.get(nas.connectionId) || []
    files.push({relativePath: nas.relativePath, size: Number(row.size) || 0})
    nasLibraryFiles.set(nas.connectionId, files)
  }
  const connections = listSourceProfiles(db.sqlite).filter(connection => !options.connectionId || connection.id === options.connectionId)
  const openRemote = options.openRemote || openSource
  for (const connection of connections) {
    signal.throwIfAborted()
    let adapter: SourceReadAdapter | undefined
    try {
      adapter = await openRemote(db, connection.id, signal)
      const remoteRoot: StorageAliasInput = {
        kind: connection.provider,
        connectionId: connection.id, rootKey: '',
      }
      const remoteFiles = await listSourceFiles(adapter, '', signal)
      for (const localRoot of localRoots) {
        const left: StorageAliasInput = {kind: 'local', rootKey: localRoot}
        if (alreadyMapped(db, left, remoteRoot)) continue
        const score = scoreRootOverlap(libraryFilesUnder(db, localRoot), remoteFiles)
        if (score.suggest) rememberSuggestion(db, left, remoteRoot, score)
      }
      // Compare saved NAS records without contacting the previous NAS, which may be offline.
      for (const [connectionId, files] of nasLibraryFiles) {
        if (connectionId === connection.id) continue
        const left: StorageAliasInput = {kind: 'nas', connectionId, rootKey: ''}
        if (alreadyMapped(db, left, remoteRoot)) continue
        const score = scoreRootOverlap(files, remoteFiles)
        if (score.suggest) rememberSuggestion(db, left, remoteRoot, score)
      }
    } catch {
      signal.throwIfAborted()
      /* An unavailable source cannot produce a suggestion. */
    } finally { adapter?.close() }
  }
  // A newly mounted local folder can also be the other face of an already imported NAS library.
  const localAdapter = createLocalOriginalAdapter()
  for (const source of listStorageSources(db)) {
    for (const alias of source.aliases.filter(entry => entry.kind !== 'local')) {
      for (const localRoot of localRoots) {
        const left: StorageAliasInput = {kind: 'local', rootKey: localRoot}
        if (alreadyMapped(db, left, alias)) continue
        try {
          const remoteFiles = libraryFilesUnderAlias(db, alias)
          const localFiles = await listSourceFiles(localAdapter, localRoot, signal)
          const score = scoreRootOverlap(localFiles, remoteFiles)
          if (score.suggest) rememberSuggestion(db, left, alias, score)
        } catch {
          signal.throwIfAborted()
          /* Skip unreadable mounts. */
        }
      }
    }
  }
  return listSourceRootSuggestions(db)
}

function libraryFilesUnderAlias(db: ApiDb, alias: StorageAliasInput): SizedPath[] {
  const rows = db.sqlite.prepare(`SELECT m.path AS path, m.filesize AS size FROM media m WHERE m.deletedAt IS NULL
    UNION ALL SELECT c.path, c.size FROM verifiedMediaCopies c JOIN media m ON m.id = c.mediaId WHERE m.deletedAt IS NULL`)
    .all() as Array<{path: string; size: number}>
  return rows.flatMap(row => {
    const relativePath = relativeUnderAlias(row.path, alias)
    return relativePath ? [{relativePath, size: Number(row.size) || 0}] : []
  })
}

function aliasFromDiscoveryRoot(db: ApiDb, root: CopyDiscoveryInput['roots'][number]): StorageAliasInput | null {
  if (!root.connectionId) {
    if (!isLocalFsPath(root.key)) return null
    const localKey = path.normalize(root.key)
    try {
      if (fs.statSync(localKey).isFile()) return {kind: 'local', rootKey: path.dirname(localKey)}
    } catch { /* Use the path as given when it cannot be stated. */ }
    return {kind: 'local', rootKey: localKey}
  }
  if (root.connectionId === DEFAULT_DRIVE_CONNECTION_ID) {
    return {kind: 'gdrive', connectionId: DEFAULT_DRIVE_CONNECTION_ID, rootKey: root.key === 'root' ? '' : root.key}
  }
  const profile = listSourceProfiles(db.sqlite).find(connection => connection.id === root.connectionId)
  if (!profile) return null
  return {kind: profile.provider, connectionId: profile.id, rootKey: root.key}
}

function inferLibraryAlias(paths: string[]): StorageAliasInput | null {
  if (!paths.length) return null
  if (paths.every(isLocalFsPath)) {
    const root = commonLocalRoot(paths)
    return root ? {kind: 'local', rootKey: root} : null
  }
  const nas = paths.map(parseNasMediaPath)
  if (nas.every(Boolean) && nas.every(item => item!.connectionId === nas[0]!.connectionId)) {
    const rootKey = commonRemoteRoot(nas.map(item => item!.relativePath))
    return rootKey == null ? null : {kind: 'nas', connectionId: nas[0]!.connectionId, rootKey}
  }
  const cloud = paths.map(parseCloudMediaPath)
  if (cloud.every(Boolean) && cloud.every(item => item!.connectionId === cloud[0]!.connectionId && item!.provider === cloud[0]!.provider)) {
    const rootKey = commonRemoteRoot(cloud.map(item => item!.resourceKey))
    return rootKey == null ? null : {kind: cloud[0]!.provider, connectionId: cloud[0]!.connectionId, rootKey}
  }
  if (paths.every(pathValue => parseDriveMediaPath(pathValue))) return null
  return null
}

function commonLocalRoot(paths: string[]) {
  let root = path.dirname(paths[0])
  for (const filePath of paths) {
    const dir = path.dirname(filePath)
    while (root && dir !== root && !pathIsInside(dir, root)) {
      const parent = path.dirname(root)
      if (parent === root) return null
      root = parent
    }
  }
  return root
}

function commonRemoteRoot(keys: string[]) {
  const folders = keys.map(key => key.replace(/^\/+|\/+$/g, '').split('/').slice(0, -1))
  if (!folders.length) return null
  let shared = folders[0]
  for (const parts of folders) {
    let index = 0
    while (index < shared.length && index < parts.length && shared[index] === parts[index]) index++
    shared = shared.slice(0, index)
  }
  return shared.join('/')
}

/** After a copy check finds many files of another root, propose matching those roots. */
export function suggestFromDiscoveryJob(
  db: ApiDb,
  job: {roots: CopyDiscoveryInput['roots']},
  items: Array<{path: string; size: number; mediaId: number | null; state: string}>,
) {
  if (!tableExists(db, 'storageSourceSuggestions')) return listSourceRootSuggestions(db)
  const proposed = items.filter(item => item.state === 'proposed' && item.mediaId)
  if (proposed.length < SOURCE_SUGGEST_MIN_MATCHES) return listSourceRootSuggestions(db)
  for (const root of job.roots) {
    const scanned = aliasFromDiscoveryRoot(db, root)
    if (!scanned) continue
    const scannedFiles: SizedPath[] = []
    const libraryCards: Array<{path: string; size: number}> = []
    for (const item of proposed) {
      const relativePath = relativeUnderAlias(item.path, scanned)
      if (relativePath == null) continue
      const card = db.sqlite.prepare('SELECT path, filesize AS size FROM media WHERE id = ? AND deletedAt IS NULL').get(item.mediaId) as {path: string; size: number} | undefined
      if (!card) continue
      scannedFiles.push({relativePath, size: item.size})
      libraryCards.push({path: card.path, size: Number(card.size) || item.size})
    }
    const library = inferLibraryAlias(libraryCards.map(card => card.path))
    if (!library || alreadyMapped(db, library, scanned)) continue
    const libraryFiles = libraryCards.flatMap(card => {
      const relativePath = relativeUnderAlias(card.path, library)
      return relativePath != null ? [{relativePath, size: card.size}] : []
    })
    const score = scoreRootOverlap(libraryFiles, scannedFiles)
    if (score.suggest) rememberSuggestion(db, library, scanned, score)
  }
  return listSourceRootSuggestions(db)
}
