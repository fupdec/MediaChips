import {chunkIds} from '@/utils/trashBatches'

export interface TrashChunkResult<K extends string> {
  /** Items of the chunks that were not confirmed by the server. */
  failed: Array<{kind: K; id: number}>
  /** First server error, for the message. */
  error: unknown
  stopped: boolean
}

/**
 * Restores or purges ids chunk by chunk (thousands of ids in one body are too much).
 * A failed chunk does not hold back the others; stopping takes effect before the next chunk.
 */
export async function runTrashChunks<K extends string>(
  groups: Record<K, number[]>,
  actions: Record<K, (body: {ids: number[]}) => Promise<unknown>>,
  options: {onProgress?: (done: number) => void; shouldStop?: () => boolean; size?: number} = {},
): Promise<TrashChunkResult<K>> {
  const result: TrashChunkResult<K> = {failed: [], error: null, stopped: false}
  let done = 0
  for (const kind of Object.keys(groups) as K[]) {
    for (const ids of chunkIds(groups[kind], options.size)) {
      if (options.shouldStop?.()) return {...result, stopped: true}
      try {
        await actions[kind]({ids})
      } catch (error) {
        result.error ??= error
        result.failed.push(...ids.map(id => ({kind, id})))
      }
      done += ids.length
      options.onProgress?.(done)
    }
  }
  return result
}
