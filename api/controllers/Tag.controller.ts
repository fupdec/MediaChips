import {searchOpenverse, importOpenversePhoto} from '../services/openverse'
import type { ApiDb, FilterLike } from '../types/db'
import { sendBadRequest, sendControllerError, sendCreated, sendNotFound, sendOk } from '../types/errors'
import type { ApiRequest, ApiResponse } from '../types/http'
import type { DeleteEntityOnePayload, EntityUpdatePayload } from '@shared/api/responses'
import type {
  CreateTagPayload,
  DuplicateTagPayload,
  MergeTagsPayload,
  MoveTagsToCategoryPayload,
  TagItemsListRequest,
  TagThumbsRequestPayload,
} from '@shared/api/payloads'
import { getRequestBody } from '../types/http'
import { createTagsRepository } from '../db/repositories/tags'
import { createMarksRepository } from '../db/repositories/marks'
import {
  deleteTagGeneratedAssets,
} from '../services/localAssetCleanup'
import {
  countTrashTags,
  ENTITY_TRASH_RETENTION_DAYS,
  getTrashedTagsForPurge,
  listExpiredTagIds,
  listTrashTags,
  restoreTrashTags,
  softDeleteTag,
} from '../services/entityTrash'
import {startEntityDeleteJob} from '../services/entityDeleteJob'
import { findDefaultTagCategoryId } from '../services/defaultTagCategory'
import { mergeTagsInCategory } from '../services/tagMerge'
import {snapshotBeforeRisk} from '../services/librarySnapshots'
import {
  moveTagsToCategory,
  normalizeTagName,
} from '../services/tagMoveToCategory'
import { duplicateTag } from '../services/tagDuplicate'
import {
  assertTagNameAvailable,
  assertTagNamesAvailable,
  findTrashedTagsByNormalizedNames,
  summarizeTrashedNameMatches,
  TagNameInTrashError,
} from '../services/tagNameUniqueness'
import { loadTagItems, loadTagSortedIds } from '../services/tagItemsLoader'
import { loadTagCategoryOrders, toCategorySort } from '../services/tagCategoryOrders'
import { createPageSettingsRepository } from '../db/repositories/pageSettings'
import { findCooccurringTags } from '../services/tagCooccurrence'
import {
  assertMetaCanHoldTags,
} from '../services/tagCategoryTree'
import {
  mapWithConcurrency,
  readImageAsDataUrl,
} from '../services/thumbEncoding'
import { addTagPhoto, addTagPhotosFromLibrary, deleteTagPhoto, removeTagPhotoFiles, updateTagPhoto, type AddTagPhotoInput } from '../services/tagPhotos'
import { createTagPhotosRepository } from '../db/repositories/tagPhotos'
import { clearTagImageSlot, listTagImageSlots, setTagImageFromPhoto, setTagImageFromSource } from '../services/tagCovers'
import { migrateTagSlotsToPhotos } from '../services/tagSlotMigration'
import { isTagImageSlot, normalizeTagCrop } from '../../shared/tagCover'
import path from 'path'

export default function (db: ApiDb) {
  const tagsRepo = createTagsRepository(db.drizzle, db.sqlite)
  const pageSettingsRepo = createPageSettingsRepository(db.drizzle)
  const marksRepo = createMarksRepository(db.drizzle)
  const getDbPath = () => db.path!

  async function purgeTrashedTagIds(ids: number[]): Promise<number[]> {
    const targets = getTrashedTagsForPurge(db, ids)
    if (targets.length) await snapshotBeforeRisk(db.path, 'purge')
    const deletedIds: number[] = []
    for (const target of targets) {
      const tag = tagsRepo.findById(target.id)
      if (!tag) continue
      const displayName = typeof tag.trashOriginalName === 'string' && tag.trashOriginalName.trim()
        ? tag.trashOriginalName.trim()
        : (typeof tag.name === 'string' ? tag.name.trim() : '')
      marksRepo.convertMetaMarksToBookmarksByTagId(target.id, displayName)
      if (tag.metaId) {
        await deleteTagGeneratedAssets(getDbPath(), tag.metaId, target.id)
      }
      removeTagPhotoFiles(db, target.id)
      tagsRepo.deleteById(target.id)
      deletedIds.push(target.id)
    }
    return deletedIds
  }

  const getSortedIds = async function (req: ApiRequest, res: ApiResponse) {
    const body = getRequestBody<{metaId?: unknown; sortBy?: string; direction?: string}>(req)
    const metaId = Number(body.metaId)
    if (!Number.isFinite(metaId)) {
      return sendBadRequest(res, 'metaId is required')
    }

    try {
      const ids = await loadTagSortedIds(db, {
        metaId,
        sortBy: body.sortBy || 'name',
        direction: body.direction === 'desc' ? 'desc' : 'asc',
      })
      sendOk(res, {ids})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while sorting tags.')
    }
  };

  const getCategoryOrders = async function (req: ApiRequest, res: ApiResponse) {
    const body = getRequestBody<{metaIds: number[]}>(req)
    try {
      const orders = await loadTagCategoryOrders(body.metaIds, {
        // Lookup only: never create default page settings rows.
        findSort: (metaId) => toCategorySort(pageSettingsRepo.findOne({metaId, tagId: null, mediaTypeId: null, tabId: null})),
        sortedIds: (metaId, sort) => loadTagSortedIds(db, {metaId, sortBy: sort.sortBy, direction: sort.sortDir}),
      })
      sendOk(res, {orders})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while sorting tags.')
    }
  };

  const getAllForItems = async function (req: ApiRequest, res: ApiResponse) {
    const body = getRequestBody<TagItemsListRequest>(req)
    const metaId = Number(body.metaId)
    if (!Number.isFinite(metaId)) {
      return sendBadRequest(res, 'metaId is required')
    }

    const ids = Array.isArray(body.ids)
      ? body.ids.map((id: unknown) => Number(id)).filter((id: unknown) => Number.isFinite(id))
      : []

    try {
      const limit = Number(body.limit)
      const page = Number(body.page) || 1
      const result = await loadTagItems(db, {
        idsOnly: body.idsOnly === true,
        metaId,
        ids,
        filters: (body.filters ?? []) as unknown as FilterLike[],
        filtersJoin: body.filtersJoin === 'or' ? 'or' : 'and',
        sortBy: body.sortBy ?? 'id',
        direction: body.direction ?? 'desc',
        find_duplicates: body.find_duplicates ?? false,
        page,
        limit: limit > 0 ? limit : null,
        skipTotals: body.skipTotals === true,
        search: typeof body.search === 'string'
          ? body.search
          : (typeof body.query === 'string' ? body.query : undefined),
        searchMode: body.searchMode === 'substring' || body.searchMode === 'chars'
          ? body.searchMode
          : undefined,
        namePrefix: typeof body.namePrefix === 'string' ? body.namePrefix : undefined,
        colorFilter: typeof body.colorFilter === 'string' ? body.colorFilter : undefined,
        groupBy: body.groupBy,
      })
      sendOk(res, result)
    } catch (err) {
      console.log(err)
      sendControllerError(res, err, 'Some error occurred while retrieving media.')
    }
  };

  const create = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<CreateTagPayload[]>(req)
      if (!Array.isArray(body) || !body.length) {
        return sendBadRequest(res, 'At least one tag is required')
      }

      const defaultMetaId = findDefaultTagCategoryId(db.sqlite)
      const items = body.map((item) => {
        const requested = Number(item.metaId)
        const metaId = Number.isFinite(requested) && requested > 0
          ? requested
          : defaultMetaId
        return {
          ...item,
          name: String(item.name ?? ''),
          metaId: metaId != null && Number(metaId) > 0 ? Number(metaId) : null,
          parentTagId: null,
        }
      })

      if (items.some((item) => item.metaId == null)) {
        return sendBadRequest(res, 'Tag category is required. Create a Tags category first.')
      }

      db.drizzle.transaction((tx) => {
        for (const item of items) {
          assertMetaCanHoldTags(tx, Number(item.metaId))
        }
      })

      assertTagNamesAvailable(
        db.sqlite,
        items.map((item) => String(item.name ?? '')),
      )

      const trashMatches = findTrashedTagsByNormalizedNames(
        db.sqlite,
        items.map((item) => String(item.name ?? '')),
      )
      const trashMode = parseTrashNameConflictMode(req)
      if (trashMatches.length && trashMode == null) {
        throw new TagNameInTrashError(trashMatches)
      }

      if (trashMatches.length && trashMode === 'restore') {
        const summary = summarizeTrashedNameMatches(trashMatches)
        if (summary.extraIds.length) {
          await purgeTrashedTagIds(summary.extraIds)
        }
        const restoredIds = restoreTrashTags(db, summary.newest.map((match) => match.id))
        const restored = restoredIds
          .map((id) => tagsRepo.findById(id))
          .filter((tag): tag is NonNullable<typeof tag> => Boolean(tag))
        const restoredKeys = new Set(restored.map((tag) => normalizeTagName(tag.name)))
        const remaining = items.filter((item) => !restoredKeys.has(normalizeTagName(item.name)))
        const created = remaining.length ? tagsRepo.bulkCreate(remaining) : []
        sendCreated(res, alignTagsToRequestedNames(items, [...restored, ...created]))
        return
      }

      // purge and create both clear trash names first so bulkCreate can insert.
      if (trashMatches.length && (trashMode === 'purge' || trashMode === 'create')) {
        await purgeTrashedTagIds(trashMatches.map((match) => match.id))
      }

      const data = tagsRepo.bulkCreate(items)
      sendCreated(res, data)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  };

  const findOne = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = tagsRepo.findById(Number(req.params.id)) ?? null
      sendOk(res, data)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while retrieving media.")
    }
  };

  const getCooccurring = function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = Number(req.params.id)
      if (!Number.isFinite(tagId) || tagId <= 0) {
        return sendBadRequest(res, 'tag id is required')
      }

      const mediaTypeRaw = req.query.mediaTypeId
      const mediaTypeId = mediaTypeRaw != null && mediaTypeRaw !== ''
        ? Number(mediaTypeRaw)
        : null

      if (mediaTypeId != null && !Number.isFinite(mediaTypeId)) {
        return sendBadRequest(res, 'mediaTypeId must be a number')
      }

      const data = findCooccurringTags(db, tagId, mediaTypeId)
      sendOk(res, data)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving co-occurring tags.')
    }
  };

  const getAssignmentCounts = function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = Number(req.params.id)
      if (!Number.isFinite(tagId) || tagId <= 0) {
        return sendBadRequest(res, 'tag id is required')
      }

      sendOk(res, tagsRepo.countAssignments(tagId))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving assignment counts.')
    }
  }
  
  const getCount = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const count = tagsRepo.countAll()
      sendOk(res, {count})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const getAll = function (req: ApiRequest, res: ApiResponse) {
    try {
      // Catalog projection: chips/bootstrap don't need oldId or row timestamps.
      const data = tagsRepo.findAllCatalog()
      sendOk(res, data)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while retrieving media.")
    }
  };

  const update = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<EntityUpdatePayload>(req)
      const { silent, ...updates } = body
      const tagId = Number(req.params.id)
      if (Object.prototype.hasOwnProperty.call(updates, 'parentTagId')) {
        delete (updates as {parentTagId?: unknown}).parentTagId
      }
      if (Object.prototype.hasOwnProperty.call(updates, 'name')) {
        assertTagNameAvailable(db.sqlite, String((updates as {name?: unknown}).name ?? ''), tagId)
      }
      tagsRepo.updateById(tagId, updates as Record<string, unknown>, {silent: Boolean(silent)})
      sendOk(res, [1])
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while retrieving media.')
    }
  };

  const merge = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MergeTagsPayload>(req)
      await snapshotBeforeRisk(db.path, 'merge')
      const result = await mergeTagsInCategory(db, {
        metaId: Number(body.metaId),
        survivorId: Number(body.survivorId),
        sourceIds: Array.isArray(body.sourceIds) ? body.sourceIds : [],
      })
      sendOk(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while merging tags.')
    }
  }

  const moveToCategory = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MoveTagsToCategoryPayload>(req)
      const result = await moveTagsToCategory(db, {
        tagIds: Array.isArray(body.tagIds) ? body.tagIds : [],
        targetMetaId: Number(body.targetMetaId),
        onConflict: body.onConflict === 'merge' ? 'merge' : 'abort',
      })
      sendOk(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while moving tags.')
    }
  }

  const duplicate = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<DuplicateTagPayload>(req)
      const result = duplicateTag(db, {
        id: Number(body.id),
        name: body.name,
      })
      sendCreated(res, result)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while duplicating tag.')
    }
  }

  const hardDeleteTag = async (tag: NonNullable<ReturnType<typeof tagsRepo.findById>>, assetMetaId: number | string) => {
    const id = Number(tag.id)
    const displayName = typeof tag.trashOriginalName === 'string' && tag.trashOriginalName.trim()
      ? tag.trashOriginalName.trim()
      : (typeof tag.name === 'string' ? tag.name.trim() : '')
    marksRepo.convertMetaMarksToBookmarksByTagId(id, displayName)
    await deleteTagGeneratedAssets(getDbPath(), assetMetaId, id)
    removeTagPhotoFiles(db, id)
    tagsRepo.deleteById(id)
  }

  const startDeleteJob = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{ids?: unknown[]; permanent?: boolean}>(req)
      sendOk(res, startEntityDeleteJob(db, {
        kind: 'tag',
        ids: body.ids || [],
        permanent: Boolean(body.permanent),
        softDelete: softDeleteTag,
        hardDelete: async (id) => {
          const tag = tagsRepo.findById(id)
          if (!tag) return
          if (!tag.metaId) throw new Error('Tag has no category')
          await hardDeleteTag(tag, tag.metaId)
        },
      }))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while starting the delete job.')
    }
  }

  const deleteOne = async function (req: ApiRequest, res: ApiResponse) {
    const body = getRequestBody<DeleteEntityOnePayload>(req)
    const id = Number(body.id)

    try {
      const tag = tagsRepo.findById(id)

      if (!tag) {
        return sendNotFound(res, 'Tag not found.')
      }

      const permanent = Boolean(body.permanent)
      if (!permanent) {
        softDeleteTag(db, id)
        return sendOk(res, {deletedIds: [id], softDeleted: true})
      }

      const assetMetaId = body.metaId ?? tag.metaId
      if (!assetMetaId) {
        return sendBadRequest(res, 'metaId is required to delete tag assets.')
      }

      await hardDeleteTag(tag, assetMetaId)
      sendOk(res, {deletedIds: [id], softDeleted: false})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const listTrash = function (req: ApiRequest, res: ApiResponse) {
    try {
      const query = req.query as {limit?: string | number; offset?: string | number} | undefined
      const limit = Number(query?.limit)
      const offset = Number(query?.offset)
      const items = listTrashTags(db, Number.isFinite(limit) ? limit : 200, Number.isFinite(offset) ? offset : 0)
      sendOk(res, {
        items,
        count: countTrashTags(db),
        retentionDays: ENTITY_TRASH_RETENTION_DAYS,
      })
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while listing trash.')
    }
  }

  const restoreTrash = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{ids?: Array<number | string>}>(req)
      const ids = (body.ids || []).map((id) => Number(id)).filter((id) => Number.isFinite(id) && id > 0)
      const restoredIds = restoreTrashTags(db, ids)
      sendOk(res, {restoredIds})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while restoring trash.')
    }
  }

  const purgeTrash = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{ids?: Array<number | string>}>(req)
      const ids = (body.ids || []).map((id) => Number(id)).filter((id) => Number.isFinite(id) && id > 0)
      const deletedIds = await purgeTrashedTagIds(ids)
      sendOk(res, {deletedIds})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while purging trash.')
    }
  }

  const purgeExpiredTrash = async function (_req: ApiRequest, res: ApiResponse) {
    try {
      const ids = listExpiredTagIds(db)
      const deletedIds = await purgeTrashedTagIds(ids)
      sendOk(res, {deletedIds})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while purging expired trash.')
    }
  };

  const getThumbs = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<TagThumbsRequestPayload>(req)
      const metaId = Number(body.metaId)
      if (!Number.isFinite(metaId)) {
        return sendBadRequest(res, 'metaId is required')
      }

      // Both end up in a file name inside the meta folder, so only plain tokens are allowed.
      const ids = Array.isArray(body.ids) ? body.ids.filter((id) => /^\d+$/.test(String(id))) : []
      const requestedTypes = Array.isArray(body.types) && body.types.length
        ? body.types.filter((type) => /^[A-Za-z0-9_-]+$/.test(String(type)))
        : null
      const types = requestedTypes ?? ['main', 'avatar']
      const metaDir = path.join(getDbPath(), 'meta', String(metaId))

      const entries = await mapWithConcurrency(ids, 6, async (id) => {
        const tagThumbs: Record<string, string> = {}

        await Promise.all(types.map(async (type) => {
          const filePath = path.join(metaDir, `${id}_${type}.jpg`)
          const dataUrl = await readImageAsDataUrl(filePath)
          if (dataUrl) {
            tagThumbs[type] = dataUrl
          }
        }))

        return Object.keys(tagThumbs).length
          ? [String(id), tagThumbs] as const
          : null
      })

      const thumbs: Record<string, Record<string, string>> = {}
      for (const entry of entries) {
        if (entry) {
          const [id, tagThumbs] = entry
          thumbs[id] = tagThumbs
        }
      }

      sendOk(res, {thumbs})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving tag thumbnails.')
    }
  }

  const tagPhotosRepo = createTagPhotosRepository(db.drizzle)

  const parsePositiveId = (value: unknown): number | null => {
    const id = Number(Array.isArray(value) ? value[0] : value)
    return Number.isInteger(id) && id > 0 ? id : null
  }

  const searchOpenverseImages = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const {query, page} = req.query as unknown as {query: string; page: number}
      sendOk(res, await searchOpenverse(query, page))
    } catch (err) {
      sendControllerError(res, err, 'Openverse search failed.')
    }
  }

  const importOpenverseImage = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const tagId = parsePositiveId(req.params.id)
      if (!tagId) return sendBadRequest(res, 'Invalid tag id')
      const {imageId} = getRequestBody<{imageId: string}>(req)
      sendCreated(res, {photo: await importOpenversePhoto(db, tagId, imageId)})
    } catch (err) {
      sendControllerError(res, err, 'Openverse import failed.')
    }
  }

  const listPhotos = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      if (!tagId) return sendBadRequest(res, 'Invalid tag id')
      // Old images of this tag (alt, extras, a cover that is not linked yet) become photos on first look.
      await migrateTagSlotsToPhotos(db, tagId).catch(() => undefined)
      sendOk(res, {photos: tagPhotosRepo.listByTagId(tagId)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving tag photos.')
    }
  }

  const listImageSlots = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      if (!tagId) return sendBadRequest(res, 'Invalid tag id')
      await migrateTagSlotsToPhotos(db, tagId).catch(() => undefined)
      sendOk(res, {slots: listTagImageSlots(db, tagId)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving tag images.')
    }
  }

  const setImageSlot = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      const slot = Array.isArray(req.params.slot) ? req.params.slot[0] : req.params.slot
      if (!tagId || !isTagImageSlot(slot)) return sendBadRequest(res, 'Invalid tag id or image slot')
      const body = getRequestBody<AddTagPhotoInput & {photoId?: number; crop?: unknown}>(req)
      const crop = normalizeTagCrop(body.crop)
      if (body.photoId) {
        const info = await setTagImageFromPhoto(db, tagId, slot, body.photoId, crop)
        return sendOk(res, {slot: info, photoId: body.photoId, created: false})
      }
      sendOk(res, await setTagImageFromSource(db, tagId, slot, body, crop))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while saving the tag image.')
    }
  }

  const clearImageSlot = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      const slot = Array.isArray(req.params.slot) ? req.params.slot[0] : req.params.slot
      if (!tagId || !isTagImageSlot(slot)) return sendBadRequest(res, 'Invalid tag id or image slot')
      clearTagImageSlot(db, tagId, slot)
      sendOk(res, {slot})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while removing the tag image.')
    }
  }

  const addPhoto = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      if (!tagId) return sendBadRequest(res, 'Invalid tag id')
      const photo = await addTagPhoto(db, tagId, getRequestBody<AddTagPhotoInput>(req))
      sendCreated(res, {photo})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while adding the photo.')
    }
  }

  const addPhotosFromLibrary = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      if (!tagId) return sendBadRequest(res, 'Invalid tag id')
      const {mediaIds} = getRequestBody<{mediaIds: number[]}>(req)
      const result = await addTagPhotosFromLibrary(db, tagId, mediaIds)
      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while adding photos from the library.')
    }
  }

  const updatePhoto = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      const photoId = parsePositiveId(req.params.photoId)
      if (!tagId || !photoId) return sendBadRequest(res, 'Invalid id')
      const photo = updateTagPhoto(db, tagId, photoId, getRequestBody<{favorite?: boolean; caption?: string | null; year?: number | null}>(req))
      if (!photo) return sendNotFound(res, 'Photo not found')
      sendOk(res, {photo})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while updating the photo.')
    }
  }

  const reorderPhotos = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      if (!tagId) return sendBadRequest(res, 'Invalid tag id')
      const {ids} = getRequestBody<{ids: number[]}>(req)
      tagPhotosRepo.reorder(tagId, ids)
      sendOk(res, {photos: tagPhotosRepo.listByTagId(tagId)})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while reordering photos.')
    }
  }

  const deletePhoto = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const tagId = parsePositiveId(req.params.id)
      const photoId = parsePositiveId(req.params.photoId)
      if (!tagId || !photoId) return sendBadRequest(res, 'Invalid id')
      if (!deleteTagPhoto(db, tagId, photoId)) return sendNotFound(res, 'Photo not found')
      sendOk(res, {deletedId: photoId})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while deleting the photo.')
    }
  }

  return {
    create,
    getCount,
    getAllForItems,
    getSortedIds,
    getCategoryOrders,
    getThumbs,
    getAll,
    findOne,
    getCooccurring,
    getAssignmentCounts,
    update,
    merge,
    moveToCategory,
    duplicate,
    deleteOne,
    startDeleteJob,
    listTrash,
    restoreTrash,
    purgeTrash,
    purgeExpiredTrash,
    listImageSlots,
    setImageSlot,
    clearImageSlot,
    searchOpenverseImages,
    importOpenverseImage,
    listPhotos,
    addPhoto,
    addPhotosFromLibrary,
    updatePhoto,
    reorderPhotos,
    deletePhoto,
  }
}

type TrashNameConflictMode = 'restore' | 'purge' | 'create'

function parseTrashNameConflictMode(req: ApiRequest): TrashNameConflictMode | null {
  const raw = (req.query as {onTrashNameConflict?: unknown} | undefined)?.onTrashNameConflict
  const value = Array.isArray(raw) ? raw[0] : raw
  if (value === 'restore' || value === 'purge' || value === 'create') return value
  return null
}

function alignTagsToRequestedNames<T extends {name?: string | null}>(
  items: Array<{name?: unknown}>,
  tags: T[],
): T[] {
  const byKey = new Map<string, T>()
  for (const tag of tags) {
    const key = normalizeTagName(tag.name)
    if (!key || byKey.has(key)) continue
    byKey.set(key, tag)
  }
  return items
    .map((item) => byKey.get(normalizeTagName(item.name)))
    .filter((tag): tag is T => Boolean(tag))
}
