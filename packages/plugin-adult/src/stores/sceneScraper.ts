import { defineStore } from 'pinia'
import { useAppStore } from '@/stores/app'
import { useDialogsStore } from '@/stores/dialogs'
import { useTasksStore } from '@/stores/tasks'
import { useSettingsStore } from '@/stores/settings'
import {
  matchScraperScenes,
  matchScraperScenesBatch,
  searchScraperScenes,
  fetchSceneMarkers,
} from '../services/sceneScraperApi'
import {
  annotateSceneMarkersWithExisting,
} from '../services/sceneScraperMarkers'
import { typedApi } from '@/services/typedApi'
import { recordSceneIdentifications } from '../services/sceneIdentifications'
import { useScraperStore } from './scraper'
import { resolvePerformerEnrichTargets } from '../utils/performerEnrichTargets'
import { resolveStudioEnrichTargets } from '../utils/studioEnrichTargets'
import { enrichStudioTagFromTpdb } from '../services/studioEnrich'
import {
  applySceneChoiceToMedia,
  matchAndAutoApplySceneToMedia,
  type SceneAutoApplyResult,
} from '../services/sceneScraperAutoApply'
import { bindExistingSceneScraperMeta } from '../services/ensureSceneScraperMeta'
import { reloadMetaCatalog } from '@/composable/metaCatalog'
import { buildSceneSearchQueryFromFilename } from '@/utils/sceneSearchQuery'
import translate, { type Locale } from '@/utils/translate'
import { getCurrentMediaType, getMediaDeleteAssetFolder } from '@/utils/mediaType'
import { refreshTagThumbDisplay } from '@/utils/tagThumbRefresh'
import { useItemsStore } from '@/stores/items'
import type { SceneScraperScene, SceneScraperMarkerEntry } from '../types/sceneScraper'
import type { ScraperPinnedItem, ScraperTransferField } from '../types/scraper'
import type { MediaItem } from '@/types/stores'
import type { AutoScrapeBatchOutcome } from '../types/autoScrapeBatch'
import { sleepMs, tpdbBatchRetryDelayMs, tpdbBulkItemGapMs } from '../utils/tpdbRateLimit'
import type { SceneReviewCandidate } from '../utils/sceneAutoApplyDecision'

export interface SceneReviewQueueEntry {
  media: MediaItem
  candidates: SceneReviewCandidate[]
}

export type SceneScraperMatchMethod = 'oshash' | 'search' | null
export type AutoSceneScrapeResult = SceneAutoApplyResult

const FINGERPRINT_PREFETCH_CHUNK = 25

function findBatchItem(mediaId: number) {
  return useDialogsStore().sceneScraperMultiple.items
    .find((item) => Number(item.media.id) === Number(mediaId))
}

export const useSceneScraperStore = defineStore('useSceneScraperStore', {
  state: () => ({
    /** Per media-type cache for silent existing-field bind attempts during auto-scrape. */
    mappingBindCache: {} as Record<number, boolean>,
    query: '',
    scenes: [] as SceneScraperScene[],
    searchInProgress: false,
    searchRequestId: 0,
    lastError: null as string | null,
    matchMethod: null as SceneScraperMatchMethod,
    oshash: null as string | null,
    currentValues: {} as Record<string, unknown>,
    fields: [] as ScraperTransferField[],
    pinned: [] as ScraperPinnedItem[],
    transferMediaId: null as number | null,
    selectedPosterUrl: null as string | null,
    /** The user picked or cleared something in the transfer form of the open scene. */
    selectionTouched: false,
    markers: [] as import('../types/sceneScraper').SceneScraperMarkerEntry[],
    markersLoading: false,
    markersSceneId: null as string | null,
    autoScrapeInProgress: false,
    autoScrapeCancelled: false,
    batchTaskId: null as string | null,
    /** Files a batch could not decide on; the review queue works through them. */
    reviewQueue: [] as SceneReviewQueueEntry[],
  }),
  actions: {
    setQueryFromFilename(filename: string) {
      this.query = buildSceneSearchQueryFromFilename(filename)
    },
    clearSearchResults() {
      this.scenes = []
      this.matchMethod = null
      this.oshash = null
      this.lastError = null
      this.fields = []
      this.selectedPosterUrl = null
      this.selectionTouched = false
      this.markers = []
      this.markersLoading = false
      this.markersSceneId = null
    },
    beginSearchRequest() {
      this.searchRequestId += 1
      this.searchInProgress = true
      this.clearSearchResults()
      return this.searchRequestId
    },
    isCurrentSearchRequest(requestId: number) {
      return this.searchRequestId === requestId
    },
    async matchScenesForMedia({
      mediaId,
      query,
      limit = 24,
    }: {
      mediaId: number
      query?: string
      limit?: number
    }) {
      const searchQuery = String(query ?? this.query).trim()
      this.query = searchQuery
      const requestId = this.beginSearchRequest()

      try {
        const result = await matchScraperScenes({
          mediaId,
          query: searchQuery || undefined,
          limit,
        })
        if (!this.isCurrentSearchRequest(requestId)) return this.scenes

        this.scenes = result.data || []
        this.matchMethod = result.matchMethod || null
        this.oshash = result.oshash || null
        return this.scenes
      } catch (error: unknown) {
        if (!this.isCurrentSearchRequest(requestId)) return this.scenes
        this.lastError = error instanceof Error ? error.message : String(error)
        this.scenes = []
        this.matchMethod = null
        this.oshash = null
        return []
      } finally {
        if (this.isCurrentSearchRequest(requestId)) {
          this.searchInProgress = false
        }
      }
    },
    async searchScenes({query, limit = 24}: {query?: string; limit?: number} = {}) {
      const searchQuery = String(query ?? this.query).trim()
      this.query = searchQuery
      const requestId = this.beginSearchRequest()

      try {
        if (!searchQuery) {
          if (!this.isCurrentSearchRequest(requestId)) return this.scenes
          this.scenes = []
          this.matchMethod = null
          return []
        }

        const result = await searchScraperScenes(searchQuery, {limit})
        if (!this.isCurrentSearchRequest(requestId)) return this.scenes

        this.scenes = result.data || []
        this.matchMethod = result.matchMethod || 'search'
        return this.scenes
      } catch (error: unknown) {
        if (!this.isCurrentSearchRequest(requestId)) return this.scenes
        this.lastError = error instanceof Error ? error.message : String(error)
        this.scenes = []
        this.matchMethod = null
        return []
      } finally {
        if (this.isCurrentSearchRequest(requestId)) {
          this.searchInProgress = false
        }
      }
    },
    reset() {
      this.query = ''
      this.scenes = []
      this.searchInProgress = false
      this.searchRequestId += 1
      this.lastError = null
      this.matchMethod = null
      this.oshash = null
      this.currentValues = {}
      this.fields = []
      this.pinned = []
      this.transferMediaId = null
      this.selectedPosterUrl = null
      this.selectionTouched = false
      this.markers = []
      this.markersLoading = false
      this.markersSceneId = null
    },
    async loadMarkersForScene({
      sceneId,
      mediaId,
    }: {
      sceneId: string
      mediaId: number
    }) {
      const normalizedSceneId = String(sceneId || '').trim()
      if (!normalizedSceneId || !mediaId) {
        this.markers = []
        this.markersSceneId = null
        return []
      }

      if (this.markersSceneId === normalizedSceneId && !this.markersLoading) {
        return this.markers
      }

      this.markersLoading = true
      this.markersSceneId = normalizedSceneId

      try {
        const appStore = useAppStore()
        const settingsStore = useSettingsStore()
        const markerMetaId = Number(settingsStore.sceneScraperMarkerMetaId) || null

        const [markersResponse, existingMarksResponse] = await Promise.all([
          fetchSceneMarkers(normalizedSceneId),
          typedApi.getMarksForVideo(mediaId),
        ])

        this.markers = annotateSceneMarkersWithExisting(
          markersResponse.data || [],
          existingMarksResponse.data || [],
          {
            allTags: appStore.tags || [],
            markerMetaId,
          },
        )
        return this.markers
      } catch (error) {
        console.error('Failed to load scene markers:', error)
        this.markers = []
        return []
      } finally {
        this.markersLoading = false
      }
    },
    setMarkers(markers: SceneScraperMarkerEntry[]) {
      this.markers = markers
    },
    cancelAutoScrape() {
      this.autoScrapeCancelled = true
    },
    /**
     * Give performers created by a scene apply their ThePornDB profile (image, aliases, country...).
     * Strict matching only: with no exact name/alias hit the tag stays name-only rather than
     * receiving a stranger's data. Failures are silent; the scene itself is already saved.
     */
    async enrichCreatedPerformers(
      result: AutoSceneScrapeResult,
      alreadyEnriched?: Set<number>,
    ): Promise<number> {
      if (!result.success || !result.createdPerformers?.length) return 0
      if (useSettingsStore().scenePerformerEnrich === '0') return 0

      const appStore = useAppStore()
      const targets = resolvePerformerEnrichTargets(
        result.createdPerformers,
        appStore.tags || [],
        appStore.meta || [],
      ).filter((target) => !alreadyEnriched?.has(Number(target.tag.id)))

      let enriched = 0
      const scraperStore = useScraperStore()
      for (const {tag, meta} of targets) {
        if (this.autoScrapeCancelled) break
        try {
          const outcome = await scraperStore.autoScrapeTag({tag, meta, strict: true})
          if (outcome.success) {
            enriched += 1
            alreadyEnriched?.add(Number(tag.id))
          }
        } catch (error) {
          console.warn('Performer enrichment failed:', error)
        }
        await sleepMs(tpdbBulkItemGapMs())
      }
      return enriched
    },
    /**
     * Fill newly created studio tags from ThePornDB /sites (logo, URL, short name).
     * Failures are silent; the scene itself is already saved.
     */
    async enrichCreatedStudios(
      result: AutoSceneScrapeResult,
      alreadyEnriched?: Set<number>,
    ): Promise<number> {
      if (!result.success || !result.createdStudios?.length) return 0
      if (useSettingsStore().sceneStudioEnrich === '0') return 0

      const appStore = useAppStore()
      const itemsStore = useItemsStore()
      const targets = resolveStudioEnrichTargets(
        result.createdStudios,
        appStore.tags || [],
        appStore.meta || [],
      ).filter((target) => !alreadyEnriched?.has(Number(target.tag.id)))

      let enriched = 0
      for (const {tag, meta, providerId} of targets) {
        if (this.autoScrapeCancelled) break
        try {
          const ok = await enrichStudioTagFromTpdb({
            tag,
            meta,
            siteId: providerId,
            siteName: tag.name,
          })
          if (ok) {
            enriched += 1
            alreadyEnriched?.add(Number(tag.id))
            refreshTagThumbDisplay(itemsStore, appStore.dbPath, meta.id, tag.id)
          }
        } catch (error) {
          console.warn('Studio enrichment failed:', error)
        }
        await sleepMs(tpdbBulkItemGapMs())
      }
      return enriched
    },
    async enrichSceneCreatedTags(
      result: AutoSceneScrapeResult,
      alreadyEnriched?: Set<number>,
    ): Promise<void> {
      await this.enrichCreatedPerformers(result, alreadyEnriched)
      await this.enrichCreatedStudios(result, alreadyEnriched)
    },
    clearReviewQueue() {
      this.reviewQueue = []
    },
    /** Drop a file from the review queue; its batch row becomes "not found". */
    skipReview(mediaId: number) {
      const index = this.reviewQueue.findIndex((entry) => Number(entry.media.id) === Number(mediaId))
      if (index < 0) return
      this.reviewQueue.splice(index, 1)
      const item = findBatchItem(mediaId)
      if (item) {
        item.status = 'not_found'
        item.error = 'not_found'
      }
    },
    async applyReviewCandidate({
      mediaId,
      sceneId,
    }: {
      mediaId: number
      sceneId: string
    }): Promise<AutoSceneScrapeResult> {
      const failed = (): AutoSceneScrapeResult => ({success: false, mediaId, error: 'not_found'})
      const index = this.reviewQueue.findIndex((entry) => Number(entry.media.id) === Number(mediaId))
      if (index < 0) return failed()

      const {media, candidates} = this.reviewQueue[index]
      const candidate = candidates.find((item) => item.scene.id === sceneId)
      if (!candidate) return failed()

      const appStore = useAppStore()
      const mediaType = getCurrentMediaType(appStore.mediaTypes, media.mediaTypeId)
      const result = await applySceneChoiceToMedia({
        media,
        scene: candidate.scene,
        allTags: appStore.tags || [],
        mediaPath: appStore.mediaPath,
        mediaTypeFolder: getMediaDeleteAssetFolder(mediaType) || 'videos',
      })

      if (result.success) {
        await this.enrichSceneCreatedTags(result)
        void recordSceneIdentifications([{
          mediaId: Number(mediaId),
          status: 'matched',
          sceneId: candidate.scene.id,
          method: 'review',
          confidence: candidate.score,
        }])
        this.reviewQueue.splice(
          this.reviewQueue.findIndex((entry) => Number(entry.media.id) === Number(mediaId)),
          1,
        )
        const item = findBatchItem(mediaId)
        if (item) {
          item.status = 'done'
          item.error = undefined
          item.sceneTitle = result.sceneTitle
        }
      }
      return result
    },
    clearBatchTask() {
      if (!this.batchTaskId) return
      useTasksStore().removeTask(this.batchTaskId)
      this.batchTaskId = null
    },
    clearMappingBindCache() {
      this.mappingBindCache = {}
    },
    async tryBindExistingMapping(mediaTypeId: number): Promise<boolean> {
      const typeId = Number(mediaTypeId)
      if (!Number.isFinite(typeId) || typeId <= 0) return false

      const cached = this.mappingBindCache[typeId]
      if (cached != null) return cached

      const locale = useSettingsStore().locale as Locale
      const t = (key: string, fallback?: string) => {
        const translated = translate(key, {}, locale)
        return translated === key && fallback ? fallback : translated
      }

      try {
        const result = await bindExistingSceneScraperMeta({mediaTypeId: typeId, t})
        this.mappingBindCache[typeId] = result.bound
        if (result.bound) {
          void reloadMetaCatalog()
        }
        return result.bound
      } catch (error) {
        console.warn('Silent scene scraper field bind failed:', error)
        this.mappingBindCache[typeId] = false
        return false
      }
    },
    async autoScrapeMedia({
      media,
      requireExactOshash = true,
      prefetchedFingerprintScenes,
      enrichTags = true,
      alreadyEnriched,
    }: {
      media: MediaItem
      requireExactOshash?: boolean
      prefetchedFingerprintScenes?: SceneScraperScene[]
      /** When false, the caller enriches later (e.g. after batch progress UI updates). */
      enrichTags?: boolean
      alreadyEnriched?: Set<number>
    }): Promise<AutoSceneScrapeResult> {
      const appStore = useAppStore()
      const mediaType = getCurrentMediaType(appStore.mediaTypes, media.mediaTypeId)
      const mediaTypeFolder = getMediaDeleteAssetFolder(mediaType) || 'videos'

      const runMatch = () => matchAndAutoApplySceneToMedia({
        media,
        // Use the live store list (not a snapshot). findOrCreateTagByName pushes
        // newly created performers/tags onto this array so later media in a batch
        // reuse them instead of inserting duplicates.
        allTags: appStore.tags || [],
        mediaPath: appStore.mediaPath,
        mediaTypeFolder,
        requireExactOshash,
        autoApplyTextMatches: useSettingsStore().sceneAutoApplyTextMatches === '1',
        prefetchedFingerprintScenes,
      })

      let result = await runMatch()

      // Fields exist but are not mapped yet (common on a fresh adult profile) —
      // bind silently and continue scraping instead of showing the setup toast.
      if (result.error === 'no_config') {
        const bound = await this.tryBindExistingMapping(Number(media.mediaTypeId))
        if (bound) {
          result = await runMatch()
        }
      }

      if (enrichTags) {
        await this.enrichSceneCreatedTags(result, alreadyEnriched)
      }
      return result
    },
    async autoScrapeMediaItems({
      mediaItems,
      requireExactOshash = true,
      silent = false,
    }: {
      mediaItems: MediaItem[]
      requireExactOshash?: boolean
      /** Background run: no dialog pops up and files already waiting for review stay in the queue. */
      silent?: boolean
    }): Promise<AutoScrapeBatchOutcome<AutoSceneScrapeResult>> {
      const dialogsStore = useDialogsStore()
      const tasksStore = useTasksStore()
      const settingsStore = useSettingsStore()
      const locale = settingsStore.locale as Locale
      const t = (key: string, params: Record<string, string | number> = {}) =>
        translate(key, params, locale)

      const results: AutoSceneScrapeResult[] = []
      let cancelled = false
      let prefetched = new Map<number, SceneScraperScene[]>()
      /** Same performer/studio across many scenes is enriched once per batch. */
      const alreadyEnriched = new Set<number>()

      const openBatchDialog = () => {
        dialogsStore.sceneScraperMultiple.show = true
      }

      // A background run skips quietly; a user-started one says what is in the way.
      const heavyToken = await tasksStore.acquireHeavyTask('sceneScraperBatch', { notify: !silent })
      if (!heavyToken) return { results, cancelled: false, total: 0, blocked: true }

      this.clearBatchTask()
      this.clearMappingBindCache()
      if (!silent) this.clearReviewQueue()
      this.autoScrapeInProgress = true
      this.autoScrapeCancelled = false
      dialogsStore.sceneScraperMultiple.items = mediaItems.map((media) => ({
        media: { id: media.id, name: media.name },
        status: 'pending',
      }))
      dialogsStore.sceneScraperMultiple.progress = 0
      if (!silent) dialogsStore.sceneScraperMultiple.show = true

      this.batchTaskId = tasksStore.setTask({
        title: t('scene_scraper.auto_scrape_multiple'),
        subtitle: t('scene_scraper.auto_scrape_progress', { processed: 0, total: mediaItems.length }),
        icon: 'movie-search',
        progress: 0,
        click: openBatchDialog,
        action: () => this.cancelAutoScrape(),
      })
      const currentTaskId = this.batchTaskId

      try {
        for (let index = 0; index < mediaItems.length; index++) {
          if (this.autoScrapeCancelled) {
            cancelled = true
            for (let pendingIndex = index; pendingIndex < mediaItems.length; pendingIndex++) {
              const pendingEntry = dialogsStore.sceneScraperMultiple.items[pendingIndex]
              if (pendingEntry.status === 'pending') {
                pendingEntry.status = 'error'
                pendingEntry.error = 'cancelled'
              }
            }
            break
          }

          // One request answers the fingerprint lookup for a whole chunk of files.
          if (index % FINGERPRINT_PREFETCH_CHUNK === 0) {
            const chunkIds = mediaItems
              .slice(index, index + FINGERPRINT_PREFETCH_CHUNK)
              .map((item) => Number(item.id))
            try {
              prefetched = await matchScraperScenesBatch(chunkIds)
            } catch (error) {
              // Rate-limited batch must not fall back to per-file fingerprints.
              console.warn('Batch fingerprint lookup paused for rate limit:', error)
              if (this.autoScrapeCancelled) {
                cancelled = true
                break
              }
              await sleepMs(tpdbBatchRetryDelayMs(0))
              if (this.autoScrapeCancelled) {
                cancelled = true
                break
              }
              try {
                prefetched = await matchScraperScenesBatch(chunkIds)
              } catch (retryError) {
                console.warn('Batch fingerprint lookup still rate-limited:', retryError)
                // Treat as fingerprint-skipped misses so we do not stampede with N
                // individual fingerprint lookups on a hot limit.
                prefetched = new Map(chunkIds.map((id) => [id, [] as SceneScraperScene[]]))
              }
            }
          }

          const media = mediaItems[index]
          const entry = dialogsStore.sceneScraperMultiple.items[index]
          entry.status = 'searching'

          const prefetchedScenes = prefetched.get(Number(media.id))
          let result = await this.autoScrapeMedia({
            media,
            requireExactOshash,
            prefetchedFingerprintScenes: prefetchedScenes,
            alreadyEnriched,
          })
          // Ride out TPDB's per-minute window instead of marking dozens of items failed.
          for (let rateTry = 0; result.error === 'rate_limited' && rateTry < 5; rateTry++) {
            if (this.autoScrapeCancelled) break
            await sleepMs(tpdbBatchRetryDelayMs(rateTry))
            if (this.autoScrapeCancelled) break
            result = await this.autoScrapeMedia({
              media,
              requireExactOshash,
              // Prefer known prefetch; otherwise [] skips a second fingerprint hit.
              prefetchedFingerprintScenes: prefetchedScenes ?? [],
              alreadyEnriched,
            })
          }
          if (this.autoScrapeCancelled) {
            cancelled = true
            entry.status = 'error'
            entry.error = 'cancelled'
            break
          }

          if (index + 1 < mediaItems.length) {
            await sleepMs(tpdbBulkItemGapMs())
          }

          entry.sceneTitle = result.sceneTitle
          entry.errorDetail = result.errorDetail
          if (result.success) {
            entry.status = 'done'
            entry.error = undefined
            entry.errorDetail = undefined
          } else if (result.error === 'needs_review' && result.reviewCandidates?.length) {
            entry.status = 'review'
            entry.error = result.error
            this.reviewQueue.push({media, candidates: result.reviewCandidates})
          } else if (result.error === 'not_found' || result.error === 'not_exact_match') {
            entry.status = 'not_found'
            entry.error = result.error
          } else {
            entry.status = 'error'
            entry.error = result.error
          }

          results.push(result)
          const progress = Math.round(((index + 1) / mediaItems.length) * 100)
          dialogsStore.sceneScraperMultiple.progress = progress
          tasksStore.updateTask(currentTaskId, {
            subtitle: t('scene_scraper.auto_scrape_progress', {
              processed: index + 1,
              total: mediaItems.length,
            }),
            progress,
          })
        }
      } finally {
        tasksStore.releaseHeavyTask(heavyToken)
        this.autoScrapeInProgress = false
        cancelled = cancelled || this.autoScrapeCancelled
        this.autoScrapeCancelled = false
        if (!cancelled) {
          dialogsStore.sceneScraperMultiple.progress = 100
        }

        const successCount = results.filter((item) => item.success).length
        const failedCount = results.length - successCount
        tasksStore.updateTask(currentTaskId, {
          subtitle: cancelled
            ? t('scene_scraper.auto_scrape_batch_stopped_summary', {
              success: successCount,
              remaining: Math.max(mediaItems.length - results.length, 0),
              total: mediaItems.length,
            })
            : t('scene_scraper.auto_scrape_batch_summary', {
              success: successCount,
              failed: failedCount,
            }),
          progress: cancelled ? dialogsStore.sceneScraperMultiple.progress : 100,
          color: cancelled ? 'warning' : failedCount > 0 ? 'warning' : 'success',
          done: true,
          action: () => {},
        })
      }

      return {
        results,
        cancelled,
        total: mediaItems.length,
      }
    },
  },
})

export default useSceneScraperStore
