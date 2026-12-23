import {chunkIds} from '@/utils/trashBatches'
import { apiClient } from '../apiClient'
import type {OpenverseImage, TagPhoto, TagPhotoSource} from '@shared/tagPhotos'
import type {TagCrop, TagImageSlot, TagImageSlotInfo} from '@shared/tagCover'
import type {GalleryKind, GalleryListItem, GallerySort} from '@shared/galleries'
import {
  API_ROUTES,
  apiChipRecipeCatalogFile,
  apiLibraryProfileSuggest,
  apiEntity,
  apiItemTagsEndpoint,
  apiItemTagsEndpointDelete,
  apiMediaType,
  apiMeta,
  apiMetaInMediaTypeByMediaType,
  apiMetaInMediaTypeByMeta,
  apiMetaInMediaTypeDelete,
  apiMetaSetting,
  apiPinnedMetaByMeta,
  apiPinnedMetaByPinned,
  apiPinnedMetaDelete,
  apiRemoveTagFromItem,
  apiTagCooccurring,
  apiTagAssignmentCounts,
  apiTagsInMedia,
  apiTagsInFolder,
  apiTagsInTag,
  apiValuesInMedia,
  apiValuesInTag,
} from '@shared/api/routes'
import type {ChipRecipe, ChipRecipeCatalog} from '@shared/chipRecipe'
import {parseChipRecipe, parseChipRecipeCatalog} from '@shared/schemas/chipRecipe'
import type { Meta, Tag, MarkFilterMeta, MetaWritePayload } from '@shared/entities/meta'
import type {
  CreateTagPayload,
  CreateTagsInMediaOnePayload,
  CreateTagsInTagOnePayload,
  DuplicateCategoryPayload,
  DuplicateTagPayload,
  MediaTypeWritePayload,
  MergeTagsPayload,
  MergeCategoriesPayload,
  MetaAssignmentOrderPayload,
  MetaAssignmentUpdatePayload,
  MoveTagsToCategoryPayload,
  ParsePathTagsPayload,
  PinChildMetaPayload,
  PinMetaAssignmentPayload,
  PostTagItemsPayload,
} from '@shared/api/payloads'
import type {
  MergeTagsResult,
  MergeCategoriesResult,
  MoveTagsToCategoryResult,
  RemoveTagFromItemPayload,
} from '@shared/api/responses'
import {
  parseAssignedMetaList,
  parseMeta,
  parseMediaType,
  parseMetaInMediaTypeAssignments,
  parseMetaInMediaTypeRows,
  parsePinnedChildMetaAssignments,
  parsePinnedMetaLinks,
  parseTagInTagEntries,
  parseTagItemsResponse,
  parseMetaList,
  parseMetaSetting,
  parsePathTagEntries,
  parseTag,
  parseTags,
  parseTagAssignmentCounts,
  parseTagsInMediaCreateOne,
  parseTagThumbsResponse,
  parseValueInTagEntries,
} from '@shared/schemas'
import { validated } from './validate'

export const metaApi = {
  getMetaById(id: number) {
    return apiClient.get(apiMeta(id)).then((res) => ({
      ...res,
      data: validated(parseMeta, res.data),
    }))
  },

  getMetaSetting(id: number) {
    return apiClient.get(apiMetaSetting(id)).then((res) => ({
      ...res,
      data: validated(parseMetaSetting, res.data),
    }))
  },

  getMediaTypeById(id: number) {
    return apiClient.get(apiMediaType(id)).then((res) => ({
      ...res,
      data: validated(parseMediaType, res.data),
    }))
  },

  getAssignedMetaForMeta(metaId: number) {
    return apiClient.get(apiMetaInMediaTypeByMeta(metaId)).then((res) => ({
      ...res,
      data: validated(parseMetaInMediaTypeAssignments, res.data),
    }))
  },

  getAssignedMetaForMediaType(mediaTypeId: number) {
    return apiClient.get(apiMetaInMediaTypeByMediaType(mediaTypeId)).then((res) => ({
      ...res,
      data: validated(parseMetaInMediaTypeRows, res.data),
    }))
  },

  getPinnedChildMeta(metaId: number) {
    return apiClient.get(apiPinnedMetaByMeta(metaId)).then((res) => ({
      ...res,
      data: validated(parsePinnedChildMetaAssignments, res.data),
    }))
  },

  getPinnedParentMeta(pinnedMetaId: number) {
    return apiClient.get(apiPinnedMetaByPinned(pinnedMetaId)).then((res) => ({
      ...res,
      data: validated(parsePinnedMetaLinks, res.data),
    }))
  },

  pinMetaToMediaType(body: PinMetaAssignmentPayload) {
    return apiClient.post(API_ROUTES.metaInMediaType, body)
  },

  unpinMetaFromMediaType(metaId: number, mediaTypeId: number) {
    return apiClient.delete(apiMetaInMediaTypeDelete(mediaTypeId, metaId))
  },

  updateMetaInMediaTypeOrder(metaId: number, mediaTypeId: number, order: number) {
    const body: MetaAssignmentOrderPayload = {
      metaId,
      mediaTypeId,
      data: { order },
    }
    return apiClient.put(API_ROUTES.metaInMediaType, body)
  },

  pinChildMeta(body: PinChildMetaPayload) {
    return apiClient.post(API_ROUTES.pinnedMeta, body)
  },

  unpinChildMeta(metaId: number, pinnedMetaId: number) {
    return apiClient.delete(apiPinnedMetaDelete(pinnedMetaId, metaId))
  },

  updateChildMetaOrder(metaId: number, pinnedMetaId: number, order: number) {
    const body: MetaAssignmentOrderPayload = {
      metaId,
      pinnedMetaId,
      data: { order },
    }
    return apiClient.put(API_ROUTES.pinnedMeta, body)
  },

  getTagsInTag(tagId: number) {
    return apiClient.get(apiTagsInTag(tagId)).then((res) => ({
      ...res,
      data: validated(parseTagInTagEntries, res.data),
    }))
  },

  getTagCooccurring(tagId: number, mediaTypeId?: number | null) {
    return apiClient.get(apiTagCooccurring(tagId, mediaTypeId)).then((res) => ({
      ...res,
      data: (Array.isArray(res.data) ? res.data : []) as Array<{
        id: number
        name: string
        metaId: number
        color: string | null
      }>,
    }))
  },

  getTagAssignmentCounts(tagId: number) {
    return apiClient.get(apiTagAssignmentCounts(tagId)).then((res) => ({
      ...res,
      data: validated(parseTagAssignmentCounts, res.data),
    }))
  },

  getValuesInTag(tagId: number) {
    return apiClient.get(apiValuesInTag(tagId)).then((res) => ({
      ...res,
      data: validated(parseValueInTagEntries, res.data),
    }))
  },

  getTagsInMedia(mediaId: number) {
    return apiClient.get(apiTagsInMedia(mediaId)).then((res) => ({
      ...res,
      data: validated(parseTagInTagEntries, res.data),
    }))
  },

  getTagsInFolder(folderPath: string) {
    return apiClient.get(apiTagsInFolder(folderPath)).then((res) => ({
      ...res,
      data: validated(parseTagInTagEntries, res.data),
    }))
  },

  getTagsInFoldersByPaths(paths: string[]) {
    return apiClient.post(API_ROUTES.tagsInFolderByPaths, {paths}).then((res) => ({
      ...res,
      data: (res.data || {}) as Record<string, ReturnType<typeof parseTagInTagEntries>>,
    }))
  },

  listFolderTags() {
    return apiClient.get(API_ROUTES.tagsInFolderList).then((res) => ({
      ...res,
      data: (Array.isArray(res.data) ? res.data : []) as Array<{
        id: number
        path: string
        tags: Array<{
          tagId: number
          metaId: number
          folderId?: number
          tag?: {id?: number; name?: string; color?: string | null} | null
        }>
      }>,
    }))
  },

  clearFolderTags(path: string) {
    return apiClient.post(API_ROUTES.tagsInFolderClearAll, {path})
  },

  createTagsInFolderOne(body: {path: string; tagId: number; metaId: number}) {
    return apiClient.post(API_ROUTES.tagsInFolderCreateOne, body)
  },

  postTagsInFolder(body: Array<{path: string; tagId: number; metaId: number}>) {
    return apiClient.post(API_ROUTES.tagsInFolder, body)
  },

  replaceFolderTagsForMeta(body: {path: string; metaId: number; tagIds: number[]}) {
    return apiClient.post(API_ROUTES.tagsInFolderReplaceForMeta, body)
  },

  deleteFolderTag(body: {path: string; tagId: number}) {
    return apiClient.post(`${API_ROUTES.tagsInFolder}/deleteFromFolder`, body)
  },

  deleteFolderTagsByMeta(body: {path: string; metaId: number}) {
    return apiClient.post(`${API_ROUTES.tagsInFolder}/deleteAllTagsByMetaId`, body)
  },

  remapFolderPaths(body: {find: string; replace: string}) {
    return apiClient.post(API_ROUTES.tagsInFolderRemapPaths, body)
  },

  getValuesInMedia(mediaId: number) {
    return apiClient.get(apiValuesInMedia(mediaId)).then((res) => ({
      ...res,
      data: validated(parseValueInTagEntries, res.data),
    }))
  },

  deleteItemTags(endpoint: string, itemId: number) {
    return apiClient.delete(apiItemTagsEndpointDelete(endpoint, itemId))
  },

  postItemTags(endpoint: string, tags: unknown[]) {
    return apiClient.post(apiItemTagsEndpoint(endpoint), tags)
  },

  deleteItemValues(endpoint: string, itemId: number) {
    return apiClient.delete(apiItemTagsEndpointDelete(endpoint, itemId))
  },

  postItemValues(endpoint: string, values: unknown[]) {
    return apiClient.post(apiItemTagsEndpoint(endpoint), values)
  },

  removeTagFromItem(type: string, body: RemoveTagFromItemPayload) {
    return apiClient.post(apiRemoveTagFromItem(type), body)
  },

  parsePathTags(body: ParsePathTagsPayload) {
    return apiClient.post(API_ROUTES.taskParsePathTags, body).then((res) => ({
      ...res,
      data: validated(parsePathTagEntries, res.data),
    }))
  },

  parseLibraryTagsStatus() {
    return apiClient.get(API_ROUTES.taskParseLibraryTagsStatus)
  },

  applyParseLibraryTags(body: {
    assignments: Array<{
      mediaId: number
      metaId: number
      tagId?: number
      tagName?: string
      willCreate?: boolean
    }>
  }) {
    return apiClient.post(API_ROUTES.taskApplyParseLibraryTags, body)
  },

  postTagSortedIds(body: {metaId: number; sortBy?: string; direction?: 'asc' | 'desc'}) {
    return apiClient.post<{ids?: unknown}>(API_ROUTES.tagSortedIds, body).then((res) => ({
      ...res,
      data: {
        ids: Array.isArray(res.data?.ids)
          ? res.data.ids.map((id) => Number(id)).filter((id) => Number.isFinite(id))
          : [],
      },
    }))
  },

  /** Saved-sort tag order for several categories; `null` = no usable saved sort. */
  postTagCategoryOrders(metaIds: number[]) {
    return apiClient.post<{orders?: unknown}>(API_ROUTES.tagCategoryOrders, {metaIds}).then((res) => {
      const raw = res.data?.orders && typeof res.data.orders === 'object' ? res.data.orders as Record<string, unknown> : {}
      const orders: Record<number, number[] | null> = {}
      for (const [key, value] of Object.entries(raw)) {
        const metaId = Number(key)
        if (!Number.isFinite(metaId)) continue
        orders[metaId] = Array.isArray(value)
          ? value.map((id) => Number(id)).filter((id) => Number.isFinite(id))
          : null
      }
      return {...res, data: {orders}}
    })
  },

  postTagItems(body: PostTagItemsPayload) {
    return apiClient.post(`${API_ROUTES.tag}/items`, body).then((res) => ({
      ...res,
      data: validated(parseTagItemsResponse, res.data),
    }))
  },

  createTagsInMediaOne(body: CreateTagsInMediaOnePayload) {
    return apiClient.post(API_ROUTES.tagsInMediaCreateOne, body).then((res) => ({
      ...res,
      data: validated(parseTagsInMediaCreateOne, res.data),
    }))
  },

  createTagsInTagOne(body: CreateTagsInTagOnePayload) {
    return apiClient.post(API_ROUTES.tagsInTagCreateOne, body).then((res) => ({
      ...res,
      data: Array.isArray(res.data) ? res.data as [unknown, boolean?] : res.data,
    }))
  },

  postTagsInMedia(body: unknown[]) {
    return apiClient.post(API_ROUTES.tagsInMedia, body)
  },

  postTagsInTag(body: CreateTagsInTagOnePayload[]) {
    return apiClient.post(API_ROUTES.tagsInTag, body)
  },

  createTags(body: CreateTagPayload[], options?: {onTrashNameConflict?: 'restore' | 'purge' | 'create'}) {
    return apiClient.post<Tag[]>(API_ROUTES.tag, body, {
      params: options?.onTrashNameConflict
        ? {onTrashNameConflict: options.onTrashNameConflict}
        : undefined,
    }).then((res) => ({
      ...res,
      data: validated(parseTags, res.data),
    }))
  },

  mergeTags(body: MergeTagsPayload) {
    return apiClient.post<MergeTagsResult>(API_ROUTES.tagMerge, body)
  },

  moveTagsToCategory(body: MoveTagsToCategoryPayload) {
    return apiClient.post<MoveTagsToCategoryResult>(API_ROUTES.tagMoveToCategory, body)
  },

  mergeCategories(body: MergeCategoriesPayload) {
    return apiClient.post<MergeCategoriesResult>(API_ROUTES.metaMergeCategories, body)
  },

  duplicateMeta(body: DuplicateCategoryPayload) {
    return apiClient.post<{
      meta: Meta
      copied: {mediaTypeAssignments: number; pinnedFields: number}
    }>(API_ROUTES.metaDuplicate, body).then((res) => ({
      ...res,
      data: {
        ...res.data,
        meta: validated(parseMeta, res.data?.meta),
      },
    }))
  },

  duplicateTag(body: DuplicateTagPayload) {
    return apiClient.post<{
      tag: Tag
      copied: {values: number; nestedLinks: number; images: number}
    }>(API_ROUTES.tagDuplicate, body).then((res) => ({
      ...res,
      data: {
        ...res.data,
        tag: validated(parseTag, res.data?.tag),
      },
    }))
  },

  getTagById(id: number) {
    return apiClient.get(apiEntity('tag', id)).then((res) => ({
      ...res,
      data: validated(parseTag, res.data),
    }))
  },

  createMeta(body: MetaWritePayload) {
    return apiClient.post(API_ROUTES.meta, body).then((res) => ({
      ...res,
      data: validated(parseMeta, res.data),
    }))
  },

  exportChipRecipe(body: {
    metaIds?: number[]
    name: string
    id?: string
    description?: string
    author?: string
    category?: string
    sfw?: boolean
    includeTags?: boolean
  }) {
    return apiClient.post(API_ROUTES.metaExportChipRecipe, body).then((res) => ({
      ...res,
      data: validated(parseChipRecipe, res.data) as ChipRecipe,
    }))
  },

  previewChipRecipe(recipe: ChipRecipe) {
    return apiClient.post(API_ROUTES.metaPreviewChipRecipe, {recipe})
  },

  importChipRecipe(recipe: ChipRecipe) {
    return apiClient.post(API_ROUTES.metaImportChipRecipe, {recipe})
  },

  getChipRecipeCatalog() {
    return apiClient.get(API_ROUTES.metaChipRecipeCatalog).then((res) => {
      const data = res.data as ChipRecipeCatalog & {
        baseUrl?: string
        catalogUrl?: string
        discord?: {discordUrl?: string; filenameExample?: string; shareHint?: string}
      }
      const catalog = parseChipRecipeCatalog({
        updatedAt: data.updatedAt,
        recipes: data.recipes,
      })
      return {
        ...res,
        data: {
          ...catalog,
          baseUrl: data.baseUrl,
          catalogUrl: data.catalogUrl,
          discord: data.discord,
        },
      }
    })
  },

  getChipRecipeCatalogFile(relativePath: string) {
    return apiClient.get(apiChipRecipeCatalogFile(relativePath)).then((res) => ({
      ...res,
      data: validated(parseChipRecipe, res.data) as ChipRecipe,
    }))
  },

  getLibraryProfileSuggest(params?: {
    sourceHint?: string
    adultUiAvailable?: boolean
    addedCount?: number
  }) {
    return apiClient.get(apiLibraryProfileSuggest(params))
  },

  updateMeta(id: number, data: MetaWritePayload) {
    return apiClient.put<Meta>(apiMeta(id), data)
  },

  deleteMeta(id: number) {
    return apiClient.delete(apiMeta(id))
  },

  getAllMetaInMediaType(params?: Record<string, unknown>) {
    return apiClient.get(API_ROUTES.metaInMediaType, { params }).then((res) => ({
      ...res,
      data: validated(parseAssignedMetaList, res.data),
    }))
  },

  getAllPinnedMeta(params?: Record<string, unknown>) {
    return apiClient.get(API_ROUTES.pinnedMeta, { params }).then((res) => ({
      ...res,
      data: validated(parseAssignedMetaList, res.data),
    }))
  },

  getMarkFilterMetas() {
    return apiClient.get(API_ROUTES.markFilterMetas).then((res) => ({
      ...res,
      data: validated(parseMetaList, res.data) as MarkFilterMeta[],
    }))
  },

  updatePinnedMetaAssignment(body: MetaAssignmentUpdatePayload) {
    return apiClient.put(API_ROUTES.pinnedMeta, body)
  },

  updateMetaInMediaTypeAssignment(body: MetaAssignmentUpdatePayload) {
    return apiClient.put(API_ROUTES.metaInMediaType, body)
  },

  createMediaType(body: MediaTypeWritePayload) {
    return apiClient.post(API_ROUTES.mediaType, body).then((res) => ({
      ...res,
      data: validated(parseMediaType, res.data),
    }))
  },

  deleteMediaType(id: number) {
    return apiClient.delete(apiMediaType(id))
  },

  updateMediaType(id: number, data: MediaTypeWritePayload) {
    return apiClient.put(apiMediaType(id), data)
  },

  /** `detect: 'untagged'` also finds performers for scanned galleries that have none yet. */
  syncGalleries(body: {detect?: 'new' | 'untagged'} = {}) {
    return apiClient.post<{created: number; updated: number; removed: number; linked: number}>(`${API_ROUTES.gallery}/sync`, body)
  },

  listGalleries(params: {tagId?: number; q?: string; sort?: GallerySort; kind?: GalleryKind; favorite?: boolean; limit?: number; offset?: number} = {}) {
    return apiClient.get<{items: GalleryListItem[]; total: number}>(API_ROUTES.gallery, {
      params: {...params, favorite: params.favorite ? '1' : undefined},
    })
  },

  listGalleryCandidates(params: {q?: string; tagId?: number; limit?: number; offset?: number} = {}) {
    return apiClient.get<{items: Array<{id: number; path: string}>; total: number}>(
      `${API_ROUTES.gallery}/candidates`,
      {params},
    )
  },

  createGallery(body: {title: string; mediaIds?: number[]; tagIds?: number[]}) {
    return apiClient.post<{gallery: GalleryListItem}>(API_ROUTES.gallery, body)
  },

  createGalleryFromTag(tagId: number, title?: string) {
    return apiClient.post<{gallery: GalleryListItem}>(`${API_ROUTES.gallery}/from-tag`, {tagId, title})
  },

  /** Sent in parts: the server accepts up to 5000 ids per request. */
  async addGalleryImages(id: number, mediaIds: number[], applyTags = false) {
    const send = (ids: number[]) => apiClient.post<{added: number; tagged: number; gallery: GalleryListItem}>(`${API_ROUTES.gallery}/${id}/images`, {mediaIds: ids, applyTags})
    const [first = [], ...rest] = chunkIds(mediaIds, 2000)
    const response = await send(first)
    for (const ids of rest) {
      const {data} = await send(ids)
      response.data = {added: response.data.added + data.added, tagged: response.data.tagged + data.tagged, gallery: data.gallery}
    }
    return response
  },

  reorderGalleryImages(id: number, mediaIds: number[]) {
    return apiClient.post<{gallery: GalleryListItem}>(`${API_ROUTES.gallery}/${id}/images/reorder`, {mediaIds})
  },

  removeGalleryImages(id: number, mediaIds: number[]) {
    return apiClient.post<{removed: number; gallery: GalleryListItem}>(`${API_ROUTES.gallery}/${id}/images/remove`, {mediaIds})
  },

  getGallery(id: number) {
    return apiClient.get<{gallery: GalleryListItem}>(`${API_ROUTES.gallery}/${id}`)
  },

  updateGallery(id: number, body: {
    title?: string
    date?: string | null
    details?: string | null
    rating?: number
    favorite?: boolean
    coverMediaId?: number | null
  }) {
    return apiClient.put<{gallery: GalleryListItem}>(`${API_ROUTES.gallery}/${id}`, body)
  },

  deleteGallery(id: number) {
    return apiClient.delete(`${API_ROUTES.gallery}/${id}`)
  },

  listGalleryImages(id: number, params: {limit?: number; offset?: number} = {}) {
    return apiClient.get<{images: Array<{mediaId: number; path: string; sortOrder: number}>; total: number}>(
      `${API_ROUTES.gallery}/${id}/images`,
      {params},
    )
  },

  setGalleryTags(id: number, tagIds: number[], applyToImages = false) {
    return apiClient.put<{tagged: number; gallery: GalleryListItem}>(`${API_ROUTES.gallery}/${id}/tags`, {tagIds, applyToImages})
  },

  applyGalleryTags(id: number) {
    return apiClient.post<{tagged: number}>(`${API_ROUTES.gallery}/${id}/apply-tags`)
  },

  listTagImageSlots(tagId: number) {
    return apiClient.get<{slots: TagImageSlotInfo[]}>(`${API_ROUTES.tag}/${tagId}/images`)
  },

  /** Makes the main image, avatar or header from a photo of the tag, or from a new picture (added to the photos). */
  setTagImageSlot(
    tagId: number,
    slot: TagImageSlot,
    body: {photoId?: number; url?: string; image?: string; source?: TagPhotoSource; crop?: TagCrop | null},
  ) {
    return apiClient.put<{slot: TagImageSlotInfo; photoId: number; created: boolean}>(`${API_ROUTES.tag}/${tagId}/images/${slot}`, body)
  },

  clearTagImageSlot(tagId: number, slot: TagImageSlot) {
    return apiClient.delete(`${API_ROUTES.tag}/${tagId}/images/${slot}`)
  },

  searchOpenverseImages(query: string, page = 1) {
    return apiClient.get<{results: OpenverseImage[]; hasNext: boolean}>(`${API_ROUTES.tag}/openverse/search`, {params: {query, page}})
  },

  importOpenverseImage(tagId: number, imageId: string) {
    return apiClient.post<{photo: TagPhoto}>(`${API_ROUTES.tag}/${tagId}/photos/openverse`, {imageId})
  },

  listTagPhotos(tagId: number) {
    return apiClient.get<{photos: TagPhoto[]}>(`${API_ROUTES.tag}/${tagId}/photos`)
  },

  addTagPhoto(tagId: number, body: {url?: string; image?: string; source?: TagPhotoSource}) {
    return apiClient.post<{photo: TagPhoto}>(`${API_ROUTES.tag}/${tagId}/photos`, body)
  },

  /** Sent in parts: the server accepts up to 500 ids per request. */
  async addTagPhotosFromLibrary(tagId: number, mediaIds: number[]) {
    const send = (ids: number[]) => apiClient.post<{added: TagPhoto[]; duplicates: number; skipped: number; limitReached: boolean}>(
      `${API_ROUTES.tag}/${tagId}/photos/from-library`,
      {mediaIds: ids},
    )
    const [first = [], ...rest] = chunkIds(mediaIds)
    const response = await send(first)
    for (const ids of rest) {
      if (response.data.limitReached) break
      const {data} = await send(ids)
      response.data = {
        added: [...response.data.added, ...data.added],
        duplicates: response.data.duplicates + data.duplicates,
        skipped: response.data.skipped + data.skipped,
        limitReached: data.limitReached,
      }
    }
    return response
  },

  updateTagPhoto(tagId: number, photoId: number, body: {favorite?: boolean; caption?: string | null; year?: number | null}) {
    return apiClient.put<{photo: TagPhoto}>(`${API_ROUTES.tag}/${tagId}/photos/${photoId}`, body)
  },

  reorderTagPhotos(tagId: number, ids: number[]) {
    return apiClient.post<{photos: TagPhoto[]}>(`${API_ROUTES.tag}/${tagId}/photos/reorder`, {ids})
  },

  deleteTagPhoto(tagId: number, photoId: number) {
    return apiClient.delete(`${API_ROUTES.tag}/${tagId}/photos/${photoId}`)
  },

  postTagThumbs(body: Record<string, unknown>) {
    return apiClient.post(API_ROUTES.tagThumbs, body).then((res) => ({
      ...res,
      data: validated(parseTagThumbsResponse, res.data),
    }))
  },

  listTagTrash(params?: {limit?: number; offset?: number}) {
    return apiClient.get<{
      items: Array<{
        kind: 'tag'
        id: number
        name: string | null
        deletedAt: string
        metaId?: number | null
      }>
      count: number
      retentionDays: number
    }>(API_ROUTES.tagTrashList, {params})
  },

  restoreTagTrash(body: {ids: number[]}) {
    return apiClient.post<{restoredIds: number[]}>(API_ROUTES.tagTrashRestore, body)
  },

  purgeTagTrash(body: {ids: number[]}) {
    return apiClient.post<{deletedIds: number[]}>(API_ROUTES.tagTrashPurge, body)
  },

  purgeExpiredTagTrash() {
    return apiClient.post<{deletedIds: number[]}>(API_ROUTES.tagTrashPurgeExpired, {})
  },
}
