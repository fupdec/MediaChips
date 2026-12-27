import fs from 'node:fs'
import {Readable} from 'node:stream'
import type {SourceReadAdapter, SourceRead} from './mediaSources/adapter'
import {ComicError} from './comicPages'

/** Random access to a comic archive, local or remote. Offsets are absolute. */
export type ComicByteSource = {
  size: number
  read: (offset: number, length: number) => Promise<Buffer>
  close: () => Promise<void>
}

const cutShort = () => new ComicError('comic_damaged', 'The archive is cut short')

export async function openLocalComicBytes(file: string): Promise<ComicByteSource> {
  const handle = await fs.promises.open(file, 'r')
  try {
    const {size} = await handle.stat()
    return {
      size,
      async read(offset, length) {
        if (!length) return Buffer.alloc(0)
        if (offset < 0 || length < 0 || offset + length > size) throw cutShort()
        const data = Buffer.alloc(length)
        const {bytesRead} = await handle.read(data, 0, length, offset)
        if (bytesRead !== length) throw cutShort()
        return data
      },
      close: () => handle.close(),
    }
  } catch (error) {
    await handle.close().catch(() => {})
    throw error
  }
}

async function collectBody(body: SourceRead['body'], expected: number): Promise<Buffer> {
  if (Buffer.isBuffer(body)) {
    if (body.length !== expected) throw new ComicError('comic_damaged', 'The remote comic returned the wrong byte range')
    return body
  }
  const chunks: Buffer[] = []
  let size = 0
  try {
    for await (const chunk of body) {
      const bytes = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk)
      size += bytes.length
      if (size > expected) throw new ComicError('comic_damaged', 'The remote comic returned the wrong byte range')
      chunks.push(bytes)
    }
  } finally {
    body.destroy()
  }
  if (size !== expected) throw new ComicError('comic_damaged', 'The remote comic returned the wrong byte range')
  return Buffer.concat(chunks, size)
}

/**
 * Reads a remote archive through the same Range contract videos and images already use.
 * A provider that ignores Range and sends the whole file is refused: that would download the comic in full.
 */
export function createRemoteComicBytes(
  adapter: SourceReadAdapter,
  key: string,
  size: number,
  signal?: AbortSignal,
): ComicByteSource {
  return {
    size,
    async read(offset, length) {
      if (!length) return Buffer.alloc(0)
      if (offset < 0 || length < 0 || offset + length > size) throw cutShort()
      signal?.throwIfAborted()
      const end = offset + length - 1
      const whole = offset === 0 && length === size
      const response = await adapter.read(key, whole ? undefined : `bytes=${offset}-${end}`, signal)
      const partial = !whole
      if (partial && response.status !== 206) {
        if (!Buffer.isBuffer(response.body)) response.body.destroy()
        throw new ComicError('comic_damaged', 'The remote source does not support reading the comic in parts')
      }
      if (!partial && response.status !== 200 && response.status !== 206) {
        if (!Buffer.isBuffer(response.body)) response.body.destroy()
        throw new ComicError('comic_not_found', 'The comic file cannot be read')
      }
      return collectBody(response.body, length)
    },
    async close() {},
  }
}

/** Streams a remote archive into a managed file without holding it in memory. */
export async function downloadRemoteComic(
  adapter: SourceReadAdapter,
  key: string,
  size: number,
  destination: string,
  signal?: AbortSignal,
): Promise<void> {
  signal?.throwIfAborted()
  const response = await adapter.read(key, undefined, signal)
  if (response.status !== 200 && response.status !== 206) {
    if (!Buffer.isBuffer(response.body)) response.body.destroy()
    throw new ComicError('comic_not_found', 'The comic file cannot be read')
  }
  const partial = `${destination}.partial`
  const handle = await fs.promises.open(partial, 'w')
  let written = 0
  try {
    const body = Buffer.isBuffer(response.body) ? Readable.from([response.body]) : response.body
    try {
      for await (const chunk of body) {
        signal?.throwIfAborted()
        const bytes = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk)
        written += bytes.length
        if (written > size) throw new ComicError('comic_damaged', 'The remote comic is larger than its recorded size')
        await handle.write(bytes)
      }
    } finally {
      if (!Buffer.isBuffer(response.body)) response.body.destroy()
    }
    if (written !== size) throw cutShort()
    await handle.close()
    await fs.promises.rename(partial, destination)
  } catch (error) {
    await handle.close().catch(() => {})
    await fs.promises.rm(partial, {force: true}).catch(() => {})
    throw error
  }
}
