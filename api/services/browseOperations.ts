import {randomUUID} from 'crypto'
import {constants} from 'fs'
import fsp from 'fs/promises'
import path from 'path'
import {folderOperationErrorCode, type FolderOperationErrorCode} from '../../shared/folderOperationErrors'
import {isCaseOnlyRename} from '../utils/caseOnlyRename'
import {normalizeMediaPath} from '../utils/normalizeUserPath'
import {renameExposesFile} from './renameAccess'
import {isPathInsideMediaRoots, isPathInsideRoot, listMediaRoots} from './mediaRoots'

export type FsOperationEntry = {
  path: string
  name: string
}

export type FsDeleteResult = {
  deleted: string[]
  failed: FsOperationFailure[]
}

export type FsOperationFailure = {
  path: string
  reason: string
  status?: number
  code?: FolderOperationErrorCode
}

export type FsCopyResult = {
  copied: string[]
  failed: FsOperationFailure[]
}

export type FsMoveResult = {
  moved: string[]
  failed: FsOperationFailure[]
}

function accessError(resolved: string): Error {
  return Object.assign(
    new Error(`Path is outside configured media roots: ${resolved}`),
    {status: 403, code: 'outside_roots'},
  )
}

async function physicalPath(resolved: string): Promise<string> {
  let existing = resolved
  while (true) {
    try {
      const canonicalExisting = await fsp.realpath(existing)
      return path.join(canonicalExisting, path.relative(existing, resolved))
    } catch (err: unknown) {
      if ((err as NodeJS.ErrnoException)?.code !== 'ENOENT') throw err
      const parent = path.dirname(existing)
      if (parent === existing) throw err
      existing = parent
    }
  }
}

export async function checkAccess(entryPath: string, envValue?: string, allowMissing = false) {
  const resolved = path.resolve(normalizeMediaPath(entryPath))
  if (!isPathInsideMediaRoots(resolved, envValue)) throw accessError(resolved)

  let physical: string
  try {
    physical = allowMissing ? await physicalPath(resolved) : await fsp.realpath(resolved)
  } catch (err: unknown) {
    // Preserve normal filesystem errors for existing sources, while allowing
    // callers that create destinations to validate their physical parent.
    if (!allowMissing || (err as NodeJS.ErrnoException)?.code !== 'ENOENT') throw err
    physical = await physicalPath(resolved)
  }
  if (!await isPhysicalPathInsideMediaRoots(physical, envValue)) throw accessError(resolved)
  return {resolved, physical}
}

function isPathInside(parent: string, child: string): boolean {
  const relative = path.relative(parent, child)
  return relative === '' || (!path.isAbsolute(relative) && !relative.startsWith('..'))
}

async function isPhysicalPathInsideMediaRoots(target: string, envValue?: string): Promise<boolean> {
  const configuredRoots = envValue?.trim()
    ? envValue.split(',').map((root) => path.resolve(normalizeMediaPath(root.trim()))).filter(Boolean)
    : listMediaRoots().map((root) => root.path)
  const physicalRoots = await Promise.all(configuredRoots.map(async (root) => {
    try {
      return await fsp.realpath(root)
    } catch {
      return null
    }
  }))
  return physicalRoots.some((root) => root != null && isPathInsideRoot(target, root))
}

async function removeRecursive(targetPath: string): Promise<void> {
  const stat = await fsp.stat(targetPath)
  if (stat.isDirectory()) {
    await fsp.rm(targetPath, {recursive: true, force: true})
  } else {
    await fsp.unlink(targetPath)
  }
}

async function copyRecursive(src: string, dest: string): Promise<void> {
  const stat = await fsp.stat(src)
  if (stat.isDirectory()) {
    await fsp.cp(src, dest, {recursive: true, force: false, errorOnExist: true})
  } else {
    await fsp.cp(src, dest, {force: false, errorOnExist: true})
  }
}

/** Files macOS writes by itself; they may come and go during a copy. */
const isSystemLeftover = (name: string) => name === '.DS_Store' || name.startsWith('._')

/**
 * Throws unless everything in the source is in the copy too, then gives the copy the dates of the source as a
 * rename would. Extra files in the copy are fine: macOS adds `._` files on some disks.
 */
async function verifyCopy(src: string, copy: string): Promise<void> {
  const original = await fsp.lstat(src)
  const copied = await fsp.lstat(copy).catch(() => null)
  const same = copied != null
    && copied.isDirectory() === original.isDirectory()
    && (!original.isFile() || copied.size === original.size)
  if (!same) throw new Error(`The source changed while it was being moved: ${src}`)

  if (original.isDirectory()) {
    for (const name of await fsp.readdir(src)) {
      if (!isSystemLeftover(name)) await verifyCopy(path.join(src, name), path.join(copy, name))
    }
  }
  // Some network disks refuse to change dates; the move still counts.
  if (!original.isSymbolicLink()) await fsp.utimes(copy, original.atime, original.mtime).catch(() => undefined)
}

async function moveToTarget(src: string, target: string): Promise<void> {
  try {
    await fsp.rename(src, target)
  } catch (err: unknown) {
    if ((err as NodeJS.ErrnoException)?.code !== 'EXDEV') throw err
    await moveAcrossDisks(src, target)
  }
}

/**
 * Another disk (every mounted volume in Docker is one) cannot be reached by a rename. The copy gets its final
 * name only when complete, and the source is removed only after the copy was compared with it.
 */
async function moveAcrossDisks(src: string, target: string): Promise<void> {
  // A read-only source would be found out only after copying all of it.
  await fsp.access(path.dirname(src), constants.W_OK)

  const partial = path.join(path.dirname(target), `.${randomUUID()}.mediachips-move`)
  try {
    await fsp.cp(src, partial, {recursive: true, force: false, errorOnExist: true, verbatimSymlinks: true})
    await verifyCopy(src, partial)
    await preflightTarget(target)
    await fsp.rename(partial, target)
  } catch (err: unknown) {
    await fsp.rm(partial, {recursive: true, force: true}).catch(() => undefined)
    throw err
  }

  try {
    await fsp.rm(src, {recursive: true})
  } catch (err: unknown) {
    // Part of a folder may be gone already, so the copy is the only complete one and has to stay.
    // Leftovers of the source are duplicates; the library follows the copy.
    console.warn('Moved to another disk, but the source could not be removed completely:', src, err)
  }
}

function targetConflictError(target: string): Error {
  return Object.assign(
    new Error(`A file or folder already exists at destination: ${target}`),
    {status: 409, code: 'name_exists'},
  )
}

/**
 * Prevent copy/move operations from replacing any existing filesystem entry.
 * lstat treats symlinks (including dangling ones) as existing; access closes
 * the small gap where a path appears between the lstat check and use.
 */
async function preflightTarget(target: string): Promise<void> {
  try {
    await fsp.lstat(target)
    throw targetConflictError(target)
  } catch (err: unknown) {
    if ((err as {status?: number})?.status === 409) throw err
    if ((err as NodeJS.ErrnoException)?.code !== 'ENOENT') throw err
  }

  try {
    await fsp.access(target)
  } catch (err: unknown) {
    if ((err as NodeJS.ErrnoException)?.code === 'ENOENT') return
    throw err
  }

  throw targetConflictError(target)
}

function toOperationFailure(entryPath: string, err: unknown): FsOperationFailure {
  const code = folderOperationErrorCode(err)
  return {
    path: entryPath,
    reason: (err as Error)?.message || 'Unknown error',
    ...((err as {status?: number})?.status === 409 ? {status: 409} : {}),
    ...(code ? {code} : {}),
  }
}

export async function deleteEntries(
  entries: FsOperationEntry[],
  envValue?: string,
): Promise<FsDeleteResult> {
  const deleted: string[] = []
  const failed: FsDeleteResult['failed'] = []

  for (const entry of entries) {
    try {
      const {resolved} = await checkAccess(entry.path, envValue)
      await removeRecursive(resolved)
      deleted.push(entry.path)
    } catch (err: unknown) {
      failed.push(toOperationFailure(entry.path, err))
    }
  }

  return {deleted, failed}
}

export async function copyEntries(
  entries: FsOperationEntry[],
  destination: string,
  envValue?: string,
): Promise<FsCopyResult> {
  const copied: string[] = []
  const failed: FsCopyResult['failed'] = []

  const {resolved: dest, physical: physicalDest} = await checkAccess(destination, envValue, true)

  for (const entry of entries) {
    try {
      const {resolved: src, physical: physicalSrc} = await checkAccess(entry.path, envValue)
      const basename = path.basename(src)
      if ((await fsp.stat(src)).isDirectory() && isPathInside(physicalSrc, physicalDest)) {
        throw new Error('Cannot copy a directory into itself')
      }
      const target = path.join(dest, basename)
      await preflightTarget(target)
      await copyRecursive(src, target)
      copied.push(entry.path)
    } catch (err: unknown) {
      failed.push(toOperationFailure(entry.path, err))
    }
  }

  return {copied, failed}
}

export async function moveEntries(
  entries: FsOperationEntry[],
  destination: string,
  envValue?: string,
): Promise<FsMoveResult> {
  const moved: string[] = []
  const failed: FsMoveResult['failed'] = []

  const {resolved: dest, physical: physicalDest} = await checkAccess(destination, envValue, true)

  for (const entry of entries) {
    try {
      const {resolved: src, physical: physicalSrc} = await checkAccess(entry.path, envValue)
      const basename = path.basename(src)
      if ((await fsp.stat(src)).isDirectory() && isPathInside(physicalSrc, physicalDest)) {
        throw new Error('Cannot move a directory into itself')
      }
      const target = path.join(dest, basename)
      await preflightTarget(target)
      await moveToTarget(src, target)
      moved.push(entry.path)
    } catch (err: unknown) {
      failed.push(toOperationFailure(entry.path, err))
    }
  }

  return {moved, failed}
}

export function validateEntries(
  entries: unknown,
): entries is FsOperationEntry[] {
  if (!Array.isArray(entries) || !entries.length) {
    throw Object.assign(new Error('Entries array is required and must be non-empty'), {status: 400})
  }
  for (const entry of entries) {
    if (
      typeof entry !== 'object'
      || entry == null
      || typeof (entry as FsOperationEntry).path !== 'string'
      || !(entry as FsOperationEntry).path.trim()
    ) {
      throw Object.assign(
        new Error('Each entry must have a non-empty string "path"'),
        {status: 400},
      )
    }
  }
  return true
}

export async function createFolder(
  targetPath: string,
  envValue?: string,
): Promise<{created: string}> {
  const {resolved} = await checkAccess(targetPath, envValue, true)
  try {
    await fsp.mkdir(resolved, {recursive: false})
  } catch (err: unknown) {
    if ((err as NodeJS.ErrnoException)?.code === 'EEXIST') throw targetConflictError(resolved)
    throw err
  }
  return {created: targetPath}
}

/** Creates an empty file; refuses to touch an existing one (flag `wx`). */
export async function createFile(
  targetPath: string,
  envValue?: string,
): Promise<{created: string}> {
  const {resolved} = await checkAccess(targetPath, envValue, true)
  try {
    await fsp.writeFile(resolved, '', {flag: 'wx'})
  } catch (err: unknown) {
    if ((err as NodeJS.ErrnoException)?.code === 'EEXIST') {
      throw Object.assign(new Error('A file or folder with this name already exists'), {status: 409, code: 'name_exists'})
    }
    throw err
  }
  return {created: targetPath}
}

export async function renameEntry(
  oldPath: string,
  newName: string,
  envValue?: string,
  isLibraryPath: (filePath: string) => boolean = () => false,
): Promise<{renamed: string}> {
  const {resolved: resolvedOld} = await checkAccess(oldPath, envValue)
  const dir = path.dirname(resolvedOld)
  const resolvedNew = path.join(dir, newName)

  // Validate new name doesn't contain path separators
  if (path.basename(newName) !== newName || !newName.trim()) {
    throw Object.assign(
      new Error('Invalid name'),
      {status: 400, code: 'invalid_name'},
    )
  }

  // Check the new path is also inside media roots
  await checkAccess(resolvedNew, envValue, true)

  // The file browser shows more than the app serves; a new extension must not get around that.
  if ((await fsp.stat(resolvedOld)).isFile() && renameExposesFile(resolvedOld, resolvedNew, isLibraryPath)) {
    throw Object.assign(
      new Error('This file cannot be renamed to a media type'),
      {status: 403, code: 'media_type_rename'},
    )
  }

  // Unlike access(), this also sees a dangling symlink, which the rename would replace.
  if (!(await isCaseOnlyRename(resolvedOld, resolvedNew))) await preflightTarget(resolvedNew)

  await fsp.rename(resolvedOld, resolvedNew)
  return {renamed: resolvedNew}
}
