import { useItemsStore } from '@/stores/items'
import { useScraperStore } from '../stores/scraper'
import { useNotificationsStore } from '@/stores/notifications'
import { useSettingsStore } from '@/stores/settings'
import {useItemsListSync} from '@/composable/itemsListSync'
import {reloadTagsCatalog} from '@/composable/appCatalogs'
import translate, { type Locale } from '@/utils/translate'
import { getAllTagsForMeta, resolveSelectedTags } from '@/utils/resolveSelectedTags'
import {
  buildPerformerScrapeFailureText,
  notifyPerformerAutoScrapeFailure,
} from '../services/performerScraperNotify'
import { performerBulkScrapeToastType } from '../utils/bulkScrapeToastType'
import type { Meta, Tag } from '@/types/stores'

export function useAutoScrapeBatch() {
  const itemsStore = useItemsStore()
  const scraperStore = useScraperStore()
  const notificationsStore = useNotificationsStore()
  const settingsStore = useSettingsStore()
  const listSync = useItemsListSync()

  async function runBatch(tags: Tag[], meta: Meta, {
    clearSelection = true,
  }: {
    clearSelection?: boolean
  } = {}) {
    if (!tags.length || !meta) return []

    const locale = settingsStore.locale as Locale
    const t = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    const { results, cancelled, total, blocked } = await scraperStore.autoScrapeTags({ tags, meta })
    if (blocked) return []

    const successCount = results.filter((item) => item.success).length
    const successfulIds = results.filter((item) => item.success).map((item) => item.tagId)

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
      const failedCount = results.length - successCount
      const summary = t('scraper.auto_scrape_batch_summary', {
        success: successCount,
        failed: failedCount,
      })
      const allConfigErrors = results.length > 0
        && results.every((item) => (
          !item.success
          && (item.error === 'no_scraper_fields' || item.error === 'no_api_key')
        ))

      if (allConfigErrors) {
        const first = results[0]
        notifyPerformerAutoScrapeFailure({
          result: {
            tagName: '',
            error: first?.error || 'no_scraper_fields',
            errorDetail: first?.errorDetail,
          },
          meta,
          t,
          type: 'error',
          title: t('scraper.auto_scrape_batch_done'),
          text: `${summary}\n${buildPerformerScrapeFailureText({
            error: first?.error || 'no_scraper_fields',
            errorDetail: first?.errorDetail,
            t,
          })}`,
        })
      } else {
        const firstHard = results.find((item) => (
          !item.success && item.error && item.error !== 'not_found'
        ))
        const detail = firstHard
          ? buildPerformerScrapeFailureText({
            tagName: firstHard.tagName,
            error: firstHard.error,
            errorDetail: firstHard.errorDetail,
            t,
          })
          : ''
        notificationsStore.setNotification({
          type: performerBulkScrapeToastType(results),
          title: t('scraper.auto_scrape_batch_done'),
          text: detail ? `${summary}\n${detail}` : summary,
        })
      }
    }

    if (successfulIds.length) {
      listSync.getItemsFromDb({
        ids: successfulIds,
        type: 'tag',
      })
      void reloadTagsCatalog()
    }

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
    return runBatch(tags, meta, { clearSelection: false })
  }

  return {
    runBatch,
    runForSelection,
    runForAll,
  }
}
