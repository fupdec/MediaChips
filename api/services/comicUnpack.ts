import fs from 'node:fs'
import path from 'node:path'
import {ArchiveReader, libarchiveWasm} from 'libarchive-wasm'
import {MAX_COMIC_INFO_BYTES, parseComicInfo} from './comicInfo'
import {
  ComicError,
  MAX_COMIC_PAGE_BYTES,
  assertPageCount,
  comicPageExtension,
  compareComicPageNames,
  isComicInfoName,
  sniffPageExtension,
} from './comicPages'

/**
 * RAR and 7z through libarchive compiled to WebAssembly. Decompression is synchronous and the whole archive is held
 * in memory, so this runs in api/workers/comicArchiveWorker.ts, never on the server thread.
 */

export const MAX_UNPACK_ARCHIVE_BYTES = 1024 ** 3
const MAX_UNPACKED_BYTES = 4 * 1024 ** 3

export type ComicUnpackIndex = {
  pageCount: number
  info: Uint8Array | null
  coverPage: number
  cover: Uint8Array | null
}

type Entry = {
  ordinal: number
  /** null when libarchive could not decode the name. */
  name: string | null
  read: () => Uint8Array
}

type Page = {ordinal: number; name: string | null; ext: string}

async function openArchive(file: string) {
  if (fs.statSync(file).size > MAX_UNPACK_ARCHIVE_BYTES) {
    throw new ComicError('comic_too_large', 'The archive is too large to unpack')
  }
  const lib = await libarchiveWasm()
  return (visit: (entry: Entry) => boolean | void) => {
    // Read again on every pass: libarchive keeps its own copy, a second one would double the peak memory.
    const bytes = fs.readFileSync(file)
    let reader: ArchiveReader
    try {
      reader = new ArchiveReader(lib, new Int8Array(bytes.buffer, bytes.byteOffset, bytes.length))
    } catch {
      throw new ComicError('comic_damaged', 'The archive cannot be read')
    }
    try {
      for (let ordinal = 0; ; ordinal += 1) {
        const entry = reader.nextEntry()
        if (!entry) return
        try {
          if (entry.getFiletype() !== 'File') continue
          if (entry.isEncrypted()) throw new ComicError('comic_encrypted', 'The archive is password protected')
          const stop = visit({
            ordinal,
            name: entry.getPathname() || null,
            read() {
              if (entry.getSize() > MAX_COMIC_PAGE_BYTES) {
                throw new ComicError('comic_too_large', 'A page in the archive is too large')
              }
              const data = entry.readData()
              return data ? new Uint8Array(data.buffer, data.byteOffset, data.length) : new Uint8Array()
            },
          })
          if (stop === true) return
        } finally {
          entry.free()
        }
      }
    } catch (error) {
      if (error instanceof ComicError) throw error
      if (reader.hasEncryptedData()) throw new ComicError('comic_encrypted', 'The archive is password protected')
      throw new ComicError('comic_damaged', `The archive is damaged: ${error instanceof Error ? error.message : error}`)
    } finally {
      reader.free()
    }
  }
}

function pageOf(entry: Entry, data?: Uint8Array): Page | null {
  const ext = entry.name === null ? sniffPageExtension(data ?? entry.read()) : comicPageExtension(entry.name)
  return ext ? {ordinal: entry.ordinal, name: entry.name, ext} : null
}

/** With a lost name there is nothing to sort by, and archives are nearly always packed in reading order. */
function inReadingOrder(pages: Page[]): Page[] {
  if (pages.some((page) => page.name === null)) return pages
  return [...pages].sort((a, b) => compareComicPageNames(a.name!, b.name!))
}

/** Page count, ComicInfo.xml and the cover, without unpacking the rest. */
export async function indexUnpackedComic(file: string): Promise<ComicUnpackIndex> {
  const walk = await openArchive(file)
  const found: Page[] = []
  let info: Uint8Array | null = null
  walk((entry) => {
    if (entry.name && isComicInfoName(entry.name)) {
      const data = entry.read()
      if (!info && data.length <= MAX_COMIC_INFO_BYTES) info = data
      return
    }
    const page = pageOf(entry)
    if (page) found.push(page)
  })
  assertPageCount(found.length)

  const pages = inReadingOrder(found)
  const marked = info ? parseComicInfo(info)?.coverPage ?? 0 : 0
  const coverPage = marked < pages.length ? marked : 0
  let cover: Uint8Array | null = null
  walk((entry) => {
    if (entry.ordinal !== pages[coverPage].ordinal) return
    cover = entry.read()
    return true
  })
  return {pageCount: pages.length, info, coverPage, cover}
}

/**
 * Unpacks every page into `outDir`. File names come from the position in the archive, never from the archive itself.
 * Returns them in reading order.
 */
export async function unpackComicPages(file: string, outDir: string): Promise<string[]> {
  const walk = await openArchive(file)
  const found: Page[] = []
  let total = 0
  walk((entry) => {
    if (entry.name !== null && !comicPageExtension(entry.name)) return
    const data = entry.read()
    const page = pageOf(entry, data)
    if (!page) return
    total += data.length
    if (total > MAX_UNPACKED_BYTES) throw new ComicError('comic_too_large', 'The archive is too large to unpack')
    found.push(page)
    fs.writeFileSync(path.join(outDir, `${page.ordinal}.${page.ext}`), data)
  })
  assertPageCount(found.length)
  return inReadingOrder(found).map((page) => `${page.ordinal}.${page.ext}`)
}
