import zlib from 'node:zlib'
import type {ComicByteSource} from './comicBytes'
import {ComicError, MAX_COMIC_PAGE_BYTES, comicPageExtension, isComicInfoName} from './comicPages'
import type {RandomAccessComic} from './comicArchive'

const EOCD = 0x06054b50
const ZIP64_EOCD = 0x06064b50
const ZIP64_LOCATOR = 0x07064b50
const CENTRAL = 0x02014b50
const LOCAL = 0x04034b50
const MAX_EOCD_SEARCH = 65557

type ZipEntry = {
  name: string
  flags: number
  method: number
  compressed: number
  uncompressed: number
  localOffset: number
}

const damaged = () => new ComicError('comic_damaged', 'The archive is damaged')
const tooLarge = () => new ComicError('comic_too_large', 'A page in the archive is too large')

const u16 = (data: Buffer, offset: number) => data.readUInt16LE(offset)
const u32 = (data: Buffer, offset: number) => data.readUInt32LE(offset)
const u64 = (data: Buffer, offset: number) => {
  const value = data.readBigUInt64LE(offset)
  if (value > BigInt(Number.MAX_SAFE_INTEGER)) throw damaged()
  return Number(value)
}

function findSignature(data: Buffer, signature: number): number {
  for (let offset = data.length - 22; offset >= 0; offset -= 1) {
    if (data.readUInt32LE(offset) === signature) return offset
  }
  return -1
}

async function locateDirectory(source: ComicByteSource): Promise<{offset: number; size: number; entries: number}> {
  if (source.size < 22) throw damaged()
  const tailSize = Math.min(source.size, MAX_EOCD_SEARCH)
  const tail = await source.read(source.size - tailSize, tailSize)
  const eocdAt = findSignature(tail, EOCD)
  if (eocdAt < 0) throw damaged()
  const comment = u16(tail, eocdAt + 20)
  if (eocdAt + 22 + comment !== tail.length) throw damaged()

  let entries = u16(tail, eocdAt + 10)
  let size = u32(tail, eocdAt + 12)
  let offset = u32(tail, eocdAt + 16)
  if (entries === 0xffff || size === 0xffffffff || offset === 0xffffffff) {
    const locatorAt = eocdAt - 20
    if (locatorAt < 0 || tail.readUInt32LE(locatorAt) !== ZIP64_LOCATOR) throw damaged()
    const zip64At = u64(tail, locatorAt + 8)
    const zip64 = await source.read(zip64At, 56)
    if (zip64.readUInt32LE(0) !== ZIP64_EOCD) throw damaged()
    entries = u64(zip64, 32)
    size = u64(zip64, 40)
    offset = u64(zip64, 48)
  }
  if (offset + size > source.size) throw damaged()
  return {offset, size, entries}
}

function zip64Sizes(extra: Buffer, compressed: number, uncompressed: number, localOffset: number) {
  let at = 0
  while (at + 4 <= extra.length) {
    const id = extra.readUInt16LE(at)
    const length = extra.readUInt16LE(at + 2)
    const data = extra.subarray(at + 4, at + 4 + length)
    if (id === 0x0001) {
      let cursor = 0
      const next = () => {
        if (cursor + 8 > data.length) throw damaged()
        const value = u64(data, cursor)
        cursor += 8
        return value
      }
      if (uncompressed === 0xffffffff) uncompressed = next()
      if (compressed === 0xffffffff) compressed = next()
      if (localOffset === 0xffffffff) localOffset = next()
      break
    }
    at += 4 + length
  }
  return {compressed, uncompressed, localOffset}
}

async function readEntries(source: ComicByteSource): Promise<ZipEntry[]> {
  const directory = await locateDirectory(source)
  const data = await source.read(directory.offset, directory.size)
  const entries: ZipEntry[] = []
  let at = 0
  for (let index = 0; index < directory.entries; index += 1) {
    if (at + 46 > data.length || data.readUInt32LE(at) !== CENTRAL) throw damaged()
    const flags = u16(data, at + 8)
    const method = u16(data, at + 10)
    let compressed = u32(data, at + 20)
    let uncompressed = u32(data, at + 24)
    const nameLength = u16(data, at + 28)
    const extraLength = u16(data, at + 30)
    const commentLength = u16(data, at + 32)
    let localOffset = u32(data, at + 42)
    const name = data.toString('latin1', at + 46, at + 46 + nameLength)
    const extra = data.subarray(at + 46 + nameLength, at + 46 + nameLength + extraLength)
    ;({compressed, uncompressed, localOffset} = zip64Sizes(extra, compressed, uncompressed, localOffset))
    at += 46 + nameLength + extraLength + commentLength
    if (!name.endsWith('/')) entries.push({name, flags, method, compressed, uncompressed, localOffset})
  }
  return entries
}

async function readEntry(source: ComicByteSource, entry: ZipEntry, maxBytes: number): Promise<Buffer> {
  if (entry.flags & 1) throw new ComicError('comic_encrypted', 'The archive is password protected')
  if (entry.uncompressed > maxBytes) throw tooLarge()
  if (entry.method !== 0 && entry.method !== 8) throw damaged()
  const header = await source.read(entry.localOffset, 30)
  if (header.readUInt32LE(0) !== LOCAL) throw damaged()
  const nameLength = u16(header, 26)
  const extraLength = u16(header, 28)
  const dataOffset = entry.localOffset + 30 + nameLength + extraLength
  const compressed = await source.read(dataOffset, entry.compressed)
  let data: Buffer
  try {
    data = entry.method === 0 ? compressed : zlib.inflateRawSync(compressed)
  } catch {
    throw damaged()
  }
  if (data.length !== entry.uncompressed || data.length > maxBytes) {
    throw data.length > maxBytes ? tooLarge() : damaged()
  }
  return data
}

/** ZIP random access over any byte source: only the directory and the requested entry are read. */
export async function openZipBytes(source: ComicByteSource): Promise<RandomAccessComic> {
  const entries = await readEntries(source)
  if (entries.some((entry) => entry.flags & 1 && comicPageExtension(entry.name))) {
    throw new ComicError('comic_encrypted', 'The archive is password protected')
  }
  const pages = entries.filter((entry) => comicPageExtension(entry.name))
  const info = entries.find((entry) => isComicInfoName(entry.name))
  const byName = new Map(entries.map((entry) => [entry.name, entry]))
  return {
    pages: pages.map((entry) => entry.name),
    info: info?.name ?? null,
    read: (name, maxBytes = MAX_COMIC_PAGE_BYTES) => readEntry(source, byName.get(name)!, maxBytes),
    close: async () => {},
  }
}
