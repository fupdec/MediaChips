import {useNotificationsStore} from '@/stores/notifications'
import {useSettingsStore} from '@/stores/settings'
import {typedApi} from '@/services/typedApi'
import type {BulkJobSnapshot} from '@/services/typedApi/media'
import {translate, type Locale} from '@/utils/translate'

export interface BulkDeleteOutcome {
  doneIds: number[]
  /** Not deleted because of an error, or because contact with the server was lost. */
  failedIds: number[]
  /** Not reached: the user stopped the job. */
  remainingIds: number[]
}

export interface BulkDeleteOptions {
  ids: number[]
  permanent: boolean
  start: () => Promise<{data: BulkJobSnapshot}>
  /** Short names for the notification. */
  describe?: (ids: number[]) => string[]
  /** Called after every run, including the ones the user continues from the notification. */
  onSettled: (outcome: BulkDeleteOutcome) => void | Promise<void>
}

const POLL_MS = 400
/** Small jobs finish before anyone could read a progress bar. */
const PROGRESS_FROM_IDS = 500
const PROGRESS_AFTER_POLLS = 3
/** A job lives on the server, so a dropped poll says nothing about it: ask again before giving up. */
const MAX_LOST_POLLS = 5

const pause = () => new Promise(resolve => setTimeout(resolve, POLL_MS))

/**
 * Runs a server delete job: progress with a stop button, an honest summary,
 * and continue/retry for whatever was not deleted.
 */
export async function runBulkDeleteJob(options: BulkDeleteOptions): Promise<void> {
  const {ids, permanent, onSettled} = options
  const notifications = useNotificationsStore()
  const locale = useSettingsStore().locale as Locale
  const t = (key: string, params: Record<string, string | number> = {}) => translate(`notifications_text.${key}`, params, locale)
  const describe = options.describe ?? (() => [])
  const total = ids.length
  /** Survives a continued run that loses the server: these ids are gone whatever happens next. */
  const confirmed = new Set<number>()

  const follow = async (begin: () => Promise<{data: BulkJobSnapshot}>): Promise<void> => {
    let job: BulkJobSnapshot | null = null
    let cancelled = false
    let progressId: number | null = null

    const requestStop = (id: string) => {
      void typedApi.stopMediaDeleteJob(id).catch(error => console.error(error))
    }
    const showProgress = () => {
      progressId = notifications.setNotification({
        type: 'info',
        icon: 'delete-outline',
        title: t(permanent ? 'items_delete_progress' : 'items_trash_progress'),
        text: `${job?.processed ?? 0} / ${job?.total ?? total}`,
        timeout: 0,
        progressPercent: 0,
        actions: [{
          id: 'delete-stop',
          text: t('items_delete_stop'),
          close: true,
          action: () => {
            cancelled = true
            if (job) requestStop(job.id)
          },
        }],
      })
    }

    if (total > PROGRESS_FROM_IDS) showProgress()
    try {
      job = (await begin()).data
      if (cancelled) requestStop(job.id)
      let polls = 0
      let lost = 0
      while (job.status === 'running' || job.status === 'stopping') {
        await pause()
        try {
          job = (await typedApi.getMediaDeleteJob(job.id)).data
          lost = 0
        } catch (error) {
          if (++lost >= MAX_LOST_POLLS) throw error
          continue
        }
        polls += 1
        if (progressId == null && !cancelled && polls >= PROGRESS_AFTER_POLLS) showProgress()
        if (progressId != null) {
          notifications.updateNotification(progressId, {
            text: `${job.processed} / ${job.total}`,
            progressPercent: Math.round((job.processed / Math.max(1, job.total)) * 100),
          })
        }
      }
    } catch (error) {
      // Lost contact with the server: keep everything that was not confirmed deleted.
      console.error(error)
      job = null
    }
    if (progressId != null) notifications.closeNotification(progressId)

    for (const id of job?.doneIds ?? []) confirmed.add(id)
    const doneIds = [...confirmed]
    const done = confirmed
    const failedIds = (job?.failedIds ?? ids).filter(id => !done.has(id))
    const failed = new Set(failedIds)
    const remainingIds = ids.filter(id => !done.has(id) && !failed.has(id))
    await onSettled({doneIds, failedIds, remainingIds})

    // Continue what was not reached and retry only what failed, on the same server job.
    const stopped = job?.status === 'stopped'
    const jobId = job?.id
    const actions = jobId && (stopped || failedIds.length)
      ? [{
        id: 'delete-resume',
        text: t(stopped ? 'items_delete_continue' : 'items_delete_retry'),
        close: true,
        action: () => { void follow(() => typedApi.resumeMediaDeleteJob(jobId)) },
      }]
      : undefined

    if (stopped) {
      notifications.setNotification({
        type: 'warning',
        title: t('items_delete_stopped'),
        text: t('items_delete_stopped_count', {done: doneIds.length, total}),
        context: describe(doneIds),
        timeout: 0,
        actions,
      })
    } else if (failedIds.length) {
      notifications.setNotification({
        type: 'warning',
        title: t('items_delete_failed'),
        text: t('items_delete_failed_count', {count: failedIds.length}),
        context: describe(failedIds),
        timeout: 0,
        actions,
      })
    } else {
      notifications.setNotification({
        type: 'info',
        title: t(permanent ? 'items_deleted' : 'items_moved_to_trash'),
        text: t('items_delete_summary', {count: doneIds.length}),
        context: describe(doneIds),
      })
    }
  }

  await follow(options.start)
}
