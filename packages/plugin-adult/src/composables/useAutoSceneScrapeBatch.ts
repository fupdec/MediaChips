import { typedApi } from '@/services/typedApi'
import { fetchUnidentifiedMediaIds } from '../services/sceneIdentifications'
import { useItemsStore } from '@/stores/items'
import { useNotificationsStore } from '@/stores/notifications'
import { useSettingsStore } from '@/stores/settings'
import { useSceneScraperStore } from '../stores/sceneScraper'
import {useItemsListSync} from '@/composable/itemsListSync'
import { resolveSelectedMediaItems } from '@/utils/resolveSelection'
import { getCurrentMediaType, isVideoMediaType } from '@/utils/mediaType'
import { useAppStore } from '@/stores/app'
import translate, { type Locale } from '@/utils/translate'
import { buildSceneScrapeSuccessNotificationText } from '../utils/sceneScraperMarkerSummary'
import { applySceneScrapeResultToCard } from '../services/sceneScraperCardRefresh'
import { notifySceneScraperNoConfig } from '../services/sceneScraperNoConfigNotify'
import { sceneBulkScrapeToastType } from '../utils/bulkScrapeToastType'
import type { MediaItem } from '@/types/stores'
import type { MediaType } from '@/types/media'

function isVideoMediaItem(media: MediaItem, mediaTypes: MediaType[]): boolean {
  const mediaType = getCurrentMediaType(mediaTypes, media.mediaTypeId)
  return isVideoMediaType(mediaType)
}

export function filterSceneScrapeMediaItems(
  mediaItems: MediaItem[],
  mediaTypes: MediaType[],
): MediaItem[] {
  return mediaItems.filter((media) => isVideoMediaItem(media, mediaTypes))
}

export async function getAllVideoMediaForType(mediaTypeId: number): Promise<MediaItem[]> {
  const response = await typedApi.getMediaIds({ mediaTypeId })
  const ids = response.data.ids || []
  if (!ids.length) return []

  const basics = await typedApi.getMediaBasics({ ids })
  return basics.data.items || []
}

/** Videos of a media type that were never looked up (or, on retry, not found last time). */
export async function getUnidentifiedVideoMediaForType(
  mediaTypeId: number,
  options: { includeNotFound?: boolean } = {},
): Promise<MediaItem[]> {
  const ids = await fetchUnidentifiedMediaIds(mediaTypeId, options)
  if (!ids.length) return []

  const basics = await typedApi.getMediaBasics({ ids })
  return basics.data.items || []
}

export function useAutoSceneScrapeBatch() {
  const itemsStore = useItemsStore()
  const sceneScraperStore = useSceneScraperStore()
  const notificationsStore = useNotificationsStore()
  const settingsStore = useSettingsStore()
  const appStore = useAppStore()
  const listSync = useItemsListSync()

  async function runBatch(mediaItems: MediaItem[], {
    clearSelection = true,
    silent = false,
  }: {
    clearSelection?: boolean
    silent?: boolean
  } = {}) {
    const videos = filterSceneScrapeMediaItems(mediaItems, appStore.mediaTypes || [])
    if (!videos.length) return []

    const locale = settingsStore.locale as Locale
    const t = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    const { results, cancelled, total, blocked } = await sceneScraperStore.autoScrapeMediaItems({
      mediaItems: videos,
      requireExactOshash: true,
      silent,
    })
    if (blocked) return []

    const successCount = results.filter((item) => item.success).length
    const successfulIds = results.filter((item) => item.success).map((item) => item.mediaId)

    if (cancelled) {
      notificationsStore.setNotification({
        type: 'info',
        title: t('scene_scraper.auto_scrape_batch_stopped'),
        text: t('scene_scraper.auto_scrape_batch_stopped_summary', {
          success: successCount,
          remaining: Math.max(total - results.length, 0),
          total,
        }),
      })
    } else {
      const failedCount = results.length - successCount
      const posterFailedCount = results.filter((item) => item.success && item.posterFailed).length
      const markersImported = results.reduce(
        (sum, item) => sum + (item.success ? (item.markersImported ?? 0) : 0),
        0,
      )
      const batchSummary = t('scene_scraper.auto_scrape_batch_summary', {
        success: successCount,
        failed: failedCount,
      })
      const markerSummary = settingsStore.sceneScraperImportMarkers === '1' && markersImported > 0
        ? t('scene_scraper.markers_imported_summary', { count: markersImported })
        : null
      const posterSummary = posterFailedCount > 0
        ? t('scene_scraper.poster_error')
        : null
      const text = [batchSummary, markerSummary, posterSummary].filter(Boolean).join(' · ')
      const allNoConfig = results.length > 0
        && results.every((item) => !item.success && item.error === 'no_config')

      if (allNoConfig) {
        notifySceneScraperNoConfig({
          mediaTypeId: videos[0]?.mediaTypeId,
          t,
          type: 'error',
          title: t('scene_scraper.auto_scrape_batch_done'),
          text,
        })
      } else {
        notificationsStore.setNotification({
          type: sceneBulkScrapeToastType(results),
          title: t('scene_scraper.auto_scrape_batch_done'),
          text,
        })
      }
    }

    if (successfulIds.length) {
      for (const result of results) {
        if (!result.success) continue
        await applySceneScrapeResultToCard(result.mediaId, result, {
          refreshThumb: true,
        })
      }
      listSync.getItemsFromDb({
        ids: successfulIds,
        type: 'media',
      })
    }

    if (clearSelection) {
      itemsStore.isSelect = false
      itemsStore.selection = []
    }

    return results
  }

  async function runForSelection() {
    const mediaItems = await resolveSelectedMediaItems(itemsStore.selection)
    return runBatch(mediaItems)
  }

  async function runForAll(mediaTypeId: number) {
    const mediaItems = await getAllVideoMediaForType(mediaTypeId)
    return runBatch(mediaItems, { clearSelection: false })
  }

  async function runForUnidentified(mediaTypeId: number, options: { includeNotFound?: boolean } = {}) {
    const mediaItems = await getUnidentifiedVideoMediaForType(mediaTypeId, options)
    return runBatch(mediaItems, { clearSelection: false })
  }

  /**
   * Background identification of freshly added files (opt-in setting). Quiet by design: it does
   * nothing when the setting is off, ThePornDB is not configured or another run is active, and
   * it never opens a dialog; files that need a decision wait in the review queue.
   */
  async function runForNewMedia(ids: number[]) {
    if (settingsStore.sceneAutoIdentifyNewMedia !== '1') return
    if (sceneScraperStore.autoScrapeInProgress || !ids.length) return

    try {
      const {data: status} = await typedApi.getSceneScraperStatus()
      if (!status?.configured) return

      const basics = await typedApi.getMediaBasics({ ids })
      const videos = filterSceneScrapeMediaItems(basics.data.items || [], appStore.mediaTypes || [])

      const typeIds = [...new Set(videos.map((media) => Number(media.mediaTypeId)).filter(Boolean))]
      const open = new Set<number>()
      for (const typeId of typeIds) {
        for (const id of await fetchUnidentifiedMediaIds(typeId)) open.add(id)
      }

      await runBatch(videos.filter((media) => open.has(Number(media.id))), {
        clearSelection: false,
        silent: true,
      })
    } catch (error) {
      console.warn('Automatic identification of new media failed:', error)
    }
  }

  async function runForMedia(media: MediaItem, {
    openManualOnMiss = true,
  }: {
    openManualOnMiss?: boolean
  } = {}) {
    const result = await sceneScraperStore.autoScrapeMedia({
      media,
      requireExactOshash: true,
    })

    const locale = settingsStore.locale as Locale
    const t = (key: string, params: Record<string, string | number> = {}) =>
      translate(key, params, locale)

    if (result.success) {
      const successText = buildSceneScrapeSuccessNotificationText({
        sceneTitle: result.sceneTitle,
        mediaName: result.mediaName,
        markersImported: result.markersImported,
        importMarkersEnabled: settingsStore.sceneScraperImportMarkers === '1',
        t,
      })
      notificationsStore.setNotification({
        type: result.posterFailed ? 'warning' : 'success',
        title: t('scene_scraper.auto_scrape_done'),
        text: result.posterFailed
          ? `${successText} · ${t('scene_scraper.poster_error')}`
          : successText,
      })
      // Await tag catalog + card relations so chips resolve after oshash auto-apply.
      await applySceneScrapeResultToCard(media.id, result, { refreshThumb: true })
      listSync.getItemsFromDb({ ids: [media.id], type: 'media' })
      return result
    }

    if ((result.error === 'not_exact_match' || result.error === 'needs_review') && openManualOnMiss) {
      const { useDialogsStore } = await import('@/stores/dialogs')
      const dialogsStore = useDialogsStore()
      dialogsStore.sceneScraper.media = {...media}
      dialogsStore.sceneScraper.show = true
      return result
    }

    if (result.error === 'no_config') {
      notifySceneScraperNoConfig({
        mediaTypeId: media.mediaTypeId,
        t,
      })
      return result
    }

    notificationsStore.setNotification({
      type: 'warning',
      title: t('scene_scraper.auto_scrape_failed'),
      text: t(`scene_scraper.auto_scrape_error.${result.error || 'api_error'}`),
    })

    return result
  }

  return {
    runBatch,
    runForSelection,
    runForAll,
    runForUnidentified,
    runForNewMedia,
    runForMedia,
  }
}
