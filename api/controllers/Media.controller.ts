import {suggestEditorTagsFromSimilar} from '../services/editorTagSuggestions'
import {getBulkJob, normalizeBulkIds, resumeBulkJob, startBulkJob, stopBulkJob, type BulkJobSnapshot} from '../services/bulkJobs'
import {getMediaSelectionStats} from '../services/mediaSelectionStats'
import {createRequestAbortSignal} from '../services/requestAbortSignal'
import type { ApiDb, FilterLike } from '../types/db'
import { apiErrorMessage, sendControllerError, sendNotFound, sendOk } from '../types/errors'
import type { ApiRequest, ApiResponse } from '../types/http'
import { getRequestBody } from '../types/http'
import type { ItemsListRequest, DeleteEntityOnePayload, DeleteMediaManyPayload, EntityUpdatePayload } from '@shared/api/responses'
import type {
  MediaDuplicateGroupsPayload,
  MediaPathUpdatePayload,
  MediaThumbsRequestPayload,
  MergeMediaPayload,
} from '@shared/api/payloads'
import {
  listMediaDuplicateGroups,
  normalizeMediaIds,
} from '../services/mediaDuplicateGroups'
import {mergeMediaItems} from '../services/mediaMerge'
import {listSimilarityGroupsAsync} from '../services/duplicateSimilarity'
import {
  clearDuplicateSearchProgress,
  readDuplicateSearchProgress,
  reportDuplicateSearchProgress,
} from '../services/duplicateSearchProgress'
import {browseLibraryFolders} from '../services/mediaFolderBrowse'
import { createMediaRepository } from '../db/repositories/media'
import { createMediaTypesRepository } from '../db/repositories/mediaTypes'
import path from 'path'
import {applyMediaRelinks} from '../services/mediaRelink'
import {
  deleteMediaGeneratedAssets,
  unlinkResolvedPath,
} from '../services/localAssetCleanup'
import {
  loadMediaItems,
  locateMediaItem,
  loadFilteredMediaIds,
  loadMediaBasicsByIds,
} from '../services/mediaItemsLoader'
import {findVisualSimilarIds} from '../services/visualHashBackfill'
import {
  suggestTagsFromSimilarForMedia,
  suggestTagsFromSimilarForMediaIds,
} from '../services/suggestTagsFromSimilar'
import {
  findSimilarByClip,
  semanticSearchMedia,
  findSimilarMarkerMoments,
} from '../services/mediaClipEmbeddings'
import {findSimilarHybrid} from '../services/mediaHybridSimilarity'
import {getClipEmbeddingStatus} from '../services/clipEmbeddingModel'
import { invalidateMediaDerivedCaches } from '../services/mediaCacheInvalidation'
import {
  mapWithConcurrency,
  readFirstExistingImageDataUrl,
} from '../services/thumbEncoding'
import { getZipArchivePath, isVirtualZipPath } from '../../shared/zipPath'
import {
  countTrashMedia,
  getTrashMediaForPurge,
  listExpiredTrashIds,
  listTrashMedia,
  restoreTrashMedia,
  softDeleteMedia,
  softDeleteMediaMany,
} from '../services/mediaTrash'
import { MEDIA_TRASH_RETENTION_DAYS } from '../../shared/mediaTrash'
import { beginForegroundWork } from '../services/nas/foregroundActivity'
import {snapshotBeforeRisk} from '../services/librarySnapshots'

export default function (db: ApiDb) {
  const mediaRepo = createMediaRepository(db.drizzle)
  const mediaTypesRepo = createMediaTypesRepository(db.drizzle)
  const getDbPath = () => db.path!

  const hardDeleteTargets = async function (
    targets: Array<Record<string, unknown>>,
    body: DeleteEntityOnePayload,
  ) {
    const deletedIds: number[] = []
    for (const target of targets) {
      const targetId = Number(target.id)
      if (!Number.isFinite(targetId) || targetId <= 0) continue

      const mediaType = target.mediaTypeId
        ? mediaTypesRepo.findById(Number(target.mediaTypeId))
        : undefined

      await deleteMediaGeneratedAssets(db, getDbPath(), {id: target.id}, mediaType?.type || '')

      const purgePath = String(
        target.trashOriginalPath
        || target.path
        || body.path
        || '',
      )
      const shouldUnlinkFile = Boolean(body.with_file || target.trashPurgeFile)
        && Boolean(purgePath)
        && !isVirtualZipPath(purgePath)

      if (shouldUnlinkFile) {
        try {
          const deleted = await unlinkResolvedPath(purgePath)
          if (!deleted) {
            console.log(`${purgePath} is unavailable.`)
          }
        } catch (error) {
          console.error(`Failed to delete media file ${purgePath}:`, apiErrorMessage(error))
        }
      }

      mediaRepo.deleteById(targetId)
      deletedIds.push(targetId)
    }
    return deletedIds
  }

  const getAll = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<ItemsListRequest>(req)
      const ids = Array.isArray(body.ids) ? body.ids.filter(Boolean) : []
      const limit = Number(body.limit)
      const page = Number(body.page) || 1

      const result = await loadMediaItems(db, {
        signal: createRequestAbortSignal(req, res),
        mediaTypeId: body.mediaTypeId,
        ids,
        filters: body.filters as unknown as FilterLike[] | undefined,
        filtersJoin: body.filtersJoin === 'or' ? 'or' : 'and',
        sortBy: body.sortBy,
        direction: body.direction,
        find_duplicates: body.find_duplicates,
        duplicates_by: body.duplicates_by || 'filesize',
        page,
        limit: limit > 0 ? limit : null,
        includeNavigation: body.includeNavigation === true && !ids.length,
        skipTotals: body.skipTotals === true,
        groupBy: body.groupBy,
      })

      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while retrieving media.")
    }
  };

  const folderBrowse = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{path?: string | null; mediaTypeId?: number | null}>(req)
      const result = await browseLibraryFolders(db, {
        path: body.path,
        mediaTypeId: body.mediaTypeId,
      })
      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while browsing library folders.')
    }
  }

  const locate = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<ItemsListRequest>(req)
      const index = await locateMediaItem(db, {
        signal: createRequestAbortSignal(req, res),
        mediaTypeId: body.mediaTypeId,
        filters: body.filters as unknown as FilterLike[] | undefined,
        filtersJoin: body.filtersJoin,
        groupBy: body.groupBy,
        sortBy: body.sortBy,
        direction: body.direction,
        find_duplicates: body.find_duplicates,
        duplicates_by: body.duplicates_by,
      }, Number(req.params.id))
      sendOk(res, {index})
    } catch (err) {
      sendControllerError(res, err, 'Could not locate media.')
    }
  }

  const getFilteredIds = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<ItemsListRequest>(req)
      const result = await loadFilteredMediaIds(db, {
        signal: createRequestAbortSignal(req, res),
        mediaTypeId: body.mediaTypeId,
        filters: body.filters as unknown as FilterLike[] | undefined,
        filtersJoin: body.filtersJoin === 'or' ? 'or' : 'and',
        sortBy: body.sortBy,
        direction: body.direction,
        find_duplicates: body.find_duplicates,
        duplicates_by: body.duplicates_by || 'filesize',
        includeNavigation: body.includeNavigation === true,
        skipTotals: body.skipTotals === true,
      })

      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving media ids.')
    }
  }

  const similarByVisual = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{seedId?: number, limit?: number}>(req)
      const seedId = Number(body.seedId)
      const parsedLimit = body.limit == null ? NaN : Number(body.limit)
      const result = findVisualSimilarIds(db, seedId, {
        ...(Number.isFinite(parsedLimit) && parsedLimit > 0 ? {limit: parsedLimit} : {}),
      })
      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while finding similar media.')
    }
  }

  const suggestTagsFromSimilar = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{
        method?: 'visual' | 'clip'
        seedId?: number
        mediaIds?: Array<number | string>
        neighborLimit?: number
        tagLimit?: number
        minCount?: number
        apply?: boolean
      }>(req)
      if (body.method === 'clip') {
        // Editor suggestions are read-only; accepting a chip edits the local form.
        sendOk(res, await suggestEditorTagsFromSimilar(db, Number(body.seedId)))
        return
      }
      const options = {
        neighborLimit: body.neighborLimit,
        tagLimit: body.tagLimit,
        minCount: body.minCount,
        apply: Boolean(body.apply),
      }
      const mediaIds = Array.isArray(body.mediaIds) ? body.mediaIds : []
      if (mediaIds.length) {
        sendOk(res, suggestTagsFromSimilarForMediaIds(db, mediaIds, options))
        return
      }
      const seedId = Number(body.seedId)
      if (!Number.isFinite(seedId) || seedId <= 0) {
        sendControllerError(res, new Error('seedId or mediaIds is required'), 'seedId or mediaIds is required')
        return
      }
      sendOk(res, suggestTagsFromSimilarForMedia(db, seedId, options))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while suggesting tags from similar media.')
    }
  }

  const similarMarkerMoments = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const {tagId, rejected} = getRequestBody<{tagId: number; rejected: string[]}>(req)
      sendOk(res, await findSimilarMarkerMoments(db, tagId, rejected))
    } catch (err) {
      sendControllerError(res, err, 'Could not find similar marker moments.')
    }
  }

  const semanticSearch = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{
        query?: string
        mediaTypeId?: number | string | null
        limit?: number
        locale?: string | null
      }>(req)
      const mediaTypeId = body.mediaTypeId == null ? null : Number(body.mediaTypeId)
      const parsedLimit = body.limit == null ? NaN : Number(body.limit)
      const locale = body.locale == null ? null : String(body.locale)
      const result = await semanticSearchMedia(db, {
        signal: createRequestAbortSignal(req, res),
        query: String(body.query || ''),
        mediaTypeId: Number.isFinite(mediaTypeId as number) ? mediaTypeId : null,
        ...(Number.isFinite(parsedLimit) && parsedLimit > 0 ? {limit: parsedLimit} : {}),
        locale,
      })
      const model = getClipEmbeddingStatus(db)
      sendOk(res, {
        ...result,
        modelStatus: result.modelStatus || model.status,
      })
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while running semantic search.')
    }
  }

  const similarByClip = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{seedId?: number, limit?: number}>(req)
      const seedId = Number(body.seedId)
      const parsedLimit = body.limit == null ? NaN : Number(body.limit)
      const result = await findSimilarByClip(db, seedId, {
        signal: createRequestAbortSignal(req, res),
        ...(Number.isFinite(parsedLimit) && parsedLimit > 0 ? {limit: parsedLimit} : {}),
      })
      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while finding semantically similar media.')
    }
  }

  const similarHybrid = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{seedId?: number, limit?: number}>(req)
      const seedId = Number(body.seedId)
      const parsedLimit = body.limit == null ? NaN : Number(body.limit)
      const result = await findSimilarHybrid(db, seedId, {
        encodeSeedIfMissing: true,
        ...(Number.isFinite(parsedLimit) && parsedLimit > 0 ? {limit: parsedLimit} : {}),
      })
      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while finding similar media.')
    }
  }

  const merge = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MergeMediaPayload>(req)
      const result = await mergeMediaItems(db, {
        survivorId: Number(body.survivorId),
        sourceIds: Array.isArray(body.sourceIds) ? body.sourceIds : [],
        withFile: Boolean(body.with_file),
        similarity: body.similarity === true,
        confirmFileDeletion: body.confirmFileDeletion === true,
        deleteSourceIds: body.deleteSourceIds,
        trustUnavailable: body.trustUnavailable === true,
        signal: createRequestAbortSignal(req, res),
      })
      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while merging media.')
    }
  }

  const duplicateGroups = async function (req: ApiRequest, res: ApiResponse) {
    // The user is waiting on this: background probing (NAS/cloud metadata, previews) holds off until it ends.
    const endForeground = beginForegroundWork()
    try {
      const body = getRequestBody<MediaDuplicateGroupsPayload>(req)
      const mediaTypeId = body.mediaTypeId == null ? null : Number(body.mediaTypeId)
      const resolvedMediaTypeId =
        mediaTypeId != null && Number.isFinite(mediaTypeId) ? mediaTypeId : undefined

      const targetMediaId = Number(body.targetMediaId)
      if (Number.isFinite(targetMediaId) && targetMediaId > 0) {
        sendOk(res, await listMediaDuplicateGroups(db, {
          signal: createRequestAbortSignal(req, res),
          duplicatesBy: String(body.duplicates_by || 'filesize'),
          mediaTypeId: resolvedMediaTypeId,
          targetMediaId,
        }))
        return
      }

      if (Array.isArray(body.targetMediaIds)) {
        sendOk(res, await listMediaDuplicateGroups(db, {
          signal: createRequestAbortSignal(req, res),
          duplicatesBy: String(body.duplicates_by || 'filesize'),
          mediaTypeId: resolvedMediaTypeId,
          targetMediaIds: body.targetMediaIds
            .map((id) => Number(id))
            .filter((id) => Number.isFinite(id) && id > 0),
        }))
        return
      }

      let mediaIds: number[] | null = null
      if (Array.isArray(body.mediaIds)) {
        mediaIds = body.mediaIds
          .map((id) => Number(id))
          .filter((id) => Number.isFinite(id) && id > 0)
      } else if (Array.isArray(body.filters) && body.filters.length > 0) {
        const idsResult = await loadFilteredMediaIds(db, {
          signal: createRequestAbortSignal(req, res),
          mediaTypeId: resolvedMediaTypeId,
          filters: body.filters as FilterLike[],
          filtersJoin: body.filtersJoin,
          find_duplicates: false,
          skipTotals: true,
        })
        mediaIds = Array.isArray(idsResult?.ids) ? idsResult.ids.map(Number) : []
      }

      if (String(body.duplicates_by) === 'similarity') {
        // Pairwise comparison is the slow part: report how far it got and let the client cancel it.
        const progressId = body.progressId
        try {
          const groups = await listSimilarityGroupsAsync(db, resolvedMediaTypeId, normalizeMediaIds(mediaIds), {
            signal: createRequestAbortSignal(req, res),
            onProgress: ({done, total}) => reportDuplicateSearchProgress(progressId, {phase: 'comparing', done, total}),
          })
          sendOk(res, {groups})
        } finally {
          clearDuplicateSearchProgress(progressId)
        }
        return
      }

      const result = await listMediaDuplicateGroups(db, {
        signal: createRequestAbortSignal(req, res),
        duplicatesBy: String(body.duplicates_by || 'filesize'),
        mediaTypeId: resolvedMediaTypeId,
        mediaIds,
      })
      sendOk(res, result)
    } catch (err) {
      // The client stopped the search: nobody is waiting for an answer.
      if (err instanceof Error && err.name === 'AbortError') return
      sendControllerError(res, err, 'Some error occurred while listing duplicate groups.')
    } finally {
      endForeground()
    }
  }

  const duplicateGroupsProgress = function (req: ApiRequest, res: ApiResponse) {
    const id = typeof req.query.id === 'string' ? req.query.id : ''
    sendOk(res, {progress: id ? readDuplicateSearchProgress(id) : null})
  }

  const getSelectionStats = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = req.body as {ids?: number[]; filter?: ItemsListRequest}
      if (body.filter) {
        // Resolve the filter scope on the server so the browser never holds every ID.
        const f = body.filter
        const result = await loadFilteredMediaIds(db, {
          signal: createRequestAbortSignal(req, res),
          mediaTypeId: f.mediaTypeId,
          filters: f.filters as unknown as FilterLike[] | undefined,
          filtersJoin: f.filtersJoin === 'or' ? 'or' : 'and',
          sortBy: f.sortBy,
          direction: f.direction,
          find_duplicates: f.find_duplicates,
          duplicates_by: f.duplicates_by || 'filesize',
          skipTotals: true,
        })
        sendOk(res, getMediaSelectionStats(db, (result.ids || []).map(Number)))
        return
      }
      sendOk(res, getMediaSelectionStats(db, body.ids || []))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while calculating selection size.')
    }
  }

  const getBasicsByIds = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const ids = Array.isArray(req.body.ids) ? req.body.ids.filter(Boolean) : []
      const items = await loadMediaBasicsByIds(db, ids)
      sendOk(res, {items})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving media.')
    }
  }

  const getThumbs = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MediaThumbsRequestPayload>(req)
      const ids = Array.isArray(body.ids) ? body.ids.filter(Boolean) : []
      const mediaType = String(body.mediaType || 'videos')
      const basePath = path.join(getDbPath(), 'media', mediaType)

      const entries = await mapWithConcurrency(ids, 8, async (id) => {
        const dataUrl = await readFirstExistingImageDataUrl(basePath, id, ['thumbs', 'grids'])
        return dataUrl ? [String(id), dataUrl] as const : null
      })

      const thumbs: Record<string, string> = {}
      for (const entry of entries) {
        if (entry) {
          const [id, dataUrl] = entry
          thumbs[id] = dataUrl
        }
      }

      sendOk(res, {thumbs})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving thumbnails.')
    }
  }

  const getStats = async function (req: ApiRequest, res: ApiResponse) {
    try {
      sendOk(res, mediaRepo.getStats(db))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const getOneById = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = mediaRepo.findById(Number(req.params.id)) ?? null
      const hasCopies = data && db.sqlite.prepare(
        'SELECT EXISTS (SELECT 1 FROM verifiedMediaCopies WHERE mediaId = ?) AS value',
      ).get(data.id) as {value: number} | null
      sendOk(res, data ? {...data, hasCopies: Boolean(hasCopies?.value)} : null)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while retrieving media.")
    }
  };

  const numberOfMediaWithTag = function (req: ApiRequest, res: ApiResponse) {
    try {
      sendOk(res, mediaRepo.countsWithTag(req.query.tagId))
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while performing query.")
    }
  };

  /** Tag grid cards ask in one batch instead of one request per card. */
  const numberOfMediaWithTags = function (req: ApiRequest, res: ApiResponse) {
    try {
      const {tagIds} = getRequestBody<{tagIds: number[]}>(req)
      const counts: Record<number, {count: number; byMediaType: Record<number, number>}> = {}
      for (const tagId of new Set(tagIds)) {
        counts[tagId] = mediaRepo.countsWithTag(tagId)
      }
      sendOk(res, {counts})
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while performing query.")
    }
  };

  const updatePath = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<MediaPathUpdatePayload>(req)
      const existing = mediaRepo.findById(Number(body.id))
      if (!existing) return sendNotFound(res, 'Media not found.')
      await applyMediaRelinks(db, [{
        id: existing.id,
        oldPath: existing.path,
        newPath: String(body.path ?? ''),
        confirmedOriginal: body.confirmedOriginal === true,
      }])
      sendOk(res, [1])
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while retrieving media.")
    }
  };

  const update = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<EntityUpdatePayload>(req)
      if (typeof body.path === 'string') {
        const existing = mediaRepo.findById(Number(req.params.id))
        if (existing && existing.path !== body.path) {
          await applyMediaRelinks(db, [{id: existing.id, oldPath: existing.path, newPath: body.path}])
        }
      }
      mediaRepo.updateById(Number(req.params.id), body, {silent: Boolean(body.silent)})
      invalidateMediaDerivedCaches()
      sendOk(res, [1])
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while retrieving media.')
    }
  }

  const deleteOne = async function (req: ApiRequest, res: ApiResponse) {
    const body = getRequestBody<DeleteEntityOnePayload>(req)
    const id = body.id

    try {
      const media = mediaRepo.findById(Number(id))

      if (!media) {
        return sendNotFound(res, 'Media not found.')
      }

      const mediaPath = String(media.path || body.path || '')
      const deleteZipGallery = Boolean(body.delete_zip_gallery) && isVirtualZipPath(mediaPath)
      const zipArchivePath = deleteZipGallery ? getZipArchivePath(mediaPath) : null
      const deleteZipFile = Boolean(body.delete_zip_file) && Boolean(zipArchivePath)
      // ZIP gallery / permanent flag keep the previous hard-delete path.
      const permanent = Boolean(body.permanent) || deleteZipGallery

      const targets = (() => {
        if (!zipArchivePath) return [media]
        const gallery = mediaRepo.findByZipArchivePrefix(zipArchivePath)
        return gallery.length ? gallery : [media]
      })()

      if (!permanent) {
        const deletedIds: number[] = []
        for (const target of targets) {
          const targetId = Number(target.id)
          if (!Number.isFinite(targetId) || targetId <= 0) continue
          softDeleteMedia(db, targetId, {purgeFile: Boolean(body.with_file)})
          deletedIds.push(targetId)
        }
        invalidateMediaDerivedCaches()
        return sendOk(res, {deletedIds, softDeleted: true, zipFileDeleted: false})
      }

      const deletedIds = await hardDeleteTargets(targets as Array<Record<string, unknown>>, body)

      let zipFileDeleted = false
      if (deleteZipFile && zipArchivePath) {
        try {
          zipFileDeleted = Boolean(await unlinkResolvedPath(zipArchivePath))
          if (!zipFileDeleted) {
            console.log(`ZIP archive unavailable for delete: ${zipArchivePath}`)
          }
        } catch (error) {
          console.error(`Failed to delete ZIP archive ${zipArchivePath}:`, apiErrorMessage(error))
        }
      }

      invalidateMediaDerivedCaches()
      sendOk(res, { deletedIds, softDeleted: false, zipFileDeleted })
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  };

  /** Deletes one chunk of media; shared by the synchronous endpoint and the server job. */
  const deleteMediaChunk = async function (ids: number[], opts: {permanent: boolean; withFile: boolean}) {
    if (!opts.permanent) {
      const {deletedIds, missingIds} = softDeleteMediaMany(db, ids, {purgeFile: opts.withFile})
      invalidateMediaDerivedCaches()
      return {deletedIds, missingIds, failedIds: [] as number[], softDeleted: true}
    }
    const deletedIds: number[] = []
    const missingIds: number[] = []
    const failedIds: number[] = []
    for (const id of ids) {
      try {
        const media = mediaRepo.findById(id)
        if (!media) {
          missingIds.push(id)
          continue
        }
        deletedIds.push(...await hardDeleteTargets([media as Record<string, unknown>], {id, with_file: opts.withFile}))
      } catch (error) {
        console.error(`Failed to delete media ${id}:`, apiErrorMessage(error))
        failedIds.push(id)
      }
    }
    invalidateMediaDerivedCaches()
    return {deletedIds, missingIds, failedIds, softDeleted: false}
  }

  const deleteMany = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<DeleteMediaManyPayload>(req)
      const ids = normalizeBulkIds(Array.isArray(body.ids) ? body.ids : [])
      sendOk(res, await deleteMediaChunk(ids, {permanent: Boolean(body.permanent), withFile: Boolean(body.with_file)}))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const startDeleteJob = function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<DeleteMediaManyPayload>(req)
      const permanent = Boolean(body.permanent)
      const withFile = Boolean(body.with_file)
      const job = startBulkJob({
        kind: 'media-delete',
        ids: Array.isArray(body.ids) ? body.ids : [],
        options: {permanent, withFile},
        // Permanent deletion touches files one by one: smaller batches keep the stop button responsive.
        ...(permanent ? {batchSize: 25} : {}),
        runChunk: async (chunk) => {
          const result = await deleteMediaChunk(chunk, {permanent, withFile})
          return {done: [...result.deletedIds, ...result.missingIds], failed: result.failedIds}
        },
      })
      sendOk(res, job)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while starting the delete job.')
    }
  }

  const bulkJobAction = (action: (id: string, body: {with_ids?: boolean}) => BulkJobSnapshot | null) => function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{id?: string; with_ids?: boolean}>(req)
      const job = action(String(body.id || ''), body)
      if (!job) return sendNotFound(res, 'Job not found')
      sendOk(res, job)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while handling the delete job.')
    }
  }

  const listTrash = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const query = req.query as {limit?: string | number; offset?: string | number} | undefined
      const limit = Number(query?.limit)
      const offset = Number(query?.offset)
      const items = listTrashMedia(db, Number.isFinite(limit) ? limit : 200, Number.isFinite(offset) ? offset : 0)
      sendOk(res, {
        items,
        count: countTrashMedia(db),
        retentionDays: MEDIA_TRASH_RETENTION_DAYS,
      })
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while listing trash.')
    }
  }

  const restoreTrash = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{ids?: Array<number | string>}>(req)
      const ids = (body.ids || []).map((id) => Number(id)).filter((id) => Number.isFinite(id) && id > 0)
      const restoredIds = restoreTrashMedia(db, ids)
      invalidateMediaDerivedCaches()
      sendOk(res, {restoredIds})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while restoring trash.')
    }
  }

  const purgeTrash = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const body = getRequestBody<{ids?: Array<number | string>}>(req)
      const ids = (body.ids || []).map((id) => Number(id)).filter((id) => Number.isFinite(id) && id > 0)
      const targets = getTrashMediaForPurge(db, ids).map((item) => ({
        id: item.id,
        path: item.path,
        trashOriginalPath: item.originalPath,
        trashPurgeFile: item.purgeFile,
        mediaTypeId: item.mediaTypeId,
        basename: item.basename,
        name: item.name,
      }))
      if (targets.length) await snapshotBeforeRisk(db.path, 'purge')
      const deletedIds = await hardDeleteTargets(targets, {id: 0, with_file: false})
      invalidateMediaDerivedCaches()
      sendOk(res, {deletedIds})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while purging trash.')
    }
  }

  const purgeExpiredTrash = async function (_req: ApiRequest, res: ApiResponse) {
    try {
      const ids = listExpiredTrashIds(db)
      if (!ids.length) {
        return sendOk(res, {deletedIds: [] as number[]})
      }
      const targets = getTrashMediaForPurge(db, ids).map((item) => ({
        id: item.id,
        path: item.path,
        trashOriginalPath: item.originalPath,
        trashPurgeFile: item.purgeFile,
        mediaTypeId: item.mediaTypeId,
        basename: item.basename,
        name: item.name,
      }))
      const deletedIds = await hardDeleteTargets(targets, {id: 0, with_file: false})
      invalidateMediaDerivedCaches()
      sendOk(res, {deletedIds})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while purging expired trash.')
    }
  }

  return {
    numberOfMediaWithTag,
    numberOfMediaWithTags,
    updatePath,
    update,
    deleteOne,
    deleteMany,
    startDeleteJob,
    getDeleteJob: bulkJobAction((id, body) => getBulkJob(id, {withIds: body.with_ids})),
    stopDeleteJob: bulkJobAction(stopBulkJob),
    resumeDeleteJob: bulkJobAction(id => resumeBulkJob(id)),
    listTrash,
    restoreTrash,
    purgeTrash,
    purgeExpiredTrash,
    getOneById,
    getAll,
    folderBrowse,
    getFilteredIds,
    locate,
    getBasicsByIds,
    getSelectionStats,
    getThumbs,
    getStats,
    similarByVisual,
    suggestTagsFromSimilar,
    semanticSearch,
    similarMarkerMoments,
    similarByClip,
    similarHybrid,
    merge,
    duplicateGroups,
    duplicateGroupsProgress,
  }
}
