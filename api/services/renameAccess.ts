import path from 'path'
import {lstatSync} from 'node:fs'
import {isRealPathInside} from '../utils/realPathContainment'
import {isManagedMediaPath} from './mediaRoots'
import type { ApiDb } from '../types/db'
import { pathVariants } from '../utils/pathVariants'
import { evaluateFileServe } from './fileServePolicy'
import { extensionOf, isLaunchablePath } from './launchablePath'
import { createLibraryPathCheck } from './libraryPathCheck'

type LibraryCheck = (filePath: string) => boolean

/**
 * True when the new name would make /api/get-file serve a file it refuses under the old
 * one (`private.txt` -> `private.jpg`), i.e. the rename is a way around the file policy.
 */
export function renameExposesFile(oldPath: string, newPath: string, isLibraryPath: LibraryCheck): boolean {
  return !evaluateFileServe(oldPath, {isLibraryPath}).allowed
    && evaluateFileServe(newPath, {isLibraryPath}).allowed
}

/**
 * Guard for the rename requests that take plain paths (HTTP and the /moving socket).
 * Only files of the library may be renamed, and not into something the file policy
 * blocks or the OS would run.
 */
export function createRenameAccessCheck(db: ApiDb, isLibraryPath: LibraryCheck = createLibraryPathCheck(db)) {
  return function isRenameAllowed(oldPath: unknown, newPath: unknown): boolean {
    if (typeof oldPath !== 'string' || typeof newPath !== 'string') return false
    if (!path.isAbsolute(oldPath) || !path.isAbsolute(newPath)) return false

    if ([oldPath, newPath].some(p => p.includes('\0') || p.split(/[\\/]/).includes('..'))) return false
    const source = path.resolve(oldPath)
    const target = path.resolve(newPath)
    if (!pathVariants(source).some((candidate) => isLibraryPath(candidate))) return false
    try {
      const entry = lstatSync(source, {throwIfNoEntry: false})
      if (entry && !entry.isFile()) return false
      if (lstatSync(target, {throwIfNoEntry: false})?.isSymbolicLink()) return false
      if (path.dirname(source) !== path.dirname(target)
        && !isRealPathInside(path.dirname(source), target)
        && !isManagedMediaPath(target)) return false
    } catch {
      return false
    }
    if (!evaluateFileServe(source).allowed || !evaluateFileServe(target).allowed) return false
    return !isLaunchablePath(target) || extensionOf(target) === extensionOf(source)
  }
}
