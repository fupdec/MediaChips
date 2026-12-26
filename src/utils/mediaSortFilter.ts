import Cols from '../../app/configs/filter-cols'
import type { FilterObject } from '@/types/common'
import type { MediaType } from '@/types/media'
import type { AssignedMeta } from '@/types/stores'
import {
  getMediaTypeKey,
  isAudioMediaType,
  isComicMediaType,
  isImageMediaType,
  isTextMediaType,
  isVideoMediaType,
  matchesMediaTypeFilter,
} from '@/utils/mediaType'

export const SORTABLE_META_TYPES = new Set([
  'number',
  'rating',
  'date',
  'string',
  'boolean',
])

export const VIDEO_ONLY_FILTER_PARAMS = ['duration', 'time', 'bitrate', 'fps', 'codec']
export const AUDIO_ONLY_FILTER_PARAMS = ['duration', 'bitrate', 'codec']

export const MEDIA_SORT_PARAMS = [
  {param: 'path', icon: 'folder', textKey: 'filters.sort.path', types: ['media']},
  {
    param: 'name',
    icon: 'alphabetical-variant',
    textKey: 'filters.sort.name',
    types: ['media', 'tag'],
  },
  {param: 'rating', icon: 'star', textKey: 'filters.sort.rating', types: ['media', 'tag']},
  {
    param: 'createdAt',
    icon: 'calendar-plus',
    textKey: 'filters.sort.date_added',
    types: ['media', 'tag'],
  },
  {
    param: 'mediaCreatedAt',
    icon: 'calendar-star',
    textKey: 'filters.sort.media_created',
    types: ['media'],
  },
  {
    param: 'updatedAt',
    icon: 'calendar-edit',
    textKey: 'filters.sort.date_updated',
    types: ['media', 'tag'],
  },
  {
    param: 'viewedAt',
    icon: 'calendar-cursor',
    textKey: 'filters.sort.viewed_date',
    types: ['media', 'tag'],
  },
  {
    param: 'views',
    icon: 'eye',
    textKey: 'filters.sort.views',
    types: ['media', 'tag'],
  },
  {
    param: 'mediaCount',
    icon: 'link-variant',
    textKey: 'filters.sort.media_count',
    types: ['tag'],
  },
  {
    param: 'videoCount',
    icon: 'video-outline',
    textKey: 'filters.sort.video_count',
    types: ['tag'],
  },
  {
    param: 'imageCount',
    icon: 'image-outline',
    textKey: 'filters.sort.image_count',
    types: ['tag'],
  },
  {
    param: 'tagCount',
    icon: 'tag-multiple-outline',
    textKey: 'filters.sort.tag_count',
    types: ['media', 'tag'],
  },
  {param: 'filesize', icon: 'harddisk', textKey: 'filters.sort.filesize', types: ['media']},
  {
    param: 'duration',
    icon: 'clock-outline',
    textKey: 'filters.sort.duration',
    types: ['media'],
    media_types: ['video', 'audio'],
  },
  {
    param: 'bitrate',
    icon: 'filmstrip',
    textKey: 'filters.sort.bitrate',
    types: ['media'],
    media_types: ['video', 'audio'],
  },
  {
    param: 'fps',
    icon: 'filmstrip',
    textKey: 'filters.sort.framerate',
    types: ['media'],
    media_types: ['video'],
  },
  {
    param: 'codec',
    icon: 'filmstrip',
    textKey: 'filters.sort.codec',
    types: ['media'],
    media_types: ['video', 'audio'],
  },
  {
    param: 'width',
    icon: 'monitor-screenshot',
    textKey: 'filters.sort.width',
    types: ['media'],
    media_types: ['video', 'image'],
  },
  {
    param: 'height',
    icon: 'monitor-screenshot',
    textKey: 'filters.sort.height',
    types: ['media'],
    media_types: ['video', 'image'],
  },
  {
    param: 'series',
    icon: 'bookshelf',
    textKey: 'comics.series',
    types: ['media'],
    media_types: ['comic'],
  },
  {
    param: 'pageCount',
    icon: 'file-multiple-outline',
    textKey: 'comics.page_count',
    types: ['media'],
    media_types: ['comic'],
  },
  {
    param: 'comicYear',
    icon: 'calendar',
    textKey: 'comics.year',
    types: ['media'],
    media_types: ['comic'],
  },
  {
    param: 'comicReadAt',
    icon: 'calendar-check',
    textKey: 'comics.last_read',
    types: ['media'],
    media_types: ['comic'],
  },
  {
    param: 'shuffle',
    icon: 'shuffle-variant',
    textKey: 'filters.sort.shuffle',
    types: ['media', 'tag'],
  },
]

export function getSortParams(itemsType: string, mediaType: MediaType | null | undefined) {
  return MEDIA_SORT_PARAMS.filter((param) =>
    param.types.includes(itemsType) &&
    matchesMediaTypeFilter(param, mediaType)
  )
}

export interface AssignedSortParam {
  param: number
  icon: string
  text: string
  types: Array<'media' | 'tag'>
}

export function getAssignedSortParams(assigned: AssignedMeta[] = []): AssignedSortParam[] {
  const params: AssignedSortParam[] = []

  for (const item of assigned) {
    const meta = item.meta
    const metaId = meta?.id
    const metaType = meta?.type

    if (metaId == null || !metaType || !SORTABLE_META_TYPES.has(metaType)) {
      continue
    }

    params.push({
      param: Number(metaId),
      icon: meta.icon || 'tag',
      text: meta.name || '',
      types: ['media', 'tag'],
    })
  }

  return params
}

export function getAllSortParams(
  itemsType: string,
  mediaType: MediaType | null | undefined,
  assigned: AssignedMeta[] = [],
) {
  return [
    ...getSortParams(itemsType, mediaType),
    ...getAssignedSortParams(assigned),
  ]
}

export type SortParamItem = ReturnType<typeof getAllSortParams>[number]

export function isAssignedSortParam(param: SortParamItem): param is AssignedSortParam {
  return typeof param.param === 'number'
}

export function getSortParamLabel(
  param: SortParamItem,
  translate: (key: string) => string,
): string {
  if (isAssignedSortParam(param)) {
    return param.text || ''
  }

  return translate(param.textKey)
}

export interface SortGroupHeader {
  header: string
}

export interface SortGroupDivider {
  divider: true
}

export type SortGroupedItem = SortParamItem | SortGroupHeader | SortGroupDivider

const PRESET_META_SORT_PARAMS = new Set(['rating', 'createdAt', 'updatedAt', 'viewedAt', 'views'])
const FILE_SORT_PARAMS = new Set(['path', 'filesize'])
const VIDEO_SORT_PARAMS = new Set(['duration', 'bitrate', 'fps', 'codec', 'width', 'height'])
const AUDIO_SORT_PARAMS = new Set(['duration', 'bitrate', 'codec'])
const IMAGE_SORT_PARAMS = new Set(['width', 'height'])
const COMIC_SORT_PARAMS = new Set(['series', 'pageCount', 'comicYear', 'comicReadAt'])

/** Section order shared by the sort and group-by menus. */
export const SORT_GROUP_ORDER = [
  'Preset meta',
  'Pinned meta',
  'File',
  'Tag',
  'Video',
  'Image',
  'Audio',
  'Comic',
  'Other',
] as const

export function getSortParamGroup(
  param: SortParamItem,
  itemsType: string,
  mediaType: MediaType | null | undefined,
) {
  if (typeof param.param === 'number') {
    return 'Pinned meta'
  }

  const key = String(param.param)
  if (key === 'shuffle') return 'Other'
  if (PRESET_META_SORT_PARAMS.has(key)) return 'Preset meta'
  if (FILE_SORT_PARAMS.has(key)) return 'File'
  if (
    key === 'tagCount'
    || key === 'mediaCount'
    || key === 'assignmentCount'
    || key === 'videoCount'
    || key === 'numberOfVideos'
    || key === 'imageCount'
    || key === 'numberOfImages'
  ) {
    return 'Tag'
  }
  if (key === 'name') return itemsType === 'tag' ? 'Tag' : 'File'

  if (IMAGE_SORT_PARAMS.has(key) && isImageMediaType(mediaType)) {
    return 'Image'
  }
  if (AUDIO_SORT_PARAMS.has(key) && isAudioMediaType(mediaType)) {
    return 'Audio'
  }
  if (COMIC_SORT_PARAMS.has(key)) {
    return 'Comic'
  }
  if (VIDEO_SORT_PARAMS.has(key)) {
    return 'Video'
  }

  return 'Other'
}

export function isSortGroupHeader(item: unknown): item is SortGroupHeader {
  return typeof item === 'object' && item !== null && 'header' in item
}

export function isSortGroupDivider(item: unknown): item is SortGroupDivider {
  return typeof item === 'object' && item !== null && 'divider' in item
}

export function isSortParamItem(item: unknown): item is SortParamItem {
  return typeof item === 'object' && item !== null && 'param' in item
}

export function buildGroupedSortItems(
  params: SortParamItem[],
  itemsType: string,
  mediaType: MediaType | null | undefined,
): SortGroupedItem[] {
  const grouped = new Map<string, SortParamItem[]>()

  for (const param of params) {
    const group = getSortParamGroup(param, itemsType, mediaType)
    const items = grouped.get(group) || []
    items.push(param)
    grouped.set(group, items)
  }

  const result: SortGroupedItem[] = []

  for (const group of SORT_GROUP_ORDER) {
    const items = grouped.get(group)
    if (!items?.length) continue

    result.push({header: group})
    result.push(...items)
    result.push({divider: true})
    grouped.delete(group)
  }

  for (const [group, items] of grouped) {
    if (!items.length) continue
    result.push({header: group})
    result.push(...items)
    result.push({divider: true})
  }

  if (result.length) {
    result.pop()
  }

  return result
}

export function normalizeSortBy(
  sortBy: unknown,
  itemsType: string,
  mediaType: MediaType | null | undefined,
  fallback = 'createdAt',
  assigned: AssignedMeta[] = [],
) {
  if (sortBy === 'shuffle') return sortBy

  const normalized = sortBy == null ? '' : String(sortBy)
  const allowed = getAllSortParams(itemsType, mediaType, assigned).map((param) => String(param.param))
  return allowed.includes(normalized) ? normalized : fallback
}

export function getAllowedFilterParams(itemsType: string, mediaType: MediaType | null | undefined) {
  const params = new Set()

  for (const item of Cols.standart || []) {
    params.add(item.param)
  }

  if (itemsType === 'media') {
    for (const item of Cols.media || []) {
      params.add(item.param)
    }
    if (isVideoMediaType(mediaType)) {
      for (const item of Cols.video || []) {
        params.add(item.param)
      }
    }
    if (isImageMediaType(mediaType)) {
      for (const item of Cols.image || []) {
        params.add(item.param)
      }
    }
    if (isAudioMediaType(mediaType)) {
      for (const item of Cols.audio || []) {
        params.add(item.param)
      }
    }
    if (isComicMediaType(mediaType)) {
      for (const item of Cols.comic || []) {
        params.add(item.param)
      }
    }
  } else if (itemsType === 'tag') {
    for (const item of Cols.metaTag || []) {
      params.add(item.param)
    }
  }

  return params
}

export function isFilterParamAllowed(
  param: unknown,
  itemsType: string,
  mediaType: MediaType | null | undefined,
) {
  if (typeof param === 'number') return true
  return getAllowedFilterParams(itemsType, mediaType).has(param)
}

export function sanitizeFiltersForMediaType(
  filters: FilterObject[],
  itemsType: string,
  mediaType: MediaType | null | undefined,
) {
  return filters.map((filter: FilterObject) => {
    if (filter.lock) return filter
    if (!isFilterParamAllowed(filter.param, itemsType, mediaType)) {
      return {...filter, active: false}
    }
    return filter
  })
}

export type DuplicateMenuMode = {
  value: string
  labelKey: string
  icon: string
}

/** Modes available for the current media type (review dialog / app-bar menu). */
export function getDuplicateMenuModes(
  mediaType: MediaType | null | undefined,
  {scene = false}: {scene?: boolean} = {},
): DuplicateMenuMode[] {
  if (isImageMediaType(mediaType)) {
    return [
      {value: 'path', labelKey: 'filters.duplicates_menu_path', icon: 'mdi-folder'},
      {value: 'filesize', labelKey: 'filters.duplicates_menu_filesize', icon: 'mdi-harddisk'},
    ]
  }
  if (isVideoMediaType(mediaType)) {
    return [
      {value: 'fingerprint', labelKey: 'filters.duplicates_menu_fingerprint', icon: 'mdi-fingerprint'},
      {value: 'visualHash', labelKey: 'filters.duplicates_menu_visual', icon: 'mdi-view-grid-outline'},
      // Needs scene lookups on record, so only offered where the adult plugin is on.
      ...(scene ? [{value: 'scene', labelKey: 'filters.duplicates_menu_scene', icon: 'mdi-movie-search-outline'}] : []),
      {value: 'filesize', labelKey: 'filters.duplicates_menu_filesize', icon: 'mdi-harddisk'},
      {value: 'path', labelKey: 'filters.duplicates_menu_path', icon: 'mdi-folder'},
    ]
  }
  if (isAudioMediaType(mediaType) || isComicMediaType(mediaType)) {
    return [
      {value: 'fingerprint', labelKey: 'filters.duplicates_menu_fingerprint', icon: 'mdi-fingerprint'},
      {value: 'filesize', labelKey: 'filters.duplicates_menu_filesize', icon: 'mdi-harddisk'},
      {value: 'path', labelKey: 'filters.duplicates_menu_path', icon: 'mdi-folder'},
    ]
  }
  // Text and any other media types.
  return [
    {value: 'path', labelKey: 'filters.duplicates_menu_path', icon: 'mdi-folder'},
    {value: 'filesize', labelKey: 'filters.duplicates_menu_filesize', icon: 'mdi-harddisk'},
  ]
}

export function getDuplicatesGroupKey(
  mediaType: MediaType | null | undefined,
  override?: string | null,
) {
  if (override) return override
  if (isImageMediaType(mediaType) || isTextMediaType(mediaType)) return 'path'
  if (isAudioMediaType(mediaType) || isVideoMediaType(mediaType) || isComicMediaType(mediaType)) return 'fingerprint'
  return 'filesize'
}

export function isDuplicateModeActive(
  mediaType: MediaType | null | undefined,
  mode: string,
  override?: string | null,
) {
  const current = getDuplicatesGroupKey(mediaType, override)
  if (mode === 'visualHash') {
    return current === 'visualHash' || current === 'visual' || current === 'visualHashNear'
  }
  if (mode === 'fingerprint') {
    return current === 'fingerprint' || current === 'oshash'
  }
  return current === mode
}

export function getDuplicatesModeLabelKey(
  mediaType: MediaType | null | undefined,
  override?: string | null,
  options: {withinFilter?: boolean} = {},
) {
  const key = getDuplicatesGroupKey(mediaType, override)
  const within = Boolean(options.withinFilter)
  if (key === 'similarity') return 'duplicateSimilarity.title'
  if (key === 'visualHash' || key === 'visual' || key === 'visualHashNear') {
    return within
      ? 'filters.show_only_duplicates_by_visual_within_filter'
      : 'filters.show_only_duplicates_by_visual'
  }
  if (key === 'scene') {
    return within
      ? 'filters.show_only_duplicates_by_scene_within_filter'
      : 'filters.show_only_duplicates_by_scene'
  }
  if (key === 'path') {
    return within
      ? 'filters.show_only_duplicates_by_path_within_filter'
      : 'filters.show_only_duplicates_by_path'
  }
  if (key === 'filesize') {
    return within
      ? 'filters.show_only_duplicates_by_filesize_within_filter'
      : 'filters.show_only_duplicates_by_filesize'
  }
  return within
    ? 'filters.show_only_duplicates_by_fingerprint_within_filter'
    : 'filters.show_only_duplicates_by_fingerprint'
}

export function getMediaTypeKeyFromId(mediaTypes: MediaType[] | null | undefined, mediaTypeId: unknown) {
  const mediaType = mediaTypes?.find((item) => item.id === Number(mediaTypeId))
  return getMediaTypeKey(mediaType)
}
