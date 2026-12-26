import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import type {ApiDb} from '../types/db'
import {HttpError} from '../types/errors'
import {createComicMetadataRepository, type ComicMetadataRow} from '../db/repositories/comicMetadata'
import {createMediaRepository} from '../db/repositories/media'
import {createTextContentRepository} from '../db/repositories/textContent'
import {GENERATED_MEDIA_FOLDERS} from '../../shared/generatedMediaFolders'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import {
  COMIC_CACHE_FOLDER,
  comicSeriesLabel,
  type ComicDetails,
  type ComicDirection,
  type ComicErrorCode,
  type ComicLayout,
  type ComicProgress,
} from '../../shared/comics'
import {resolveExistingPath} from './contentHash'
import {parseComicInfo, type ComicInfo} from './comicInfo'
import {detectComicFormat, readComicInfoFile, withRandomAccessComic, type ComicFormat} from './comicArchive'
import {ComicError, comicPageMime} from './comicPages'
import {createComicUnpackRunner, type ComicUnpackRunner} from './comicUnpackRunner'
import {writeImageBufferThumbTo} from './folderThumb'
import {pinSourceDb} from './mediaSources/context'

const COVER_HEIGHT = 640
const CACHE_LIMIT_BYTES = 2 * 1024 ** 3
const MANIFEST = 'pages.json'

const ERROR_STATUS: Record<ComicErrorCode, number> = {
  comic_not_found: 404,
  comic_page_missing: 404,
  comic_remote: 422,
  comic_unsupported: 422,
  comic_encrypted: 422,
  comic_too_large: 422,
  comic_empty: 422,
  comic_damaged: 422,
}

export function comicHttpError(error: unknown): unknown {
  if (error instanceof ComicError) return new HttpError(ERROR_STATUS[error.code], error.message, {code: error.code})
  if (error instanceof Error && 'syscall' in error) {
    // The raw message carries the full path of the file.
    return new HttpError(404, 'The comic file cannot be read', {code: 'comic_not_found'})
  }
  return error
}

export const comicCoverPath = (dbPath: string, mediaId: number) =>
  path.join(dbPath, GENERATED_MEDIA_FOLDERS['comic-thumbs'], `${mediaId}.jpg`)

const fileStamp = (stat: fs.Stats) => `${stat.size}|${Math.floor(stat.mtimeMs)}`

type ComicIndex = {format: ComicFormat; pageCount: number; coverPage: number; info: ComicInfo | null; cover: Buffer | null}

async function comicFormat(file: string): Promise<ComicFormat> {
  const format = await detectComicFormat(file)
  if (!format) throw new ComicError('comic_unsupported', 'This is not a ZIP, RAR, 7z or TAR archive')
  return format
}

export async function readComicIndex(file: string, runner: ComicUnpackRunner): Promise<ComicIndex> {
  const format = await comicFormat(file)
  if (format === 'zip' || format === 'tar') {
    return withRandomAccessComic(file, format, async (comic) => {
      const xml = await readComicInfoFile(comic)
      const info = xml && parseComicInfo(xml)
      const marked = info?.coverPage ?? 0
      const coverPage = marked < comic.pages.length ? marked : 0
      // A broken first page should not make the whole comic unreadable.
      const cover = await comic.read(comic.pages[coverPage]).catch(() => null)
      return {format, pageCount: comic.pages.length, coverPage, info, cover}
    })
  }
  const index = await runner.index(file)
  return {
    format,
    pageCount: index.pageCount,
    coverPage: index.coverPage,
    info: index.info && parseComicInfo(index.info),
    cover: index.cover && Buffer.from(index.cover),
  }
}

/** Everything worth finding by, kept where the global search already looks. */
function searchText(info: ComicInfo): string {
  return [
    info.title, comicSeriesLabel(info), info.writer, info.artist, info.publisher, info.genre, info.summary,
  ].filter(Boolean).join('\n')
}

function toDetails(row: ComicMetadataRow): ComicDetails {
  const pageCount = row.pageCount ?? 0
  return {
    mediaId: row.mediaId,
    format: row.format ?? '',
    pageCount,
    coverPage: row.coverPage ?? 0,
    title: row.title,
    series: row.series,
    number: row.number,
    volume: row.volume,
    year: row.year,
    publisher: row.publisher,
    writer: row.writer,
    artist: row.artist,
    genre: row.genre,
    language: row.language,
    summary: row.summary,
    direction: (row.userDirection ?? row.direction ?? 'ltr') as ComicDirection,
    layout: row.userLayout as ComicLayout | null,
    currentPage: Math.min(row.currentPage ?? 0, Math.max(0, pageCount - 1)),
    finished: Boolean(row.finished),
    readAt: row.readAt,
    version: crypto.createHash('sha256').update(row.fileStamp ?? '').digest('hex').slice(0, 16),
  }
}

/** Runs the same job once for callers that ask for it at the same time. */
function createSharedJobs<T>() {
  const jobs = new Map<string, Promise<T>>()
  return (key: string, start: () => Promise<T>): Promise<T> => {
    const current = jobs.get(key)
    if (current) return current
    const job = start().finally(() => jobs.delete(key))
    jobs.set(key, job)
    return job
  }
}

export function createComicService(options: {runner?: ComicUnpackRunner; cacheLimitBytes?: number} = {}) {
  const runner = options.runner ?? createComicUnpackRunner()
  const shareIndex = createSharedJobs<void>()
  const shareUnpack = createSharedJobs<{dir: string; files: string[]}>()

  async function locate(db: ApiDb, mediaId: number): Promise<string> {
    const media = createMediaRepository(db.drizzle).findById(mediaId)
    if (!media || media.deletedAt) throw new ComicError('comic_not_found', 'Comic not found')
    if (!media.path || isRemoteMediaPath(media.path)) {
      throw new ComicError('comic_remote', 'Only comics stored on this computer can be opened')
    }
    const file = await resolveExistingPath(media.path)
    if (!file) throw new ComicError('comic_not_found', 'The comic file is missing')
    return file
  }

  /** Reads the file into the library: page count, ComicInfo fields, search text and cover. Progress is left alone. */
  async function index(sourceDb: ApiDb, mediaId: number, file: string): Promise<void> {
    const {db, assertCurrent} = pinSourceDb(sourceDb)
    const dbPath = db.path!
    return shareIndex(`${dbPath}|${mediaId}`, async () => {
      const stamp = fileStamp(await fs.promises.stat(file))
      const result = await readComicIndex(file, runner)
      assertCurrent()
      const {info} = result
      if (result.cover) {
        await writeImageBufferThumbTo(result.cover, comicCoverPath(dbPath, mediaId), {height: COVER_HEIGHT})
          .catch((error) => console.error(`Comic cover failed for media ${mediaId}:`, error instanceof Error ? error.message : error))
        assertCurrent()
      }
      createComicMetadataRepository(db.drizzle).upsert({
        mediaId,
        format: result.format,
        fileStamp: stamp,
        pageCount: result.pageCount,
        coverPage: result.coverPage,
        title: info?.title ?? null,
        series: info?.series ?? null,
        number: info?.number ?? null,
        volume: info?.volume ?? null,
        year: info?.year ?? null,
        publisher: info?.publisher ?? null,
        writer: info?.writer ?? null,
        artist: info?.artist ?? null,
        genre: info?.genre ?? null,
        language: info?.language ?? null,
        summary: info?.summary ?? null,
        direction: info?.direction ?? 'ltr',
      })
      createTextContentRepository(db.drizzle).upsert({
        mediaId,
        content: info ? searchText(info) : '',
        excerpt: '',
        truncated: 0,
      })
    })
  }

  async function ensureIndexed(db: ApiDb, mediaId: number, file: string): Promise<ComicMetadataRow> {
    const repo = createComicMetadataRepository(db.drizzle)
    const row = repo.findByMediaId(mediaId)
    const stat = await fs.promises.stat(file)
    if (!row || row.fileStamp !== fileStamp(stat) || !fs.existsSync(comicCoverPath(db.path!, mediaId))) {
      await index(db, mediaId, file)
    }
    return repo.findByMediaId(mediaId)!
  }

  async function trimCache(cacheDir: string, keep: string) {
    const limit = options.cacheLimitBytes ?? CACHE_LIMIT_BYTES
    const entries: {dir: string; bytes: number; at: number}[] = []
    for (const name of await fs.promises.readdir(cacheDir)) {
      const dir = path.join(cacheDir, name)
      // Another comic is being unpacked there right now, or a crash left it behind: age tells them apart.
      const stat = await fs.promises.stat(dir).catch(() => null)
      if (!stat?.isDirectory()) continue
      if (name.endsWith('.partial')) {
        if (Date.now() - stat.mtimeMs > 24 * 60 * 60_000) await fs.promises.rm(dir, {recursive: true, force: true})
        continue
      }
      let bytes = 0
      for (const file of await fs.promises.readdir(dir)) {
        bytes += (await fs.promises.stat(path.join(dir, file)).catch(() => null))?.size ?? 0
      }
      entries.push({dir, bytes, at: stat.mtimeMs})
    }
    let total = entries.reduce((sum, entry) => sum + entry.bytes, 0)
    for (const entry of entries.sort((a, b) => a.at - b.at)) {
      if (total <= limit) break
      if (entry.dir === keep) continue
      await fs.promises.rm(entry.dir, {recursive: true, force: true})
      total -= entry.bytes
    }
  }

  async function readManifest(dir: string): Promise<string[] | null> {
    try {
      const files = JSON.parse(await fs.promises.readFile(path.join(dir, MANIFEST), 'utf8')) as unknown
      return Array.isArray(files) && files.every((name) => /^\d+\.[a-z]+$/.test(String(name))) ? files : null
    } catch {
      return null
    }
  }

  /** RAR and 7z have no cheap access to one page, so the comic being read is unpacked once and kept for a while. */
  async function unpacked(dbPath: string, file: string): Promise<{dir: string; files: string[]}> {
    const stamp = fileStamp(await fs.promises.stat(file))
    const key = crypto.createHash('sha256').update(`${file}|${stamp}`).digest('hex')
    const cacheDir = path.join(dbPath, COMIC_CACHE_FOLDER)
    const dir = path.join(cacheDir, key)
    const cached = await readManifest(dir)
    if (cached) return {dir, files: cached}

    return shareUnpack(dir, async () => {
      const partial = `${dir}.partial`
      await fs.promises.rm(partial, {recursive: true, force: true})
      await fs.promises.mkdir(partial, {recursive: true})
      try {
        const files = await runner.unpack(file, partial)
        await fs.promises.writeFile(path.join(partial, MANIFEST), JSON.stringify(files))
        await fs.promises.rm(dir, {recursive: true, force: true})
        await fs.promises.rename(partial, dir)
        await trimCache(cacheDir, dir).catch((error) => console.error('Comic cache trim failed:', error))
        return {dir, files}
      } catch (error) {
        await fs.promises.rm(partial, {recursive: true, force: true}).catch(() => {})
        throw error
      }
    })
  }

  return {
    index,

    async details(db: ApiDb, mediaId: number): Promise<ComicDetails> {
      return toDetails(await ensureIndexed(db, mediaId, await locate(db, mediaId)))
    },

    async page(sourceDb: ApiDb, mediaId: number, pageIndex: number): Promise<{data: Buffer; mime: string}> {
      const {db} = pinSourceDb(sourceDb)
      const file = await locate(db, mediaId)
      const format = await comicFormat(file)
      const missing = () => new ComicError('comic_page_missing', 'There is no such page')
      if (format === 'zip' || format === 'tar') {
        return withRandomAccessComic(file, format, async (comic) => {
          const name = comic.pages[pageIndex]
          if (name === undefined) throw missing()
          const data = await comic.read(name)
          return {data, mime: comicPageMime(data, name.slice(name.lastIndexOf('.') + 1).toLowerCase())}
        })
      }
      const {dir, files} = await unpacked(db.path!, file)
      if (files[pageIndex] === undefined) throw missing()
      // The folder's own date marks when the comic was last read; trimming starts from the oldest.
      const now = new Date()
      void fs.promises.utimes(dir, now, now).catch(() => {})
      const data = await fs.promises.readFile(path.join(dir, files[pageIndex]))
      return {data, mime: comicPageMime(data, path.extname(files[pageIndex]).slice(1))}
    },

    saveProgress(db: ApiDb, mediaId: number, input: {page?: number; finished?: boolean}): ComicProgress {
      const repo = createComicMetadataRepository(db.drizzle)
      const row = repo.findByMediaId(mediaId)
      if (!row) throw new ComicError('comic_not_found', 'Comic not found')
      const last = Math.max(0, (row.pageCount ?? 0) - 1)
      const currentPage = input.page === undefined ? row.currentPage ?? 0 : Math.min(input.page, last)
      const finished = input.finished ?? Boolean(row.finished)
      const readAt = !finished && currentPage === 0 && input.finished === false ? null : new Date().toISOString()
      repo.upsert({mediaId, currentPage, finished: finished ? 1 : 0, readAt})
      return {mediaId, currentPage, finished, readAt}
    },

    saveView(db: ApiDb, mediaId: number, view: {direction?: ComicDirection; layout?: ComicLayout}): void {
      const repo = createComicMetadataRepository(db.drizzle)
      if (!repo.findByMediaId(mediaId)) throw new ComicError('comic_not_found', 'Comic not found')
      repo.upsert({
        mediaId,
        ...(view.direction && {userDirection: view.direction}),
        ...(view.layout && {userLayout: view.layout}),
      })
    },
  }
}

export type ComicService = ReturnType<typeof createComicService>

/** One instance for import and reading: they share the worker limit and never index the same file twice at once. */
export const comics = createComicService()
