import type {CloudMediaMetadataSnapshot} from '@shared/cloudAccounts'
import type { AxiosRequestConfig } from 'axios'
import { apiClient } from '../apiClient'
import {
  API_ROUTES,
  apiEntity,
  apiMark,
  apiMarksForVideo,
  apiMediaNumberOfMediaWithTag,
  apiVideoMetadata,
} from '@shared/api/routes'
import type {
  ItemsListRequest,
  MediaListResponseData,
  DeleteEntityOnePayload,
  DeleteMediaManyPayload,
  DeleteMediaManyResult,
  EntityUpdatePayload,
  MarkForVideo,
  MediaDuplicateGroupsResult,
  DuplicateSearchProgress,
  MergeMediaResult,
} from '@shared/api/responses'
import type {
  MarkClipsRequestPayload,
  MarkItemsRequestPayload,
  MediaDuplicateGroupsPayload,
  MediaIdsRequestPayload,
  MediaPathUpdatePayload,
  MergeMediaPayload,
  VideoMetadataUpdatePayload,
} from '@shared/api/payloads'
import {
  parseMark,
  parseMarkClipsResponse,
  parseMarksForVideo,
  parseMediaCountWithTag,
  parseMediaCountsWithTags,
  parseMediaIdsResponse,
  parseMediaListResponse,
  parseMediaFolderBrowseResponse,
  parseVideoMetadata,
} from '@shared/schemas'
import { validated } from './validate'
import type {MediaRelinkCandidate, MediaRelinkInput} from '@shared/mediaRelink'
import type {DetachCopiesQuery, DetachCopiesPreview, DetachCopiesResult} from '@shared/mediaCopiesBulk'

export type MediaFolderBrowseRequest = {
  path?: string | null
  mediaTypeId?: number | null
}

export type BulkJobSnapshot = {
  id: string; kind: string; status: 'running' | 'stopping' | 'stopped' | 'completed'
  total: number; processed: number; doneIds: number[]; failedIds: number[]
  doneCount: number; failedCount: number; remaining: number
}

export type MediaSelectionStats = {
  count: number; filesize: number; missing: number; unknownSize: number
  /** Selected cards with several linked file copies; trashing them removes every copy. */
  multiCopyCards: number
  /** Detach prefixes of the remote sources among those copies (e.g. `gdrive://`). */
  multiCopyRemotePrefixes: string[]
}

export const mediaApi = {
  getCloudMediaMetadata(ids: number[], config?: AxiosRequestConfig) {
    return apiClient.post<{items: CloudMediaMetadataSnapshot[]}>('/api/cloud-accounts/metadata/snapshot', {ids}, config)
  },
  /** Asks the server to hold NAS probes and previews for `ms` while the user scrolls. */
  holdRemoteBackgroundWork(ms: number) {
    return apiClient.post<void>('/api/cloud-accounts/metadata/hold', {ms}, {timeout: 5_000})
  },
  previewMediaRelink(body: {id: number; oldPath: string; newPath: string} | {oldRoot: string; newRoot: string}) {
    return apiClient.post<{candidates: MediaRelinkCandidate[]}>('/api/Media/relink/preview', body)
  },

  applyMediaRelinks(matches: MediaRelinkInput[]) {
    return apiClient.post<{updated: number}>('/api/Media/relink/apply', {matches})
  },
  previewDetachCopies(body: DetachCopiesQuery) {
    return apiClient.post<DetachCopiesPreview>('/api/Media/copies-bulk/detach/preview', body)
  },
  applyDetachCopies(body: DetachCopiesQuery & {expectedCopies: number}) {
    return apiClient.post<DetachCopiesResult>('/api/Media/copies-bulk/detach/apply', body)
  },
  getCatalogSources() {
    return apiClient.get<Array<{value: string; name: string}>>('/api/Media/catalogSources')
  },
  getMediaItems(body: ItemsListRequest) {
    return apiClient.post<MediaListResponseData>(API_ROUTES.mediaItems, body).then((res) => ({
      ...res,
      data: validated(parseMediaListResponse, res.data),
    }))
  },

  folderBrowse(body: MediaFolderBrowseRequest = {}) {
    return apiClient.post(API_ROUTES.mediaFolderBrowse, body).then((res) => ({
      ...res,
      data: validated(parseMediaFolderBrowseResponse, res.data),
    }))
  },

  postItemsList(url: string, body: ItemsListRequest, config?: AxiosRequestConfig) {
    return apiClient.post<MediaListResponseData>(url, body, config).then((res) => ({
      ...res,
      data: validated(parseMediaListResponse, res.data),
    }))
  },

  updateEntity(model: string, id: number, data: EntityUpdatePayload) {
    return apiClient.put(apiEntity(model, id), data)
  },

  createMark(mark: MarkForVideo) {
    return apiClient.post(API_ROUTES.mark, mark).then((res) => ({
      ...res,
      data: validated(parseMark, res.data),
    }))
  },

  getMarkIds(body: MarkItemsRequestPayload) {
    return apiClient.post<{ids: number[]}>(API_ROUTES.mark + '/ids', body)
  },

  bulkEditMarks(body: import('@shared/bulkMarks').BulkMarksRequest) {
    return apiClient.post(API_ROUTES.mark + '/bulk-edit', body)
  },

  updateMark(id: number, mark: Partial<MarkForVideo>) {
    return apiClient.put(apiMark(id), mark).then((res) => ({
      ...res,
      data: validated(parseMark, res.data),
    }))
  },

  deleteMark(id: number, options: {permanent?: boolean} = {}) {
    return apiClient.delete(apiMark(id), {
      data: options.permanent ? {permanent: true} : undefined,
      params: options.permanent ? {permanent: '1'} : undefined,
    })
  },

  listMarkTrash(params?: {limit?: number; offset?: number}) {
    return apiClient.get<{
      items: Array<{
        kind: 'mark'
        id: number
        name: string | null
        deletedAt: string
        metaId?: number | null
        mediaId?: number | null
      }>
      count: number
      retentionDays: number
    }>(API_ROUTES.markTrashList, {params})
  },

  restoreMarkTrash(body: {ids: number[]}) {
    return apiClient.post<{restoredIds: number[]}>(API_ROUTES.markTrashRestore, body)
  },

  purgeMarkTrash(body: {ids: number[]}) {
    return apiClient.post<{deletedIds: number[]}>(API_ROUTES.markTrashPurge, body)
  },

  purgeExpiredMarkTrash() {
    return apiClient.post<{deletedIds: number[]}>(API_ROUTES.markTrashPurgeExpired, {})
  },

  updateVideoMetadata(id: number, data: VideoMetadataUpdatePayload) {
    return apiClient.put(apiVideoMetadata(id), data)
  },

  updateMediaPath(body: MediaPathUpdatePayload) {
    return apiClient.post(API_ROUTES.mediaUpdatePath, body)
  },

  deleteMediaOne(body: DeleteEntityOnePayload) {
    return apiClient.post(API_ROUTES.mediaDeleteOne, body)
  },

  deleteMediaMany(body: DeleteMediaManyPayload) {
    return apiClient.post<DeleteMediaManyResult>(API_ROUTES.mediaDeleteMany, body)
  },

  startMediaDeleteJob(body: DeleteMediaManyPayload) {
    return apiClient.post<BulkJobSnapshot>('/api/Media/deleteJob/start', body)
  },

  /** Follow, stop and resume it with the media delete job calls below: job ids are shared. */
  startEntityDeleteJob(type: 'Tag' | 'Mark' | 'Playlist' | 'SavedFilter', body: {ids: number[]; permanent: boolean}) {
    return apiClient.post<BulkJobSnapshot>(`/api/${type}/deleteJob/start`, body)
  },

  /** withIds: false returns counters only, without the done/failed id lists. */
  getMediaDeleteJob(id: string, opts: {withIds?: boolean} = {}) {
    return apiClient.post<BulkJobSnapshot>('/api/Media/deleteJob/status', {id, with_ids: opts.withIds})
  },

  stopMediaDeleteJob(id: string) {
    return apiClient.post<BulkJobSnapshot>('/api/Media/deleteJob/stop', {id})
  },

  resumeMediaDeleteJob(id: string) {
    return apiClient.post<BulkJobSnapshot>('/api/Media/deleteJob/resume', {id})
  },

  listMediaTrash(params?: {limit?: number; offset?: number}) {
    return apiClient.get<{
      items: Array<{
        id: number
        name: string | null
        basename: string | null
        path: string | null
        originalPath: string | null
        mediaTypeId: number | null
        deletedAt: string
        purgeFile: boolean
        filesize: number | null
      }>
      count: number
      retentionDays: number
    }>(API_ROUTES.mediaTrashList, {params})
  },

  restoreMediaTrash(body: {ids: number[]}) {
    return apiClient.post<{restoredIds: number[]}>(API_ROUTES.mediaTrashRestore, body)
  },

  purgeMediaTrash(body: {ids: number[]}) {
    return apiClient.post<{deletedIds: number[]}>(API_ROUTES.mediaTrashPurge, body)
  },

  purgeExpiredMediaTrash() {
    return apiClient.post<{deletedIds: number[]}>(API_ROUTES.mediaTrashPurgeExpired, {})
  },

  getMediaSelectionStats(ids: number[], config?: AxiosRequestConfig) {
    return apiClient.post<MediaSelectionStats>('/api/Media/selection-stats', {ids}, config)
  },

  /** Count and size of everything a filter matches, computed on the server. */
  getMediaFilterSelectionStats(filter: Record<string, unknown>, config?: AxiosRequestConfig) {
    return apiClient.post<MediaSelectionStats>('/api/Media/selection-stats', {filter}, config)
  },

  getMediaBasics(body: { ids: number[] }) {
    return apiClient.post<MediaListResponseData>(API_ROUTES.mediaBasics, body).then((res) => ({
      ...res,
      data: validated(parseMediaListResponse, res.data),
    }))
  },

  getMediaIds(body: MediaIdsRequestPayload) {
    return apiClient.post(API_ROUTES.mediaIds, body).then((res) => ({
      ...res,
      data: validated(parseMediaIdsResponse, res.data),
    }))
  },

  getMediaPosition(id: number, body: MediaIdsRequestPayload) {
    return apiClient.post<{index: number}>(`/api/Media/${id}/position`, body)
  },

  getMediaById(id: number) {
    return apiClient.get(`/api/Media/${id}`)
  },

  similarByVisual(body: {seedId: number, limit?: number}) {
    return apiClient.post<{
      seedId: number
      hasVisualHash: boolean
      ids: number[]
    }>(API_ROUTES.mediaSimilarByVisual, body)
  },

  suggestTagsFromSimilar(body: {
    method?: 'visual' | 'clip'
    seedId?: number
    mediaIds?: number[]
    neighborLimit?: number
    tagLimit?: number
    minCount?: number
    apply?: boolean
  }) {
    return apiClient.post<{
      mediaId?: number
      hasVisualHash?: boolean
      neighborCount?: number
      suggestions?: Array<{tagId: number; metaId: number; name: string; count: number; neighborIds?: number[]}>
      neighbors?: Array<{id: number; name: string}>
      applied?: number
      items?: Array<{
        mediaId: number
        hasVisualHash: boolean
        neighborCount: number
        suggestions: Array<{tagId: number; metaId: number; name: string; count: number}>
        applied: number
      }>
      suggested?: number
    }>(API_ROUTES.mediaSuggestTagsFromSimilar, body)
  },

  similarMarkerMoments(tagId: number, rejected: string[]) {
    return apiClient.post<{
      markCount: number
      seedCount: number
      indexedCount: number
      modelStatus: string
      hits: Array<{id: number; time: number; markId?: number}>
    }>(API_ROUTES.mediaSimilarMarkerMoments, {tagId, rejected})
  },

  semanticSearch(body: {query: string, mediaTypeId?: number | null, limit?: number, locale?: string | null}) {
    return apiClient.post<{
      ids: number[]
      hits?: Array<{id: number; tileIndex: number | null; time: number | null}>
      seekableCount?: number
      missingEmbeddingsCount: number
      indexedCount?: number
      previewCandidatesCount?: number
      modelStatus?: string
      originalQuery?: string
      searchQuery?: string
      translated?: boolean
      sourceLang?: string | null
      error?: string
    }>(API_ROUTES.mediaSemanticSearch, body)
  },

  similarByClip(body: {seedId: number, limit?: number}) {
    return apiClient.post<{
      seedId: number
      hasEmbedding: boolean
      seedTileCount: number
      ids: number[]
    }>(API_ROUTES.mediaSimilarByClip, body)
  },

  /** CLIP + tags hybrid (Home Similar ranking) for a fixed seed. */
  similarHybrid(body: {seedId: number, limit?: number}) {
    return apiClient.post<{
      seedId: number
      hasSignals: boolean
      hasEmbedding: boolean
      hasTags: boolean
      ids: number[]
      hits?: Array<{
        id: number
        score: number
        signals?: Partial<Record<'clip' | 'tags', number>>
        tileIndex?: number | null
      }>
    }>(API_ROUTES.mediaSimilarHybrid, body)
  },

  mergeMedia(body: MergeMediaPayload) {
    return apiClient.post<MergeMediaResult>(API_ROUTES.mediaMerge, body, {timeout: 30 * 60_000})
  },

  getMediaDuplicateGroupsProgress(id: string, signal?: AbortSignal) {
    return apiClient.get<{progress: DuplicateSearchProgress | null}>(API_ROUTES.mediaDuplicateGroupsProgress, {params: {id}, signal})
  },

  getMediaDuplicateGroups(body: MediaDuplicateGroupsPayload, signal?: AbortSignal) {
    return apiClient.post<MediaDuplicateGroupsResult>(API_ROUTES.mediaDuplicateGroups, body, {signal})
  },

  getMarksForVideo(id: number) {
    return apiClient.get(apiMarksForVideo(id)).then((res) => ({
      ...res,
      data: validated(parseMarksForVideo, res.data),
    }))
  },

  getVideoMetadata(id: number) {
    return apiClient.get(apiVideoMetadata(id)).then((res) => ({
      ...res,
      data: validated(parseVideoMetadata, res.data),
    }))
  },

  postMarkItems(body: MarkItemsRequestPayload, config?: AxiosRequestConfig) {
    return apiClient.post<MediaListResponseData>(API_ROUTES.markItems, body, config).then((res) => ({
      ...res,
      data: validated(parseMediaListResponse, res.data),
    }))
  },

  getMarkClips(body: MarkClipsRequestPayload) {
    return apiClient.post(API_ROUTES.markClips, body).then((res) => ({
      ...res,
      data: validated(parseMarkClipsResponse, res.data),
    }))
  },

  /** Counts for many tags in one request (tag grid cards). */
  getMediaCountsWithTags(tagIds: number[]) {
    return apiClient.post(API_ROUTES.mediaNumberOfMediaWithTags, {tagIds}).then((res) => ({
      ...res,
      data: validated(parseMediaCountsWithTags, res.data),
    }))
  },

  getMediaCountWithTag(tagId: number) {
    return apiClient.get(apiMediaNumberOfMediaWithTag(tagId)).then((res) => ({
      ...res,
      data: validated(parseMediaCountWithTag, res.data),
    }))
  },

  deleteEntityOne(type: string, body: DeleteEntityOnePayload) {
    return apiClient.post(`/api/${type}/deleteOne`, body)
  },
}
