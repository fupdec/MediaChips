import type { ApiDb } from '../types/db'
import type { ApiRequest, ApiResponse } from '../types/http'
import createTaskControllerShared from './tasks/taskControllerShared'
import createTasksFileController from './tasks/TasksFile.controller'
import createTasksMediaController from './tasks/TasksMedia.controller'
import createTasksVideoPreviewController from './tasks/TasksVideoPreview.controller'
import createTasksDatabaseController from './tasks/TasksDatabase.controller'
import createTasksTaggingController from './tasks/TasksTagging.controller'
import createTasksFacesController from './tasks/TasksFaces.controller'
import createTasksMaintenanceController from './tasks/TasksMaintenance.controller'
import createTasksLibraryActionsController from './tasks/TasksLibraryActions.controller'
import { startVideoConversion, getVideoConversionJob, cancelVideoConversion, cancelAllVideoConversions } from '../services/videoConversionService'
import { startVideoTrim, getVideoTrimJob, cancelVideoTrim, deleteTrimOriginal } from '../services/videoTrimService'
import { startVideoUpscale, getVideoUpscaleJob, cancelVideoUpscale, listActiveVideoUpscaleJobs, isUpscaleModelInUse, upscalePreviewFrame as generateUpscalePreviewFrame } from '../services/videoUpscaleService'
import { deleteCustomUpscaleModel, ensureCustomUpscaleModelsDir, importCustomUpscaleModelFile, listCustomUpscaleModels } from '../services/upscaleCustomModels'
import { deleteUpscaleCatalogModel, listUpscaleCatalogStatus, startUpscaleCatalogDownload } from '../services/upscaleModelCatalog'
import { findInstalledRealesrganEngine, REALESRGAN_ENGINE_DOWNLOAD_SIZE_MB } from '../services/realesrganEngine'
import { sendBadRequest, sendNotFound, sendOk } from '../types/errors'
import { createMediaRepository } from '../db/repositories/media'
import { createMediaTypesRepository } from '../db/repositories/mediaTypes'
import { isVideoMediaType } from '../utils/mediaType'
import type { ConvertVideosPayload, TestVideoSegmentPayload, TrimVideoPayload, TrimVideoDeleteOriginalPayload, UpscalePreviewFramePayload, UpscaleVideosPayload } from '@shared/api/payloads'
import fs from 'fs'
import path from 'path'
import { cutVideoSegment, ffprobe, resolveFfprobeDuration } from '../utils/ffmpeg'

export default function createTaskController(db: ApiDb) {
  const shared = createTaskControllerShared(db)

  const convertVideos = (req: ApiRequest, res: ApiResponse) => {
    try {
      const body = req.body as unknown as ConvertVideosPayload
      const mediaRepo = createMediaRepository(db.drizzle)
      for (const item of body.items) {
        const media = mediaRepo.findById(item.id)
        if (!media) return sendBadRequest(res, `Media ${item.id} not found`)
        if (String(media.path) !== item.path) return sendBadRequest(res, `Media path mismatch for ${item.id}`)
      }
      return sendOk(res, {data: startVideoConversion(db, body.items, body.options)})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  const createTestVideoSegment = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const body = req.body as unknown as TestVideoSegmentPayload
      const mediaRepo = createMediaRepository(db.drizzle)
      const media = mediaRepo.findById(body.id)
      if (!media) return sendBadRequest(res, `Media ${body.id} not found`)
      if (String(media.path) !== body.path) return sendBadRequest(res, `Media path mismatch for ${body.id}`)
      if (!fs.existsSync(body.path)) return sendBadRequest(res, 'Source file not found')
      fs.mkdirSync(body.destination, {recursive: true})
      const parsed = path.parse(body.path)
      let output = path.join(body.destination, `${parsed.name}_TEST_5S.mp4`)
      let index = 1
      while (fs.existsSync(output)) output = path.join(body.destination, `${parsed.name}_TEST_5S_${++index}.mp4`)
      const probe = await ffprobe(body.path)
      const duration = await resolveFfprobeDuration(body.path, probe.format?.duration)
      if (!duration || duration <= 0) return sendBadRequest(res, 'Source has no usable duration')
      const durationSeconds = Math.min(5, duration)
      const startSeconds = Math.max(0, (duration - durationSeconds) / 2)
      await cutVideoSegment({input: body.path, outputPath: output, startSeconds, durationSeconds})
      return sendOk(res, {data: {outputPath: output, durationSeconds}})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }

  const trimVideo = (req: ApiRequest, res: ApiResponse) => {
    try {
      const body = req.body as unknown as TrimVideoPayload
      const mediaRepo = createMediaRepository(db.drizzle)
      const media = mediaRepo.findById(body.id)
      if (!media) return sendBadRequest(res, `Media ${body.id} not found`)
      if (String(media.path) !== body.path) return sendBadRequest(res, `Media path mismatch for ${body.id}`)
      return sendOk(res, {data: startVideoTrim(db, body)})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  const trimStatus = (req: ApiRequest, res: ApiResponse) => {
    const job = getVideoTrimJob(String(req.params.jobId))
    return job ? sendOk(res, {data: job}) : sendNotFound(res, 'Trim job not found')
  }
  const cancelTrim = (req: ApiRequest, res: ApiResponse) => sendOk(res, {data: {cancelled: cancelVideoTrim(String(req.params.jobId))}})
  const trimDeleteOriginal = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const body = req.body as unknown as TrimVideoDeleteOriginalPayload
      return sendOk(res, {data: await deleteTrimOriginal(db, body)})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }

  /** Only videos already in the library: each item must match its card's path and be a video card. */
  const startUpscaleVideos = (req: ApiRequest, res: ApiResponse) => {
    try {
      const body = req.body as unknown as UpscaleVideosPayload
      const mediaRepo = createMediaRepository(db.drizzle)
      const mediaTypesRepo = createMediaTypesRepository(db.drizzle)
      for (const item of body.items) {
        const media = mediaRepo.findById(item.id)
        if (!media || media.deletedAt) return sendBadRequest(res, `Media ${item.id} is not in the library`)
        if (String(media.path) !== item.path) return sendBadRequest(res, `Media path mismatch for ${item.id}`)
        if (!isVideoMediaType(mediaTypesRepo.findById(Number(media.mediaTypeId)))) return sendBadRequest(res, `Media ${item.id} is not a video`)
      }
      return sendOk(res, {data: startVideoUpscale(db, body.items, body.options)})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  const upscaleStatus = (req: ApiRequest, res: ApiResponse) => {
    const job = getVideoUpscaleJob(String(req.params.jobId))
    return job ? sendOk(res, {data: job}) : sendNotFound(res, 'Upscale job not found')
  }
  const upscaleJobs = (_req: ApiRequest, res: ApiResponse) => sendOk(res, {data: listActiveVideoUpscaleJobs()})
  const cancelUpscale = (req: ApiRequest, res: ApiResponse) => sendOk(res, {data: {cancelled: cancelVideoUpscale(String(req.params.jobId))}})
  const upscaleEngineStatus = async (_req: ApiRequest, res: ApiResponse) => {
    try {
      const engine = await findInstalledRealesrganEngine(db)
      return sendOk(res, {data: {installed: Boolean(engine), downloadSizeMb: REALESRGAN_ENGINE_DOWNLOAD_SIZE_MB}})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  const upscaleCustomModels = async (_req: ApiRequest, res: ApiResponse) => {
    try {
      const dir = ensureCustomUpscaleModelsDir(db)
      return sendOk(res, {data: {dir, models: await listCustomUpscaleModels(db), catalog: listUpscaleCatalogStatus(db)}})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  /** Starts the download and returns at once; progress comes from the model list. */
  const downloadUpscaleCatalogModel = (req: ApiRequest, res: ApiResponse) => {
    try {
      startUpscaleCatalogDownload(db, (req.body as unknown as {key: string}).key)
      return sendOk(res, {data: {catalog: listUpscaleCatalogStatus(db)}})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  const deleteUpscaleCatalogModelHandler = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const {key} = req.body as unknown as {key: string}
      if (isUpscaleModelInUse({source: 'catalog', id: key})) return sendBadRequest(res, 'The model is used by a running upscale. Stop it first.')
      await deleteUpscaleCatalogModel(db, key)
      return sendOk(res, {data: {catalog: listUpscaleCatalogStatus(db)}})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  /** Raw body: one `.param`, `.bin` or `.zip` named by `?file=`. */
  const uploadUpscaleCustomModel = async (req: ApiRequest, res: ApiResponse) => {
    if (!req.is('application/octet-stream')) return sendBadRequest(res, 'Expected application/octet-stream')
    try {
      const ids = await importCustomUpscaleModelFile(db, String(req.query.file || ''), req)
      return sendOk(res, {data: {ids, models: await listCustomUpscaleModels(db)}})
    } catch (error) {
      if (!res.destroyed) return sendBadRequest(res, error instanceof Error ? error.message : String(error))
    }
  }
  const deleteUpscaleCustomModel = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const {id} = req.body as unknown as {id: string}
      if (isUpscaleModelInUse({source: 'custom', id})) return sendBadRequest(res, 'The model is used by a running upscale. Stop it first.')
      const deleted = await deleteCustomUpscaleModel(db, id)
      return sendOk(res, {data: {deleted, models: await listCustomUpscaleModels(db)}})
    } catch (error) { return sendBadRequest(res, error instanceof Error ? error.message : String(error)) }
  }
  const upscalePreviewFrame = async (req: ApiRequest, res: ApiResponse) => {
    const controller = new AbortController()
    // The request closes as soon as its body is read; only the response tells that the client left.
    const onClose = () => { if (!res.writableEnded) controller.abort() }
    res.on('close', onClose)
    try {
      const body = req.body as unknown as UpscalePreviewFramePayload
      const mediaRepo = createMediaRepository(db.drizzle)
      const mediaTypesRepo = createMediaTypesRepository(db.drizzle)
      const media = mediaRepo.findById(body.item.id)
      if (!media || media.deletedAt) return sendBadRequest(res, `Media ${body.item.id} is not in the library`)
      if (String(media.path) !== body.item.path) return sendBadRequest(res, `Media path mismatch for ${body.item.id}`)
      if (!isVideoMediaType(mediaTypesRepo.findById(Number(media.mediaTypeId)))) return sendBadRequest(res, `Media ${body.item.id} is not a video`)
      const result = await generateUpscalePreviewFrame(db, body.item, body.options, controller.signal)
      if (res.writableEnded) return
      return sendOk(res, {data: result})
    } catch (error) {
      if (controller.signal.aborted || res.writableEnded) return
      return sendBadRequest(res, error instanceof Error ? error.message : String(error))
    } finally {
      res.off('close', onClose)
    }
  }

  const conversionStatus = (req: ApiRequest, res: ApiResponse) => {
    const job = getVideoConversionJob(String(req.params.jobId))
    return job ? sendOk(res, {data: job}) : sendNotFound(res, 'Conversion job not found')
  }
  const cancelConversion = (req: ApiRequest, res: ApiResponse) => sendOk(res, {data: {cancelled: cancelVideoConversion(String(req.params.jobId))}})
  const cancelAllConversions = (_req: ApiRequest, res: ApiResponse) => sendOk(res, {data: {cancelled: cancelAllVideoConversions()}})

  const importSavedFilters = (_req: ApiRequest, _res: ApiResponse) => {
    // res.status(201).send(_saved_filters.savedFilters)
  }

  return {
    importSavedFilters,
    convertVideos,
    createTestVideoSegment,
    trimVideo,
    trimStatus,
    cancelTrim,
    trimDeleteOriginal,
    startUpscaleVideos,
    upscaleStatus,
    upscaleJobs,
    cancelUpscale,
    upscaleEngineStatus,
    upscaleCustomModels,
    uploadUpscaleCustomModel,
    deleteUpscaleCustomModel,
    downloadUpscaleCatalogModel,
    deleteUpscaleCatalogModel: deleteUpscaleCatalogModelHandler,
    upscalePreviewFrame,
    conversionStatus,
    cancelConversion,
    cancelAllConversions,
    ...createTasksFileController(shared),
    ...createTasksMediaController(shared),
    ...createTasksVideoPreviewController(shared),
    ...createTasksDatabaseController(shared),
    ...createTasksTaggingController(shared),
    ...createTasksFacesController(shared),
    ...createTasksMaintenanceController(shared),
    ...createTasksLibraryActionsController(shared),
  }
}
