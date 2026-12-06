import type {ApiDb} from '../types/db'
import {getAutomaticImageTagsConfig, automaticImageTagsSignature, applyAutomaticImageTags} from './automaticImageTags'
import {CLIP_EMBEDDING_INDEX_KEY, getClipEmbeddingStatus} from './clipEmbeddingModel'
import {upsertClipEmbeddingForMedia} from './mediaClipEmbeddings'
import {pinSourceDb} from './mediaSources/context'
import {onLibraryRestoreStart, runLibraryBackgroundTask} from './libraryMaintenance'
import {trackBackgroundWork} from './backgroundTasks'
import {listOtherClientsHeavyKinds} from './heavyTaskLeases'
import {canUseProFeature} from './proAccess'

/** Small resumable batches; both the model and scanned results remain library-local. */
export function createAutomaticImageTagsBackground(db: ApiDb) {
  let running = false, disposed = false, aborted = false
  let indexCursor = 0, indexRetryAt = 0, connection: unknown
  const unsubscribe = onLibraryRestoreStart(() => { aborted = true; connection = undefined })
  return {
    async tick() {
      return runLibraryBackgroundTask(async () => {
        if (running || disposed || listOtherClientsHeavyKinds(null).length || !canUseProFeature('ai_search')) return
        running = true
        aborted = false
        try {
          const pinned = pinSourceDb(db), current = pinned.db
          const config = getAutomaticImageTagsConfig(current)
          if (!config.enabled || !config.metaIds.length) return
          if (connection !== current.sqlite) {
            connection = current.sqlite
            indexCursor = 0
            indexRetryAt = 0
          }
          const assertCurrent = () => {
            pinned.assertCurrent()
            if (disposed || aborted) throw new Error('Automatic tagging stopped')
          }
          // Reuse previews; never fetch originals, create thumbnails or download a model here.
          if (Date.now() >= indexRetryAt && ['loaded', 'downloaded'].includes(getClipEmbeddingStatus(current).status)) {
            const missing = current.sqlite.prepare(`SELECT m.id FROM media m JOIN mediaTypes mt ON mt.id = m.mediaTypeId
              LEFT JOIN mediaClipEmbeddings e ON e.mediaId = m.id AND e.model = ?
              WHERE mt.type = 'image' AND COALESCE(m.deletedAt, '') = '' AND e.mediaId IS NULL AND m.id > ?
              ORDER BY m.id LIMIT 4`).all(CLIP_EMBEDDING_INDEX_KEY, indexCursor) as Array<{id: number}>
            if (!missing.length) { indexCursor = 0; indexRetryAt = Date.now() + 60_000 }
            for (const row of missing) {
              assertCurrent()
              if (!getAutomaticImageTagsConfig(current).enabled || !canUseProFeature('ai_search')) return
              try {
                await trackBackgroundWork('automaticImageTags', () => upsertClipEmbeddingForMedia(current, row.id), result => Boolean(result))
              } catch {
                // One missing/broken preview must not block the rest. Retry on the next indexing pass.
              }
              assertCurrent()
              indexCursor = row.id
            }
          }
          const signature = automaticImageTagsSignature(current, config.metaIds)
          const rows = current.sqlite.prepare(`SELECT m.id, e.updatedAt FROM media m
            JOIN mediaTypes mt ON mt.id = m.mediaTypeId
            JOIN mediaClipEmbeddings e ON e.mediaId = m.id AND e.model = ?
            LEFT JOIN automaticTagScans s ON s.mediaId = m.id
            WHERE mt.type = 'image' AND COALESCE(m.deletedAt, '') = ''
              AND (s.mediaId IS NULL OR s.retryAfter <= ?)
              AND (s.mediaId IS NULL OR s.signature <> ? OR s.embeddingUpdatedAt <> e.updatedAt)
            ORDER BY m.id LIMIT 4`).all(CLIP_EMBEDDING_INDEX_KEY, Date.now(), signature) as Array<{id: number; updatedAt: string}>
          const scanned = current.sqlite.prepare(`INSERT INTO automaticTagScans(mediaId, signature, embeddingUpdatedAt, retryAfter)
            VALUES (?, ?, ?, ?) ON CONFLICT(mediaId) DO UPDATE SET signature = excluded.signature, embeddingUpdatedAt = excluded.embeddingUpdatedAt, retryAfter = excluded.retryAfter`)
          for (const row of rows) {
            assertCurrent()
            if (JSON.stringify(getAutomaticImageTagsConfig(current)) !== JSON.stringify(config) || !canUseProFeature('ai_search')) return
            try {
              await trackBackgroundWork('automaticImageTags', () => applyAutomaticImageTags(current, row.id, assertCurrent))
            } catch {
              assertCurrent()
              scanned.run(row.id, '', row.updatedAt, Date.now() + 60_000)
              continue
            }
            assertCurrent()
            // A changed revision will naturally retry this file, including changes made during search.
            scanned.run(row.id, signature, row.updatedAt, 0)
          }
        } finally { running = false }
      })
    },
    dispose() { disposed = true; unsubscribe() },
  }
}
