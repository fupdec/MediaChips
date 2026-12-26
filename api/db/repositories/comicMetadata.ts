import { eq } from 'drizzle-orm'
import type { DrizzleClient } from '../client'
import { comicMetadata } from '../schema/comicMetadata'

export type ComicMetadataRow = typeof comicMetadata.$inferSelect
export type ComicMetadataInsert = typeof comicMetadata.$inferInsert

export function createComicMetadataRepository(db: DrizzleClient) {
  return {
    /** Callers pass only the columns they own, so re-reading a file never resets the reading progress. */
    upsert(data: ComicMetadataInsert): void {
      db.insert(comicMetadata)
        .values(data)
        .onConflictDoUpdate({target: comicMetadata.mediaId, set: data})
        .run()
    },

    findByMediaId(mediaId: number): ComicMetadataRow | undefined {
      return db.select().from(comicMetadata).where(eq(comicMetadata.mediaId, mediaId)).get()
    },

    deleteByMediaId(mediaId: number): void {
      db.delete(comicMetadata).where(eq(comicMetadata.mediaId, mediaId)).run()
    },
  }
}
