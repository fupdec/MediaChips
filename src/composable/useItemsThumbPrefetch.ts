import { onScopeDispose, watch, type ComputedRef, type Ref } from 'vue'
import { debounce } from '@/utils/debounce'
import { useAppStore } from '@/stores/app'
import { useItemsStore } from '@/stores/items'
import { useSettingsStore } from '@/stores/settings'
import { isImageMediaType, isVideoMediaType, getMediaDeleteAssetFolder } from '@/utils/mediaType'
import { loadMediaThumbUrls } from '@/utils/mediaThumbLoader'
import { loadTagThumbUrls } from '@/utils/tagThumbLoader'
import {
  getCachedThumb,
  mediaThumbKey,
  setCachedMediaThumbs,
  setCachedTagThumbs,
} from '@/utils/thumbDisplayCache'
import { CARD_THUMB_MAX_EDGE } from '@/utils/thumbSource'
import { visibleItemIds } from '@/utils/visibleItemsWindow'
import {
  enqueueQuietMetaBackfillMany,
  needsQuietMetaBackfill,
} from '@/utils/quietMediaBackfill'
import { warmDisplayImageUrl } from '@/utils/probeImageUrl'
import { mapWithConcurrency } from '@/utils/mapWithConcurrency'
import type { MediaType } from '@/types/media'
import type { MediaItem, Tag } from '@/types/stores'

/** Cap quiet lite-import metadata ids queued per prefetch pass. */
const QUIET_BACKFILL_MAX = 32

const PREFETCH_FALLBACK_LIMIT = 80
const PREFETCH_AHEAD_LIMIT = 64
const PREFETCH_BEHIND_LIMIT = 16
/** HTTP-warm only the nearest cards so decode work stays bounded (visible first, then ahead). */
const WARM_AHEAD_LIMIT = 32
const WARM_CONCURRENCY = 8

interface UseItemsThumbPrefetchOptions {
  items: ComputedRef<Array<MediaItem | Tag>>
  itemsType: ComputedRef<'media' | 'tag'>
  mediaType: Ref<MediaType | null>
  metaId?: ComputedRef<number | undefined>
}

function getItemsSignature(items: Array<MediaItem | Tag>): string {
  if (!items.length) return '0'
  const firstId = items[0]?.id ?? ''
  const lastId = items[items.length - 1]?.id ?? ''
  return `${items.length}:${firstId}:${lastId}`
}

function resolvePrefetchItems<T extends { id: number | string }>(items: T[]): T[] {
  if (!items.length) return []

  const visible = visibleItemIds.value
  if (visible.length) {
    const visibleSet = new Set(visible.map((id) => Number(id)))
    const visibleIndexes: number[] = []
    for (let index = 0; index < items.length; index += 1) {
      if (visibleSet.has(Number(items[index].id))) visibleIndexes.push(index)
    }
    if (visibleIndexes.length) {
      const firstVisible = visibleIndexes[0]
      const lastVisible = visibleIndexes[visibleIndexes.length - 1]
      const from = Math.max(0, firstVisible - PREFETCH_BEHIND_LIMIT)
      const to = Math.min(items.length, lastVisible + 1 + PREFETCH_AHEAD_LIMIT)
      return items.slice(from, to)
    }
  }

  // After scrollbar jumps, IO visibility can lag — warm the loaded window head.
  if (items.length <= PREFETCH_FALLBACK_LIMIT) return items
  return items.slice(0, PREFETCH_FALLBACK_LIMIT)
}

export type WarmTarget<T> = {id: T; priority: 'auto' | 'low'}

/**
 * Cards to decode-warm, in order. Visible cards come first at normal priority: video cards
 * use VImg, which starts its request only after its own visibility check, so the warm-up is
 * what gets their thumbs going early and decoded by the time VImg paints. Cards ahead of the
 * viewport follow at low priority, then the nearest ones behind it. Before the first
 * visibility report the head of the window is warmed: those are the cards being mounted.
 */
export function pickWarmTargets<T extends number | string>(
  ids: T[],
  visibleIds: Array<number | string>,
  limit: number,
): Array<WarmTarget<T>> {
  if (limit <= 0) return []
  const visible = new Set(visibleIds.map(Number))
  let firstVisible = -1
  let lastVisible = -1
  ids.forEach((id, index) => {
    if (!visible.has(Number(id))) return
    if (firstVisible < 0) firstVisible = index
    lastVisible = index
  })
  if (firstVisible < 0) {
    return ids.slice(0, limit).map((id) => ({id, priority: 'auto' as const}))
  }
  const onScreen = ids.slice(firstVisible, lastVisible + 1).filter((id) => visible.has(Number(id)))
  const ahead = ids.slice(lastVisible + 1)
  const behind = ids.slice(0, firstVisible).reverse()
  return [
    ...onScreen.map((id) => ({id, priority: 'auto' as const})),
    ...[...ahead, ...behind].map((id) => ({id, priority: 'low' as const})),
  ].slice(0, limit)
}

function isCardThumbCached(
  folder: string,
  id: number | string,
  subfolder: 'thumbs' | 'grids',
): boolean {
  const key = folder === 'videos'
    ? mediaThumbKey(folder, id, subfolder)
    : mediaThumbKey(folder, id)
  const cached = getCachedThumb(key)
  if (!cached) return false
  const hasMaxEdge = String(cached).includes('maxEdge=')
  // Timeline/grid sprites need the full sheet; maxEdge entries are unusable.
  return subfolder === 'grids' ? !hasMaxEdge : hasMaxEdge
}

export function useItemsThumbPrefetch({
  items,
  itemsType,
  mediaType,
  metaId,
}: UseItemsThumbPrefetchOptions) {
  const appStore = useAppStore()
  const itemsStore = useItemsStore()
  const settingsStore = useSettingsStore()
  let warmAbort: AbortController | null = null
  let warmTimer: ReturnType<typeof setTimeout> | null = null
  let generation = 0
  let lastPrefetchFirstId: number | string | null = null

  const invalidate = () => {
    generation += 1
    warmAbort?.abort()
    warmAbort = null
    if (warmTimer) clearTimeout(warmTimer)
    warmTimer = null
  }

  const prefetch = async () => {
    const expectedGeneration = generation
    const list = resolvePrefetchItems(items.value)
    if (!list.length) return

    if (itemsType.value === 'media' && mediaType.value) {
      const folder = getMediaDeleteAssetFolder(mediaType.value)
      if (!folder || !appStore.mediaPath) return

      if (isImageMediaType(mediaType.value) || isVideoMediaType(mediaType.value)) {
        const pendingIds = list
          .filter((item) => needsQuietMetaBackfill(item as MediaItem, isVideoMediaType(mediaType.value)))
          .slice(0, QUIET_BACKFILL_MAX)
          .map((item) => Number(item.id))
          .filter((id) => Number.isFinite(id) && id > 0)
        // One debounced bulk HTTP call for missing width/height (no task UI).
        if (pendingIds.length) enqueueQuietMetaBackfillMany(pendingIds)
      }

      const isTimelineView = Number(itemsStore.view) === 2
      const subfolder = folder === 'videos'
        && (isTimelineView || settingsStore.videoPreviewStatic === 'grid')
        ? 'grids' as const
        : 'thumbs' as const

      const missing = list.filter((item) => !isCardThumbCached(folder, item.id, subfolder))
      const thumbs = missing.length
        ? await loadMediaThumbUrls(
          appStore.mediaPath,
          folder,
          missing.map((item) => item.id),
          {
            // Full sprites for timeline; downscaled thumbs for card grid.
            maxEdge: subfolder === 'grids' ? null : CARD_THUMB_MAX_EDGE,
            subfolder,
          },
        )
        : {}

      if (expectedGeneration !== generation) return
      if (Object.keys(thumbs).length) {
        setCachedMediaThumbs(folder, thumbs, subfolder)
      }

      const firstId = list[0]?.id ?? null
      const jumpedWindow = lastPrefetchFirstId != null
        && firstId != null
        && firstId !== lastPrefetchFirstId
      lastPrefetchFirstId = firstId

      // Far scrollbar seeks already jank from remount — defer decode-warm.
      warmAbort?.abort()
      if (warmTimer) clearTimeout(warmTimer)
      warmAbort = new AbortController()
      const signal = warmAbort.signal
      const warmTargets = pickWarmTargets(list.map((item) => item.id), visibleItemIds.value, WARM_AHEAD_LIMIT)
        .map(({id, priority}) => {
          const key = folder === 'videos'
            ? mediaThumbKey(folder, id, subfolder)
            : mediaThumbKey(folder, id)
          return {url: getCachedThumb(key) || thumbs[id], priority}
        })
        .filter((target): target is {url: string; priority: 'auto' | 'low'} => Boolean(target.url))

      const runWarm = () => {
        warmTimer = null
        void mapWithConcurrency(warmTargets, WARM_CONCURRENCY, async ({url, priority}) => {
          if (!signal.aborted) await warmDisplayImageUrl(url, signal, {priority})
        })
      }
      if (jumpedWindow) warmTimer = setTimeout(runWarm, 350)
      else runWarm()
      return
    }

    if (itemsType.value === 'tag' && metaId?.value && appStore.dbPath) {
      const targetMetaId = metaId.value
      const types = Number(itemsStore.view) === 2
        ? ['avatar', 'main']
        : ['main']

      const thumbs = await loadTagThumbUrls(
        appStore.dbPath,
        targetMetaId,
        list.map((item) => item.id),
        types,
      )
      if (expectedGeneration !== generation) return
      setCachedTagThumbs(targetMetaId, thumbs)
    }
  }

  // Leading for immediate paint; trailing so the final scroll window is not dropped.
  const debouncedPrefetch = debounce(() => {
    void prefetch().catch(error => console.error('Unable to prefetch thumbnails', error))
  }, 20, { leading: true, trailing: true })

  watch(
    () => [
      appStore.dbPath,
      appStore.mediaPath,
      itemsType.value,
      mediaType.value?.id ?? null,
      metaId?.value ?? null,
      Number(itemsStore.view),
      settingsStore.videoPreviewStatic,
      getItemsSignature(items.value),
      visibleItemIds.value.join(','),
    ],
    () => {
      invalidate()
      debouncedPrefetch()
    },
    { immediate: true },
  )

  onScopeDispose(() => {
    invalidate()
    debouncedPrefetch.cancel()
  })
}
