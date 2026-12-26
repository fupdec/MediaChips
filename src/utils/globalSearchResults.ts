import {textMatchesGlobalSearchQuery} from '@/services/formatUtils'
import type {SettingsSearchItem} from '@/utils/settingsNavigation'
import type {MediaItem, Tag} from '@/types/stores'

/** Result model of the global search palette: grouping, ordering and the flat row list it renders. */

export type MatchedSearchTag = {
  id: number
  name: string
  metaId?: number | null
  matchSource?: 'name' | 'synonym' | 'bookmark' | 'both'
  matchedSynonyms?: string[]
  matchedBookmark?: string
}

export type GlobalSearchMedia = MediaItem & {
  matchSource?: 'name' | 'tag' | 'bookmark' | 'content' | 'both'
  matchedTags?: MatchedSearchTag[]
  matchedBookmark?: string
  matchedContent?: string
}

export type GlobalSearchTag = Tag & {
  matchSource?: 'name' | 'synonym' | 'bookmark' | 'both'
  matchedSynonyms?: string[]
  matchedBookmark?: string
}

export interface SearchGroup {
  data: Array<GlobalSearchMedia | GlobalSearchTag>
  name?: string
  icon?: string
  mediaTypeId?: number
  metaId?: number
  is_media: boolean
  group_id: string
  nextOffset?: number | null
  totalMatches?: number
  loadingMore?: boolean
}

export type FlatResultRow =
  | { kind: 'documentation'; item: SettingsSearchItem; id: string }
  | { kind: 'setting'; item: SettingsSearchItem; id: string }
  | { kind: 'section'; section: 'tags' | 'filtered' | 'settings' | 'documentation'; title: string; id: string }
  | { kind: 'header'; group: SearchGroup; id: string }
  | { kind: 'item'; group: SearchGroup; item: GlobalSearchMedia | GlobalSearchTag; id: string }
  | { kind: 'show-more'; group: SearchGroup; hiddenCount: number; id: string }

type Ordered = {id: number; name?: string; icon?: string}

export function groupByKey<T>(items: T[], key: keyof T): Record<string, T[]> {
  const grouped: Record<string, T[]> = {}
  for (const item of items) {
    const groupKey = String(item[key])
    ;(grouped[groupKey] ??= []).push(item)
  }
  return grouped
}

export function normalizeSearchMedia(
  items: Array<{
    id: number
    name?: string | null
    path?: string
    mediaTypeId?: number
    width?: number | null
    height?: number | null
    matchSource?: 'name' | 'tag' | 'bookmark' | 'content' | 'both'
    matchedBookmark?: string
    matchedContent?: string
    matchedTags?: MatchedSearchTag[]
  }>,
): GlobalSearchMedia[] {
  return items.map((item) => ({
    ...item,
    name: item.name ?? undefined,
    matchedBookmark: item.matchedBookmark || undefined,
    matchedContent: item.matchedContent || undefined,
    matchedTags: item.matchedTags?.length ? item.matchedTags : undefined,
  }))
}

export function normalizeSearchTags(
  items: Array<{
    id: number
    name?: string | null
    synonyms?: string | null
    metaId?: number | null
    matchSource?: 'name' | 'synonym' | 'bookmark' | 'both'
    matchedSynonyms?: string[]
    matchedBookmark?: string
  }>,
): GlobalSearchTag[] {
  return items.map((item) => ({
    ...item,
    name: item.name ?? undefined,
    synonyms: item.synonyms ?? undefined,
    metaId: item.metaId ?? undefined,
    matchedBookmark: item.matchedBookmark || undefined,
  }))
}

/** One group per media type; media of a type the library no longer has are dropped. */
export function buildMediaGroups<T extends Ordered>(
  data: GlobalSearchMedia[],
  mediaTypes: T[],
  typeName: (type: T) => string,
): SearchGroup[] {
  const grouped = groupByKey(data, 'mediaTypeId')
  return Object.keys(grouped).flatMap((id) => {
    const type = mediaTypes.find((item) => item.id === Number(id))
    if (!type) return []
    return [{
      data: grouped[id],
      name: typeName(type),
      icon: type.icon,
      mediaTypeId: type.id,
      is_media: true,
      group_id: `media-${type.id}`,
    }]
  })
}

/** One group per category (meta); tags of an unknown category are dropped. */
export function buildTagGroups(data: GlobalSearchTag[], metas: Ordered[]): SearchGroup[] {
  const grouped = groupByKey(data, 'metaId')
  return Object.keys(grouped).flatMap((metaId) => {
    const meta = metas.find((item) => item.id === Number(metaId))
    if (!meta) return []
    return [{
      data: grouped[metaId],
      name: meta.name,
      icon: meta.icon,
      metaId: meta.id,
      is_media: false,
      group_id: `meta-${meta.id}`,
    }]
  })
}

/** Match findIndex semantics: first duplicate wins and NaN never matches. */
function indexCatalogPositions(items: Ordered[]): Map<number, number> {
  const positions = new Map<number, number>()
  items.forEach((item, index) => {
    const id = item.id
    if (!Number.isNaN(id) && !positions.has(id)) positions.set(id, index)
  })
  return positions
}

/** Tag groups first, each kind in the library's own order of categories and media types. Sorts in place. */
export function sortGroups(groups: SearchGroup[], mediaTypes: Ordered[], metas: Ordered[]): SearchGroup[] {
  const mediaPositions = indexCatalogPositions(mediaTypes)
  const metaPositions = indexCatalogPositions(metas)
  return groups.sort((a, b) => {
    if (a.is_media !== b.is_media) return a.is_media ? 1 : -1
    if (a.is_media) {
      return (mediaPositions.get(a.mediaTypeId ?? NaN) ?? -1)
        - (mediaPositions.get(b.mediaTypeId ?? NaN) ?? -1)
    }
    return (metaPositions.get(a.metaId ?? NaN) ?? -1)
      - (metaPositions.get(b.metaId ?? NaN) ?? -1)
  })
}

/**
 * The rows of the result list. With pinned tags the list shows two sections (tags, then media filtered by the
 * pinned tags) and no settings or documentation; otherwise groups in their order, then settings and docs.
 */
export function buildFlatResults(input: {
  groups: SearchGroup[]
  sectioned: boolean
  visibleCount: (group: SearchGroup) => number
  settings: SettingsSearchItem[]
  documentation: SettingsSearchItem[]
  titles: Record<'tags' | 'filtered' | 'settings' | 'documentation', string>
}): FlatResultRow[] {
  const flat: FlatResultRow[] = []
  const appendGroup = (group: SearchGroup) => {
    flat.push({kind: 'header', group, id: `h-${group.group_id}`})
    const visibleCount = input.visibleCount(group)
    for (const item of group.data.slice(0, visibleCount)) {
      flat.push({kind: 'item', group, item, id: `${group.group_id}-${item.id}`})
    }
    const hiddenCount = group.data.length - visibleCount
    if (hiddenCount || group.nextOffset != null) {
      flat.push({kind: 'show-more', group, hiddenCount, id: `more-${group.group_id}`})
    }
  }

  if (input.sectioned) {
    const tagGroups = input.groups.filter((group) => !group.is_media)
    const mediaGroups = input.groups.filter((group) => group.is_media)
    if (tagGroups.length) {
      flat.push({kind: 'section', section: 'tags', title: input.titles.tags, id: 'section-tags'})
      tagGroups.forEach(appendGroup)
    }
    if (mediaGroups.length) {
      flat.push({kind: 'section', section: 'filtered', title: input.titles.filtered, id: 'section-filtered'})
      mediaGroups.forEach(appendGroup)
    }
    return flat
  }

  input.groups.forEach(appendGroup)
  if (input.settings.length) {
    flat.push({kind: 'section', section: 'settings', title: input.titles.settings, id: 'section-settings'})
    for (const item of input.settings) flat.push({kind: 'setting', item, id: `setting-${item.tab}-${item.section}`})
  }
  if (input.documentation.length) {
    flat.push({kind: 'section', section: 'documentation', title: input.titles.documentation, id: 'section-documentation'})
    for (const item of input.documentation) flat.push({kind: 'documentation', item, id: `doc-${item.section}`})
  }
  return flat
}

/** Rows the keyboard selection can land on. */
export function navigableRowIndices(rows: FlatResultRow[]): number[] {
  return rows.reduce<number[]>((indices, row, index) => {
    if (row.kind === 'item' || row.kind === 'setting' || row.kind === 'documentation' || row.kind === 'show-more') {
      indices.push(index)
    }
    return indices
  }, [])
}

/**
 * Where the keyboard selection goes when the list changes: it follows its row, or is dropped with it.
 * "Show more" keeps its place instead, where the first revealed item appears.
 */
export function selectionAfterUpdate(previous: FlatResultRow[], next: FlatResultRow[], index: number): number {
  const row = previous[index]
  if (!row) return -1
  if (row.kind === 'show-more') return index < next.length ? index : -1
  return next.findIndex((entry) => entry.id === row.id)
}

export function getMatchedSynonymsText(item: GlobalSearchTag): string {
  if (item.matchedSynonyms?.length) return item.matchedSynonyms.join(', ')
  if (item.matchSource === 'synonym' && item.synonyms) return item.synonyms
  return ''
}

export function getMatchedBookmarkText(item: GlobalSearchMedia | GlobalSearchTag): string {
  return item.matchedBookmark || ''
}

export function getMatchedContentText(item: GlobalSearchMedia | GlobalSearchTag): string {
  if (!('matchedContent' in item)) return ''
  const content = (item as GlobalSearchMedia).matchedContent
  return typeof content === 'string' ? content : ''
}

/** Tag chips the backend attached to a media result (matched by tag only or by name and tag). */
export function getMatchedTags(item: GlobalSearchMedia | GlobalSearchTag, isMedia: boolean): MatchedSearchTag[] {
  if (!isMedia) return []
  return (item as GlobalSearchMedia).matchedTags || []
}

/** The text a matched-tag chip shows: whichever of name, synonym or bookmark the query matched. */
export function matchedTagChipLabel(tag: MatchedSearchTag, query: string): string {
  if (!query) return tag.name
  if (textMatchesGlobalSearchQuery(tag.name, query)) return tag.name
  const synonym = tag.matchedSynonyms?.find((entry) => textMatchesGlobalSearchQuery(entry, query))
  if (synonym) return synonym
  if (tag.matchedBookmark && textMatchesGlobalSearchQuery(tag.matchedBookmark, query)) return tag.matchedBookmark
  if (tag.matchSource === 'synonym' && tag.matchedSynonyms?.[0]) return tag.matchedSynonyms[0]
  return tag.name
}

export function shouldShowMatchedSynonyms(item: GlobalSearchMedia | GlobalSearchTag, isMedia: boolean): boolean {
  if (isMedia) return false
  const tag = item as GlobalSearchTag
  return Boolean(tag.matchedSynonyms?.length || tag.matchSource === 'synonym')
}

export function shouldShowMatchedBookmark(item: GlobalSearchMedia | GlobalSearchTag): boolean {
  return Boolean(item.matchedBookmark)
}

export function shouldShowMatchedContent(item: GlobalSearchMedia | GlobalSearchTag): boolean {
  return Boolean(getMatchedContentText(item))
}
