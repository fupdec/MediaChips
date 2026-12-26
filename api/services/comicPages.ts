import type {ComicErrorCode} from '../../shared/comics'

/** Shared by the main thread (ZIP, TAR) and the unpacking worker (RAR, 7z): no database or Express imports here. */

export class ComicError extends Error {
  code: ComicErrorCode

  constructor(code: ComicErrorCode, message: string) {
    super(message)
    this.name = 'ComicError'
    this.code = code
  }
}

const PAGE_MIME: Record<string, string> = {
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  jfif: 'image/jpeg',
  png: 'image/png',
  webp: 'image/webp',
  gif: 'image/gif',
  bmp: 'image/bmp',
  avif: 'image/avif',
}

export const MAX_COMIC_PAGES = 5000
export const MAX_COMIC_PAGE_BYTES = 50 * 1024 * 1024

export function comicPageExtension(name: string): string | null {
  const segments = name.split(/[\\/]/)
  const base = segments[segments.length - 1]
  // Hidden files and the resource forks macOS adds next to every image.
  if (!base || base.startsWith('.') || segments.includes('__MACOSX')) return null
  const dot = base.lastIndexOf('.')
  const ext = dot < 0 ? '' : base.slice(dot + 1).toLowerCase()
  return ext in PAGE_MIME ? ext : null
}

export const isComicInfoName = (name: string) => /(^|[\\/])ComicInfo\.xml$/i.test(name) && !name.includes('__MACOSX')

/** Image type by content, for entries whose names are lost or wrong. */
export function sniffPageExtension(bytes: Uint8Array): string | null {
  const ascii = (from: number, to: number) => String.fromCharCode(...bytes.subarray(from, to))
  if (bytes.length < 12) return null
  if (bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return 'jpg'
  if (bytes[0] === 0x89 && ascii(1, 4) === 'PNG') return 'png'
  if (ascii(0, 4) === 'RIFF' && ascii(8, 12) === 'WEBP') return 'webp'
  if (ascii(0, 4) === 'GIF8') return 'gif'
  if (ascii(0, 2) === 'BM') return 'bmp'
  if (ascii(4, 8) === 'ftyp' && /avi[fs]/.test(ascii(8, 12))) return 'avif'
  return null
}

export const comicPageMime = (bytes: Uint8Array, ext: string) =>
  PAGE_MIME[sniffPageExtension(bytes) ?? ext] ?? 'application/octet-stream'

const collator = new Intl.Collator('en', {numeric: true, sensitivity: 'base'})

/** Folder by folder, "2" before "10", so chapters keep their pages together. */
export function compareComicPageNames(a: string, b: string): number {
  const left = a.split(/[\\/]/)
  const right = b.split(/[\\/]/)
  for (let i = 0; i < Math.min(left.length, right.length); i += 1) {
    const order = collator.compare(left[i], right[i])
    if (order) return order
  }
  return left.length - right.length || (a < b ? -1 : a > b ? 1 : 0)
}

export function assertPageCount(count: number) {
  if (!count) throw new ComicError('comic_empty', 'The archive has no pages')
  if (count > MAX_COMIC_PAGES) throw new ComicError('comic_too_large', `The archive has more than ${MAX_COMIC_PAGES} pages`)
}
