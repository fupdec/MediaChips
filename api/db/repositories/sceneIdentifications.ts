import {and, eq, inArray, notExists, sql} from 'drizzle-orm'
import type {DrizzleClient} from '../client'
import {media} from '../schema/media'
import {
  sceneIdentifications,
  type SceneIdentificationStatus,
} from '../schema/sceneIdentifications'
import {forEachChunk} from '../utils/chunk'

export type SceneIdentificationRow = typeof sceneIdentifications.$inferSelect

export interface SceneIdentificationInput {
  mediaId: number
  provider: string
  status: SceneIdentificationStatus
  sceneId?: string | null
  method?: string | null
  confidence?: number | null
}

export function createSceneIdentificationsRepository(db: DrizzleClient) {
  return {
    findByMediaId(mediaId: number, provider: string): SceneIdentificationRow | undefined {
      return db.select().from(sceneIdentifications)
        .where(and(eq(sceneIdentifications.mediaId, mediaId), eq(sceneIdentifications.provider, provider)))
        .get()
    },

    /** Insert or replace the latest outcome per file and provider. */
    upsertMany(items: SceneIdentificationInput[], checkedAt: string = new Date().toISOString()): void {
      if (!items.length) return
      // Last write wins when the same file appears twice in one call.
      const byKey = new Map(items.map((item) => [`${item.mediaId}:${item.provider}`, item]))
      const rows = [...byKey.values()].map((item) => ({
        mediaId: item.mediaId,
        provider: item.provider,
        status: item.status,
        sceneId: item.sceneId ?? null,
        method: item.method ?? null,
        confidence: item.confidence ?? null,
        checkedAt,
      }))
      forEachChunk(rows, (chunk) => {
        db.insert(sceneIdentifications)
          .values(chunk)
          .onConflictDoUpdate({
            target: [sceneIdentifications.mediaId, sceneIdentifications.provider],
            set: {
              status: sql`excluded.status`,
              sceneId: sql`excluded.sceneId`,
              method: sql`excluded.method`,
              confidence: sql`excluded.confidence`,
              checkedAt: sql`excluded.checkedAt`,
            },
          })
          .run()
      }, 100)
    },

    /**
     * Files of one media type with no recorded outcome. Files that were looked up and not
     * found are skipped unless `includeNotFound` (an explicit "try again").
     */
    findUnidentifiedMediaIds({
      provider,
      mediaTypeId,
      includeNotFound = false,
    }: {
      provider: string
      mediaTypeId: number
      includeNotFound?: boolean
    }): number[] {
      const skipped: SceneIdentificationStatus[] = includeNotFound ? ['matched'] : ['matched', 'not_found']
      const known = db.select({one: sql`1`}).from(sceneIdentifications).where(and(
        eq(sceneIdentifications.mediaId, media.id),
        eq(sceneIdentifications.provider, provider),
        inArray(sceneIdentifications.status, skipped),
      ))

      return db.select({id: media.id}).from(media)
        .where(and(eq(media.mediaTypeId, mediaTypeId), notExists(known)))
        .orderBy(media.id)
        .all()
        .map((row) => row.id)
    },

    /** Forget "not found" outcomes so those files are looked up again. */
    clearNotFound(provider: string): number {
      return db.delete(sceneIdentifications)
        .where(and(eq(sceneIdentifications.provider, provider), eq(sceneIdentifications.status, 'not_found')))
        .run().changes
    },
  }
}
