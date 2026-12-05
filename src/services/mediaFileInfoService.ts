import {useAppStore} from '@/stores/app'
import {getApiBaseUrl} from '@/services/apiClient'
import {typedApi} from '@/services/typedApi'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import type {MediaItem} from '@/types/stores'
import {mapWithConcurrency} from '@/utils/mapWithConcurrency'
import {isNasMediaPath} from '@shared/remoteMedia'

/** Parallel refresh of selection metadata without flooding the API. */
export const MEDIA_FILE_INFO_REFRESH_CONCURRENCY = 4

const MEDIA_FILE_INFO_FIELDS = [
  'filesize',
  'duration',
  'width',
  'height',
  'ext',
  'codec',
  'bitrate',
  'fps',
  'orientation',
  'path',
  'basename',
  'name',
] as const

type MediaFileInfoField = (typeof MEDIA_FILE_INFO_FIELDS)[number]

export type MediaFileInfoRefreshOptions = {
  /** An explicit "Update file info": NAS files are probed again and the request waits for the result. */
  force?: boolean
}

const inFlightByStore = new WeakMap<object, Map<string, Promise<Partial<MediaItem> | null>>>()

function refreshContext() {
  const app = useAppStore()
  const key = () => JSON.stringify([app.dbPath, getApiBaseUrl(app)])
  const expected = key()
  return {app, key: expected, isCurrent: () => key() === expected}
}

export function pickMediaFileInfo(item: Partial<MediaItem>): Partial<MediaItem> {
  const picked: Partial<MediaItem> = {}
  for (const key of MEDIA_FILE_INFO_FIELDS) {
    const value = item[key as MediaFileInfoField]
    if (value !== undefined) {
      Object.assign(picked, {[key]: value})
    }
  }
  return picked
}

export function syncMediaFileInfo(mediaId: number, fileInfo: Partial<MediaItem>) {
  const itemsStore = useItemsStore()
  const dialogsStore = useDialogsStore()

  itemsStore.updateItem({id: mediaId, item: fileInfo})

  const editingMedia = dialogsStore.mediaEditing.media
  if (dialogsStore.mediaEditing.show && editingMedia && Number(editingMedia.id) === Number(mediaId)) {
    dialogsStore.mediaEditing.media = {...editingMedia, ...fileInfo}
  }
}

async function loadRefreshedMediaFileInfo(
  mediaId: number,
  context: ReturnType<typeof refreshContext>,
  options: MediaFileInfoRefreshOptions,
): Promise<Partial<MediaItem> | null> {
  if (options.force) await typedApi.updateMediaInfo(mediaId, {force: true})
  else await typedApi.updateMediaInfo(mediaId)
  if (!context.isCurrent()) return null

  const res = await typedApi.getMediaItems({
    ids: [mediaId],
    skipTotals: true,
    includeNavigation: false,
  })

  if (!context.isCurrent()) return null
  const item = res.data.items?.find((entry) => Number(entry.id) === Number(mediaId))
  if (!item) return null

  const fileInfo = pickMediaFileInfo(item)
  syncMediaFileInfo(mediaId, fileInfo)
  return fileInfo
}

/**
 * Re-probe file metadata (size, duration, resolution, codec, …)
 * and sync the result into the items list + open editing dialog.
 */
export async function refreshMediaFileInfo(
  mediaId: number,
  options: MediaFileInfoRefreshOptions = {},
): Promise<Partial<MediaItem> | null> {
  const id = Number(mediaId)
  if (!Number.isSafeInteger(id) || id <= 0) return null

  const context = refreshContext()
  let inFlight = inFlightByStore.get(context.app)
  if (!inFlight) {
    inFlight = new Map()
    inFlightByStore.set(context.app, inFlight)
  }
  // A forced refresh must not reuse an automatic one in flight: that one answers before the NAS probe ends.
  const key = JSON.stringify([context.key, id, !!options.force])
  const requests = inFlight
  const existing = requests.get(key)
  if (existing) return existing

  const promise = loadRefreshedMediaFileInfo(id, context, options)
    .catch((error) => {
      console.error('Failed to refresh media file info:', error)
      return null
    })
    .finally(() => {
      requests.delete(key)
    })

  requests.set(key, promise)
  return promise
}

/**
 * Refresh many media ids with bounded concurrency; returns successfully updated ids.
 * A forced refresh sends NAS cards one at a time: the server probes them one after another anyway, and each waiting
 * request holds one of the few connections the browser keeps to the app.
 */
export async function refreshMediaFileInfoMany(
  mediaIds: number[],
  concurrency: number = MEDIA_FILE_INFO_REFRESH_CONCURRENCY,
  options: MediaFileInfoRefreshOptions = {},
): Promise<number[]> {
  const ids = [...new Set(mediaIds.map(Number).filter((id) => Number.isSafeInteger(id) && id > 0))]
  if (!ids.length) return []

  const context = refreshContext()
  const itemsStore = useItemsStore()
  const nas = new Set(options.force
    ? ids.filter((id) => isNasMediaPath(itemsStore.resolveMediaById(id)?.path))
    : [])
  const run = (list: number[], limit: number) => mapWithConcurrency(list, limit, async (id) => {
    if (!context.isCurrent()) return null
    const fileInfo = await refreshMediaFileInfo(id, options)
    return fileInfo ? id : null
  })
  const results = await Promise.all([
    run(ids.filter((id) => !nas.has(id)), concurrency),
    run(ids.filter((id) => nas.has(id)), 1),
  ])
  const updated = new Set(results.flat().filter((id): id is number => id != null))
  return ids.filter((id) => updated.has(id))
}
