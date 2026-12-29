import {
  MEDIA_TYPE_VIDEO,
  MEDIA_TYPE_IMAGE,
  MEDIA_TYPE_AUDIO,
  MEDIA_TYPE_TEXT,
  MEDIA_TYPE_COMIC,
  type MediaType,
  type MediaTypeFilterParam,
} from '@/types/media'

export {
  MEDIA_TYPE_VIDEO,
  MEDIA_TYPE_IMAGE,
  MEDIA_TYPE_AUDIO,
  MEDIA_TYPE_TEXT,
  MEDIA_TYPE_COMIC,
}

import {
  getMediaTypeKey,
  normalizeMediaTypeKey,
  isManagedMediaType,
  findBuiltInMediaTypeByKind,
  type MediaKind,
} from '@shared/mediaKinds'
export * from '@shared/mediaKinds'

/** Same icons as the built-in sections have by default. */
export const MEDIA_KIND_ICONS: Record<MediaKind, string> = {
  video: 'video-outline',
  image: 'image-outline',
  audio: 'music',
  text: 'sticker-text-outline',
  comic: 'book-open-page-variant-outline',
  file: 'file-outline',
}

export const isVideoMediaType = (mediaType: MediaType | null | undefined): boolean =>
  getMediaTypeKey(mediaType) === MEDIA_TYPE_VIDEO

export const isImageMediaType = (mediaType: MediaType | null | undefined): boolean =>
  getMediaTypeKey(mediaType) === MEDIA_TYPE_IMAGE

export const isAudioMediaType = (mediaType: MediaType | null | undefined): boolean =>
  getMediaTypeKey(mediaType) === MEDIA_TYPE_AUDIO

const AUDIO_EXTENSIONS = new Set([
  '.mp3', '.wav', '.flac', '.ogg', '.m4a', '.aac', '.opus', '.wma',
])

export const isAudioFilePath = (filePath: string | null | undefined): boolean => {
  if (!filePath) return false
  const ext = String(filePath).slice(String(filePath).lastIndexOf('.')).toLowerCase()
  return AUDIO_EXTENSIONS.has(ext)
}

export const isTextMediaType = (mediaType: MediaType | null | undefined): boolean =>
  getMediaTypeKey(mediaType) === MEDIA_TYPE_TEXT

export const isComicMediaType = (mediaType: MediaType | null | undefined): boolean =>
  getMediaTypeKey(mediaType) === MEDIA_TYPE_COMIC

export const isFileMediaType = (mediaType: MediaType | null | undefined): boolean =>
  getMediaTypeKey(mediaType) === 'file'

export type MediaPlaceholderKind = 'image' | 'video' | 'audio' | 'comic' | 'file'

/** Missing-picture tile of a media card; texts draw their own icon. */
export function getMediaPlaceholderKind(mediaType: MediaType | null | undefined): MediaPlaceholderKind | null {
  if (isImageMediaType(mediaType)) return 'image'
  if (isAudioMediaType(mediaType)) return 'audio'
  if (isComicMediaType(mediaType)) return 'comic'
  if (isFileMediaType(mediaType)) return 'file'
  if (isTextMediaType(mediaType)) return null
  return 'video'
}

/** Card picture ratio picked for a custom section; null keeps the ratio of its kind. */
export function getCustomImageAspect(mediaType: MediaType | null | undefined): number | null {
  if (!mediaType?.custom) return null
  const ratio = Number(mediaType.imageAspectRatio)
  return Number.isFinite(ratio) && ratio > 0 ? ratio : null
}

export const findMediaTypeById = (mediaTypes: MediaType[] | null | undefined, id: unknown): MediaType | null => {
  if (!mediaTypes?.length || id == null) return null
  return mediaTypes.find(item => item.id === Number(id)) || null
}

export const getCurrentMediaType = (
  mediaTypes: MediaType[] | null | undefined,
  mediaTypeId: unknown,
): MediaType | null => findMediaTypeById(mediaTypes, mediaTypeId)

export function getDefaultVideoType(rows: MediaType[] | null | undefined) {
  return findBuiltInMediaTypeByKind(rows, 'video') ?? rows?.find(isVideoMediaType)
}

export const getDefaultMediaTypeId = (mediaTypes: MediaType[] | null | undefined): number | null => {
  const videoType = getDefaultVideoType(mediaTypes)
  return videoType?.id ?? mediaTypes?.[0]?.id ?? null
}

export const parseMediaTypeExtensions = (extensions: string | null | undefined): string[] =>
  String(extensions || '')
    .split(',')
    .map((ext) => ext.trim().toLowerCase())
    .filter(Boolean)

/** Extensions as people type them (`.PDF`, `jpg, png`) -> unique lowercase names without the dot. */
export const normalizeExtensionInput = (values: string[]): string[] =>
  [...new Set(values
    .flatMap(value => String(value).split(/[\s,;]+/))
    .map(ext => ext.replace(/^[*.]+/, '').toLowerCase())
    .filter(Boolean))]

export const buildExtensionPathRegex = (extensions: string | null | undefined): string => {
  const parts = parseMediaTypeExtensions(extensions)
  if (!parts.length) return '$^'
  return `.${parts.join('$|.')}$`
}

export const inferMediaTypeFromPaths = (
  paths: string[],
  mediaTypes: MediaType[] | null | undefined,
): MediaType | null => {
  const candidates = (mediaTypes || []).filter((item) => !item.hidden)
  if (!candidates.length || !paths.length) return null

  // Keep candidate order for ties and count each extension only once per type.
  const typeIdsByExtension = new Map<string, number[]>()
  for (const mediaType of candidates) {
    for (const ext of new Set(parseMediaTypeExtensions(mediaType.extensions))) {
      const ids = typeIdsByExtension.get(ext) ?? []
      ids.push(mediaType.id)
      typeIdsByExtension.set(ext, ids)
    }
  }
  const matchCounts = new Map<number, number>()

  for (const filePath of paths) {
    const ext = String(filePath).split('.').pop()?.toLowerCase()
    if (!ext) continue

    for (const id of typeIdsByExtension.get(ext) || []) {
      matchCounts.set(id, (matchCounts.get(id) || 0) + 1)
    }
  }

  if (!matchCounts.size) return null

  let bestId = 0
  let bestCount = 0
  for (const [id, count] of matchCounts) {
    if (count > bestCount) {
      bestCount = count
      bestId = id
    }
  }

  return candidates.find((item) => item.id === bestId) || null
}

export const getMediaDeleteAssetFolder = (mediaType: MediaType | null | undefined): string | null => {
  const key = getMediaTypeKey(mediaType)
  if (key === MEDIA_TYPE_VIDEO) return 'videos'
  if (key === MEDIA_TYPE_IMAGE) return 'images'
  if (key === MEDIA_TYPE_AUDIO) return 'audios'
  if (key === MEDIA_TYPE_TEXT) return 'texts'
  if (key === MEDIA_TYPE_COMIC) return 'comics'
  return null
}

export const mediaTypeMatches = (
  mediaType: MediaType | null | undefined,
  allowedTypes: string[] = [],
): boolean => {
  if (!allowedTypes?.length) return true
  const key = getMediaTypeKey(mediaType)
  return allowedTypes.some(type => normalizeMediaTypeKey(type) === key)
}

export const matchesMediaTypeFilter = (
  param: MediaTypeFilterParam,
  mediaType: MediaType | null | undefined,
): boolean => {
  if (param.media_types?.length) {
    return mediaTypeMatches(mediaType, param.media_types)
  }

  if (param.media_type_id?.length) {
    return param.media_type_id.includes(Number(mediaType?.id))
  }

  return true
}

// Match the sidebar for older rows without an explicit position and for ties.
function compareMediaOrder(a: MediaType, b: MediaType) {
  return (a.order ?? Infinity) - (b.order ?? Infinity) || a.id - b.id
}

export function getMenuOrderedMediaTypes(mediaTypes: MediaType[] | null | undefined): MediaType[] {
  return [...(mediaTypes || [])]
    .filter(item => !item.hidden)
    .sort(compareMediaOrder)
}

/** All managed types including hidden (for choose-library-folder imports). */
export function getManagedMediaTypesIncludingHidden(
  mediaTypes: MediaType[] | null | undefined,
): MediaType[] {
  return [...(mediaTypes || [])]
    .filter(isManagedMediaType)
    .sort(compareMediaOrder)
}

/**
 * Empty/omitted `selectedIds` → visible managed types (normal Add media).
 * Explicit `selectedIds` may include hidden managed types (choose-library-folder).
 */
export function resolveTargetMediaTypesForAdding(
  mediaTypes: MediaType[] | null | undefined,
  selectedIds: number[] | null | undefined,
): MediaType[] {
  if (!selectedIds?.length) {
    return getMenuOrderedMediaTypes(mediaTypes).filter(isManagedMediaType)
  }
  const idSet = new Set(selectedIds.map(Number).filter((id) => Number.isFinite(id)))
  return getManagedMediaTypesIncludingHidden(mediaTypes)
    .filter((item) => idSet.has(Number(item.id)))
}

export function combineMediaTypeExtensions(mediaTypes: MediaType[]): string {
  const parts = new Set<string>()
  for (const mediaType of mediaTypes) {
    for (const ext of parseMediaTypeExtensions(mediaType.extensions)) {
      parts.add(ext)
    }
  }
  return [...parts].join(',')
}

function extensionOwners(mediaTypes: MediaType[]) {
  const extToType = new Map<string, MediaType>()
  for (const mediaType of [...mediaTypes].sort(compareMediaOrder)) {
    for (const ext of parseMediaTypeExtensions(mediaType.extensions)) {
      if (!extToType.has(ext)) extToType.set(ext, mediaType)
    }
  }

  return extToType
}

// Bulk import scans each section separately. Give each extension to just one scan.
export function resolveImportExtensions(mediaTypes: MediaType[]) {
  const owners = extensionOwners(mediaTypes)
  const extensionsById = new Map<number, string>()
  for (const [ext, {id}] of owners) {
    const previous = extensionsById.get(id)
    extensionsById.set(id, previous ? previous + ',' + ext : ext)
  }
  const zipOwner = owners.get('zip')
  const expandZips = zipOwner ? isImageMediaType(zipOwner) : mediaTypes.some(isImageMediaType)
  return {extensionsById, expandZips}
}

/** Assign each path to the first matching media type (by menu order). */
export function bucketFilesByMediaType(
  files: string[],
  mediaTypes: MediaType[],
): Map<number, string[]> {
  const extToType = extensionOwners(mediaTypes)
  const buckets = new Map<number, string[]>()
  for (const mediaType of mediaTypes) {
    buckets.set(Number(mediaType.id), [])
  }

  for (const filePath of files) {
    const ext = String(filePath).split('.').pop()?.toLowerCase()
    if (!ext) continue
    const mediaType = extToType.get(ext)
    if (!mediaType) continue
    buckets.get(Number(mediaType.id))?.push(filePath)
  }

  return buckets
}

export function sortByMenuMediaTypeOrder<T>(
  items: T[],
  mediaTypes: MediaType[] | null | undefined,
  getMediaTypeId: (item: T) => unknown = (item) => (
    (item as { mediaType?: MediaType; mediaTypeId?: number }).mediaType?.id
    ?? (item as { mediaTypeId?: number }).mediaTypeId
  ),
): T[] {
  const orderById = new Map(
    getMenuOrderedMediaTypes(mediaTypes).map((mediaType, index) => [mediaType.id, index]),
  )

  return [...items].sort((a, b) => {
    const aOrder = orderById.get(Number(getMediaTypeId(a))) ?? Number.MAX_SAFE_INTEGER
    const bOrder = orderById.get(Number(getMediaTypeId(b))) ?? Number.MAX_SAFE_INTEGER
    return aOrder - bOrder
  })
}
