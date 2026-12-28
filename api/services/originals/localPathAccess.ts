import fs from 'fs'
import os from 'os'
import path from 'path'
import type {ApiDb} from '../../types/db'
import {isPathInside} from '../../utils/isPathInside'
import {isRealPathInside, realPathOfPossiblyMissing} from '../../utils/realPathContainment'
import {createLibraryPathCheck} from '../libraryPathCheck'
import {isManagedMediaPath} from '../mediaRoots'

const PARENT_TTL_MS = 10_000

function realOrResolved(target: string): string {
  try {
    return fs.realpathSync.native(target)
  } catch {
    return path.resolve(target)
  }
}

const HOME = realOrResolved(os.homedir())
const TMP = realOrResolved(os.tmpdir())

type ParentCache = {
  at: number
  sqlite: ApiDb['sqlite']
  dirs: string[]
}

let parentCache: ParentCache | null = null

function isFilesystemRoot(dir: string): boolean {
  return dir === path.parse(dir).root
}

function isBroadRoot(dir: string): boolean {
  return dir === HOME || dir === TMP || isFilesystemRoot(dir)
}

/** Folders of library files, walking up until home, tmp or a volume root. */
function folderTreeRoots(start: string): string[] {
  const roots: string[] = []
  let dir = start
  if (dir === HOME || dir === TMP) return [dir]
  while (dir && !isBroadRoot(dir) && !isFilesystemRoot(path.dirname(dir))) {
    roots.push(dir)
    const parent = path.dirname(dir)
    if (parent === dir) break
    dir = parent
  }
  return roots
}

function libraryFolderRoots(db: ApiDb): string[] {
  const now = Date.now()
  if (parentCache && parentCache.sqlite === db.sqlite && now - parentCache.at < PARENT_TTL_MS) {
    return parentCache.dirs
  }
  const rows = db.sqlite.prepare(`
    SELECT path FROM media WHERE path IS NOT NULL AND path != ''
    UNION
    SELECT trashOriginalPath FROM media WHERE trashOriginalPath IS NOT NULL AND trashOriginalPath != ''
    UNION
    SELECT path FROM verifiedMediaCopies WHERE path IS NOT NULL AND path != ''
  `).all() as Array<{path?: string | null}>
  const dirs = [...new Set(rows.flatMap((row) => {
    const value = String(row.path || '')
    if (!value || value.includes('://')) return []
    try {
      return folderTreeRoots(realPathOfPossiblyMissing(path.dirname(value)))
    } catch {
      return folderTreeRoots(path.resolve(path.dirname(value)))
    }
  }))]
  parentCache = {at: now, sqlite: db.sqlite, dirs}
  return dirs
}

/** Local originals may be read or written only next to library files or under managed roots. */
export function createLocalOriginalPathCheck(db: ApiDb) {
  const isLibraryPath = createLibraryPathCheck(db)
  return function isAllowedLocalOriginalPath(target: string): boolean {
    if (!target || !path.isAbsolute(target) || target.includes('\0')) return false
    try {
      if (db.path && (isRealPathInside(db.path, target) || isPathInside(db.path, target))) return true
      if (isLibraryPath(target) || isManagedMediaPath(target)) return true
      const resolved = realPathOfPossiblyMissing(target)
      return libraryFolderRoots(db).some((dir) => isPathInside(dir, resolved))
    } catch {
      return false
    }
  }
}

export function isAllowedPreviewInputPath(db: ApiDb, dbPath: string | null | undefined, target: string): boolean {
  if (!target) return false
  try {
    if (dbPath && isRealPathInside(dbPath, target)) return true
  } catch {
    // Fall through to the library check.
  }
  if (dbPath && isPathInside(dbPath, target)) return true
  try {
    return createLocalOriginalPathCheck(db)(target)
  } catch {
    return false
  }
}
