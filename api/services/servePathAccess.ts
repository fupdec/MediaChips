import fs from 'fs'
import path from 'path'
import {isRealPathInsideMediaRoots} from './mediaRoots'

export function realPathOrSelf(target: string): string {
  try {
    return fs.realpathSync.native(target)
  } catch {
    return path.resolve(target)
  }
}

/** Folder-browser roots: Docker media mounts, or desktop system places. */
export function isBrowsableServePath(target: string): boolean {
  if (!target) return false
  // Judge the real target so a link under a browse root cannot expose a file outside it.
  return isRealPathInsideMediaRoots(realPathOrSelf(target))
}

export function isLibraryOrBrowsablePath(
  target: string,
  isLibraryPath: (filePath: string) => boolean,
): boolean {
  if (!target) return false
  const resolved = realPathOrSelf(target)
  return isLibraryPath(target) || isLibraryPath(resolved) || isBrowsableServePath(resolved)
}
