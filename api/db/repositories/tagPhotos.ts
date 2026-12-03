import {and, asc, eq, sql} from 'drizzle-orm'
import {FACE_REFERENCE_PHOTOS_MAX, type TagPhotoSource, type PhotoAttribution} from '../../../shared/tagPhotos'
import type {DrizzleClient} from '../client'
import {tagPhotos} from '../schema/tagPhotos'

export type TagPhotoRow = typeof tagPhotos.$inferSelect

export interface TagPhotoInput {
  tagId: number
  source: TagPhotoSource
  width: number
  height: number
  favorite?: boolean
  caption?: string | null
  year?: number | null
  sourceMediaId?: number | null
  attribution?: PhotoAttribution | null
  phash?: string | null
}

export interface TagPhotoPatch {
  favorite?: boolean
  caption?: string | null
  year?: number | null
}

/** Photos to offer as face references: favorites first, then the tag's own order. */
export function listFaceReferencePhotoIds(db: DrizzleClient, tagId: number): number[] {
  const rows = createTagPhotosRepository(db).listByTagId(tagId)
  return [...rows.filter((row) => row.favorite), ...rows.filter((row) => !row.favorite)]
    .slice(0, FACE_REFERENCE_PHOTOS_MAX)
    .map((row) => row.id)
}

export function createTagPhotosRepository(db: DrizzleClient) {
  return {
    listByTagId(tagId: number): TagPhotoRow[] {
      return db.select().from(tagPhotos)
        .where(eq(tagPhotos.tagId, tagId))
        .orderBy(asc(tagPhotos.sortOrder), asc(tagPhotos.id))
        .all()
    },

    findById(tagId: number, photoId: number): TagPhotoRow | undefined {
      return db.select().from(tagPhotos)
        .where(and(eq(tagPhotos.tagId, tagId), eq(tagPhotos.id, photoId)))
        .get()
    },

    countByTagId(tagId: number): number {
      const row = db.select({count: sql<number>`count(*)`}).from(tagPhotos)
        .where(eq(tagPhotos.tagId, tagId))
        .get()
      return Number(row?.count ?? 0)
    },

    /** Appends to the end of the tag's photos. */
    insert(input: TagPhotoInput, createdAt: string = new Date().toISOString()): TagPhotoRow {
      const last = db.select({max: sql<number | null>`max(${tagPhotos.sortOrder})`}).from(tagPhotos)
        .where(eq(tagPhotos.tagId, input.tagId))
        .get()
      const sortOrder = last?.max == null ? 0 : Number(last.max) + 1
      return db.insert(tagPhotos).values({
        tagId: input.tagId,
        sortOrder,
        source: input.source,
        width: input.width,
        height: input.height,
        favorite: input.favorite ?? false,
        caption: input.caption ?? null,
        year: input.year ?? null,
        sourceMediaId: input.sourceMediaId ?? null,
        phash: input.phash ?? null,
        attribution: input.attribution ?? null,
        createdAt,
      }).returning().get()
    },

    /** Updates the editable details; returns the new row, or undefined when the photo is not this tag's. */
    update(tagId: number, photoId: number, patch: TagPhotoPatch): TagPhotoRow | undefined {
      const values: Partial<typeof tagPhotos.$inferInsert> = {}
      if (patch.favorite !== undefined) values.favorite = patch.favorite
      if (patch.caption !== undefined) values.caption = patch.caption
      if (patch.year !== undefined) values.year = patch.year
      if (Object.keys(values).length) {
        db.update(tagPhotos).set(values)
          .where(and(eq(tagPhotos.tagId, tagId), eq(tagPhotos.id, photoId)))
          .run()
      }
      return this.findById(tagId, photoId)
    },

    setPhash(photoId: number, phash: string | null): void {
      db.update(tagPhotos).set({phash}).where(eq(tagPhotos.id, photoId)).run()
    },

    /** Library images this tag already has photos of. */
    listSourceMediaIds(tagId: number): number[] {
      return db.select({id: tagPhotos.sourceMediaId}).from(tagPhotos)
        .where(and(eq(tagPhotos.tagId, tagId), sql`${tagPhotos.sourceMediaId} IS NOT NULL`))
        .all()
        .map((row) => Number(row.id))
    },

    delete(tagId: number, photoId: number): boolean {
      const result = db.delete(tagPhotos)
        .where(and(eq(tagPhotos.tagId, tagId), eq(tagPhotos.id, photoId)))
        .run()
      return result.changes > 0
    },

    /**
     * Applies the given order. Ids that are not photos of this tag are ignored; photos
     * missing from the list keep their relative order after the listed ones.
     */
    reorder(tagId: number, orderedIds: number[]): void {
      const current = this.listByTagId(tagId)
      const known = new Set(current.map((row) => row.id))
      const seen = new Set<number>()
      const ids: number[] = []
      for (const id of orderedIds) {
        if (known.has(id) && !seen.has(id)) {
          seen.add(id)
          ids.push(id)
        }
      }
      for (const row of current) {
        if (!seen.has(row.id)) ids.push(row.id)
      }
      db.transaction((tx) => {
        ids.forEach((id, index) => {
          tx.update(tagPhotos).set({sortOrder: index})
            .where(and(eq(tagPhotos.tagId, tagId), eq(tagPhotos.id, id)))
            .run()
        })
      })
    },

    /** Re-parents every photo of `fromTagId` to `toTagId`, after the target's own photos. */
    moveAll(fromTagId: number, toTagId: number): TagPhotoRow[] {
      const moved = this.listByTagId(fromTagId)
      if (!moved.length) return []
      const last = db.select({max: sql<number | null>`max(${tagPhotos.sortOrder})`}).from(tagPhotos)
        .where(eq(tagPhotos.tagId, toTagId))
        .get()
      let next = last?.max == null ? 0 : Number(last.max) + 1
      db.transaction((tx) => {
        for (const row of moved) {
          tx.update(tagPhotos).set({tagId: toTagId, sortOrder: next++})
            .where(eq(tagPhotos.id, row.id))
            .run()
        }
      })
      return moved
    },
  }
}
