import fs from 'node:fs'
import path from 'node:path'
import {randomUUID} from 'node:crypto'

/**
 * Small settings and secret files must survive a crash or power cut mid-write. Writing in place
 * can leave an empty or half-written file (a lost library list, a reset Pro trial, a signed-out
 * cloud account). These files are written next to the target, flushed to disk, renamed over it
 * (atomic on one filesystem) and the folder is flushed too, so after a power cut there is either
 * the old file or the new one.
 */

export type DurableWriteOptions = {
  mode?: number
  /**
   * Bind-mounted files (Docker/Synology) can refuse the rename. With this set, such a file is
   * written in place instead (and still flushed), which is how these files were written before.
   */
  inPlaceWhenRenameFails?: (error: NodeJS.ErrnoException) => boolean
  /** Never replace an existing file; throws EEXIST instead. */
  exclusive?: boolean
}

function errnoCode(error: unknown): string {
  return error && typeof error === 'object' && 'code' in error ? String((error as {code?: unknown}).code) : ''
}

function writeAndFlush(file: string, data: string | Uint8Array, flags: string, mode?: number) {
  const fd = fs.openSync(file, flags, mode)
  try {
    fs.writeFileSync(fd, data)
    fs.fsyncSync(fd)
  } finally {
    fs.closeSync(fd)
  }
}

/** Makes sure a file written by another process (ffmpeg) is on disk, not only in the cache. */
export function flushFile(file: string) {
  const fd = fs.openSync(file, 'r+')
  try { fs.fsyncSync(fd) } finally { fs.closeSync(fd) }
}

/** Flushes the rename itself. Windows cannot open folders for this; NTFS renames are journaled. */
export function flushDirectory(directory: string) {
  let fd: number | undefined
  try {
    fd = fs.openSync(directory, 'r')
    fs.fsyncSync(fd)
  } catch {
    // Not supported on this platform or filesystem; the data itself is already on disk.
  } finally {
    if (fd !== undefined) fs.closeSync(fd)
  }
}

export function writeFileDurably(filePath: string, data: string | Uint8Array, options: DurableWriteOptions = {}): void {
  const directory = path.dirname(filePath)
  fs.mkdirSync(directory, {recursive: true})
  const temporary = `${filePath}.${randomUUID()}.tmp`
  try {
    writeAndFlush(temporary, data, 'wx', options.mode)
    if (options.exclusive) {
      // link() fails when the target exists, so a concurrent writer can never be overwritten.
      try {
        fs.linkSync(temporary, filePath)
      } catch (error) {
        if (errnoCode(error) === 'EEXIST') throw error
        if (fs.existsSync(filePath)) throw Object.assign(new Error(`File already exists: ${filePath}`), {code: 'EEXIST'})
        fs.renameSync(temporary, filePath)
      }
    } else {
      try {
        fs.renameSync(temporary, filePath)
      } catch (error) {
        if (!options.inPlaceWhenRenameFails?.(error as NodeJS.ErrnoException)) throw error
        writeAndFlush(filePath, data, 'w', options.mode)
      }
    }
    flushDirectory(directory)
  } finally {
    fs.rmSync(temporary, {force: true})
  }
}
