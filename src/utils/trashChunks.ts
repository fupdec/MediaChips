import {chunkIds} from '@/utils/trashBatches'

export interface TrashChunkResult<K extends string> {
  /** Items of the chunks that were not confirmed by the server. */
  failed: Array<{kind: K; id: number}>
  /** Accepted by the server but not restored: the name or the file is taken by another item. */
  blocked: Array<{kind: K; id: number}>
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
  const result: TrashChunkResult<K> = {failed: [], blocked: [], error: null, stopped: false}
  let done = 0
  for (const kind of Object.keys(groups) as K[]) {
    for (const ids of chunkIds(groups[kind], options.size)) {
      if (options.shouldStop?.()) return {...result, stopped: true}
      try {
        const restoredIds = (await actions[kind]({ids}) as {data?: {restoredIds?: unknown}} | undefined)?.data?.restoredIds
        if (Array.isArray(restoredIds)) {
          const restored = new Set(restoredIds.map(Number))
          result.blocked.push(...ids.filter(id => !restored.has(id)).map(id => ({kind, id})))
        }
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
