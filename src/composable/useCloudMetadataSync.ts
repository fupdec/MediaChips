import {isNasMediaPath} from '@shared/remoteMedia'
import {buildLocalFileUrl} from '@/services/fileService'
import path from 'path-browserify'
import {computed, onScopeDispose, watch, type Ref} from 'vue'
import {parseCloudMediaPath} from '@shared/cloudAccounts'
import {isDriveMediaPath} from '@shared/cloudDrive'
import {typedApi} from '@/services/typedApi'
import {getApiBaseUrl} from '@/services/apiClient'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useDialogsStore} from '@/stores/dialogs'
import {getLoadedHomeMedia} from '@/composable/useHomeMedia'
import type {MediaItem} from '@/types/stores'

export const CLOUD_METADATA_SYNC_MS = 5000
/**
 * A card whose snapshot comes back without the missing fields (file offline, probe not done yet,
 * field the file does not have) was asked for again every 5 s for as long as it stayed on screen.
 * Each unsuccessful attempt now waits longer: 5 s, 10 s, 20 s, then every 30 s, so a result that
 * finally arrives still shows up quickly while a stuck card costs six times fewer requests.
 */
export const CLOUD_METADATA_MAX_RETRY_MS = 30_000
export const cloudMetadataRetryDelayMs = (tries: number) =>
  Math.min(CLOUD_METADATA_MAX_RETRY_MS, CLOUD_METADATA_SYNC_MS * 2 ** Math.max(0, tries - 1))
/**
 * While the user scrolls a page with NAS cards, the server holds NAS probes and previews: they read whole chunks of
 * files over the network and would compete with the thumbnails and pages the user is scrolling through. A scroll has
 * no end event, so the hold is repeated at most every SCROLL_PING_MS and simply runs out SCROLL_HOLD_MS later.
 */
export const SCROLL_HOLD_MS = 2500
export const SCROLL_PING_MS = 1000
/** Card patches re-render the grid; they wait until the scroll settles. */
export const SCROLL_SETTLE_MS = 1000
const BATCH_SIZE = 64
const numericFields = ['filesize', 'duration', 'width', 'height', 'bitrate', 'fps'] as const
const textFields = ['codec', 'title', 'artist', 'album'] as const
const metadataFields = [...numericFields, ...textFields] as const
const positive = (value: unknown) => Number.isFinite(Number(value)) && Number(value) > 0

function needsMetadata(item: MediaItem, kind: string): boolean {
  if (!Number.isSafeInteger(Number(item.id)) || Number(item.id) <= 0 || !['video', 'audio', 'image'].includes(kind)) return false
  const cloud = parseCloudMediaPath(item.path)
  const nas = isNasMediaPath(item.path)
  if (!cloud && !isDriveMediaPath(item.path) && !nas) return false
  if (nas && item.thumbnailState !== 'ready' && item.thumbnailState !== 'unavailable') return true
  if (!positive(item.filesize)) return true
  if (kind === 'image') return !positive(item.width) || !positive(item.height)
  if (kind === 'video' && (!positive(item.duration) || !positive(item.width) || !positive(item.height))) return true
  if ((cloud?.provider === 'onedrive' || nas) && ['video', 'audio'].includes(kind)) {
    return !positive(item.duration) || !positive(item.bitrate)
      || (kind === 'video' && (!positive(item.fps) || !String(item.codec || '').trim()))
  }
  return false
}

/** Read persisted metadata only; cloud probing belongs to the server worker. */
export function useCloudMetadataSync(enabled: Ref<boolean>) {
  const app = useAppStore(), items = useItemsStore(), dialogs = useDialogsStore()
  let generation = 0, cursor = 0
  const attempts = new Map<number, {at: number; tries: number}>()
  const due = (id: number) => {
    const attempt = attempts.get(id)
    return !attempt || Date.now() - attempt.at >= cloudMetadataRetryDelayMs(attempt.tries)
  }
  const thumbVersions = new Map<number, number>()
  let timer: ReturnType<typeof setInterval> | undefined
  let controller: AbortController | undefined
  const context = computed(() => `${app.dbPath}\n${getApiBaseUrl(app)}`)
  const cards = (): MediaItem[] => [
    ...items.itemsOnPage, ...items.entities, ...getLoadedHomeMedia(),
    ...(dialogs.mediaEditing.show && dialogs.mediaEditing.media ? [dialogs.mediaEditing.media] : []),
  ] as MediaItem[]
  const targets = () => [...cards(), ...items.navigationItems]

  let lastScrollAt = 0, lastHoldAt = 0
  const onScroll = () => {
    const now = Date.now()
    lastScrollAt = now
    if (!enabled.value || !app.dbPath || now - lastHoldAt < SCROLL_PING_MS) return
    lastHoldAt = now
    if (!cards().some(item => isNasMediaPath(item.path))) return
    void typedApi.holdRemoteBackgroundWork(SCROLL_HOLD_MS).catch(() => { /* Older server or offline: nothing to hold. */ })
  }
  const scrollEvents = ['scroll', 'wheel', 'touchmove'] as const
  for (const type of scrollEvents) window.addEventListener(type, onScroll, {capture: true, passive: true})

  const tick = async () => {
    if (!enabled.value || !app.dbPath || controller || document.visibilityState === 'hidden') return
    if (Date.now() - lastScrollAt < SCROLL_SETTLE_MS) return
    const candidates = cards().filter(item => needsMetadata(item,
      app.mediaTypes.find(type => Number(type.id) === Number(item.mediaTypeId))?.type || '',
    ))
    const unique = [...new Map(candidates.map(item => [item.id, item])).values()]
      .filter(item => due(Number(item.id)))
    if (!unique.length) { cursor = 0; return }
    if (cursor >= unique.length) cursor = 0
    const batch = unique.slice(cursor, cursor + BATCH_SIZE)
    cursor = (cursor + BATCH_SIZE) % unique.length
    const now = Date.now()
    for (const item of batch) {
      const id = Number(item.id)
      attempts.set(id, {at: now, tries: (attempts.get(id)?.tries ?? 0) + 1})
    }
    const paths = new Map(batch.map(item => [Number(item.id), item.path]))
    const originalValues = new Map(targets().filter(item => paths.get(Number(item.id)) === item.path)
      .map(item => [item, Object.fromEntries(metadataFields.map(field => [field, item[field]]))]))
    const expectedGeneration = generation, request = new AbortController()
    controller = request
    try {
      const response = await typedApi.getCloudMediaMetadata(batch.map(item => Number(item.id)), {signal: request.signal, timeout: 15_000})
      if (expectedGeneration !== generation || request.signal.aborted || !enabled.value) return
      const rows = new Map((response.data.items || []).map(item => [Number(item.id), item]))
      for (const target of targets()) {
        const row = rows.get(Number(target.id)), before = originalValues.get(target)
        if (!row || !before || !row.path || row.path !== target.path || paths.get(Number(target.id)) !== row.path) continue
        if (isNasMediaPath(target.path)) {
          if (row.thumbnailState) target.thumbnailState = row.thumbnailState
          if (row.thumbnailVersion && thumbVersions.get(target.id) !== row.thumbnailVersion) {
            thumbVersions.set(target.id, row.thumbnailVersion)
            items.refreshThumb(target.id, {broadcast: false})
          }
          if (row.thumbnailVersion) {
            const kind = app.mediaTypes.find(type => Number(type.id) === Number(target.mediaTypeId))?.type || 'video'
            const folder = kind === 'image' ? 'images' : kind === 'audio' ? 'audios' : 'videos'
            target.thumb = buildLocalFileUrl(path.join(app.mediaPath, folder, 'thumbs', `${target.id}.jpg`), false, row.thumbnailVersion, {maxEdge: 640})
          }
        }
        let cardTouched = false
        for (const field of metadataFields) {
          const value = row[field]
          // Only background-filled gaps are applied. Edits made during the request win.
          if (!Object.is(target[field], before[field])) continue
          if ((numericFields as readonly string[]).includes(field)) {
            if (!positive(target[field]) && positive(value)) {
              Object.assign(target, {[field]: value})
              cardTouched = true
            }
          } else if (!String(target[field] || '').trim() && typeof value === 'string' && value.trim()) {
            Object.assign(target, {[field]: value})
            cardTouched = true
          }
        }
        if (cardTouched || (isNasMediaPath(target.path) && row.thumbnailVersion)) {
          items.bumpCardRevision(target.id)
        }
      }
    } catch { /* A reconnect or failed snapshot keeps the existing cards intact. */ }
    finally { if (controller === request) controller = undefined }
  }

  const reset = () => {
    generation++; cursor = 0; thumbVersions.clear(); attempts.clear()
    controller?.abort(); controller = undefined
    clearInterval(timer); timer = undefined
    if (!enabled.value || !app.dbPath) return
    timer = setInterval(() => { void tick() }, CLOUD_METADATA_SYNC_MS)
  }
  const stop = watch([enabled, context], reset, {immediate: true, flush: 'sync'})
  onScopeDispose(() => {
    for (const type of scrollEvents) window.removeEventListener(type, onScroll, true)
    stop(); generation++
    clearInterval(timer); controller?.abort(); controller = undefined
  })
}
