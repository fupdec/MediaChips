import type {ApiDb} from '../types/db'
import {chunkArray} from '../db/utils/chunk'
import {remoteCopySourcePrefix} from '../../shared/mediaCopiesBulk'

/** Aggregate the explicit selection, independent of the current page or filters. */
export function getMediaSelectionStats(db: Pick<ApiDb, 'sqlite'>, ids: number[]) {
  const uniqueIds = [...new Set(ids)]
  let count = 0
  let filesize = 0
  let unknownSize = 0
  let multiCopyCards = 0
  const prefixes = new Set<string>()
  for (const batch of chunkArray(uniqueIds, 500)) {
    const placeholders = batch.map(() => '?').join(',')
    const row = db.sqlite.prepare(`
      SELECT COUNT(*) AS count, COALESCE(SUM(filesize), 0) AS filesize,
             COALESCE(SUM(CASE WHEN filesize IS NULL THEN 1 ELSE 0 END), 0) AS unknownSize
      FROM media WHERE id IN (${placeholders})
    `).get(...batch) as {count: number; filesize: number; unknownSize: number}
    count += row.count
    filesize += row.filesize
    unknownSize += row.unknownSize
    // Trashing a card takes every linked copy with it, so the confirmation must say when there is more than one.
    const copies = db.sqlite.prepare(`
      SELECT mediaId, path FROM verifiedMediaCopies
      WHERE mediaId IN (${placeholders})
        AND mediaId IN (SELECT mediaId FROM verifiedMediaCopies GROUP BY mediaId HAVING COUNT(*) > 1)
    `).all(...batch) as Array<{mediaId: number; path: string}>
    multiCopyCards += new Set(copies.map(copy => copy.mediaId)).size
    for (const copy of copies) {
      const prefix = remoteCopySourcePrefix(String(copy.path))
      if (prefix) prefixes.add(prefix)
    }
  }
  /**
   * `missing` = requested IDs no longer in the library; `unknownSize` = files without a recorded size.
   * `multiCopyCards` = selected cards with several file copies; `multiCopyRemotePrefixes` = remote sources among them.
   */
  return {count, filesize, missing: uniqueIds.length - count, unknownSize, multiCopyCards, multiCopyRemotePrefixes: [...prefixes].sort()}
}
