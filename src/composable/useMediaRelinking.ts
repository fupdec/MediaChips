import {ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useTasksStore} from '@/stores/tasks'
import {postApiNdjsonStream} from '@/services/ndjsonStream'
import type {MediaRelinkEvent, MediaRelinkInput} from '@shared/mediaRelink'

/** Both repair screens use the same cancellable task and require a committed result. */
export function useMediaRelinking() {
  const {t} = useI18n()
  const tasks = useTasksStore()
  const processed = ref(0)
  const total = ref(0)
  const currentPath = ref('')
  let controller: AbortController | null = null
  const stop = () => controller?.abort()

  async function relink(matches: MediaRelinkInput[]) {
    if (controller) throw new Error(t('media.relink.failed'))
    controller = new AbortController()
    const lease = await tasks.acquireHeavyTask('findMissing')
    if (!lease) {
      controller = null
      throw new Error(t('media.relink.failed'))
    }
    processed.value = 0
    total.value = matches.length
    currentPath.value = ''
    const taskId = tasks.setTask({
      title: t('media.relink.change_root'), icon: 'file-link-outline', progress: 0, action: stop,
    })
    let result: {updated: number} | undefined
    let failed = false
    try {
      await postApiNdjsonStream<MediaRelinkEvent>('/api/Media/relink/apply-stream', {
        body: {matches}, signal: controller.signal,
      }, (event) => {
        if (event.type === 'error') throw new Error(event.message)
        if (event.type === 'done') result = {updated: event.updated}
        if (event.type === 'progress') {
          processed.value = event.processed
          total.value = event.total
          currentPath.value = event.path
          tasks.updateTask(taskId, {
            progress: event.total ? event.processed / event.total * 100 : 0,
            subtitle: `${event.processed} / ${event.total}`, description: event.path,
          })
        }
      })
      if (!result) throw new Error(t('media.relink.failed'))
      return result
    } catch (error) {
      failed = true
      throw error
    } finally {
      controller = null
      tasks.releaseHeavyTask(lease)
      tasks.updateTask(taskId, {done: true, action: undefined, color: failed ? 'warning' : 'success'})
    }
  }
  return {relink, stop, processed, total, currentPath}
}
