import {access} from 'node:fs/promises'
import type {ApiDb} from '../types/db'
import {HttpError} from '../types/errors'
import {pathVariants} from '../utils/pathVariants'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import type {MissingMediaCard, MissingMediaStatus, TrashedMissingMedia, TrashMissingMediaResult} from '../../shared/fileAvailability'
import {createDisconnectedDriveLookup, missingMediaLibraryToken, type DisconnectedDriveLookup} from './missingMediaVolumes'
import {restoreTrashMedia, softDeleteMediaMany} from './mediaTrash'
import {invalidateMediaDerivedCaches} from './mediaCacheInvalidation'
import {assertLibraryOperationCurrent} from './libraryMaintenance'

type MediaRow = {id: number; path: string | null; deletedAt: string | null; trashOriginalPath: string | null}
type LocationState = 'exists' | 'missing' | 'unknown'

export interface MissingMediaCheckOptions {
  pathState?: (filePath: string) => Promise<LocationState>
  disconnectedDrive?: DisconnectedDriveLookup
}

async function locationState(filePath: string): Promise<LocationState> {
  if (filePath.includes('!/')) {
    const {isVirtualZipPath, zipEntryExists} = await import('./zipGallery')
    if (isVirtualZipPath(filePath)) {
      const archive = filePath.slice(0, filePath.search(/\.zip!\//i) + 4)
      const archiveState = await locationState(archive)
      if (archiveState !== 'exists') return archiveState
      return await zipEntryExists(filePath) ? 'exists' : 'missing'
    }
  }
  let unknown = false
  for (const variant of pathVariants(filePath)) {
    try {
      await access(variant)
      return 'exists'
    } catch (error) {
      const code = (error as NodeJS.ErrnoException).code
      if (code !== 'ENOENT' && code !== 'ENOTDIR') unknown = true
    }
  }
  return unknown ? 'unknown' : 'missing'
}

function captureLibrary(db: ApiDb, expected?: string) {
  const token = missingMediaLibraryToken(db)
  if (expected !== undefined && expected !== token) {
    throw new HttpError(409, 'The active library changed.', {code: 'library_changed'})
  }
  return {
    token,
    assert() {
      assertLibraryOperationCurrent()
      if (missingMediaLibraryToken(db) !== token) {
        throw new HttpError(409, 'The active library changed.', {code: 'library_changed'})
      }
    },
  }
}

function readRow(db: ApiDb, id: number): MediaRow | undefined {
  return db.sqlite.prepare('SELECT id, path, deletedAt, trashOriginalPath FROM media WHERE id = ?').get(id) as MediaRow | undefined
}

function copyPaths(db: ApiDb, id: number): string[] {
  return (db.sqlite.prepare('SELECT path FROM verifiedMediaCopies WHERE mediaId = ? ORDER BY id').all(id) as Array<{path: string}>)
    .map(row => row.path)
}

async function inspect(
  db: ApiDb,
  id: number,
  expectedPath: string,
  library: string,
  check: (filePath: string) => Promise<LocationState>,
  disconnected: DisconnectedDriveLookup,
): Promise<MissingMediaStatus> {
  const base = {library, id, path: expectedPath}
  const row = readRow(db, id)
  if (!row || row.deletedAt || String(row.path || '') !== expectedPath) return {...base, state: 'changed'}
  // Cards without a path cannot be restored from Trash.
  if (!expectedPath || isRemoteMediaPath(expectedPath)) return {...base, state: 'available'}

  const copies = copyPaths(db, id)
  const paths = [expectedPath, ...copies].filter(Boolean)
  let drive: string | null = null
  for (const filePath of paths) {
    if (isRemoteMediaPath(filePath)) return {...base, state: 'available'}
    const offline = await disconnected(filePath)
    if (offline) {
      drive ??= offline
      continue
    }
    const state = await check(filePath)
    if (state !== 'missing') return {...base, state: 'available'}
    // The drive may have been disconnected between the two checks.
    const after = await disconnected(filePath)
    if (after) drive ??= after
  }
  return {...base, state: 'missing', ...(drive ? {disconnectedDrive: drive} : {})}
}

export async function getMissingMediaCardStatus(
  db: ApiDb,
  id: number,
  expectedPath: string,
  options: MissingMediaCheckOptions = {},
): Promise<MissingMediaStatus> {
  const library = captureLibrary(db)
  const result = await inspect(
    db, id, expectedPath, library.token,
    options.pathState || locationState,
    options.disconnectedDrive || createDisconnectedDriveLookup(db),
  )
  library.assert()
  return result
}

/** Moves only still-missing cards to Trash. Files on disk are never marked for deletion. */
export async function trashMissingMedia(
  db: ApiDb,
  input: {
    library: string
    items: Array<{id: number; path: string}>
    /** Disconnected drives for which the user explicitly confirmed removal. */
    confirmedDrives?: string[]
  },
  options: MissingMediaCheckOptions = {},
): Promise<TrashMissingMediaResult> {
  const library = captureLibrary(db, input.library)
  const check = options.pathState || locationState
  const disconnected = options.disconnectedDrive || createDisconnectedDriveLookup(db)
  const confirmed = new Set(input.confirmedDrives || [])
  const items = [...new Map(input.items.map(item => [item.id, item])).values()]
  const inspected: MissingMediaStatus[] = new Array(items.length)
  const copiesBefore = new Map<number, string>()

  let next = 0
  await Promise.all(Array.from({length: Math.min(8, items.length)}, async () => {
    while (next < items.length) {
      const index = next++
      const item = items[index]!
      library.assert()
      copiesBefore.set(item.id, JSON.stringify(copyPaths(db, item.id)))
      inspected[index] = await inspect(db, item.id, item.path, library.token, check, disconnected)
    }
  }))
  library.assert()

  const result = db.sqlite.transaction((): TrashMissingMediaResult => {
    const ids: number[] = []
    const skipped: MissingMediaCard[] = []
    for (const item of inspected) {
      const row = readRow(db, item.id)
      const unchanged = row && !row.deletedAt && String(row.path || '') === item.path
        && JSON.stringify(copyPaths(db, item.id)) === copiesBefore.get(item.id)
      if (item.state !== 'missing' || !unchanged || (item.disconnectedDrive && !confirmed.has(item.disconnectedDrive))) {
        skipped.push({
          id: item.id,
          path: item.path,
          ...(item.disconnectedDrive ? {disconnectedDrive: item.disconnectedDrive} : {}),
        })
        continue
      }
      ids.push(item.id)
    }
    const {deletedIds} = softDeleteMediaMany(db, ids, {purgeFile: false})
    const trashed: TrashedMissingMedia[] = deletedIds.map(id => {
      const row = readRow(db, id)!
      return {id, path: String(row.trashOriginalPath || ''), deletedAt: String(row.deletedAt || '')}
    })
    return {trashed, skipped}
  })()
  if (result.trashed.length) invalidateMediaDerivedCaches()
  return result
}

/** Undo only the specific Trash entries created by this operation. */
export function restoreMissingMedia(
  db: ApiDb,
  input: {library: string; items: TrashedMissingMedia[]},
): {restoredIds: number[]} {
  const library = captureLibrary(db, input.library)
  library.assert()
  const restoredIds = db.sqlite.transaction(() => {
    const ids = input.items.filter(item => {
      const row = readRow(db, item.id)
      return Boolean(row?.deletedAt && row.deletedAt === item.deletedAt && String(row.trashOriginalPath || '') === item.path)
    }).map(item => item.id)
    return restoreTrashMedia(db, ids)
  })()
  if (restoredIds.length) invalidateMediaDerivedCaches()
  return {restoredIds}
}
