import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import type {ApiDb} from '../types/db'
import {isRemoteMediaPath, isNasMediaPath} from '../../shared/remoteMedia'
import {isCloudMediaPath} from '../../shared/cloudAccounts'
import {isDriveMediaPath} from '../../shared/cloudDrive'
import {isWebVideoPath} from '../../shared/webVideo'
import {COMIC_CACHE_FOLDER} from '../../shared/comics'
import {openCopySource, type OpenCopySource} from './mediaSources/copies'
import {resolveMediaLocation, nasVersionMatches} from './mediaSources/locations'
import type {SourceReadAdapter} from './mediaSources/adapter'
import {createRemoteComicBytes, downloadRemoteComic, type ComicByteSource} from './comicBytes'
import {ComicError} from './comicPages'
import {MAX_UNPACK_ARCHIVE_BYTES} from './comicUnpack'

export type RemoteComicHandle = {
  stamp: string
  size: number
  adapter: SourceReadAdapter
  key: string
  bytes: ComicByteSource
  close: () => void
}

const READABLE_REMOTE = (value: unknown) =>
  isNasMediaPath(value) || isDriveMediaPath(value) || isCloudMediaPath(value)

/** Web pages are not comic archives; NAS, WebDAV, SFTP and the cloud adapters share Range reads. */
export function isReadableRemoteComicPath(value: unknown): boolean {
  return READABLE_REMOTE(value)
}

export function isUnsupportedRemoteComicPath(value: unknown): boolean {
  return isRemoteMediaPath(value) && !READABLE_REMOTE(value) || isWebVideoPath(value)
}

export async function openRemoteComic(
  db: ApiDb,
  mediaId: number,
  mediaPath: string,
  open: OpenCopySource = openCopySource,
  signal: AbortSignal = AbortSignal.timeout(120_000),
): Promise<RemoteComicHandle> {
  if (!READABLE_REMOTE(mediaPath)) {
    throw new ComicError('comic_remote', 'This comic is stored on a source that cannot be opened')
  }
  let resolved: ReturnType<typeof resolveMediaLocation>
  try {
    resolved = resolveMediaLocation(db, mediaId)
  } catch {
    throw new ComicError('comic_not_found', 'The comic file is missing')
  }
  if (resolved.provider === 'local') throw new ComicError('comic_not_found', 'The comic file is missing')

  let adapter: SourceReadAdapter | undefined
  try {
    const opened = await open(db, mediaPath, signal)
    adapter = opened.adapter
    const file = await adapter.stat(opened.key, signal)
    if (file.isDirectory || !Number.isSafeInteger(file.size) || file.size <= 0) {
      throw new ComicError('comic_not_found', 'The comic file is missing')
    }
    const stored = resolved.location.version
    const matches = resolved.provider === 'nas' ? nasVersionMatches(stored, file.version) : !stored || stored === file.version
    if (!matches) throw new ComicError('comic_not_found', 'The comic file changed')
    return {
      stamp: `${file.size}|${file.version}`,
      size: file.size,
      adapter,
      key: opened.key,
      bytes: createRemoteComicBytes(adapter, opened.key, file.size, signal),
      close: () => adapter!.close(),
    }
  } catch (error) {
    adapter?.close()
    if (error instanceof ComicError) throw error
    throw new ComicError('comic_not_found', 'The comic file cannot be read')
  }
}

/** RAR and 7z need the whole archive on disk; the copy stays inside the library cache. */
export async function materializeRemoteComic(
  dbPath: string,
  handle: RemoteComicHandle,
  signal?: AbortSignal,
): Promise<string> {
  if (handle.size > MAX_UNPACK_ARCHIVE_BYTES) {
    throw new ComicError('comic_too_large', 'The archive is too large to unpack')
  }
  const dir = path.join(dbPath, COMIC_CACHE_FOLDER, 'archives')
  await fs.promises.mkdir(dir, {recursive: true})
  const file = path.join(dir, crypto.createHash('sha256').update(handle.stamp).digest('hex'))
  const existing = await fs.promises.stat(file).catch(() => null)
  if (existing?.isFile() && existing.size === handle.size) return file
  await downloadRemoteComic(handle.adapter, handle.key, handle.size, file, signal)
  return file
}
