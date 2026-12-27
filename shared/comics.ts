export const COMIC_EXTENSIONS = ['cbz', 'cbr', 'cb7', 'cbt'] as const

export function isComicFileName(name: string): boolean {
  const ext = name.split('.').pop()?.toLowerCase() || ''
  return (COMIC_EXTENSIONS as readonly string[]).includes(ext)
}

/** Unpacked pages of RAR and 7z comics, inside the library folder. */
export const COMIC_CACHE_FOLDER = 'comic_cache'

export const COMIC_DIRECTIONS = ['ltr', 'rtl'] as const
export type ComicDirection = typeof COMIC_DIRECTIONS[number]

export const COMIC_LAYOUTS = ['single', 'double', 'vertical'] as const
export type ComicLayout = typeof COMIC_LAYOUTS[number]

export type ComicErrorCode =
  | 'comic_not_found'
  | 'comic_remote'
  | 'comic_unsupported'
  | 'comic_encrypted'
  | 'comic_too_large'
  | 'comic_empty'
  | 'comic_damaged'
  | 'comic_page_missing'

export interface ComicDetails {
  mediaId: number
  format: string
  pageCount: number
  coverPage: number
  title: string | null
  series: string | null
  number: string | null
  volume: string | null
  year: number | null
  publisher: string | null
  writer: string | null
  artist: string | null
  genre: string | null
  language: string | null
  summary: string | null
  /** The reader's own choice when there is one, otherwise what the file says. */
  direction: ComicDirection
  /** null: the reader has not chosen a layout for this comic. */
  layout: ComicLayout | null
  /** Zero-based page to continue from. */
  currentPage: number
  finished: boolean
  readAt: string | null
  /** Changes with the file, so page URLs can be cached for good. */
  version: string
}

export interface ComicProgress {
  mediaId: number
  currentPage: number
  finished: boolean
  readAt: string | null
}

/** Share of a comic already read, 0-100. An untouched comic is 0 even though the first page counts as open. */
export function comicReadPercent(comic: {
  pageCount?: unknown
  currentPage?: unknown
  finished?: unknown
}): number {
  if (Number(comic.finished)) return 100
  const pages = Number(comic.pageCount) || 0
  const page = Number(comic.currentPage) || 0
  if (pages < 2 || page <= 0) return 0
  return Math.min(100, Math.round((page + 1) / pages * 100))
}

/** "Series #3" / "Series, vol. 2 #3" line shown under the card title. */
export function comicSeriesLabel(comic: {series?: unknown; volume?: unknown; number?: unknown}): string {
  const text = (value: unknown) => String(value ?? '').trim()
  const series = text(comic.series)
  if (!series) return ''
  const volume = text(comic.volume)
  const number = text(comic.number)
  return [series, volume && `(${volume})`, number && `#${number}`].filter(Boolean).join(' ')
}
