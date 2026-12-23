import {randomUUID} from 'node:crypto'
import {open, rename, stat, unlink} from 'node:fs/promises'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import type {DuplicateFileDeletion, DuplicateKeptReason} from '../../shared/duplicateFileDeletion'
import {createMediaRepository} from '../db/repositories/media'
import type {ApiDb} from '../types/db'
import {HttpError} from '../types/errors'
import {normalizeMediaPath} from '../utils/normalizeUserPath'
import {resolveExistingPath} from './contentHash'
import {applyMediaRelinks} from './mediaRelink'
import {isVirtualZipPath} from './zipGallery'

const COMPARE_CHUNK_BYTES = 1024 * 1024

function keep(reason: DuplicateKeptReason, message: string): never {
  throw new HttpError(reason === 'missing' ? 404 : 409, message, {code: reason})
}

async function readFull(file: Awaited<ReturnType<typeof open>>, buffer: Buffer, position: number) {
  let filled = 0
  while (filled < buffer.length) {
    const {bytesRead} = await file.read(buffer, filled, buffer.length - filled, position + filled)
    if (!bytesRead) break
    filled += bytesRead
  }
  return filled
}

/** Byte by byte: fingerprints only sample a file and cannot justify deleting it. */
export async function haveSameContent(first: string, second: string): Promise<boolean> {
  const left = await open(first, 'r')
  try {
    const right = await open(second, 'r')
    try {
      const a = Buffer.allocUnsafe(COMPARE_CHUNK_BYTES)
      const b = Buffer.allocUnsafe(COMPARE_CHUNK_BYTES)
      for (let position = 0; ;) {
        const [readA, readB] = await Promise.all([readFull(left, a, position), readFull(right, b, position)])
        if (readA !== readB || !a.subarray(0, readA).equals(b.subarray(0, readB))) return false
        if (readA < COMPARE_CHUNK_BYTES) return true
        position += readA
      }
    } finally {
      await right.close()
    }
  } finally {
    await left.close()
  }
}

async function fileState(filePath: string) {
  const info = await stat(filePath, {bigint: true})
  return {info, version: `${info.dev}:${info.ino}:${info.size}:${info.mtimeNs}`}
}

async function deleteVerified(
  db: ApiDb,
  input: DuplicateFileDeletion,
  isDeletable: (path: string) => boolean,
): Promise<void> {
  for (const value of [input.path, input.keepPath]) {
    if (isRemoteMediaPath(value) || isVirtualZipPath(value)) keep('protected', 'Only local files can be deleted')
  }
  const target = await resolveExistingPath(normalizeMediaPath(input.path))
  const kept = await resolveExistingPath(normalizeMediaPath(input.keepPath))
  if (!target) keep('missing', 'File not found')
  if (!kept) keep('missing', 'The copy that has to stay was not found')

  const before = await Promise.all([fileState(target), fileState(kept)])
  const [targetInfo, keptInfo] = before.map((state) => state.info)
  if (!targetInfo.isFile() || !keptInfo.isFile()) keep('protected', 'Only files can be deleted')
  if (targetInfo.dev === keptInfo.dev && targetInfo.ino === keptInfo.ino) {
    keep('same_file', 'Both paths lead to the same file')
  }

  const repo = createMediaRepository(db.drizzle)
  const owner = repo.findByPathVariants([input.path, target])
  const card = input.mediaId ? repo.findById(input.mediaId) : undefined
  if (input.mediaId) {
    if (!card || card.deletedAt || owner?.id !== card.id || ![input.path, target].includes(card.path)) {
      keep('in_library', 'The media card uses another file now')
    }
  } else if (owner) {
    keep('in_library', 'The file belongs to a media card')
  }
  if (!isDeletable(target)) keep('protected', 'This file cannot be deleted through the API')

  if (targetInfo.size !== keptInfo.size || !await haveSameContent(target, kept)) {
    keep('different', 'The files are not identical')
  }
  const after = await Promise.all([fileState(target), fileState(kept)])
  if (after.some((state, index) => state.version !== before[index].version)) {
    keep('different', 'The files changed during the check')
  }

  if (card) {
    await applyMediaRelinks(db, [{
      id: card.id, oldPath: card.path, newPath: input.keepPath, confirmedOriginal: true,
    }])
  }

  // Two mounts of one folder can show one file under different ids. Set the file aside first:
  // if the other copy disappears with it, there was only one, and it goes back.
  const aside = `${target}.${randomUUID()}.deleting`
  await rename(target, aside)
  try {
    if ((await fileState(kept)).version !== before[1].version) throw new Error('The remaining copy changed')
  } catch {
    await rename(aside, target)
    keep('same_file', 'The copy that has to stay is not a separate file')
  }
  try {
    await unlink(aside)
  } catch (error) {
    await rename(aside, target)
    throw error
  }
}

let queue: Promise<unknown> = Promise.resolve()

/**
 * Deletes one of two copies for good, and only while the other is there and has the same content.
 * One at a time: requests that name each other's copy as the one to keep must not delete both.
 */
export function deleteDuplicateFile(
  db: ApiDb,
  input: DuplicateFileDeletion,
  isDeletable: (path: string) => boolean,
): Promise<void> {
  const run = queue.then(() => deleteVerified(db, input, isDeletable))
  queue = run.catch(() => {})
  return run
}
