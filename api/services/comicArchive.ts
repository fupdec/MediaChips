import fs from 'node:fs'
import StreamZip from 'node-stream-zip'
import {MAX_COMIC_INFO_BYTES} from './comicInfo'
import {
  ComicError,
  MAX_COMIC_PAGE_BYTES,
  assertPageCount,
  comicPageExtension,
  compareComicPageNames,
  isComicInfoName,
} from './comicPages'
import {isEncryptedZipEntry} from './zipVirtualPath'

export type ComicFormat = 'zip' | 'tar' | 'rar' | '7z'

/** By content: many .cbr files in the wild are renamed ZIPs. */
export async function detectComicFormat(file: string): Promise<ComicFormat | null> {
  const handle = await fs.promises.open(file, 'r')
  try {
    const head = Buffer.alloc(265)
    const {bytesRead} = await handle.read(head, 0, head.length, 0)
    if (bytesRead < 8) return null
    if (head.readUInt32LE(0) === 0x04034b50) return 'zip'
    if (head.toString('latin1', 0, 6) === 'Rar!\x1a\x07') return 'rar'
    if (head.toString('latin1', 0, 6) === '7z\xbc\xaf\x27\x1c') return '7z'
    if (head.toString('latin1', 257, 262) === 'ustar') return 'tar'
    return null
  } finally {
    await handle.close()
  }
}

/** ZIP and TAR allow reading one page without touching the others. */
export type RandomAccessComic = {
  pages: string[]
  info: string | null
  read: (name: string, maxBytes?: number) => Promise<Buffer>
  close: () => Promise<void>
}

const tooLarge = () => new ComicError('comic_too_large', 'A page in the archive is too large')

async function openZip(file: string): Promise<RandomAccessComic> {
  // Names in old archives use any code page. Latin-1 maps every byte, so two names never collapse into one.
  const zip = new StreamZip.async({file, nameEncoding: 'latin1'})
  try {
    const entries = Object.values(await zip.entries()).filter((entry) => !entry.isDirectory)
    const pages = entries.filter((entry) => comicPageExtension(entry.name))
    if (pages.some((entry) => isEncryptedZipEntry(entry))) {
      throw new ComicError('comic_encrypted', 'The archive is password protected')
    }
    return {
      pages: pages.map((entry) => entry.name),
      info: entries.find((entry) => isComicInfoName(entry.name))?.name ?? null,
      async read(name, maxBytes = MAX_COMIC_PAGE_BYTES) {
        const chunks: Buffer[] = []
        let size = 0
        const stream = await zip.stream(name)
        // Count what really comes out: the size in the header may be a lie.
        for await (const chunk of stream) {
          size += (chunk as Buffer).length
          if (size > maxBytes) throw tooLarge()
          chunks.push(chunk as Buffer)
        }
        return Buffer.concat(chunks, size)
      },
      close: () => zip.close(),
    }
  } catch (error) {
    await zip.close().catch(() => {})
    throw error
  }
}

const tarString = (block: Buffer, from: number, length: number) => {
  const end = block.indexOf(0, from)
  return block.toString('latin1', from, end >= from && end < from + length ? end : from + length)
}

const tarNumber = (block: Buffer, from: number, length: number) => {
  // GNU base-256 for files over 8 GB; far beyond any page.
  if (block[from] & 0x80) return Number.NaN
  const text = tarString(block, from, length).trim()
  return text ? Number.parseInt(text, 8) : 0
}

const paxPath = (data: Buffer) => /(?:^|\n)\d+ path=([^\n]*)\n/.exec(data.toString('latin1'))?.[1]

async function openTar(file: string): Promise<RandomAccessComic> {
  const handle = await fs.promises.open(file, 'r')
  try {
    const {size: fileSize} = await handle.stat()
    const files = new Map<string, {offset: number; size: number}>()
    const readAt = async (offset: number, size: number) => {
      const data = Buffer.alloc(size)
      const {bytesRead} = await handle.read(data, 0, size, offset)
      if (bytesRead !== size) throw new ComicError('comic_damaged', 'The archive is cut short')
      return data
    }

    let longName: string | undefined
    for (let offset = 0; offset + 512 <= fileSize;) {
      const header = await readAt(offset, 512)
      if (header.every((byte) => byte === 0)) break
      const size = tarNumber(header, 124, 12)
      if (!Number.isSafeInteger(size) || size < 0) throw new ComicError('comic_damaged', 'The archive is damaged')
      const dataOffset = offset + 512
      offset = dataOffset + Math.ceil(size / 512) * 512

      const type = header.toString('latin1', 156, 157)
      if (type === 'L' || type === 'x') {
        if (size > 1024 * 1024) throw new ComicError('comic_damaged', 'The archive is damaged')
        const data = await readAt(dataOffset, size)
        longName = type === 'L' ? tarString(data, 0, data.length) : paxPath(data) ?? longName
        continue
      }
      const prefix = header.toString('latin1', 257, 263) === 'ustar\0' ? tarString(header, 345, 155) : ''
      const shortName = tarString(header, 0, 100)
      const name = longName ?? (prefix ? `${prefix}/${shortName}` : shortName)
      longName = undefined
      if (type === '0' || type === '\0') files.set(name, {offset: dataOffset, size})
    }

    const names = [...files.keys()]
    return {
      pages: names.filter((name) => comicPageExtension(name)),
      info: names.find(isComicInfoName) ?? null,
      async read(name, maxBytes = MAX_COMIC_PAGE_BYTES) {
        const entry = files.get(name)!
        if (entry.size > maxBytes) throw tooLarge()
        return readAt(entry.offset, entry.size)
      },
      close: () => handle.close(),
    }
  } catch (error) {
    await handle.close().catch(() => {})
    throw error
  }
}

/** Opens a ZIP or TAR comic for the duration of `use`; pages arrive in reading order. */
export async function withRandomAccessComic<T>(
  file: string,
  format: 'zip' | 'tar',
  use: (comic: RandomAccessComic) => Promise<T>,
): Promise<T> {
  let comic: RandomAccessComic | undefined
  try {
    comic = await (format === 'zip' ? openZip(file) : openTar(file))
    assertPageCount(comic.pages.length)
    comic.pages.sort(compareComicPageNames)
    return await use(comic)
  } catch (error) {
    if (error instanceof ComicError || (error as NodeJS.ErrnoException)?.syscall) throw error
    throw new ComicError('comic_damaged', error instanceof Error ? error.message : String(error))
  } finally {
    await comic?.close().catch(() => {})
  }
}

export const readComicInfoFile = (comic: RandomAccessComic) =>
  comic.info ? comic.read(comic.info, MAX_COMIC_INFO_BYTES).catch(() => null) : Promise.resolve(null)
