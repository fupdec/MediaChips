import { typedApi } from '@/services/typedApi'
import { matchScraperScenes } from './sceneScraperApi'
import { applySceneScrapedTagNames } from './sceneScraperApply'
import { applyScenePosterToVideoThumb } from './sceneScraperPoster'
import { applySceneMarkersFromTpdb } from './sceneScraperApi'
import { applySelectedSceneMarkers } from './sceneScraperMarkers'
import { useSettingsStore } from '@/stores/settings'
import { isScraperRenameDefaultOn, renameMediaFromScraper } from '@/services/scraperRename'
import { buildSceneTransferFields } from '../utils/buildSceneTransferFields'
import { buildSceneSearchQueryFromFilename } from '@/utils/sceneSearchQuery'
import { applyTransferAllToFields, applyTransferToEmptyFields } from '../utils/sceneTransferApply'
import { pickBestSceneImage } from '../utils/sceneScraperPoster'
import {
  decideSceneAutoApply,
  shouldApplyAutoPoster,
  type SceneReviewCandidate,
} from '../utils/sceneAutoApplyDecision'
import { recordSceneIdentifications } from './sceneIdentifications'
import { sortPinnedAssignmentItems } from '@/utils/pinnedMetaOrder'
import { parseMetaBooleanValue, serializeMetaBooleanValue } from '@shared/schemas/coercion'
import type { AssignedMeta } from '@shared/entities/meta'
import type { EntityUpdatePayload, TagInTagEntry, ValueInTagEntry } from '@shared/api/responses'
import type { ItemTagRef, ItemValueRef, MediaItem, Tag } from '@/types/stores'
import type { SceneScraperMarkerEntry, SceneScraperScene } from '../types/sceneScraper'
import type { ScraperPinnedItem, ScraperTransferField } from '../types/scraper'

/** A performer tag created while applying a scene; it has a name only so far. */
export interface CreatedPerformerTag {
  tagId: number
  metaId: number
}

/** A studio tag created while applying a scene; optional TPDB site id for direct fetch. */
export interface CreatedStudioTag {
  tagId: number
  metaId: number
  providerId?: string | null
}

export type SceneAutoApplyError =
  | 'not_exact_match'
  | 'needs_review'
  | 'not_found'
  | 'no_config'
  | 'save_failed'
  | 'api_error'
  | 'rate_limited'

function classifySceneMatchError(error: unknown): SceneAutoApplyError {
  const message = error instanceof Error ? error.message : String(error || '')
  if (/api key is not configured|TPDB_API_KEY|rejected the API key/i.test(message)) {
    return 'api_error'
  }
  if (/rate limit|too many attempts|status code 429/i.test(message)) {
    return 'rate_limited'
  }
  return 'api_error'
}

export interface SceneAutoApplyResult {
  success: boolean
  mediaId: number
  mediaName?: string | null
  mediaBookmark?: string | null
  sceneTitle?: string | null
  markersImported?: number
  mediaTags?: ItemTagRef[]
  mediaValues?: ItemValueRef[]
  posterFailed?: boolean
  /** Set when the "rename file" setting is on and the original was renamed. */
  renamedPath?: string
  /** Performer tags this apply created (names only) - the caller may enrich them. */
  createdPerformers?: CreatedPerformerTag[]
  /** Studio tags this apply created (names only) - the caller may enrich them from /sites. */
  createdStudios?: CreatedStudioTag[]
  /** Set with `error: 'needs_review'`: candidates for the review queue, best first. */
  reviewCandidates?: SceneReviewCandidate[]
  error?: SceneAutoApplyError
  /** Extra detail for `save_failed` / unexpected throws (shown in the batch UI). */
  errorDetail?: string
}

type MediaFieldValue = string | number | boolean | string[] | number[] | null | undefined

interface MediaValues {
  name?: string | null
  rating?: number
  favorite?: number
  views?: number
  bookmark?: string | null
  [key: string]: MediaFieldValue
}

interface TagInMediaPayload {
  mediaId: number
  tagId: number
  metaId: number
}

interface ValueInMediaPayload {
  value: unknown
  mediaId: number
  metaId: number
}

/** Names a card may still carry from the file itself (with and without the extension). */
function fileNameVariants(media: MediaItem): string[] {
  const file = String(media.basename || media.path?.split(/[\\/]/).pop() || '')
  return [file, file.replace(/\.[a-z0-9]{2,4}$/i, '')]
}

export function isExactOshashMatch(
  matchMethod: string | null | undefined,
  sceneCount: number,
): boolean {
  return matchMethod === 'oshash' && sceneCount === 1
}

export function hasSceneScraperMapping(assignedItems: AssignedMeta[]): boolean {
  return assignedItems.some((item) => Boolean(item.scraper))
}

function getDefaultMetaValue(type?: string): MediaFieldValue {
  if (type === 'array') return []
  if (type === 'boolean') return false
  return null
}

function getAssignedItemKey(item: AssignedMeta): string | number | undefined {
  return item.pinnedMetaId ?? item.meta?.id ?? item.metaId
}

function getAssignedItemByMetaId(
  assignedItems: AssignedMeta[],
  metaId: number,
): AssignedMeta | undefined {
  return assignedItems.find(
    (item) =>
      Number(item.meta?.id ?? item.metaId) === Number(metaId)
      || Number(getAssignedItemKey(item)) === Number(metaId),
  )
}

function getStorageKeyForMetaId(
  assignedItems: AssignedMeta[],
  metaId: number,
): string | number {
  const assignedItem = getAssignedItemByMetaId(assignedItems, metaId)
  return assignedItem ? (getAssignedItemKey(assignedItem) ?? metaId) : metaId
}

function resolveStorageKeyFromDbMetaId(
  assignedItems: AssignedMeta[],
  dbMetaId: string | number,
): string | number {
  return getStorageKeyForMetaId(assignedItems, Number(dbMetaId))
}

function normalizeEntityFieldValue(key: string, value: MediaFieldValue): MediaFieldValue {
  switch (key) {
    case 'rating':
    case 'views':
      return value == null || value === '' ? 0 : Number(value) || 0
    case 'favorite':
      return value === true || value === 1 ? 1 : 0
    case 'bookmark':
      return value == null || value === '' ? null : value
    case 'name':
      return typeof value === 'string' ? value.trim() : value
    default:
      return value
  }
}

function buildEntityUpdateData(vals: MediaValues): EntityUpdatePayload {
  const updateData: Record<string, MediaFieldValue> = {}
  const fieldKeys = ['name', 'rating', 'favorite', 'views', 'bookmark'] as const

  for (const key of fieldKeys) {
    if (!(key in vals)) continue
    updateData[key] = normalizeEntityFieldValue(key, vals[key])
  }

  return updateData as EntityUpdatePayload
}

function seedMediaEntityFields(vals: MediaValues, media: MediaItem) {
  vals.name = media.name ?? null
  vals.rating = Number(media.rating) || 0
  vals.favorite = Number(media.favorite) || 0
  vals.views = Number(media.views) || 0
  vals.bookmark = media.bookmark ?? null
}

async function loadAssignedMetaForMedia(media: MediaItem): Promise<AssignedMeta[]> {
  const mediaTypeId = media.mediaTypeId
  if (!mediaTypeId) return []

  const response = await typedApi.getAssignedMetaForMediaType(mediaTypeId)
  return sortPinnedAssignmentItems(response.data)
}

async function loadMediaValues(
  media: MediaItem,
  assignedItems: AssignedMeta[],
): Promise<MediaValues> {
  const [tagsResponse, valuesResponse] = await Promise.all([
    typedApi.getTagsInMedia(media.id),
    typedApi.getValuesInMedia(media.id),
  ])

  const vals: MediaValues = {}
  seedMediaEntityFields(vals, media)

  for (const item of assignedItems) {
    const key = getAssignedItemKey(item)
    if (key == null) continue
    vals[key] = getDefaultMetaValue(item.meta?.type)
  }

  for (const value of valuesResponse.data as ValueInTagEntry[]) {
    const key = resolveStorageKeyFromDbMetaId(assignedItems, value.metaId)
    const item = getAssignedItemByMetaId(assignedItems, Number(value.metaId))

    let val = value.value
    if (item?.meta?.type === 'rating' || item?.meta?.type === 'number') {
      if (val == null || val === '') {
        val = null
      } else {
        const n = Number(val)
        val = Number.isNaN(n) ? null : n
      }
    } else if (item?.meta?.type === 'boolean') {
      val = parseMetaBooleanValue(val)
    }

    vals[key] = val as MediaFieldValue
  }

  const parsedTags: Record<string, number[]> = {}
  for (const tagEntry of tagsResponse.data as TagInTagEntry[]) {
    const metaIdKey = String(tagEntry.metaId)
    if (!parsedTags[metaIdKey]) {
      parsedTags[metaIdKey] = [tagEntry.tagId]
    } else {
      parsedTags[metaIdKey].push(tagEntry.tagId)
    }
  }

  for (const metaId in parsedTags) {
    const key = resolveStorageKeyFromDbMetaId(assignedItems, metaId)
    vals[key] = parsedTags[metaId]
  }

  return vals
}

async function applyTransferredFieldsToMediaValues({
  fields,
  vals,
  allTags,
  assignedItems,
  sceneStudio,
}: {
  fields: ScraperTransferField[]
  vals: MediaValues
  allTags: Tag[]
  assignedItems: AssignedMeta[]
  sceneStudio?: {id?: string | null; name?: string | null} | null
}): Promise<{createdPerformers: CreatedPerformerTag[]; createdStudios: CreatedStudioTag[]}> {
  const createdPerformers: CreatedPerformerTag[] = []
  const createdStudios: CreatedStudioTag[] = []
  for (const field of fields) {
    if (!field.isTransfered) continue

    if (field.dataType === 'bookmark') {
      vals.bookmark = field.valueCurrent as string | null
      continue
    }

    if (field.dataType === 'mediaName') {
      const nextName = String(field.valueCurrent ?? '').trim()
      vals.name = nextName || null
      continue
    }

    const metaId = Number(field.meta.id)
    const storageKey = getStorageKeyForMetaId(assignedItems, metaId)

    if (field.dataType === 'array') {
      // valueCurrent is the authoritative name list from the transfer UI.
      const tagsBefore = allTags.length
      vals[storageKey] = await applySceneScrapedTagNames({
        metaId,
        names: field.valueCurrent,
        currentTagIds: [],
        allTags,
      })
      if (field.key === 'performers') {
        // Tags created just now carry only a name; they are candidates for enrichment.
        for (const tag of allTags.slice(tagsBefore)) {
          createdPerformers.push({tagId: Number(tag.id), metaId})
        }
      }
      if (field.key === 'studio') {
        for (const tag of allTags.slice(tagsBefore)) {
          createdStudios.push({
            tagId: Number(tag.id),
            metaId,
            providerId: sceneStudio?.id || null,
          })
        }
      }
      continue
    }

    vals[storageKey] = field.valueCurrent as MediaFieldValue
  }

  return {createdPerformers, createdStudios}
}

async function saveMediaValues(
  mediaId: number,
  vals: MediaValues,
  assignedItems: AssignedMeta[],
): Promise<void> {
  const tags: TagInMediaPayload[] = []
  const values: ValueInMediaPayload[] = []
  const assignedKeys = new Set(
    assignedItems.map((item) => String(getAssignedItemKey(item))),
  )

  for (const key in vals) {
    const isMeta = /^\d+$/.test(String(key))
    if (!isMeta || !assignedKeys.has(String(key))) continue

    let val = vals[key]
    const assignedItem = assignedItems.find(
      (item) => String(getAssignedItemKey(item)) === String(key),
    )
    const metaType = assignedItem?.meta?.type
    const metaId = Number(assignedItem?.meta?.id ?? assignedItem?.metaId ?? key)
    if (!Number.isFinite(metaId) || metaId <= 0) continue

    if (metaType === 'boolean') {
      val = serializeMetaBooleanValue(val)
    } else if (typeof val === 'string') {
      val = val.trim()
      if (val.length === 0) val = null
    } else if (Array.isArray(val)) {
      for (const rawId of val) {
        const tagId = Number(rawId)
        if (!Number.isFinite(tagId) || tagId <= 0) continue
        tags.push({
          mediaId,
          tagId,
          metaId,
        })
      }
      continue
    }

    if (!Array.isArray(val)) {
      values.push({
        value: val,
        mediaId,
        metaId,
      })
    }
  }

  await typedApi.updateEntity('media', mediaId, buildEntityUpdateData(vals))
  await typedApi.deleteItemTags('TagsInMedia', mediaId)

  if (tags.length > 0) {
    await typedApi.postItemTags('TagsInMedia', tags)
  }

  await typedApi.deleteItemValues('ValuesInMedia', mediaId)

  if (values.length > 0) {
    await typedApi.postItemValues('ValuesInMedia', values)
  }
}

async function readMediaCardRelations(mediaId: number): Promise<{
  mediaTags: ItemTagRef[]
  mediaValues: ItemValueRef[]
}> {
  const [tagsResponse, valuesResponse] = await Promise.all([
    typedApi.getTagsInMedia(mediaId),
    typedApi.getValuesInMedia(mediaId),
  ])

  const mediaTags: ItemTagRef[] = (tagsResponse.data || []).map((entry) => ({
    tagId: Number(entry.tagId),
    metaId: Number(entry.metaId),
  })).filter((entry) => Number.isFinite(entry.tagId) && Number.isFinite(entry.metaId))

  const mediaValues: ItemValueRef[] = (valuesResponse.data || []).map((entry) => ({
    metaId: Number(entry.metaId),
    value: entry.value,
  })).filter((entry) => Number.isFinite(entry.metaId))

  return {mediaTags, mediaValues}
}

function buildSearchQuery(media: MediaItem): string {
  const filename = String(
    media.basename || media.name || media.path?.split('/').pop() || '',
  )
  return buildSceneSearchQueryFromFilename(filename)
}

/** Load pinned meta + current media values for the transfer UI when the editor is closed. */
export async function loadSceneTransferContext(media: MediaItem): Promise<{
  assignedItems: AssignedMeta[]
  currentValues: MediaValues
}> {
  const assignedItems = await loadAssignedMetaForMedia(media)
  const currentValues = await loadMediaValues(media, assignedItems)
  return {assignedItems, currentValues}
}

/**
 * Persist a manual scene-scraper transfer (selected fields / poster / markers).
 * Unlike auto-apply, field selection comes from the transfer UI.
 */
export async function applyManualSceneTransferToMedia({
  media,
  fields,
  allTags,
  mediaPath,
  mediaTypeFolder = 'videos',
  selectedPosterUrl = null,
  markers = [],
  sceneTitle = null,
  sceneId = null,
}: {
  media: MediaItem
  fields: ScraperTransferField[]
  allTags: Tag[]
  mediaPath: string
  mediaTypeFolder?: string
  selectedPosterUrl?: string | null
  markers?: SceneScraperMarkerEntry[]
  sceneTitle?: string | null
  /** Provider id of the scene the user picked; recorded so the file counts as identified. */
  sceneId?: string | null
}): Promise<SceneAutoApplyResult> {
  const mediaId = Number(media.id)

  try {
    const assignedItems = await loadAssignedMetaForMedia(media)
    if (!hasSceneScraperMapping(assignedItems)) {
      return {
        success: false,
        mediaId,
        mediaName: media.name,
        sceneTitle,
        error: 'no_config',
      }
    }

    const vals = await loadMediaValues(media, assignedItems)
    const studioField = fields.find((field) => field.key === 'studio' && field.isTransfered)
    const studioName = Array.isArray(studioField?.valueCurrent)
      ? String(studioField?.valueCurrent[0] || '').trim()
      : String(studioField?.valueCurrent || '').trim()
    const {createdPerformers, createdStudios} = await applyTransferredFieldsToMediaValues({
      fields,
      vals,
      allTags,
      assignedItems,
      sceneStudio: studioName ? {name: studioName} : null,
    })

    const posterUrl = String(selectedPosterUrl || '').trim()
    let posterFailed = false
    if (posterUrl) {
      try {
        const posterResult = await applyScenePosterToVideoThumb({
          url: posterUrl,
          mediaId,
          mediaPath,
          mediaTypeFolder,
          mediaWidth: media.width,
          mediaHeight: media.height,
        })
        posterFailed = !posterResult.success
      } catch (error) {
        console.error('Manual scene poster apply threw:', error)
        posterFailed = true
      }
    }

    await saveMediaValues(mediaId, vals, assignedItems)

    let markersImported = 0
    const settingsStore = useSettingsStore()
    if (markers.length) {
      try {
        const markerMetaId = Number(settingsStore.sceneScraperMarkerMetaId) || null
        markersImported = await applySelectedSceneMarkers({
          mediaId,
          markers,
          markerMetaId,
          allTags,
        })
      } catch (error) {
        console.error('Manual scene marker import failed:', error)
      }
    }

    // Re-read relations from DB so the card update matches what was persisted.
    let mediaTags: ItemTagRef[] | undefined
    let mediaValues: ItemValueRef[] | undefined
    try {
      const relations = await readMediaCardRelations(mediaId)
      mediaTags = relations.mediaTags
      mediaValues = relations.mediaValues
    } catch (error) {
      console.warn('Manual scene transfer saved, but card relations reload failed:', error)
    }

    if (sceneId) {
      void recordSceneIdentifications([{mediaId, status: 'matched', sceneId, method: 'manual'}])
    }

    return {
      success: true,
      mediaId,
      mediaName: typeof vals.name === 'string' ? vals.name : media.name,
      mediaBookmark: typeof vals.bookmark === 'string' || vals.bookmark == null
        ? (vals.bookmark as string | null)
        : media.bookmark ?? null,
      sceneTitle,
      markersImported,
      posterFailed,
      createdPerformers,
      createdStudios,
      mediaTags,
      mediaValues,
    }
  } catch (error) {
    console.error('Manual scene transfer failed:', error)
    const detail = error instanceof Error && error.message.trim()
      ? error.message.trim()
      : String(error || '').trim()
    return {
      success: false,
      mediaId,
      mediaName: media.name,
      sceneTitle,
      error: 'save_failed',
      errorDetail: detail || undefined,
    }
  }
}

export async function autoApplySceneToMedia({
  media,
  scene,
  assignedItems,
  allTags,
  mediaPath,
  mediaTypeFolder = 'videos',
  applyPoster = true,
}: {
  media: MediaItem
  scene: SceneScraperScene
  assignedItems: AssignedMeta[]
  allTags: Tag[]
  mediaPath: string
  mediaTypeFolder?: string
  applyPoster?: boolean
}): Promise<SceneAutoApplyResult> {
  const mediaId = Number(media.id)

  try {
    if (!hasSceneScraperMapping(assignedItems)) {
      return {
        success: false,
        mediaId,
        mediaName: media.name,
        error: 'no_config',
      }
    }

    const pinned = assignedItems.filter((item) => item.scraper) as ScraperPinnedItem[]
    const currentValues = await loadMediaValues(media, assignedItems)
    const settings = useSettingsStore()
    const transferFields = buildSceneTransferFields({
      scene,
      pinned,
      currentValues,
      tags: allTags,
      performerGender: settings.scraperPerformerGender,
    })
    const fields = settings.sceneAutoApplyOnlyEmpty === '0'
      ? applyTransferAllToFields(transferFields)
      : applyTransferToEmptyFields(transferFields, {
        placeholderNames: fileNameVariants(media),
      })

    const vals = {...currentValues}
    const {createdPerformers, createdStudios} = await applyTransferredFieldsToMediaValues({
      fields,
      vals,
      allTags,
      assignedItems,
      sceneStudio: scene.studio,
    })

    let posterFailed = false
    if (shouldApplyAutoPoster(settings.sceneAutoApplyPoster, applyPoster)) {
      const poster = pickBestSceneImage(scene.images)
      if (poster?.url) {
        try {
          const posterResult = await applyScenePosterToVideoThumb({
            url: poster.url,
            mediaId,
            mediaPath,
            mediaTypeFolder,
            mediaWidth: media.width,
            mediaHeight: media.height,
          })
          posterFailed = !posterResult.success
        } catch (error) {
          // Poster is best-effort — do not fail the whole scene apply.
          console.error('Scene poster apply threw:', error)
          posterFailed = true
        }
      }
    }

    await saveMediaValues(mediaId, vals, assignedItems)

    let markersImported = 0
    const settingsStore = useSettingsStore()
    if (settingsStore.sceneScraperImportMarkers === '1') {
      try {
        const markerMetaId = Number(settingsStore.sceneScraperMarkerMetaId) || null
        const markerResult = await applySceneMarkersFromTpdb({
          sceneId: scene.id,
          mediaId,
          markerMetaId,
        })
        markersImported = markerResult.imported
      } catch (error) {
        console.error('Scene marker import failed:', error)
      }
    }

    // Non-fatal: metadata is already saved; a name clash just leaves the file as is.
    let renamedPath: string | undefined
    if (isScraperRenameDefaultOn()) {
      const renamed = await renameMediaFromScraper(media, {
        title: scene.title,
        releaseDate: scene.release_date ?? scene.date,
        studio: scene.studio?.name,
        id: scene.id,
      })
      if (renamed.renamed) renamedPath = renamed.newPath
    }

    let mediaTags: ItemTagRef[] | undefined
    let mediaValues: ItemValueRef[] | undefined
    try {
      const relations = await readMediaCardRelations(mediaId)
      mediaTags = relations.mediaTags
      mediaValues = relations.mediaValues
    } catch (error) {
      console.warn('Scene apply saved, but card relations reload failed:', error)
    }

    return {
      success: true,
      mediaId,
      renamedPath,
      mediaName: typeof vals.name === 'string' ? vals.name : media.name,
      mediaBookmark: typeof vals.bookmark === 'string' || vals.bookmark == null
        ? (vals.bookmark as string | null)
        : media.bookmark ?? null,
      sceneTitle: scene.title,
      markersImported,
      posterFailed,
      createdPerformers,
      createdStudios,
      mediaTags,
      mediaValues,
    }
  } catch (error) {
    console.error('Scene auto-apply failed:', error)
    const detail = error instanceof Error && error.message.trim()
      ? error.message.trim()
      : String(error || '').trim()
    return {
      success: false,
      mediaId,
      mediaName: media.name,
      sceneTitle: scene.title,
      error: 'save_failed',
      errorDetail: detail || undefined,
    }
  }
}

/** Apply a scene the user picked in the review queue, with the same field mapping as auto-apply. */
export async function applySceneChoiceToMedia({
  media,
  scene,
  allTags,
  mediaPath,
  mediaTypeFolder = 'videos',
}: {
  media: MediaItem
  scene: SceneScraperScene
  allTags: Tag[]
  mediaPath: string
  mediaTypeFolder?: string
}): Promise<SceneAutoApplyResult> {
  const assignedItems = await loadAssignedMetaForMedia(media)
  return autoApplySceneToMedia({media, scene, assignedItems, allTags, mediaPath, mediaTypeFolder})
}

export async function matchAndAutoApplySceneToMedia({
  media,
  allTags,
  mediaPath,
  mediaTypeFolder = 'videos',
  applyPoster = true,
  requireExactOshash = true,
  autoApplyTextMatches = false,
  prefetchedFingerprintScenes,
}: {
  media: MediaItem
  allTags: Tag[]
  mediaPath: string
  mediaTypeFolder?: string
  applyPoster?: boolean
  requireExactOshash?: boolean
  /** Apply a file-name match without review when it is confident and clearly ahead. */
  autoApplyTextMatches?: boolean
  /**
   * Result of a batch fingerprint lookup: scenes = hit (no request needed), `[]` = confirmed
   * miss (go straight to the text search), undefined = unknown (ask the server as usual).
   */
  prefetchedFingerprintScenes?: SceneScraperScene[]
}): Promise<SceneAutoApplyResult> {
  const mediaId = Number(media.id)
  const assignedItems = await loadAssignedMetaForMedia(media)

  if (!hasSceneScraperMapping(assignedItems)) {
    return {
      success: false,
      mediaId,
      mediaName: media.name,
      error: 'no_config',
    }
  }

  let matchResult
  try {
    matchResult = prefetchedFingerprintScenes?.length
      ? {matchMethod: 'oshash' as const, data: prefetchedFingerprintScenes}
      : await matchScraperScenes({
        mediaId,
        query: buildSearchQuery(media),
        limit: 1,
        skipFingerprint: prefetchedFingerprintScenes?.length === 0,
      })
  } catch (error) {
    console.error('Scene match failed:', error)
    return {
      success: false,
      mediaId,
      mediaName: media.name,
      error: classifySceneMatchError(error),
    }
  }

  if (!(matchResult.data || []).length) {
    void recordSceneIdentifications([{mediaId, status: 'not_found'}])
    return {
      success: false,
      mediaId,
      mediaName: media.name,
      error: 'not_found',
    }
  }

  const decision = decideSceneAutoApply({
    response: matchResult,
    requireExactOshash,
    autoApplyTextMatches,
  })

  if (decision.kind === 'review') {
    return {
      success: false,
      mediaId,
      mediaName: media.name,
      error: 'needs_review',
      reviewCandidates: decision.candidates,
    }
  }

  if (decision.kind === 'no_match') {
    // Only weak candidates: nothing credible to apply, remember it so the file is not retried blindly.
    void recordSceneIdentifications([{mediaId, status: 'not_found'}])
    return {
      success: false,
      mediaId,
      mediaName: media.name,
      error: 'not_exact_match',
    }
  }

  const applied = await autoApplySceneToMedia({
    media,
    scene: decision.scene,
    assignedItems,
    allTags,
    mediaPath,
    mediaTypeFolder,
    applyPoster,
  })

  if (applied.success) {
    const isFingerprint = matchResult.matchMethod === 'oshash'
    void recordSceneIdentifications([{
      mediaId,
      status: 'matched',
      sceneId: decision.scene.id,
      method: isFingerprint ? 'oshash' : 'search',
      confidence: isFingerprint
        ? 1
        : matchResult.matches?.find((entry) => entry.sceneId === decision.scene.id)?.score ?? null,
    }])
  }

  return applied
}
