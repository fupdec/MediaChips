import { and, asc, count, desc, eq, gt, inArray, isNull, or, sql } from 'drizzle-orm'
import type { DrizzleClient } from '../client'
import { media } from '../schema/media'
import {verifiedMediaCopies} from '../schema/mediaCopies'
import { tagsInMedia } from '../schema/tagsInMedia'
import { folderPaths, tagsInFolders } from '../schema/folderPaths'
import { nowIso } from '../utils/timestamps'
import { forEachChunk, mapChunks } from '../utils/chunk'
import { queryGet } from '../utils/rawQuery'
import type { ApiDb } from '../../types/db'
import { buildFolderPathLikePatterns } from '../../utils/watcherFolderPaths'
import { escapeLikePattern } from '../../services/globalSearchMerge'

export type MediaRow = typeof media.$inferSelect
export type MediaInsert = typeof media.$inferInsert
export type MediaPathEntry = Pick<MediaRow, 'id' | 'path' | 'mediaTypeId'>
/** Path parse / tag preview — identity + path only. */
export type MediaIdPathRow = Pick<MediaRow, 'id' | 'path'>
/** Missing-media recovery — existence + oshash/size matching fields. */
export type MediaMissingScanRow = Pick<MediaRow, 'id' | 'path' | 'filesize' | 'oshash'>
/**
 * Library merge match + null-fill — omits trash-only / unused columns so large
 * imports do not pin full SELECT * rows in the path/hash indexes.
 */
export type MediaMergeRow = Pick<MediaRow,
  | 'id'
  | 'path'
  | 'basename'
  | 'name'
  | 'ext'
  | 'filesize'
  | 'contentHash'
  | 'oshash'
  | 'visualHash'
  | 'visualHashTiles'
  | 'rating'
  | 'favorite'
  | 'bookmark'
  | 'views'
  | 'oldId'
  | 'viewedAt'
  | 'mediaCreatedAt'
  | 'deletedAt'
  | 'mediaTypeId'
  | 'createdAt'
  | 'updatedAt'
>

const mediaMergeColumns = {
  id: media.id,
  path: media.path,
  basename: media.basename,
  name: media.name,
  ext: media.ext,
  filesize: media.filesize,
  contentHash: media.contentHash,
  oshash: media.oshash,
  visualHash: media.visualHash,
  visualHashTiles: media.visualHashTiles,
  rating: media.rating,
  favorite: media.favorite,
  bookmark: media.bookmark,
  views: media.views,
  oldId: media.oldId,
  viewedAt: media.viewedAt,
  mediaCreatedAt: media.mediaCreatedAt,
  deletedAt: media.deletedAt,
  mediaTypeId: media.mediaTypeId,
  createdAt: media.createdAt,
  updatedAt: media.updatedAt,
} as const

const isActiveMedia = or(isNull(media.deletedAt), eq(media.deletedAt, ''))

const MEDIA_MUTABLE_COLUMNS = new Set([
  'path', 'basename', 'name', 'ext', 'filesize', 'contentHash', 'oshash', 'visualHash',
  'visualHashTiles', 'visualHashThumbnail', 'rating', 'favorite', 'bookmark', 'views', 'oldId', 'viewedAt',
  'mediaCreatedAt', 'deletedAt', 'trashOriginalPath', 'trashPurgeFile', 'mediaTypeId',
])

function pickMediaFields(data: object): Partial<MediaInsert> {
  const picked: Partial<MediaInsert> = {}
  for (const [key, value] of Object.entries(data)) {
    if (MEDIA_MUTABLE_COLUMNS.has(key)) {
      (picked as Record<string, unknown>)[key] = value
    }
  }
  return picked
}

export function createMediaRepository(db: DrizzleClient) {
  return {
    findById(id: number): MediaRow | undefined {
      return db.select().from(media).where(eq(media.id, id)).get()
    },

    /** Chunked `IN` lookup; returns rows in `ids` order (duplicates preserved when present). */
    findByIds(ids: number[]): MediaRow[] {
      if (!ids.length) return []
      const unique = [...new Set(ids.filter((id) => Number.isFinite(id)))]
      if (!unique.length) return []
      const rows = mapChunks(unique, (chunk) => (
        db.select().from(media).where(inArray(media.id, chunk)).all()
      ))
      const byId = new Map(rows.map((row) => [row.id, row]))
      return ids
        .map((id) => byId.get(id))
        .filter((row): row is MediaRow => row != null)
    },

    findAllRaw(): MediaRow[] {
      return db.select().from(media).all()
    },

    /** Lean active rows for import-from-library target indexes (no trash path payloads). */
    findAllLeanForMerge(): MediaMergeRow[] {
      return db.select(mediaMergeColumns)
        .from(media)
        .where(isActiveMedia)
        .orderBy(asc(media.id))
        .all()
    },

    /** Chunked lean source media cursor for import-from-library matching. */
    findLeanForMergeAfterId(lastId: number, limit: number): MediaMergeRow[] {
      const safeLimit = Math.max(1, Math.floor(limit) || 1)
      return db.select(mediaMergeColumns)
        .from(media)
        .where(and(gt(media.id, lastId), isActiveMedia))
        .orderBy(asc(media.id))
        .limit(safeLimit)
        .all()
    },

    countActiveForMerge(): number {
      const row = db.select({value: count()}).from(media).where(isActiveMedia).get()
      return Number(row?.value || 0)
    },

    findAllOrderedById(): MediaRow[] {
      return db.select().from(media).orderBy(asc(media.id)).all()
    },

    /** Ordered id+path rows for path parsers (no hash/tiles/bookmark payloads). */
    findAllIdsAndPathsOrderedById(): MediaIdPathRow[] {
      return db.select({
        id: media.id,
        path: media.path,
      })
        .from(media)
        .orderBy(asc(media.id))
        .all()
    },

    /** Ordered missing-media scan rows (path existence + size/oshash match). */
    findAllForMissingScanOrderedById(folder?: string): MediaMissingScanRow[] {
      const patterns = folder ? buildFolderPathLikePatterns(folder) : []
      const inFolder = patterns.length ? or(...patterns.map(pattern => sql`${media.path} LIKE ${pattern} ESCAPE '\\'`)) : undefined
      return db.select({
        id: media.id,
        path: media.path,
        filesize: media.filesize,
        oshash: media.oshash,
      })
        .from(media)
        .where(and(isActiveMedia, inFolder))
        .orderBy(asc(media.id))
        .all()
    },

    findByPaths(paths: string[], mediaTypeId?: number): MediaPathEntry[] {
      if (!paths.length) return []

      const where = mediaTypeId != null
        ? and(inArray(media.path, paths), eq(media.mediaTypeId, mediaTypeId))
        : inArray(media.path, paths)

      return db.select({
        id: media.id,
        path: media.path,
        mediaTypeId: media.mediaTypeId,
      })
        .from(media)
        .where(where)
        .all()
    },

    findIdAndPathByLikePatterns(patterns: string[]): Array<{id: number; path: string}> {
      if (!patterns.length) return []
      return db.select({
        id: media.id,
        path: media.path,
      })
        .from(media)
        .where(or(...patterns.map((pattern) => sql`${media.path} LIKE ${pattern} ESCAPE '\\'`)))
        .all()
    },

    findByMediaTypeIds(typeIds: number[]): MediaRow[] {
      if (!typeIds.length) return []

      return db.select()
        .from(media)
        .where(inArray(media.mediaTypeId, typeIds))
        .all()
    },

    findPathEntriesByMediaTypeIds(typeIds: number[]): MediaPathEntry[] {
      if (!typeIds.length) return []

      return db.select({
        id: media.id,
        path: media.path,
        mediaTypeId: media.mediaTypeId,
      })
        .from(media)
        .where(inArray(media.mediaTypeId, typeIds))
        .all()
    },

    findPathEntriesByMediaTypeIdsUnderFolder(
      typeIds: number[],
      folderPath: string,
    ): MediaPathEntry[] {
      if (!typeIds.length) return []

      const patterns = buildFolderPathLikePatterns(folderPath)
      if (!patterns.length) {
        return this.findPathEntriesByMediaTypeIds(typeIds)
      }

      const pathConditions = patterns.map((pattern) => sql`${media.path} LIKE ${pattern} ESCAPE '\\'`)

      return db.select({
        id: media.id,
        path: media.path,
        mediaTypeId: media.mediaTypeId,
      })
        .from(media)
        .where(and(
          inArray(media.mediaTypeId, typeIds),
          or(...pathConditions),
        ))
        .all()
    },

    findByMediaType(
      mediaTypeId: number,
      options: {limit?: number; orderByCreatedDesc?: boolean} = {},
    ): MediaRow[] {
      let query = db.select().from(media).where(eq(media.mediaTypeId, mediaTypeId))

      if (options.orderByCreatedDesc) {
        query = query.orderBy(desc(media.createdAt)) as typeof query
      }

      if (options.limit) {
        query = query.limit(options.limit) as typeof query
      }

      return query.all()
    },

    searchByPathLike(query: string): MediaRow[] {
      return db.select()
        .from(media)
        .where(sql`${media.path} LIKE ${`%${escapeLikePattern(query)}%`} ESCAPE '\\'`)
        .all()
    },

    /** All media rows whose path starts with `zipPath!/` (ZIP gallery entries). */
    findByZipArchivePrefix(zipPath: string): MediaRow[] {
      const prefix = String(zipPath || '')
      if (!prefix) return []

      const escaped = prefix
        .replace(/\\/g, '\\\\')
        .replace(/%/g, '\\%')
        .replace(/_/g, '\\_')

      return db.select()
        .from(media)
        .where(sql`${media.path} LIKE ${`${escaped}!/%`} ESCAPE '\\'`)
        .all()
    },

    findByPathVariants(variants: string[]): MediaRow | undefined {
      if (!variants.length) return undefined

      const conditions = variants.map((variant) => or(
        sql`lower(${media.path}) = ${variant.toLowerCase()}`,
        sql`EXISTS (SELECT 1 FROM ${verifiedMediaCopies} WHERE ${verifiedMediaCopies.mediaId} = ${media.id} AND lower(${verifiedMediaCopies.path}) = ${variant.toLowerCase()})`,
      ))

      return db.select()
        .from(media)
        .where(or(...conditions))
        .get()
    },

    findByContentHash(contentHash: string, mediaTypeId?: unknown): MediaRow | undefined {
      const hash = String(contentHash || '').trim()
      if (!hash) return undefined

      const conditions = [eq(media.contentHash, hash)]
      if (mediaTypeId != null && mediaTypeId !== '') {
        conditions.push(eq(media.mediaTypeId, Number(mediaTypeId)))
      }

      return db.select()
        .from(media)
        .where(and(...conditions))
        .get()
    },

    findByOshash(oshash: string, mediaTypeId?: unknown): MediaRow | undefined {
      const hash = String(oshash || '').trim()
      if (!hash) return undefined

      const conditions = [eq(media.oshash, hash)]
      if (mediaTypeId != null && mediaTypeId !== '') {
        conditions.push(eq(media.mediaTypeId, Number(mediaTypeId)))
      }

      return db.select()
        .from(media)
        .where(and(...conditions))
        .get()
    },

    findByBasenameFilesizeAndMediaType(
      basename: string,
      filesize: number,
      mediaTypeId: unknown,
    ): MediaRow | undefined {
      if (!basename) return undefined

      return db.select()
        .from(media)
        .where(and(
          eq(media.basename, basename),
          eq(media.filesize, filesize),
          eq(media.mediaTypeId, Number(mediaTypeId)),
        ))
        .get()
    },

    findWithoutOshashBySizeAndMediaType(filesize: number, mediaTypeId: number): MediaRow[] {
      return db.select().from(media).where(and(
        eq(media.filesize, filesize),
        eq(media.mediaTypeId, mediaTypeId),
        isNull(media.deletedAt),
        or(isNull(media.oshash), eq(media.oshash, '')),
      )).all()
    },

    findLegacyHashCandidates(
      filesize: number,
      mediaTypeId: unknown,
      basename?: string | null,
    ): MediaRow[] {
      const conditions = [
        eq(media.filesize, filesize),
        eq(media.mediaTypeId, Number(mediaTypeId)),
        or(isNull(media.contentHash), eq(media.contentHash, '')),
      ]

      if (basename) {
        conditions.push(eq(media.basename, basename))
      }

      return db.select()
        .from(media)
        .where(and(...conditions))
        .all()
    },

    findOrCreateByPath(pathValue: string, defaults: Partial<MediaInsert>): {row: MediaRow; created: boolean} {
      const existing = db.select().from(media).where(or(eq(media.path, pathValue),
        sql`EXISTS (SELECT 1 FROM ${verifiedMediaCopies} WHERE ${verifiedMediaCopies.mediaId} = ${media.id} AND ${verifiedMediaCopies.path} = ${pathValue})`,
      )).get()
      if (existing) {
        return {row: existing, created: false}
      }

      const timestamp = nowIso()
      const row = db.insert(media)
        .values({
          path: pathValue,
          basename: defaults.basename ?? null,
          name: defaults.name ?? null,
          ext: defaults.ext ?? null,
          filesize: defaults.filesize ?? 0,
          contentHash: defaults.contentHash ?? null,
          mediaTypeId: defaults.mediaTypeId == null ? null : Number(defaults.mediaTypeId),
          createdAt: timestamp,
          updatedAt: timestamp,
        })
        .returning()
        .get()

      return {row, created: true}
    },

    create(defaults: Partial<MediaInsert>): MediaRow {
      const timestamp = nowIso()
      return db.insert(media)
        .values({
          path: defaults.path ?? '',
          basename: defaults.basename ?? null,
          name: defaults.name ?? null,
          ext: defaults.ext ?? null,
          filesize: defaults.filesize ?? 0,
          contentHash: defaults.contentHash ?? null,
          mediaTypeId: defaults.mediaTypeId == null ? null : Number(defaults.mediaTypeId),
          createdAt: timestamp,
          updatedAt: timestamp,
        })
        .returning()
        .get()
    },

    bulkCreate(items: Array<Partial<MediaInsert>>): void {
      if (!items.length) return

      const timestamp = nowIso()
      forEachChunk(items, (chunk) => {
        db.insert(media)
          .values(chunk.map((item) => ({
            path: item.path ?? '',
            basename: item.basename ?? null,
            name: item.name ?? null,
            ext: item.ext ?? null,
            filesize: item.filesize ?? 0,
            contentHash: item.contentHash ?? null,
            rating: item.rating ?? 0,
            favorite: item.favorite ?? false,
            bookmark: item.bookmark ?? null,
            views: item.views ?? 0,
            oldId: item.oldId == null ? null : String(item.oldId),
            mediaTypeId: item.mediaTypeId == null ? null : Number(item.mediaTypeId),
            createdAt: item.createdAt ?? timestamp,
            updatedAt: item.updatedAt ?? timestamp,
          })))
          .run()
      })
    },

    /**
     * Thin-row bulk insert for fast import. Skips existing paths via
     * ON CONFLICT DO NOTHING. Returns only newly inserted rows.
     */
    bulkCreateLite(items: Array<Partial<MediaInsert>>): Array<Pick<MediaRow, 'id' | 'path'>> {
      if (!items.length) return []

      const retainedPaths = new Set(mapChunks(items, chunk => db.select({path: verifiedMediaCopies.path})
        .from(verifiedMediaCopies).where(inArray(verifiedMediaCopies.path, chunk.map(item => item.path ?? ''))).all()).map(row => row.path))
      const newItems = items.filter(item => !retainedPaths.has(item.path ?? ''))
      if (!newItems.length) return []
      const timestamp = nowIso()
      return mapChunks(newItems, (chunk) => (
        db.insert(media)
          .values(chunk.map((item) => ({
            path: item.path ?? '',
            basename: item.basename ?? null,
            name: item.name ?? null,
            ext: item.ext ?? null,
            filesize: item.filesize ?? 0,
            mediaTypeId: item.mediaTypeId == null ? null : Number(item.mediaTypeId),
            createdAt: item.createdAt ?? timestamp,
            updatedAt: item.updatedAt ?? timestamp,
          })))
          .onConflictDoNothing()
          .returning({
            id: media.id,
            path: media.path,
          })
          .all()
      ))
    },

    findOldIdMappings(): Array<{id: number; oldId: string | null}> {
      return db.select({id: media.id, oldId: media.oldId}).from(media).all()
    },

    updateById(id: number, data: object, options: {silent?: boolean} = {}): void {
      const payload = pickMediaFields(data)
      if (!options.silent) {
        payload.updatedAt = nowIso()
      }

      db.update(media)
        .set(payload)
        .where(eq(media.id, id))
        .run()
    },

    deleteById(id: number): void {
      db.delete(media).where(eq(media.id, id)).run()
    },

    countAll(): number {
      const row = db.select({count: count()}).from(media).get()
      return Number(row?.count ?? 0)
    },

    countPendingContentHash(): number {
      const row = db.select({count: count()})
        .from(media)
        .where(or(isNull(media.contentHash), eq(media.contentHash, '')))
        .get()
      return Number(row?.count ?? 0)
    },

    findNextForBackfill(lastId: number, force = false): MediaRow | undefined {
      if (force) {
        return db.select()
          .from(media)
          .where(gt(media.id, lastId))
          .orderBy(media.id)
          .limit(1)
          .get()
      }

      return db.select()
        .from(media)
        .where(and(
          gt(media.id, lastId),
          or(isNull(media.contentHash), eq(media.contentHash, '')),
        ))
        .orderBy(media.id)
        .limit(1)
        .get()
    },

    countForBackfill(force = false): number {
      if (force) {
        return this.countAll()
      }
      return this.countPendingContentHash()
    },

    /** Media with the tag directly or through a tagged folder, with their media type. */
    listWithTag(tagId: unknown): Array<{id: number; mediaTypeId: number | null}> {
      const tag = Number(tagId)
      const found = new Map<number, number | null>()

      const direct = db.select({id: media.id, mediaTypeId: media.mediaTypeId})
        .from(media)
        .innerJoin(tagsInMedia, eq(tagsInMedia.mediaId, media.id))
        .where(eq(tagsInMedia.tagId, tag))
        .all()
      for (const row of direct) found.set(row.id, row.mediaTypeId)

      const folders = db.select({path: folderPaths.path})
        .from(folderPaths)
        .innerJoin(tagsInFolders, eq(tagsInFolders.folderId, folderPaths.id))
        .where(eq(tagsInFolders.tagId, tag))
        .all()

      for (const folder of folders) {
        const patterns = buildFolderPathLikePatterns(folder.path || '')
        if (!patterns.length) continue

        const inherited = db.select({id: media.id, mediaTypeId: media.mediaTypeId})
          .from(media)
          .where(or(...patterns.map((pattern) => sql`${media.path} LIKE ${pattern} ESCAPE '\\'`)))
          .all()
        for (const row of inherited) found.set(row.id, row.mediaTypeId)
      }

      return [...found].map(([id, mediaTypeId]) => ({id, mediaTypeId}))
    },

    countWithTag(tagId: unknown): number {
      return this.listWithTag(tagId).length
    },

    /** Same set as countWithTag, split by media type id (media without a type are skipped). */
    countWithTagByMediaType(tagId: unknown): Record<number, number> {
      return this.countsWithTag(tagId).byMediaType
    },

    /**
     * Total and per-media-type counts from one listWithTag pass. Folder-inherited tags scan
     * media paths with LIKE, so callers wanting both numbers must not list twice.
     */
    countsWithTag(tagId: unknown): {count: number; byMediaType: Record<number, number>} {
      const tag = Number(tagId)
      const hasFolderLinks = db.select({folderId: tagsInFolders.folderId})
        .from(tagsInFolders)
        .where(eq(tagsInFolders.tagId, tag))
        .limit(1)
        .all()
        .length > 0
      if (!hasFolderLinks) {
        // Common case: only direct links. Count in SQL instead of materializing every row.
        const groups = db.select({
          mediaTypeId: media.mediaTypeId,
          count: sql<number>`COUNT(DISTINCT ${media.id})`,
        })
          .from(media)
          .innerJoin(tagsInMedia, eq(tagsInMedia.mediaId, media.id))
          .where(eq(tagsInMedia.tagId, tag))
          .groupBy(media.mediaTypeId)
          .all()
        const byMediaType: Record<number, number> = {}
        let total = 0
        for (const group of groups) {
          const n = Number(group.count) || 0
          total += n
          if (group.mediaTypeId != null) byMediaType[group.mediaTypeId] = n
        }
        return {count: total, byMediaType}
      }

      const rows = this.listWithTag(tagId)
      const byMediaType: Record<number, number> = {}
      for (const row of rows) {
        if (row.mediaTypeId == null) continue
        byMediaType[row.mediaTypeId] = (byMediaType[row.mediaTypeId] ?? 0) + 1
      }
      return {count: rows.length, byMediaType}
    },

    getStats(apiDb: ApiDb): {total: number; filesize: number} {
      const row = queryGet<{total: number; filesize: number}>(apiDb, `
        SELECT
          COUNT(*) AS total,
          COALESCE(SUM(filesize), 0) AS filesize
        FROM media
        WHERE deletedAt IS NULL OR deletedAt = ''
      `)

      return {
        total: Number(row?.total ?? 0),
        filesize: Number(row?.filesize ?? 0),
      }
    },

    findPaths(): string[] {
      return db.select({path: media.path}).from(media).all()
        .map((row) => row.path)
        .filter((pathValue): pathValue is string => Boolean(pathValue))
    },

    findIdsByMediaType(mediaTypeId: number): Array<{id: number}> {
      return db.select({id: media.id})
        .from(media)
        .where(eq(media.mediaTypeId, mediaTypeId))
        .all()
    },

    countByMediaType(mediaTypeId: number | number[]): number {
      const row = db.select({count: count()})
        .from(media)
        .where(inArray(media.mediaTypeId, Array.isArray(mediaTypeId) ? mediaTypeId : [mediaTypeId]))
        .get()
      return Number(row?.count ?? 0)
    },

    /** How many of `ids` exist for this media type (chunked IN). */
    countByIdsAndMediaType(mediaTypeId: number | number[], ids: number[]): number {
      const unique = [...new Set(ids.filter((id) => Number.isFinite(id) && id > 0))]
      if (!unique.length) return 0

      // Callers pass every generated thumb id (100k+ on big libraries): one indexed id scan plus a
      // Set lookup is ~4x faster than hundreds of chunked IN (...) queries and blocks the server less.
      const typeIds = new Set(db.select({id: media.id})
        .from(media)
        .where(inArray(media.mediaTypeId, Array.isArray(mediaTypeId) ? mediaTypeId : [mediaTypeId]))
        .all()
        .map((row) => row.id))
      let total = 0
      for (const id of unique) {
        if (typeIds.has(id)) total += 1
      }
      return total
    },

    findNextByMediaTypeAfterId(mediaTypeId: number | number[], lastId: number): MediaRow | undefined {
      return db.select()
        .from(media)
        .where(and(
          inArray(media.mediaTypeId, Array.isArray(mediaTypeId) ? mediaTypeId : [mediaTypeId]),
          gt(media.id, lastId),
        ))
        .orderBy(asc(media.id))
        .limit(1)
        .get()
    },

    updateByIds(ids: number[], data: object, options: {silent?: boolean} = {}): void {
      if (!ids.length) return

      const payload = pickMediaFields(data)
      if (!options.silent) {
        payload.updatedAt = nowIso()
      }

      db.update(media)
        .set(payload)
        .where(inArray(media.id, ids))
        .run()
    },
  }
}
