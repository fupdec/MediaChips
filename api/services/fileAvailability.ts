import type {ApiDb} from '../types/db'
import {createMediaRepository} from '../db/repositories/media'
import {findVerifiedCopyPaths} from '../db/repositories/fileAvailability'
import {fileExists} from './contentHash'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import {commonMissingFileFolder, missingFileFolder} from '../../shared/fileAvailability'
export {missingFileFolder}
import type {DisconnectedDrive, FileAvailabilityEvent, FileAvailabilityReport, MissingFileFolder, MissingMediaCard} from '../../shared/fileAvailability'
import {createDisconnectedDriveLookup, missingMediaLibraryToken, type DisconnectedDriveLookup} from './missingMediaVolumes'

const CONCURRENCY = 16
const CHUNK_SIZE = 200
const MAX_FOLDERS = 100
const SAMPLE_PATHS = 5

type CardState = 'available' | 'copy' | 'missing' | 'remote'

/** Read-only check of every active card. Remote locations are reported separately. */
export async function* iterateFileAvailability(
  db: ApiDb,
  options: {
    shouldStop?: () => boolean
    pathExists?: (filePath: string) => Promise<boolean>
    includeCards?: boolean
    disconnectedDrive?: DisconnectedDriveLookup
  } = {},
): AsyncGenerator<FileAvailabilityEvent> {
  const shouldStop = options.shouldStop || (() => false)
  const pathExists = options.pathExists || fileExists
  const sqlite = db.sqlite
  const drizzle = db.drizzle
  const databasePath = db.path
  const assertLibrary = () => {
    if (db.sqlite !== sqlite || db.drizzle !== drizzle || db.path !== databasePath) {
      throw new Error('The active library changed.')
    }
  }

  const cards = createMediaRepository(drizzle).findAllForMissingScanOrderedById()
  const copies = new Map<number, string[]>()
  for (const copy of findVerifiedCopyPaths(drizzle)) {
    const list = copies.get(copy.mediaId)
    if (list) list.push(copy.path)
    else copies.set(copy.mediaId, [copy.path])
  }

  const report: FileAvailabilityReport = {
    total: cards.length,
    processed: 0,
    available: 0,
    availableCopies: 0,
    missing: 0,
    remote: 0,
    folders: [],
    folderCount: 0,
    stopped: false,
  }
  const folders = new Map<string, MissingFileFolder>()
  const missingCards: MissingMediaCard[] = []
  const library = options.includeCards ? missingMediaLibraryToken(db) : undefined

  const check = async (id: number, primary: string): Promise<CardState> => {
    const paths = [primary, ...(copies.get(id) || [])].filter(Boolean)
    for (const [index, filePath] of paths.entries()) {
      if (shouldStop()) return 'missing'
      if (isRemoteMediaPath(filePath)) continue
      if (await pathExists(filePath)) return index === 0 && filePath === primary ? 'available' : 'copy'
    }
    return paths.some(filePath => isRemoteMediaPath(filePath)) ? 'remote' : 'missing'
  }

  for (let offset = 0; offset < cards.length && !shouldStop(); offset += CHUNK_SIZE) {
    const chunk = cards.slice(offset, offset + CHUNK_SIZE)
    const results: Array<CardState | undefined> = new Array(chunk.length)
    let next = 0
    await Promise.all(Array.from({length: Math.min(CONCURRENCY, chunk.length)}, async () => {
      while (!shouldStop()) {
        const index = next++
        if (index >= chunk.length) return
        const card = chunk[index]!
        const state = await check(Number(card.id), String(card.path || ''))
        if (!shouldStop()) results[index] = state
      }
    }))
    assertLibrary()

    chunk.forEach((card, index) => {
      const state = results[index]
      if (!state) return
      report.processed++
      if (state === 'available') report.available++
      else if (state === 'copy') report.availableCopies++
      else if (state === 'remote') report.remote++
      else {
        report.missing++
        const filePath = String(card.path || '')
        if (options.includeCards) missingCards.push({id: Number(card.id), path: filePath})
        const location = missingFileFolder(filePath)
        let folder = folders.get(location.folder)
        if (!folder) {
          folder = {...location, count: 0, paths: []}
          folders.set(location.folder, folder)
        }
        folder.count++
        if (folder.paths.length < SAMPLE_PATHS) folder.paths.push(filePath)
      }
    })

    const {folders: _folders, folderCount: _folderCount, stopped: _stopped, ...counts} = report
    yield {type: 'progress', ...counts}
  }

  assertLibrary()
  report.stopped = shouldStop() && report.processed < report.total
  report.folderCount = folders.size
  report.folders = [...folders.values()]
    .sort((a, b) => b.count - a.count || a.folder.localeCompare(b.folder))
    .slice(0, MAX_FOLDERS)
  for (const folder of folders.values()) {
    if (folder.canRestore) {
      report.restore = {folder: commonMissingFileFolder(folders.values())}
      break
    }
  }
  if (options.includeCards) {
    const disconnected = options.disconnectedDrive || createDisconnectedDriveLookup(db)
    const drives = new Map<string, DisconnectedDrive>()
    for (const card of missingCards) {
      for (const filePath of [card.path, ...(copies.get(card.id) || [])]) {
        if (!filePath || isRemoteMediaPath(filePath)) continue
        const drive = await disconnected(filePath)
        if (drive) {
          card.disconnectedDrive = drive
          const entry = drives.get(drive)
          if (entry) entry.count++
          else drives.set(drive, {drive, count: 1})
          break
        }
      }
    }
    assertLibrary()
    if (missingMediaLibraryToken(db) !== library) throw new Error('The active library changed.')
    report.missingCards = missingCards
    report.disconnectedDrives = [...drives.values()]
    report.library = library
  }
  yield {type: 'complete', ...report}
}
