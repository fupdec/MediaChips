import type {ApiDb} from '../types/db'
import {apiErrorMessage} from '../types/errors'
import {startBulkJob, type BulkJobSnapshot} from './bulkJobs'
import {softDeleteBatch} from './entityTrash'

/**
 * Bulk delete of tags, markers, playlists and saved filters as a server job.
 * Progress, stop and resume go through the shared job endpoints (`/api/Media/deleteJob/*`).
 */
export function startEntityDeleteJob(db: ApiDb, input: {
  kind: 'tag' | 'mark' | 'playlist' | 'savedFilter'
  ids: unknown[]
  permanent: boolean
  softDelete: (db: ApiDb, id: number) => boolean
  hardDelete: (id: number) => void | Promise<void>
  /** Runs after every batch, e.g. to drop derived caches. */
  afterBatch?: () => void
}): BulkJobSnapshot {
  return startBulkJob({
    kind: `${input.kind}-delete`,
    ids: input.ids as number[],
    // Two libraries can be open one after another with the same ids.
    options: {permanent: input.permanent, library: db.sqlite.name},
    // Permanent deletion touches files one by one: smaller batches keep the stop button responsive.
    batchSize: input.permanent ? 25 : 500,
    runChunk: async (chunk) => {
      if (!input.permanent) {
        softDeleteBatch(db, chunk, input.softDelete)
        input.afterBatch?.()
        return {done: chunk}
      }
      const done: number[] = []
      const failed: number[] = []
      for (const id of chunk) {
        try {
          await input.hardDelete(id)
          done.push(id)
        } catch (error) {
          console.error(`Failed to delete ${input.kind} ${id}:`, apiErrorMessage(error))
          failed.push(id)
        }
      }
      input.afterBatch?.()
      return {done, failed}
    },
  })
}
