import fs from 'fs'
import path from 'path'
import type { Statement } from 'better-sqlite3'
import type { ApiDb } from '../types/db'
import { isPathInside } from '../utils/isPathInside'
import { isDockerDataRuntime, isRealPathInsideMediaRoots } from './mediaRoots'

function realPathOrSelf(target: string): string {
  try {
    return fs.realpathSync.native(target)
  } catch {
    return path.resolve(target)
  }
}

/**
 * "Does this local path belong to the library?" for /api/get-file: a media row
 * (or its pre-trash path), a verified copy, or anything under a watched folder
 * (pending files there are previewed before they are added). In Docker the
 * mounted media roots count too. Fails closed: a lookup error means "no".
 */

const WATCHED_ROOTS_TTL_MS = 10_000

type Prepared = {
  sqlite: ApiDb['sqlite']
  knownPath: Statement<[string, string, string], unknown>
  watchedRoots: Statement<[], {path: string | null}>
}

export interface LibraryPathCheckOptions {
  now?: () => number
  /** Treat MEDIA_CHIPS_MEDIA_ROOTS (or /media/*) as library; defaults to the Docker runtime only. */
  includeMediaRoots?: boolean
}

export function createLibraryPathCheck(db: ApiDb, options: LibraryPathCheckOptions = {}) {
  const now = options.now ?? Date.now
  const includeMediaRoots = options.includeMediaRoots ?? isDockerDataRuntime()
  let prepared: Prepared | null = null
  let watchedCache: {at: number; roots: string[]; sqlite: ApiDb['sqlite']} | null = null

  // The active library can be swapped at runtime; re-prepare against the live connection.
  function statements(): Prepared {
    if (prepared && prepared.sqlite === db.sqlite) return prepared
    prepared = {
      sqlite: db.sqlite,
      knownPath: db.sqlite.prepare(`
        SELECT 1 FROM media WHERE path = ? OR trashOriginalPath = ?
        UNION ALL
        SELECT 1 FROM verifiedMediaCopies WHERE path = ?
        LIMIT 1
      `),
      watchedRoots: db.sqlite.prepare('SELECT path FROM watchedFolders') as Statement<[], {path: string | null}>,
    }
    return prepared
  }

  function watchedRoots(): string[] {
    const current = now()
    if (watchedCache && watchedCache.sqlite === db.sqlite && current - watchedCache.at < WATCHED_ROOTS_TTL_MS) {
      return watchedCache.roots
    }
    const roots = statements().watchedRoots.all()
      .map((row) => String(row.path || '').trim())
      .filter(Boolean)
      .map((root) => realPathOrSelf(root))
    watchedCache = {at: current, roots, sqlite: db.sqlite}
    return roots
  }

  return function isLibraryPath(filePath: string): boolean {
    if (!filePath) return false
    try {
      const resolved = realPathOrSelf(filePath)
      // A symlink is judged by its real target: a library row or media-root path
      // that merely names the link must not serve a file from outside.
      const requestedIsLink = (() => {
        try {
          return fs.lstatSync(filePath).isSymbolicLink()
        } catch {
          return false
        }
      })()
      if (!requestedIsLink && statements().knownPath.get(filePath, filePath, filePath)) return true
      if (statements().knownPath.get(resolved, resolved, resolved)) return true
      // Watched-folder membership follows the real target, so a symlink cannot
      // smuggle a file from outside the folder into the library preview.
      if (watchedRoots().some((root) => isPathInside(root, resolved))) return true
      return includeMediaRoots && isRealPathInsideMediaRoots(resolved)
    } catch (error) {
      console.warn('[get-file] library path lookup failed:', error instanceof Error ? error.message : error)
      return false
    }
  }
}
