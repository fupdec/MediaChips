import {typedApi} from '@/services/typedApi'
import {useTasksStore} from '@/stores/tasks'
import {chunkIds} from '@/utils/trashBatches'

type SuggestBody = Omit<Parameters<typeof typedApi.suggestTagsFromSimilar>[0], 'mediaIds' | 'seedId' | 'method'>
type SuggestItem = NonNullable<Awaited<ReturnType<typeof typedApi.suggestTagsFromSimilar>>['data']['items']>[number]

/** The server compares every file with its neighbours synchronously: small parts keep it responsive. */
const CHUNK_SIZE = 100

/**
 * "Tags from similar" for any number of files (one request takes at most 200).
 * With `task`, larger selections get progress and a stop button. A failed part does not undo
 * the others; the error is thrown only when nothing went through.
 */
export async function suggestTagsForMany(
  mediaIds: number[],
  body: SuggestBody,
  task?: {title: string; icon: string},
): Promise<{items: SuggestItem[]; applied: number; suggested: number}> {
  const chunks = chunkIds(mediaIds, CHUNK_SIZE)
  const result = {items: [] as SuggestItem[], applied: 0, suggested: 0}
  const tasksStore = useTasksStore()
  let stopped = false
  const taskId = task && chunks.length > 1
    ? tasksStore.setTask({...task, progress: 0, action: () => { stopped = true }})
    : null
  let succeeded = 0
  let firstError: unknown = null
  try {
    for (const [index, ids] of chunks.entries()) {
      if (stopped) break
      try {
        const {data} = await typedApi.suggestTagsFromSimilar({...body, mediaIds: ids})
        for (const item of data?.items ?? []) result.items.push(item)
        result.applied += Number(data?.applied || 0)
        result.suggested += Number(data?.suggested || 0)
        succeeded += 1
      } catch (error) {
        console.error('Failed to read tags of similar media:', error)
        firstError ??= error
      }
      if (taskId !== null) tasksStore.updateTask(taskId, {progress: (index + 1) / chunks.length * 100})
    }
  } finally {
    if (taskId !== null) tasksStore.removeTask(taskId)
  }
  if (!succeeded && firstError) throw firstError
  return result
}
