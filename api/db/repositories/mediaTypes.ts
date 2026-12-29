import { and, count, eq, isNotNull, isNull } from 'drizzle-orm'
import type { DrizzleClient } from '../client'
import { media } from '../schema/media'
import { mediaTypes } from '../schema/mediaTypes'
import { metaInMediaTypes } from '../schema/metaInMediaTypes'
import { pageSettings } from '../schema/pageSettings'
import { savedFilters } from '../schema/savedFilters'
import { tabs } from '../schema/tabs'
import { mediaTypesInWatchedFolders } from '../schema/watchedFolders'
import { nowIso } from '../utils/timestamps'

export type MediaTypeRow = typeof mediaTypes.$inferSelect
export type MediaTypeInsert = typeof mediaTypes.$inferInsert

export function createMediaTypesRepository(db: DrizzleClient) {
  return {
    create(data: Partial<MediaTypeInsert>): MediaTypeRow {
      const timestamp = nowIso()
      return db.insert(mediaTypes)
        .values({
          name: data.name ?? null,
          icon: data.icon ?? null,
          extensions: data.extensions ?? null,
          order: data.order ?? null,
          hidden: data.hidden ?? false,
          custom: data.custom ?? true,
          type: data.type ?? null,
          imageAspectRatio: data.imageAspectRatio ?? null,
          createdAt: timestamp,
          updatedAt: timestamp,
        })
        .returning()
        .get()
    },

    findAll(): MediaTypeRow[] {
      return db.select().from(mediaTypes).all()
    },

    findById(id: number): MediaTypeRow | undefined {
      return db.select().from(mediaTypes).where(eq(mediaTypes.id, id)).get()
    },

    findByType(type: string): MediaTypeRow | undefined {
      return db.select().from(mediaTypes).where(and(eq(mediaTypes.type, type), eq(mediaTypes.custom, false))).get()
    },

    hasMedia(id: number): boolean {
      return !!db.select({id: media.id}).from(media).where(eq(media.mediaTypeId, id)).get()
    },

    updateById(id: number, data: Partial<MediaTypeInsert>): void {
      db.update(mediaTypes)
        .set({
          ...data,
          updatedAt: nowIso(),
        })
        .where(eq(mediaTypes.id, id))
        .run()
    },

    /**
     * Removes an unused custom type together with its settings. Cards keep only the type id, so a type that still
     * has cards (Trash included, they can be restored) stays: without it they would vanish from every page.
     */
    deleteUnusedCustom(id: number): {deleted: boolean; reason?: 'not_found' | 'built_in' | 'in_use'; mediaCount?: number} {
      return db.transaction((tx) => {
        const row = tx.select().from(mediaTypes).where(eq(mediaTypes.id, id)).get()
        if (!row) return {deleted: false, reason: 'not_found' as const}
        if (!row.custom) return {deleted: false, reason: 'built_in' as const}
        const mediaCount = tx.select({value: count()}).from(media).where(eq(media.mediaTypeId, id)).get()?.value ?? 0
        if (mediaCount > 0) return {deleted: false, reason: 'in_use' as const, mediaCount}

        const now = nowIso()
        tx.update(savedFilters)
          .set({deletedAt: now, updatedAt: now})
          .where(and(eq(savedFilters.mediaTypeId, id), isNull(savedFilters.deletedAt), isNotNull(savedFilters.name)))
          .run()
        tx.delete(metaInMediaTypes).where(eq(metaInMediaTypes.mediaTypeId, id)).run()
        tx.delete(pageSettings).where(eq(pageSettings.mediaTypeId, id)).run()
        tx.delete(tabs).where(eq(tabs.mediaTypeId, id)).run()
        tx.delete(mediaTypesInWatchedFolders)
          .where(eq(mediaTypesInWatchedFolders.mediaTypeId, id))
          .run()
        tx.delete(mediaTypes).where(eq(mediaTypes.id, id)).run()
        return {deleted: true}
      })
    },
  }
}
