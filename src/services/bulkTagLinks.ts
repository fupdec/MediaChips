import {chunkIds} from '@/utils/trashBatches'

export interface BulkTagLinksResult<L> {
  /** Links that did not exist before. */
  added: L[]
  failed: L[]
  /** First server error, for the message. */
  error: unknown
  stopped: boolean
}

const BATCH_SIZE = 500
/** Enough to single out several bad links per batch without flooding a server that rejects everything. */
const MAX_REJECTED_REQUESTS = 40

const wasRejected = (error: unknown) => Boolean((error as {response?: unknown} | null)?.response)

/**
 * Sends tag links in batches instead of one request per link. A batch is all or nothing on the
 * server, so a rejected one is halved until the bad link is singled out and the others are saved.
 */
export async function linkTagsInBatches<L>(
  links: L[],
  post: (links: L[]) => Promise<{data: unknown}>,
  options: {onProgress?: (done: number) => void; shouldStop?: () => boolean; size?: number} = {},
): Promise<BulkTagLinksResult<L>> {
  const result: BulkTagLinksResult<L> = {added: [], failed: [], error: null, stopped: false}

  const send = async (batch: L[], budget: {left: number}): Promise<void> => {
    try {
      const {data} = await post(batch)
      if (Array.isArray(data)) result.added.push(...data as L[])
    } catch (error) {
      result.error ??= error
      budget.left -= 1
      // No answer at all: splitting would only repeat the same dead request.
      if (batch.length === 1 || budget.left <= 0 || !wasRejected(error)) {
        result.failed.push(...batch)
        return
      }
      const middle = Math.ceil(batch.length / 2)
      await send(batch.slice(0, middle), budget)
      await send(batch.slice(middle), budget)
    }
  }

  let done = 0
  for (const batch of chunkIds(links, options.size ?? BATCH_SIZE)) {
    if (options.shouldStop?.()) return {...result, stopped: true}
    await send(batch, {left: MAX_REJECTED_REQUESTS})
    done += batch.length
    options.onProgress?.(done)
  }
  return result
}
