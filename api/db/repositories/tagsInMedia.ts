import { and, eq, inArray } from 'drizzle-orm'
import type { DrizzleClient } from '../client'
import { media } from '../schema/media'
import { meta } from '../schema/meta'
import { tags } from '../schema/tags'
import { tagsInMedia } from '../schema/tagsInMedia'
import { nowIso } from '../utils/timestamps'
import { mapChunks } from '../utils/chunk'

type TagSummary = Pick<typeof tags.$inferSelect, 'name' | 'color' | 'metaId'>
type MetaSummary = Pick<typeof meta.$inferSelect, 'name' | 'icon'>

function touchMediaUpdatedAt(db: DrizzleClient, mediaIds: Array<number | null | undefined>) {
  const uniqueIds = [...new Set(mediaIds.map(Number).filter(Boolean))]
  if (!uniqueIds.length) return

  const updatedAt = nowIso()
  const chunkSize = 500

  for (let index = 0; index < uniqueIds.length; index += chunkSize) {
    const chunk = uniqueIds.slice(index, index + chunkSize)
    db.update(media)
      .set({ updatedAt })
      .where(inArray(media.id, chunk))
      .run()
  }
}

export function createTagsInMediaRepository(db: DrizzleClient) {
  return {
    bulkCreate(items: Array<typeof tagsInMedia.$inferInsert>) {
      if (!items.length) return []

      const unique = new Map<string, typeof tagsInMedia.$inferInsert>()
      for (const item of items) {
        unique.set(`${item.mediaId}:${item.tagId}:${item.metaId}`, item)
      }

      // All or nothing: a caller that retries a rejected batch in parts must not find half of it saved.
      return db.transaction((tx) => {
        const inserted = mapChunks([...unique.values()], (chunk) => (
          tx.insert(tagsInMedia).values(chunk).onConflictDoNothing().returning().all()
        ))
        touchMediaUpdatedAt(tx as unknown as DrizzleClient, inserted.map((row) => row.mediaId))
        return inserted
      })
    },

    findOrCreate(data: typeof tagsInMedia.$inferInsert) {
      const existing = db.select()
        .from(tagsInMedia)
        .where(and(
          eq(tagsInMedia.mediaId, data.mediaId),
          eq(tagsInMedia.tagId, data.tagId),
          eq(tagsInMedia.metaId, data.metaId),
        ))
        .get()

      if (existing) return [existing, false] as const

      const created = db.insert(tagsInMedia)
        .values(data)
        .onConflictDoNothing()
        .returning()
        .get()

      if (created) {
        touchMediaUpdatedAt(db, [data.mediaId])
        return [created, true] as const
      }

      const raced = db.select()
        .from(tagsInMedia)
        .where(and(
          eq(tagsInMedia.mediaId, data.mediaId),
          eq(tagsInMedia.tagId, data.tagId),
          eq(tagsInMedia.metaId, data.metaId),
        ))
        .get()

      return [raced!, false] as const
    },

    findAllByMediaId(mediaId: number) {
      const rows = db.select()
        .from(tagsInMedia)
        .where(eq(tagsInMedia.mediaId, mediaId))
        .all()

      const tagIds = [...new Set(rows.map((row) => row.tagId))]
      const tagRows = tagIds.length
        ? db.select({name: tags.name, color: tags.color, metaId: tags.metaId, id: tags.id})
          .from(tags)
          .where(inArray(tags.id, tagIds))
          .all()
        : []
      const tagById = new Map(tagRows.map((row) => [row.id, row as TagSummary & {id: number}]))

      const metaIds = [...new Set(tagRows.map((row) => row.metaId).filter((id): id is number => id != null))]
      const metaRows = metaIds.length
        ? db.select({id: meta.id, name: meta.name, icon: meta.icon})
          .from(meta)
          .where(inArray(meta.id, metaIds))
          .all()
        : []
      const metaById = new Map(metaRows.map((row) => [row.id, row as MetaSummary]))

      return rows.map((row) => {
        const tag = tagById.get(row.tagId)
        return {
          ...row,
          tag: tag
            ? {
              ...tag,
              meta: tag.metaId ? metaById.get(tag.metaId) ?? null : null,
            }
            : null,
        }
      })
    },

    deleteByMediaId(mediaId: number): void {
      db.delete(tagsInMedia).where(eq(tagsInMedia.mediaId, mediaId)).run()
    },

    deleteOne(mediaId: number, tagId: number): void {
      db.delete(tagsInMedia)
        .where(and(
          eq(tagsInMedia.mediaId, mediaId),
          eq(tagsInMedia.tagId, tagId),
        ))
        .run()
    },

    deleteByMediaAndMeta(mediaId: number, metaId: number): void {
      db.delete(tagsInMedia)
        .where(and(
          eq(tagsInMedia.mediaId, mediaId),
          eq(tagsInMedia.metaId, metaId),
        ))
        .run()
    },

    deleteByMediaIdsAndMeta(mediaIds: number[], metaId: number): void {
      if (!mediaIds.length) return

      db.delete(tagsInMedia)
        .where(and(
          inArray(tagsInMedia.mediaId, mediaIds),
          eq(tagsInMedia.metaId, metaId),
        ))
        .run()
    },

    deleteByMediaIdsMetaAndTagIds(mediaIds: number[], metaId: number, tagIds: number[]): void {
      if (!mediaIds.length || !tagIds.length) return

      db.delete(tagsInMedia)
        .where(and(
          inArray(tagsInMedia.mediaId, mediaIds),
          eq(tagsInMedia.metaId, metaId),
          inArray(tagsInMedia.tagId, tagIds),
        ))
        .run()
    },
  }
}
