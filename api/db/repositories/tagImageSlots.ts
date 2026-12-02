import {and, eq, inArray} from 'drizzle-orm'
import {normalizeTagCrop, type TagCrop, type TagImageSlot, type TagImageSlotInfo} from '../../../shared/tagCover'
import type {DrizzleClient} from '../client'
import {tagImageSlots} from '../schema/tagImageSlots'

export type TagImageSlotRow = typeof tagImageSlots.$inferSelect

export function toTagImageSlotInfo(row: TagImageSlotRow): TagImageSlotInfo {
  const crop = row.cropX == null || row.cropY == null || row.cropW == null || row.cropH == null
    ? null
    : normalizeTagCrop({x: row.cropX, y: row.cropY, w: row.cropW, h: row.cropH})
  return {slot: row.slot as TagImageSlot, photoId: row.photoId ?? null, crop, updatedAt: row.updatedAt}
}

export function createTagImageSlotsRepository(db: DrizzleClient) {
  return {
    listByTagId(tagId: number): TagImageSlotRow[] {
      return db.select().from(tagImageSlots).where(eq(tagImageSlots.tagId, tagId)).all()
    },

    find(tagId: number, slot: TagImageSlot): TagImageSlotRow | undefined {
      return db.select().from(tagImageSlots)
        .where(and(eq(tagImageSlots.tagId, tagId), eq(tagImageSlots.slot, slot)))
        .get()
    },

    upsert(tagId: number, slot: TagImageSlot, photoId: number | null, crop: TagCrop | null): TagImageSlotRow {
      const values = {
        tagId,
        slot,
        photoId,
        cropX: crop?.x ?? null,
        cropY: crop?.y ?? null,
        cropW: crop?.w ?? null,
        cropH: crop?.h ?? null,
        updatedAt: new Date().toISOString(),
      }
      return db.insert(tagImageSlots).values(values)
        .onConflictDoUpdate({target: [tagImageSlots.tagId, tagImageSlots.slot], set: values})
        .returning().get()
    },

    delete(tagId: number, slot: TagImageSlot): void {
      db.delete(tagImageSlots)
        .where(and(eq(tagImageSlots.tagId, tagId), eq(tagImageSlots.slot, slot)))
        .run()
    },

    /** Rows that are made from one of the given photos. */
    listByPhotoIds(photoIds: number[]): TagImageSlotRow[] {
      if (!photoIds.length) return []
      return db.select().from(tagImageSlots).where(inArray(tagImageSlots.photoId, photoIds)).all()
    },
  }
}
