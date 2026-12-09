import {useItemsStore} from '@/stores/items'
import {useDialogsStore} from '@/stores/dialogs'
import {useNotificationsStore} from '@/stores/notifications'
import {useSettingsStore} from '@/stores/settings'
import {useTasksStore} from '@/stores/tasks'
import {useItemsListSync} from '@/composable/itemsListSync'
import {reloadTagsCatalog} from '@/composable/appCatalogs'
import translate, {type Locale} from '@/utils/translate'
import {resolveSelectedTags, getAllTagsForMeta} from '@/utils/resolveSelectedTags'
import {autoScrapeStudioTag, type StudioAutoScrapeResult} from '../services/studioAutoScrape'
import {buildStudioScrapeFailureText} from '../services/studioScraperNotify'
import {sleepMs, tpdbBulkItemGapMs} from '../utils/tpdbRateLimit'
import {studioBulkScrapeToastType} from '../utils/bulkScrapeToastType'
import type {Meta, Tag} from '@/types/stores'

let autoScrapeInProgress = false
let autoScrapeCancelled = false

export function useAutoStudioScrapeBatch() {
  const itemsStore = useItemsStore()
  const dialogsStore = useDialogsStore()
  const notificationsStore = useNotificationsStore()
  const settingsStore = useSettingsStore()
  const tasksStore = useTasksStore()
  const listSync = useItemsListSync()

  async function runBatch(tags: Tag[], meta: Meta, {
    clearSelection = true,
  }: {
    clearSelection?: boolean
  } = {}) {
    if (!tags.length || !meta || autoScrapeInProgress) return []
    const heavyToken = await tasksStore.acquireHeavyTask('studioScraperBatch')
    if (!heavyToken) return []

    const locale = settingsStore.locale as Locale
    const t = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    autoScrapeInProgress = true
    autoScrapeCancelled = false
    const results: StudioAutoScrapeResult[] = []
    const total = tags.length

    dialogsStore.process.show = true
    dialogsStore.process.text = t('scraper.auto_scrape_progress', {processed: 0, total})

    try {
      for (let index = 0; index < tags.length; index += 1) {
        if (autoScrapeCancelled) break
        const tag = tags[index]
        dialogsStore.process.text = t('scraper.auto_scrape_progress', {
          processed: index + 1,
          total,
        })

        const result = await autoScrapeStudioTag({tag, meta})
        results.push(result)
        if (result.success) {
          listSync.getItemsFromDb({ids: [result.tagId], type: 'tag'})
        }
        if (index + 1 < tags.length) {
          await sleepMs(tpdbBulkItemGapMs())
        }
      }
    } finally {
      tasksStore.releaseHeavyTask(heavyToken)
      dialogsStore.process.show = false
      dialogsStore.process.text = null
      autoScrapeInProgress = false
    }

    const successCount = results.filter((item) => item.success).length
    const failedCount = results.length - successCount
    const cancelled = autoScrapeCancelled
    autoScrapeCancelled = false

    if (cancelled) {
      notificationsStore.setNotification({
        type: 'info',
        title: t('scraper.auto_scrape_batch_stopped'),
        text: t('scraper.auto_scrape_batch_stopped_summary', {
          success: successCount,
          remaining: Math.max(total - results.length, 0),
          total,
        }),
      })
    } else {
      const summary = t('scraper.auto_scrape_batch_summary', {
        success: successCount,
        failed: failedCount,
      })
      const firstHard = results.find((item) => (
        !item.success && item.error && item.error !== 'not_found'
      ))
      const detail = firstHard
        ? buildStudioScrapeFailureText({
          tagName: firstHard.siteName || firstHard.tagName,
          error: firstHard.error,
          errorDetail: firstHard.errorDetail,
          t,
        })
        : ''
      notificationsStore.setNotification({
        type: studioBulkScrapeToastType(results),
        title: t('scraper.auto_scrape_batch_done'),
        text: detail ? `${summary}\n${detail}` : summary,
      })
    }

    if (successCount) void reloadTagsCatalog()
    if (clearSelection) {
      itemsStore.isSelect = false
      itemsStore.selection = []
    }

    return results
  }

  async function runForSelection(meta: Meta) {
    const tags = resolveSelectedTags(itemsStore.selection)
    return runBatch(tags, meta)
  }

  async function runForAll(meta: Meta) {
    const tags = getAllTagsForMeta(meta.id)
    return runBatch(tags, meta, {clearSelection: false})
  }

  function cancel() {
    autoScrapeCancelled = true
  }

  function isInProgress() {
    return autoScrapeInProgress
  }

  return {runBatch, runForSelection, runForAll, cancel, isInProgress}
}
