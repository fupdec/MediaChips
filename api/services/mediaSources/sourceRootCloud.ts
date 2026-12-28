import type {ApiDb} from '../../types/db'
import type {StorageAliasInput} from '../../../shared/sourceRootMapping'
import {parseCloudMediaPath} from '../../../shared/cloudAccounts'
import {parseDriveMediaPath} from '../../../shared/cloudDrive'
import {DEFAULT_DRIVE_CONNECTION_ID} from '../../../shared/mediaSources'
import type {SourceObject, SourceReadAdapter} from './adapter'
import {joinRemoteRoot, relativeUnderAlias} from './sourceRootPaths'
import {sourceError} from './context'

export type RootOpen = (db: ApiDb, alias: StorageAliasInput, signal: AbortSignal) => Promise<{adapter: SourceReadAdapter; close: () => void}>
export type IndexedFile = {relativePath: string; file: SourceObject}

export const isCloudAlias = (alias: StorageAliasInput) =>
  alias.kind === 'gdrive' || alias.kind === 'onedrive' || alias.kind === 'dropbox'

export function cloudKeyForAlias(filePath: string, alias: StorageAliasInput): string | null {
  if (!isCloudAlias(alias)) return null
  const cloud = parseCloudMediaPath(filePath)
  if (cloud) return cloud.provider === alias.kind && cloud.connectionId === alias.connectionId ? cloud.resourceKey : null
  if (alias.kind === 'gdrive' && alias.connectionId === DEFAULT_DRIVE_CONNECTION_ID) return parseDriveMediaPath(filePath)
  return null
}

function exists(db: ApiDb, table: string) {
  return !!db.sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(table)
}

/** Cloud providers store opaque IDs, so previous locations are read only from the library catalog. */
export function storedCloudResources(db: ApiDb, alias: StorageAliasInput, resources: Array<{mediaId: number; path: string; size: number}>) {
  const catalog = new Map<string, string>()
  const selected = new Set<string>()
  const root = alias.rootKey === 'root' ? '' : alias.rootKey
  let catalogKnown = false
  if (exists(db, 'sourceCatalogRoots') && exists(db, 'sourceCatalogEntries')) {
    const rows = db.sqlite.prepare(`SELECT r.rootKey AS rootKey, e.resourceKey AS resourceKey, e.name AS name
      FROM sourceCatalogEntries e JOIN sourceCatalogRoots r ON r.id = e.rootId WHERE r.connectionId = ?`)
      .all(alias.connectionId || '') as Array<{rootKey: string; resourceKey: string; name: string}>
    for (const row of rows) {
      catalog.set(row.resourceKey, row.name)
      if (row.rootKey === root) selected.add(row.resourceKey)
    }
    catalogKnown = !!db.sqlite.prepare('SELECT 1 FROM sourceCatalogRoots WHERE connectionId = ? AND rootKey = ? AND lastResult IS NOT NULL')
      .get(alias.connectionId || '', root)
  }
  const cards = new Map<number, {basename: string | null; name: string | null}>()
  const result: Array<{mediaId: number; path: string; size: number; relativePath: string}> = []
  let unknownFolder = false
  for (const resource of resources) {
    const key = cloudKeyForAlias(resource.path, alias)
    if (key == null) continue
    const legacy = relativeUnderAlias(resource.path, alias)
    if (root && !selected.has(key) && !legacy) {
      if (!catalogKnown) unknownFolder = true
      continue
    }
    let name = catalog.get(key) || ''
    if (!name) {
      if (!cards.has(resource.mediaId)) {
        const card = db.sqlite.prepare('SELECT basename, name FROM media WHERE id = ?').get(resource.mediaId) as
          {basename: string | null; name: string | null} | undefined
        cards.set(resource.mediaId, card || {basename: null, name: null})
      }
      const card = cards.get(resource.mediaId)!
      name = card.basename || card.name || ''
    }
    // Preserve compatibility with libraries whose cloud keys already contain relative paths.
    const relativePath = legacy && legacy.includes('/') ? legacy : name
    if (relativePath) result.push({...resource, relativePath})
  }
  if (!result.length && unknownFolder) throw sourceError('cloud_folder_not_cataloged', 409)
  return result
}

/** Reads only the destination. Directory listings are reused within one mapping operation. */
export function createDestinationIndex(db: ApiDb, alias: StorageAliasInput, signal: AbortSignal, open: RootOpen) {
  const directories = new Map<string, Promise<SourceObject[]>>()
  let all: Promise<IndexedFile[]> | undefined

  const list = (key: string) => {
    let pending = directories.get(key)
    if (!pending) {
      pending = (async () => {
        const opened = await open(db, alias, signal)
        try {
          const entries: SourceObject[] = []
          const tokens = new Set<string>()
          let token: string | undefined
          do {
            signal.throwIfAborted()
            const page = await opened.adapter.list(key, token, signal)
            entries.push(...page.entries)
            if (entries.length > 500_000) throw sourceError('catalog_too_large')
            token = page.nextPageToken
            if (token && tokens.has(token)) throw sourceError('invalid_pagination')
            if (token) tokens.add(token)
          } while (token)
          return entries
        } finally { opened.close() }
      })()
      directories.set(key, pending)
    }
    return pending
  }

  const root = isCloudAlias(alias) ? alias.rootKey || 'root' : alias.rootKey

  async function resolveCloud(relativePath: string): Promise<SourceObject> {
    const parts = relativePath.split('/')
    let key = root
    let found: SourceObject | undefined
    for (let i = 0; i < parts.length; i++) {
      const matches = (await list(key)).filter(entry => entry.name === parts[i])
      if (matches.length !== 1) throw sourceError(matches.length ? 'ambiguous_mapping' : 'not_found')
      found = matches[0]
      if (i < parts.length - 1 && !found.isDirectory) throw sourceError('not_found')
      key = found.resourceKey
    }
    if (!found) throw sourceError('not_found')
    return found
  }

  /** `skipUnreadable` ignores inaccessible subfolders (system folders on a volume root); the root itself must be readable. */
  function inventory(skipUnreadable = false): Promise<IndexedFile[]> {
    if (!all) all = (async () => {
      const result: IndexedFile[] = []
      const pending = [{key: root, relativePath: ''}]
      const seen = new Set<string>()
      let count = 0
      while (pending.length) {
        signal.throwIfAborted()
        const current = pending.pop()!
        if (seen.has(current.key)) continue
        seen.add(current.key)
        let entries: SourceObject[]
        try { entries = await list(current.key) }
        catch (err) {
          signal.throwIfAborted()
          if (!skipUnreadable || current.key === root || (err as {code?: string}).code === 'catalog_too_large') throw err
          continue
        }
        for (const entry of entries) {
          if (++count > 500_000) throw sourceError('catalog_too_large')
          const relativePath = joinRemoteRoot(current.relativePath, entry.name)
          if (entry.isDirectory) pending.push({key: entry.resourceKey, relativePath})
          else result.push({relativePath, file: entry})
        }
      }
      return result
    })()
    return all
  }

  return {resolveCloud, inventory}
}
