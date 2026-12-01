import {and, eq, inArray, notExists, sql} from 'drizzle-orm'
import {
  SCENE_CONFIDENCE_BUCKET_EDGES,
  type SceneIdentificationStats,
} from '../../../shared/sceneIdentification'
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

    /** Aggregates for the settings page: coverage, how matches were found, confidence spread. */
    getStats({provider, mediaTypeId}: {provider: string; mediaTypeId?: number | null}): SceneIdentificationStats {
      const scoped = mediaTypeId != null && Number.isFinite(mediaTypeId) && mediaTypeId > 0
      const typeClause = scoped ? sql`AND media.mediaTypeId = ${mediaTypeId}` : sql``

      const totalMedia = Number(db.get<{n: number}>(
        sql`SELECT COUNT(*) AS n FROM media WHERE 1 = 1 ${scoped ? sql`AND media.mediaTypeId = ${mediaTypeId}` : sql``}`,
      )?.n ?? 0)

      const rows = db.all<{status: string; method: string | null; confidence: number | null; checkedAt: string}>(sql`
        SELECT si.status AS status, si.method AS method, si.confidence AS confidence, si.checkedAt AS checkedAt
        FROM sceneIdentifications si
        JOIN media ON media.id = si.mediaId
        WHERE si.provider = ${provider} ${typeClause}
      `)

      const stats: SceneIdentificationStats = {
        totalMedia,
        matched: 0,
        notFound: 0,
        byMethod: {oshash: 0, search: 0, review: 0, manual: 0},
        confidence: {
          search: new Array(SCENE_CONFIDENCE_BUCKET_EDGES.length + 1).fill(0),
          review: new Array(SCENE_CONFIDENCE_BUCKET_EDGES.length + 1).fill(0),
        },
        lastCheckedAt: null,
      }

      for (const row of rows) {
        if (!stats.lastCheckedAt || row.checkedAt > stats.lastCheckedAt) stats.lastCheckedAt = row.checkedAt
        if (row.status !== 'matched') {
          stats.notFound += 1
          continue
        }
        stats.matched += 1
        const method = row.method as keyof SceneIdentificationStats['byMethod'] | null
        if (method && method in stats.byMethod) stats.byMethod[method] += 1
        if ((method === 'search' || method === 'review') && row.confidence != null) {
          const edge = SCENE_CONFIDENCE_BUCKET_EDGES.findIndex((limit) => row.confidence! < limit)
          stats.confidence[method][edge === -1 ? SCENE_CONFIDENCE_BUCKET_EDGES.length : edge] += 1
        }
      }

      return stats
    },

    /** Forget "not found" outcomes so those files are looked up again. */
    clearNotFound(provider: string): number {
      return db.delete(sceneIdentifications)
        .where(and(eq(sceneIdentifications.provider, provider), eq(sceneIdentifications.status, 'not_found')))
        .run().changes
    },
  }
}
