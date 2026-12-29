import type { FilterObject } from '../entities/filter'
import type { MediaItem } from '../entities/media'
import type { MediaType } from '../entities/media'
import type { Meta, Tag } from '../entities/meta'
import type { Playlist } from '../entities/playlist'
import type { Tab } from '../entities/tab'
import type { SavedFilter } from '../entities/filter'
import type { AssignedMeta } from '../entities/meta'
import type { ItemsGroupSummary } from '../itemsGroupBy'

export interface SettingEntry {
  option: string
  value: string
}

export interface MediaListResponseData {
  items?: MediaItem[]
  totalFiltered?: number
  totalFilesize?: number
  total?: number
  pages?: number
  page?: number
  limit?: number
  navigation?: MediaItem[]
  groups?: ItemsGroupSummary[]
}

export interface PageSettingData {
  page?: number
  limit?: number
  size?: number
  view?: number | string
  sortBy?: string
  sortDir?: string
  firstChar?: string
  filterId?: number
  query?: unknown
}

export interface PageSettingsRecord extends PageSettingData {
  [key: string]: unknown
}

export interface PageSettingWritePayload {
  data: PageSettingData
  query: {
    tagId?: number | null
    mediaTypeId?: number | null
    metaId?: number | null
    tabId?: number | null
  }
}

export interface HomeMediaResponse {
  continueWatching?: MediaItem[]
  favorites?: MediaItem[]
  topViews?: MediaItem[]
  inbox?: MediaItem[]
  items?: MediaItem[]
  [key: string]: unknown
}

export interface ApiBootstrapLists {
  mediaTypes: MediaType[]
  tags: Tag[]
  meta: Meta[]
  tabs: Tab[]
  playlists: Playlist[]
}

export interface ItemsListRequest {
  idsOnly?: boolean
  metaId?: number
  mediaTypeId?: number
  filters?: FilterObject[]
  filtersJoin?: 'and' | 'or'
  sortBy?: string
  direction?: string
  find_duplicates?: boolean
  duplicates_by?: string
  ids?: number[]
  includeNavigation?: boolean
  page?: number
  limit?: number
  skipTotals?: boolean
  /** Serialized group-by setting, e.g. `firstLetter` or `pinnedMeta:42`. */
  groupBy?: string
  /** Tag autocomplete / name+synonym search. */
  search?: string
  query?: string
  /** Filter tags by first letter (A-Z). */
  namePrefix?: string
  /** Filter tags by color (`#rrggbb`) or `none` (no color). */
  colorFilter?: string
}

export type ItemsPageListQuery = ItemsListRequest

export interface GetItemsFromDbEvent {
  ids?: Array<number | string | undefined>
  type: string
  /** Optional partial fields to apply immediately (before refetch). */
  patch?: Record<string, unknown>
}

export interface RemoveEntitiesPayload {
  ids: number[]
  type: string
}

export type RemoveEntitiesEvent =
  | RemoveEntitiesPayload
  | { detail: RemoveEntitiesPayload }

export interface SetItemsFiltersEvent {
  filters: FilterObject[]
}

export interface ViewImageEvent {
  src?: string
  path?: string
  name?: string
  [key: string]: unknown
}

export interface OpenTagsAddWithNamesEvent {
  names?: string[] | string
  metaId?: number
  title?: string
  /** When set, selected tags are created and assigned to these media (path re-parse). */
  mediaIds?: number[]
  [key: string]: unknown
}

export interface SavedFilterFindAllRequest {
  mediaTypeId?: number | null
  metaId?: number | null
  tagId?: number | null
  tabId?: number | null
}

export interface FilterRowInSavedFilter {
  filterRow?: FilterObject & Record<string, unknown>
}

export interface TagInFilterRow {
  tagId: number
}

export interface TagInTagEntry {
  metaId: number
  tagId: number
}

export interface ValueInTagEntry {
  metaId: number
  value: unknown
}

export interface PinnedMetaLink {
  metaId: number
  pinnedMetaId?: number
}

export interface MarkForVideo {
  id?: number
  type: string
  time: number
  end?: number | null
  mediaId?: number
  metaId?: number
  text?: string | null
  icon?: string | null
  name?: string
  meta?: { id?: number; icon?: string; [key: string]: unknown }
  tag?: { name?: string; color?: string; metaId?: number; [key: string]: unknown }
  [key: string]: unknown
}

export interface MarkClipItem {
  id: number
  markId: number
  path?: string
  name?: string
  basename?: string
  mediaTypeId?: number
  segmentStart: number
  segmentEnd: number
  time?: number
  [key: string]: unknown
}

export interface MarkClipsResponse {
  items: MarkClipItem[]
  count: number
}

export interface DynamicPlaylistSummary {
  id: number
  count?: number | null
  previewIds?: number[]
  [key: string]: unknown
}

export interface SavedFilterMediaResponse {
  items?: MediaItem[]
  count?: number
}

export interface SavedFilterSummaryResponse {
  count?: number
  previewIds?: number[]
}

export interface MediaIdsResponse {
  ids?: number[]
  totalFiltered?: number
  totalFilesize?: number
  navigation?: MediaItem[]
}

export interface LatestBackup {
  /** ISO time. */
  createdAt: string
  /** An automatic copy: it holds the database without pictures. */
  auto: boolean
}

export interface DatabaseSizesResponse {
  sizes?: Record<string, number>
  /** Number of .zip backups under each database folder. */
  backupCounts?: Record<string, number>
  /** The newest backup of each database that has one. */
  latestBackups?: Record<string, LatestBackup>
  /** Bytes of unused pages in each library database that compacting would give back. */
  reclaimable?: Record<string, number>
}

export interface CompactDatabaseResponse {
  /** Size of the database file before and after compacting, in bytes. */
  before: number
  after: number
}

export interface DuplicateDbResponse {
  database: {
    id: string
    name: string
    active: boolean
    createdAt: number
    icon?: string
  }
}

export interface BackupEntry {
  date: string
  size?: number | string
  name?: string
  path?: string
  /** An automatic copy of the database only (scheduled snapshot or pre-upgrade copy). */
  auto?: boolean
  /** A ZIP archive that holds only the database; restoring it keeps the current pictures and media. */
  databaseOnly?: boolean
  /** ISO time the backup was made (from its name, or the file time for names of unknown shape). */
  createdAt?: string
  /** A full ZIP backup, a scheduled or pre-operation snapshot, or the copy made before an upgrade. */
  kind?: 'manual' | 'snapshot' | 'pre-upgrade'
  /** Why a snapshot was taken: scheduled, purge, merge, restore, reset, import. */
  reason?: string
}

export interface MediaPathFile {
  id: number
  path?: string
  [key: string]: unknown
}

export interface AddMediaResponse {
  id?: number
  message?: string
  duplicate?: {
    parameter?: string
    path?: string
    id?: number
    [key: string]: unknown
  }
  [key: string]: unknown
}

export interface ParsePathTagEntry {
  mediaId: number
  path?: string
  tagId?: number
  metaId?: number
  [key: string]: unknown
}

export interface RemoveTagFromItemPayload {
  tagId: number
  mediaId?: number
  parentTagId?: number
}

export interface DeleteEntityOnePayload {
  id: number
  metaId?: number | null
  with_file?: boolean
  /** Skip Trash and hard-delete immediately (also used by Trash purge). */
  permanent?: boolean
  /** When true and media is a ZIP virtual path, delete all media from the same archive. */
  delete_zip_gallery?: boolean
  /** When true with delete_zip_gallery, also unlink the .zip archive file from disk. */
  delete_zip_file?: boolean
  path?: string | null
  type?: string | null
  [key: string]: unknown
}

export interface DeleteMediaManyPayload {
  ids: number[]
  with_file?: boolean
  /** Skip Trash and hard-delete immediately. */
  permanent?: boolean
}

export interface DeleteMediaManyResult {
  /** Rows deleted or moved to Trash. */
  deletedIds: number[]
  /** Ids that no longer exist in the library (nothing left to delete). */
  missingIds: number[]
  /** Ids whose permanent delete failed; they are still in the library. */
  failedIds: number[]
  softDeleted: boolean
}

export interface MergeTagsResult {
  survivor: {
    id: number
    name: string
    synonyms?: string | null
    metaId?: number | null
    [key: string]: unknown
  }
  deletedIds: number[]
  migrated: {
    mediaLinks: number
    nestedAsChild: number
    nestedAsParent: number
    nestedNameDeduped: number
    filterRows: number
    values: number
    marks: number
    tabs: number
    savedFilters: number
    pageSettings: number
  }
}

export interface MergeMediaResult {
  fileWarnings?: string[]
  unavailableCopyPaths?: string[]
  survivor: {
    id: number
    path?: string | null
    name?: string | null
    filesize?: number | null
    rating?: number | null
    mediaTypeId?: number | null
    [key: string]: unknown
  }
  deletedIds: number[]
  migrated: {
    tagLinks: number
    values: number
    marks: number
    playlists: number
  }
}

/** Progress of a running duplicate search; `total` is 0 while it is still unknown. */
export interface DuplicateSearchProgress {
  phase: 'loading' | 'comparing'
  done: number
  total: number
  startedAt: number
  updatedAt: number
}

export interface MediaDuplicateGroupsResult {
  groups: Array<{
    originalId?: number
    similarityItems?: import('../duplicateSimilarity').SimilarityItem[]
    similarity?: import('../duplicateSimilarity').SimilarityEvidence[]
    key: string
    itemIds: number[]
    confidence?: 'confident' | 'possible'
    matches?: Array<{
      ids: [number, number]
      confidence: 'confident' | 'possible'
      reason: 'grid' | 'tiles' | 'thumbnails' | 'thumbnailFrame'
      matchingTiles?: number
      thumbnailId?: number
      frameIndex?: number
    }>
  }>
}

export interface TagNameConflict {
  tagId: number
  name: string
  existingTagId: number
}

export interface UnassignedMediaTypeInfo {
  id: number
  name: string
}

export interface MoveTagsToCategoryResult {
  movedIds: number[]
  mergedIds: number[]
  targetMetaId: number
  survivors: Array<{
    id: number
    name: string
    synonyms?: string | null
    metaId?: number | null
    [key: string]: unknown
  }>
}

export interface MergeCategoriesResult {
  survivor: {
    id: number
    name?: string | null
    type?: string | null
    [key: string]: unknown
  }
  deletedIds: number[]
  autoMergedTagIds: number[]
  migrated: {
    tags: number
    mediaLinks: number
    nestedLinks: number
    filterRows: number
    filterRowTags: number
    tabs: number
    savedFilters: number
    pageSettings: number
    mediaTypeAssignments: number
    pinnedFields: number
    autoMergedTagPairs: number
  }
}

export interface WatchedFolderUpdatePayload {
  /** Replaces the media types watched in the folder. */
  types?: number[]
  path?: string
  name?: string
  watch?: boolean
  icon?: string | null
  excludedPaths?: string[]
  [key: string]: unknown
}

export interface WatchedFolderCreatePayload {
  folder: {
    path: string
    name?: string
    watch?: boolean
    icon?: string | null
    excludedPaths?: string[]
    [key: string]: unknown
  }
  types: number[]
  [key: string]: unknown
}

export interface VideoTimelineTaskPayload {
  id: number
  path?: string
  [key: string]: unknown
}

export interface EntityUpdatePayload {
  name?: string | null
  color?: string | null
  synonyms?: string | null
  rating?: number
  favorite?: number | boolean
  views?: number
  bookmark?: string | null
  country?: string | null
  viewedAt?: string
  silent?: boolean
  [key: string]: unknown
}

export interface FileExistsResponse {
  exists?: boolean
}

export interface ResolvePathResponse {
  exists?: boolean
}

export type { AssignedMeta, SavedFilter }
