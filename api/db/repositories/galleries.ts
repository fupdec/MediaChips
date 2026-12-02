import {and, asc, desc, eq, inArray, like, notInArray, sql, type SQL} from 'drizzle-orm'
import type {Gallery, GalleryKind, GalleryListItem, GallerySort} from '../../../shared/galleries'
import type {DrizzleClient} from '../client'
import {galleries, galleryImages, tagsInGalleries} from '../schema/galleries'
import {media} from '../schema/media'
import {mediaTypes} from '../schema/mediaTypes'
import {tags} from '../schema/tags'
import {tagsInMedia} from '../schema/tagsInMedia'

export type GalleryRow = typeof galleries.$inferSelect

export interface GalleryListQuery {
  ids?: number[]
  tagId?: number
  q?: string
  includeHidden?: boolean
  favorite?: boolean
  kind?: GalleryKind
  sort?: GallerySort
  limit?: number
  offset?: number
}

export interface GalleryCreateInput {
  title: string
  kind: GalleryKind
  path?: string | null
  coverMediaId?: number | null
  date?: string | null
  details?: string | null
}

export interface GalleryUpdateInput {
  title?: string
  coverMediaId?: number | null
  date?: string | null
  details?: string | null
  rating?: number
  favorite?: boolean
  hidden?: boolean
}

export interface GalleryImageEntry {
  mediaId: number
  path: string
  sortOrder: number
}

export interface ImageMediaQuery {
  q?: string
  /** Only images that carry this tag. */
  tagId?: number
  limit?: number
  offset?: number
}

const escapeLike = (value: string) => value.replace(/[\\%_]/g, (char) => `\\${char}`)

export function toGallery(row: GalleryRow): Gallery {
  return {
    id: row.id,
    title: row.title,
    kind: row.kind as GalleryKind,
    path: row.path,
    coverMediaId: row.coverMediaId,
    date: row.date,
    details: row.details,
    rating: row.rating,
    favorite: Boolean(row.favorite),
    hidden: Boolean(row.hidden),
    createdAt: row.createdAt,
    updatedAt: row.updatedAt,
  }
}

function orderFor(sort: GallerySort | undefined): SQL[] {
  switch (sort) {
    case 'title':
      return [sql`${galleries.title} COLLATE NOCASE ASC`, asc(galleries.id)]
    case 'rating':
      return [desc(galleries.rating), desc(galleries.id)]
    case 'images':
      return [sql`(SELECT count(*) FROM galleryImages gi WHERE gi.galleryId = ${galleries.id}) DESC`, desc(galleries.id)]
    case 'date':
      // Undated galleries go last.
      return [sql`${galleries.date} IS NULL`, desc(galleries.date), desc(galleries.id)]
    default:
      return [desc(galleries.createdAt), desc(galleries.id)]
  }
}

export function createGalleriesRepository(db: DrizzleClient) {
  const filters = (query: GalleryListQuery): SQL | undefined => {
    const parts: SQL[] = []
    if (query.ids) parts.push(inArray(galleries.id, query.ids))
    if (!query.includeHidden) parts.push(eq(galleries.hidden, false))
    if (query.tagId) {
      parts.push(inArray(
        galleries.id,
        db.select({id: tagsInGalleries.galleryId}).from(tagsInGalleries).where(eq(tagsInGalleries.tagId, query.tagId)),
      ))
    }
    if (query.favorite) parts.push(eq(galleries.favorite, true))
    if (query.kind) parts.push(eq(galleries.kind, query.kind))
    const q = query.q?.trim()
    if (q) parts.push(sql`${galleries.title} LIKE ${`%${escapeLike(q)}%`} ESCAPE '\\'`)
    return parts.length ? and(...parts) : undefined
  }

  return {
    findById(id: number): GalleryRow | undefined {
      return db.select().from(galleries).where(eq(galleries.id, id)).get()
    },

    findByPath(path: string): GalleryRow | undefined {
      return db.select().from(galleries).where(eq(galleries.path, path)).get()
    },

    count(query: GalleryListQuery = {}): number {
      const row = db.select({count: sql<number>`count(*)`}).from(galleries).where(filters(query)).get()
      return Number(row?.count ?? 0)
    },

    /** Newest first unless sorted otherwise; adds the image count, the cover's path and the linked tag ids. */
    list(query: GalleryListQuery = {}): GalleryListItem[] {
      const limit = Math.min(Math.max(Math.trunc(query.limit ?? 60), 1), 500)
      const offset = Math.max(Math.trunc(query.offset ?? 0), 0)
      const rows = db.select().from(galleries)
        .where(filters(query))
        .orderBy(...orderFor(query.sort))
        .limit(limit)
        .offset(offset)
        .all()
      if (!rows.length) return []
      const ids = rows.map((row) => row.id)

      const counts = new Map(
        db.select({id: galleryImages.galleryId, count: sql<number>`count(*)`}).from(galleryImages)
          .where(inArray(galleryImages.galleryId, ids))
          .groupBy(galleryImages.galleryId)
          .all()
          .map((row) => [row.id, Number(row.count)] as const),
      )

      // Cover = the chosen image, else the first image of the gallery. Only the first image of each
      // gallery without a cover is read: loading every image of a page of big galleries was the slow part.
      const firstImage = new Map<number, number>()
      const withoutCover = rows.filter((row) => row.coverMediaId == null).map((row) => row.id)
      if (withoutCover.length) {
        const firstRows = db.all<{galleryId: number; mediaId: number}>(sql`
          SELECT galleryId, mediaId FROM (
            SELECT ${galleryImages.galleryId} AS galleryId, ${galleryImages.mediaId} AS mediaId,
              ROW_NUMBER() OVER (
                PARTITION BY ${galleryImages.galleryId}
                ORDER BY ${galleryImages.sortOrder}, ${galleryImages.mediaId}
              ) AS rn
            FROM ${galleryImages}
            WHERE ${inArray(galleryImages.galleryId, withoutCover)}
          ) WHERE rn = 1
        `)
        for (const row of firstRows) firstImage.set(Number(row.galleryId), Number(row.mediaId))
      }
      const coverIds = rows.map((row) => row.coverMediaId ?? firstImage.get(row.id)).filter((id): id is number => id != null)
      const coverPaths = new Map(
        coverIds.length
          ? db.select({id: media.id, path: media.path}).from(media).where(inArray(media.id, coverIds)).all()
            .map((row) => [row.id, row.path] as const)
          : [],
      )

      const tagIds = new Map<number, number[]>()
      for (const row of db.select({galleryId: tagsInGalleries.galleryId, tagId: tagsInGalleries.tagId})
        .from(tagsInGalleries)
        .where(inArray(tagsInGalleries.galleryId, ids))
        .all()) {
        const list = tagIds.get(row.galleryId) ?? []
        list.push(row.tagId)
        tagIds.set(row.galleryId, list)
      }

      return rows.map((row) => {
        const coverId = row.coverMediaId ?? firstImage.get(row.id) ?? null
        return {
          ...toGallery(row),
          coverMediaId: coverId,
          imageCount: counts.get(row.id) ?? 0,
          coverPath: coverId == null ? null : (coverPaths.get(coverId) ?? null),
          tagIds: tagIds.get(row.id) ?? [],
        }
      })
    },

    /** Library images (not trashed) matching a path/name search, newest first: the picker's source. */
    listImageMedia(query: ImageMediaQuery = {}): {items: Array<{id: number; path: string}>; total: number} {
      const parts: SQL[] = [
        sql`lower(${mediaTypes.type}) = 'image'`,
        sql`(${media.deletedAt} IS NULL OR ${media.deletedAt} = '')`,
      ]
      const q = query.q?.trim()
      if (q) parts.push(sql`${media.path} LIKE ${`%${escapeLike(q)}%`} ESCAPE '\\'`)
      if (query.tagId) {
        parts.push(sql`EXISTS (SELECT 1 FROM ${tagsInMedia} WHERE ${tagsInMedia.mediaId} = ${media.id} AND ${tagsInMedia.tagId} = ${query.tagId})`)
      }
      const where = and(...parts)
      const base = db.select({id: media.id, path: media.path}).from(media)
        .innerJoin(mediaTypes, eq(mediaTypes.id, media.mediaTypeId))
        .where(where)
      const total = db.select({count: sql<number>`count(*)`}).from(media)
        .innerJoin(mediaTypes, eq(mediaTypes.id, media.mediaTypeId))
        .where(where).get()
      return {
        items: base.orderBy(query.tagId ? asc(media.path) : desc(media.id), asc(media.id))
          .limit(Math.min(Math.max(Math.trunc(query.limit ?? 60), 1), 200))
          .offset(Math.max(Math.trunc(query.offset ?? 0), 0))
          .all(),
        total: Number(total?.count ?? 0),
      }
    },

    /** Library images (not trashed) that carry the tag, in file-name order. */
    listImageMediaIdsByTag(tagId: number, limit = 5000): number[] {
      return db.selectDistinct({id: media.id, path: media.path}).from(tagsInMedia)
        .innerJoin(media, eq(media.id, tagsInMedia.mediaId))
        .innerJoin(mediaTypes, eq(mediaTypes.id, media.mediaTypeId))
        .where(and(
          eq(tagsInMedia.tagId, tagId),
          sql`lower(${mediaTypes.type}) = 'image'`,
          sql`(${media.deletedAt} IS NULL OR ${media.deletedAt} = '')`,
        ))
        .orderBy(asc(media.path), asc(media.id))
        .limit(Math.min(Math.max(Math.trunc(limit), 1), 5000))
        .all()
        .map((row) => row.id)
    },

    getItem(id: number): GalleryListItem | undefined {
      return this.list({ids: [id], includeHidden: true, limit: 1})[0]
    },

    create(input: GalleryCreateInput, now: string = new Date().toISOString()): GalleryRow {
      return db.insert(galleries).values({
        title: input.title,
        kind: input.kind,
        path: input.path ?? null,
        coverMediaId: input.coverMediaId ?? null,
        date: input.date ?? null,
        details: input.details ?? null,
        createdAt: now,
        updatedAt: now,
      }).returning().get()
    },

    update(id: number, patch: GalleryUpdateInput, now: string = new Date().toISOString()): GalleryRow | undefined {
      const values: Partial<typeof galleries.$inferInsert> = {updatedAt: now}
      if (patch.title !== undefined) values.title = patch.title
      if (patch.coverMediaId !== undefined) values.coverMediaId = patch.coverMediaId
      if (patch.date !== undefined) values.date = patch.date
      if (patch.details !== undefined) values.details = patch.details
      if (patch.rating !== undefined) values.rating = patch.rating
      if (patch.favorite !== undefined) values.favorite = patch.favorite
      if (patch.hidden !== undefined) values.hidden = patch.hidden
      return db.update(galleries).set(values).where(eq(galleries.id, id)).returning().get()
    },

    delete(id: number): boolean {
      return db.delete(galleries).where(eq(galleries.id, id)).run().changes > 0
    },

    countImages(galleryId: number): number {
      const row = db.select({count: sql<number>`count(*)`}).from(galleryImages)
        .where(eq(galleryImages.galleryId, galleryId)).get()
      return Number(row?.count ?? 0)
    },

    listImages(galleryId: number, limit = 120, offset = 0): GalleryImageEntry[] {
      return db.select({mediaId: galleryImages.mediaId, path: media.path, sortOrder: galleryImages.sortOrder})
        .from(galleryImages)
        .innerJoin(media, eq(media.id, galleryImages.mediaId))
        .where(eq(galleryImages.galleryId, galleryId))
        .orderBy(asc(galleryImages.sortOrder), asc(galleryImages.mediaId))
        .limit(Math.min(Math.max(Math.trunc(limit), 1), 1000))
        .offset(Math.max(Math.trunc(offset), 0))
        .all()
    },

    /** Appends images (already present ones are left where they are). Returns how many were added. */
    addImages(galleryId: number, mediaIds: number[]): number {
      const wanted = [...new Set(mediaIds)]
      if (!wanted.length) return 0
      const existing = new Set(
        db.select({id: galleryImages.mediaId}).from(galleryImages)
          .where(and(eq(galleryImages.galleryId, galleryId), inArray(galleryImages.mediaId, wanted)))
          .all().map((row) => row.id),
      )
      const valid = new Set(
        db.select({id: media.id}).from(media).where(inArray(media.id, wanted)).all().map((row) => row.id),
      )
      const toAdd = wanted.filter((id) => valid.has(id) && !existing.has(id))
      if (!toAdd.length) return 0
      const last = db.select({max: sql<number | null>`max(${galleryImages.sortOrder})`}).from(galleryImages)
        .where(eq(galleryImages.galleryId, galleryId)).get()
      let next = last?.max == null ? 0 : Number(last.max) + 1
      db.insert(galleryImages).values(toAdd.map((mediaId) => ({galleryId, mediaId, sortOrder: next++}))).run()
      return toAdd.length
    },

    removeImages(galleryId: number, mediaIds: number[]): number {
      if (!mediaIds.length) return 0
      return db.delete(galleryImages)
        .where(and(eq(galleryImages.galleryId, galleryId), inArray(galleryImages.mediaId, mediaIds)))
        .run().changes
    },

    /**
     * Puts the listed images first, in this order; ids that are not in the gallery are ignored and
     * images missing from the list keep their relative order after the listed ones.
     */
    reorderImages(galleryId: number, orderedMediaIds: number[]): void {
      const current = db.select({mediaId: galleryImages.mediaId}).from(galleryImages)
        .where(eq(galleryImages.galleryId, galleryId))
        .orderBy(asc(galleryImages.sortOrder), asc(galleryImages.mediaId))
        .all().map((row) => row.mediaId)
      const known = new Set(current)
      const seen = new Set<number>()
      const ids: number[] = []
      for (const id of orderedMediaIds) {
        if (known.has(id) && !seen.has(id)) {
          seen.add(id)
          ids.push(id)
        }
      }
      for (const id of current) if (!seen.has(id)) ids.push(id)
      db.transaction((tx) => {
        ids.forEach((mediaId, sortOrder) => {
          tx.update(galleryImages).set({sortOrder})
            .where(and(eq(galleryImages.galleryId, galleryId), eq(galleryImages.mediaId, mediaId))).run()
        })
      })
    },

    /** Makes the gallery hold exactly these images, in this order. */
    replaceImages(galleryId: number, orderedMediaIds: number[]): void {
      const ids = [...new Set(orderedMediaIds)]
      db.transaction((tx) => {
        if (ids.length) {
          tx.delete(galleryImages)
            .where(and(eq(galleryImages.galleryId, galleryId), notInArray(galleryImages.mediaId, ids)))
            .run()
        } else {
          tx.delete(galleryImages).where(eq(galleryImages.galleryId, galleryId)).run()
          return
        }
        const have = new Set(
          tx.select({id: galleryImages.mediaId}).from(galleryImages)
            .where(eq(galleryImages.galleryId, galleryId)).all().map((row) => row.id),
        )
        ids.forEach((mediaId, sortOrder) => {
          if (have.has(mediaId)) {
            tx.update(galleryImages).set({sortOrder})
              .where(and(eq(galleryImages.galleryId, galleryId), eq(galleryImages.mediaId, mediaId))).run()
          } else {
            tx.insert(galleryImages).values({galleryId, mediaId, sortOrder}).run()
          }
        })
      })
    },

    /** The gallery's tag links with their categories, as stored. */
    listTagLinks(galleryId: number): Array<{tagId: number; metaId: number}> {
      return db.select({tagId: tagsInGalleries.tagId, metaId: tagsInGalleries.metaId}).from(tagsInGalleries)
        .where(eq(tagsInGalleries.galleryId, galleryId)).all()
    },

    /** Every image id of the gallery (no paging). */
    listImageIds(galleryId: number): number[] {
      return db.select({id: galleryImages.mediaId}).from(galleryImages)
        .where(eq(galleryImages.galleryId, galleryId)).all().map((row) => row.id)
    },

    listTagIds(galleryId: number): number[] {
      return db.select({id: tagsInGalleries.tagId}).from(tagsInGalleries)
        .where(eq(tagsInGalleries.galleryId, galleryId)).all().map((row) => row.id)
    },

    /** Replaces the gallery's tags; unknown tag ids are ignored. */
    setTags(galleryId: number, tagIds: number[]): number[] {
      const wanted = [...new Set(tagIds)]
      const rows = wanted.length
        ? db.select({id: tags.id, metaId: tags.metaId}).from(tags).where(inArray(tags.id, wanted)).all()
        : []
      db.transaction((tx) => {
        tx.delete(tagsInGalleries).where(eq(tagsInGalleries.galleryId, galleryId)).run()
        const values = rows.filter((row) => row.metaId != null)
          .map((row) => ({galleryId, tagId: row.id, metaId: Number(row.metaId)}))
        if (values.length) tx.insert(tagsInGalleries).values(values).run()
      })
      return this.listTagIds(galleryId)
    },

    /** Re-points the tag's galleries at another tag (tag merge). */
    moveTag(fromTagId: number, toTagId: number, toMetaId: number): void {
      db.transaction((tx) => {
        const galleryIds = tx.select({id: tagsInGalleries.galleryId}).from(tagsInGalleries)
          .where(eq(tagsInGalleries.tagId, fromTagId)).all().map((row) => row.id)
        tx.delete(tagsInGalleries).where(eq(tagsInGalleries.tagId, fromTagId)).run()
        if (galleryIds.length) {
          tx.insert(tagsInGalleries)
            .values(galleryIds.map((galleryId) => ({galleryId, tagId: toTagId, metaId: toMetaId})))
            .onConflictDoNothing().run()
        }
      })
    },

    /** Auto galleries (folder/zip) the user has not hidden, as `path -> id`. */
    listAutoPaths(): Array<{id: number; path: string; hidden: boolean; coverMediaId: number | null}> {
      return db.select({
        id: galleries.id,
        path: galleries.path,
        hidden: galleries.hidden,
        coverMediaId: galleries.coverMediaId,
      }).from(galleries)
        .where(sql`${galleries.kind} <> 'manual' AND ${galleries.path} IS NOT NULL`)
        .all().map((row) => ({
          id: row.id,
          path: row.path as string,
          hidden: Boolean(row.hidden),
          coverMediaId: row.coverMediaId ?? null,
        }))
    },

    /** Ordered image ids of every folder/zip gallery in one query, so a scan can skip unchanged ones. */
    listAutoImageIds(): Map<number, number[]> {
      const result = new Map<number, number[]>()
      const rows = db.select({galleryId: galleryImages.galleryId, mediaId: galleryImages.mediaId})
        .from(galleryImages)
        .innerJoin(galleries, eq(galleries.id, galleryImages.galleryId))
        .where(sql`${galleries.kind} <> 'manual'`)
        .orderBy(asc(galleryImages.galleryId), asc(galleryImages.sortOrder), asc(galleryImages.mediaId))
        .all()
      for (const row of rows) {
        const list = result.get(row.galleryId)
        if (list) list.push(row.mediaId)
        else result.set(row.galleryId, [row.mediaId])
      }
      return result
    },
  }
}
