import type { ApiDb } from '../types/db'
import { queryAll } from '../db/utils/rawQuery'
import { MEDIA_NOT_IN_TRASH_SQL } from '../../shared/mediaTrash'
import { getHomeMediaByIds } from './homeMedia'

/** A media item must be this old (days since it was added) to count as "forgotten" rather than "new". */
export const REDISCOVER_MIN_AGE_DAYS = 30
/** Not opened for this many days (or never opened) → forgotten. */
export const REDISCOVER_IDLE_DAYS = 90
/** Rating from which an item is considered a "treasure" (favorites always qualify). */
export const REDISCOVER_MIN_RATING = 4

/**
 * Well-rated or favorite media that has not been opened for a long time (or never) and is not new:
 * the "forgotten treasures" of the library, sampled randomly.
 */
export async function getRediscoverMedia(db: ApiDb, limit = 12) {
  const safeLimit = Math.min(Math.max(Math.floor(Number(limit) || 12), 1), 24)
  const rows = queryAll<{id: number}>(db, `SELECT media.id AS id
    FROM media
    WHERE ${MEDIA_NOT_IN_TRASH_SQL}
      AND (media.favorite = 1 OR COALESCE(media.rating, 0) >= :minRating)
      AND datetime(media.createdAt) < datetime('now', :minAge)
      AND (
        media.viewedAt IS NULL
        OR datetime(media.viewedAt) < datetime('now', :idle)
      )
    ORDER BY RANDOM()
    LIMIT :limit`, {
    minRating: REDISCOVER_MIN_RATING,
    minAge: `-${REDISCOVER_MIN_AGE_DAYS} days`,
    idle: `-${REDISCOVER_IDLE_DAYS} days`,
    limit: safeLimit,
  })
  return await getHomeMediaByIds(db, rows.map((row) => row.id))
}
