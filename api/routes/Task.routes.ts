import fs from 'fs'
import path from 'path'
import {Transform} from 'stream'
import {pipeline} from 'stream/promises'
import {MANUAL_MODEL_MAX_BYTES, MANUAL_MODELS, type ManualModelKind} from '../../shared/manualModels'
import {getFaceModelsRoot} from '../services/faceOrtRuntime'
import {installManualModel} from '../services/manualModelImport'
import type { ApiDb } from '../types/db'
import type { Express, NextFunction, Request, RequestHandler, Response, Router } from 'express'
import { apiErrorMessage, apiErrorStack } from '../types/errors'
import express from 'express'
import { validateBody, validateQuery } from '../middleware/validateBody'
import { isSingleItemRequest, requireHeavyTaskSlot } from '../middleware/heavyTaskSlot'
import {LibraryActionApplyRequestSchema, LibraryActionPreviewRequestSchema} from '../../shared/libraryActions'
import type { HeavyTaskKind } from '../../shared/heavyTaskConflict'
import {
  PathPayloadSchema,
  DeleteDuplicateFileRequestSchema,
  CheckFilesPayloadSchema,
  AddMediaRequestSchema,
  AddMediaBulkRequestSchema,
  ParsePathTagsRequestSchema,
  ApplyParseLibraryTagsRequestSchema,
  RenameFileRequestSchema,
  OpenPathRequestSchema,
  OpenInExternalPlayerRequestSchema,
  GetFileListRequestSchema,
  UpdateMediaInfoRequestSchema,
  EnsureMediaMetadataBulkRequestSchema,
  SearchMediaByPathRequestSchema,
  UpdateMediaMultipleRequestSchema,
  DatabaseSizesRequestSchema,
  DeleteDbRequestSchema,
  CompactDatabaseRequestSchema,
  DuplicateDbRequestSchema,
  MergeLibraryRequestSchema,
  FolderSizeRequestSchema,
  ClearDataRequestSchema,
  CreateThumbRequestSchema,
  CreateImageRequestSchema,
  CreateMarkThumbRequestSchema,
  VideoPreviewTaskRequestSchema,
  ConvertVideosRequestSchema,
  UpscaleVideosRequestSchema,
  UpscalePreviewFrameRequestSchema,
  UpscaleCustomModelDeleteRequestSchema,
  UpscaleCatalogModelRequestSchema,
  TestVideoSegmentRequestSchema,
  TrimVideoRequestSchema,
  TrimVideoDeleteOriginalRequestSchema,
  SuggestTagsRequestSchema,
  BackupNameRequestSchema,
  FaceMediaIdRequestSchema,
  FaceAssignRequestSchema,
  FaceClearRequestSchema,
  FaceTagIdRequestSchema,
  FaceTagIdQuerySchema,
  FaceStreamDetectionRequestSchema,
  FaceStreamEnrollmentRequestSchema,
  FaceStreamMatchingRequestSchema,
  FaceEnrollmentQualityReportRequestSchema,
  AutoChapterStreamRequestSchema,
  GenerateAutoChaptersRequestSchema,
  ExportMarkClipsRequestSchema,
} from '../../shared/schemas/requests'

type TaskHandlers = Record<string, RequestHandler | undefined>

function loadTaskHandlers(db: ApiDb): TaskHandlers {
  try {
    const createTaskController = require('../controllers/Task.controller').default as (
      database: ApiDb,
    ) => TaskHandlers
    return createTaskController(db)
  } catch (err) {
    console.error(
      'Task.controller unavailable, using video core fallback:',
      apiErrorStack(err) || apiErrorMessage(err),
    )
    const createTaskVideoCoreController = require('../controllers/taskVideoCore.controller').default as (
      database: ApiDb,
    ) => TaskHandlers
    return createTaskVideoCoreController(db)
  }
}

function loadMigrateHandlers(db: ApiDb): TaskHandlers | null {
  try {
    const createTasksMigrateFromLowDbController = require(
      '../controllers/tasks/TasksMigrateFromLowDb.controller',
    ).default as (database: ApiDb) => TaskHandlers
    return createTasksMigrateFromLowDbController(db)
  } catch (err) {
    console.error(
      'Migration Task routes unavailable:',
      apiErrorStack(err) || apiErrorMessage(err),
    )
    return null
  }
}

export default function registerRoutes(app: Express, db: ApiDb) {
  const router = express.Router()

  const importingModels = new Set<string>()
  router.post('/importModel', async (req, res) => {
    const kind = String(req.query.kind || '')
    if (!Object.prototype.hasOwnProperty.call(MANUAL_MODELS, kind) || (!req.is('application/octet-stream') && !req.is('application/json'))) {
      res.status(400).json({message: 'Invalid model or upload type'})
      return
    }
    if (importingModels.has(kind)) {
      res.status(409).json({message: 'A model import is already in progress'})
      return
    }
    importingModels.add(kind)
    const modelsRoot = getFaceModelsRoot(db)
    const maxBytes = MANUAL_MODEL_MAX_BYTES
    const maxLabel = `${maxBytes / 1024 ** 3} GB`
    let temporary: string | undefined
    try {
      const reset = {
        clip: () => import('../services/clipEmbeddingModel'),
        faceDetect: () => import('../services/faceDetector'),
        faceEmbed: () => import('../services/faceEmbedRuntime'),
        faceAlign: () => import('../services/faceAlign'),
        faceGender: () => import('../services/faceGender'),
      }
      const service = await reset[kind as ManualModelKind]()
      if (service.isModelImportBusy()) throw new Error('Model is in use or loading. Stop the task or restart the app before importing.')
      await fs.promises.mkdir(modelsRoot, {recursive: true})
      let upload: string
      let zipped: boolean
      if (req.is('application/json')) {
        const source = req.body?.path
        if (typeof source !== 'string' || !path.isAbsolute(source)) throw new Error('Expected an absolute model file path')
        upload = await fs.promises.realpath(source)
        const info = await fs.promises.stat(upload)
        if (!info.isFile() || info.size > maxBytes) throw new Error(`Invalid model file or file exceeds ${maxLabel}`)
        const extension = path.extname(upload).toLowerCase()
        const allowed = kind === 'clip' ? ['.zip'] : ['.onnx', '.zip']
        if (!allowed.includes(extension)) throw new Error('Unsupported model file format')
        zipped = extension === '.zip'
      } else {
        temporary = await fs.promises.mkdtemp(path.join(modelsRoot, '.upload-'))
        let bytes = 0
        const limit = new Transform({transform(chunk, _encoding, callback) {
          bytes += chunk.length
          callback(bytes > maxBytes ? new Error(`Upload exceeds ${maxLabel}`) : null, chunk)
        }})
        upload = path.join(temporary, 'model')
        await pipeline(req, limit, fs.createWriteStream(upload))
        zipped = req.query.zip === '1'
      }
      if (service.isModelImportBusy()) throw new Error('Model is in use or loading. Stop the task before importing.')
      await installManualModel(upload, zipped, kind as ManualModelKind, modelsRoot)
      if ('clearModelImportError' in service) service.clearModelImportError()
      res.json({installed: true})
    } catch (error) {
      if (!res.destroyed) res.status(400).json({message: apiErrorMessage(error)})
    } finally {
      importingModels.delete(kind)
      if (temporary) await fs.promises.rm(temporary, {recursive: true, force: true})
    }
  })

  let taskHandlers: TaskHandlers | null = null
  const getTask = (): TaskHandlers => {
    taskHandlers ??= loadTaskHandlers(db)
    return taskHandlers
  }

  let migrateHandlers: TaskHandlers | null | undefined
  const getMigrate = (): TaskHandlers | null => {
    if (migrateHandlers === undefined) {
      migrateHandlers = loadMigrateHandlers(db)
    }
    return migrateHandlers
  }

  const lazyMigrate = (handler: string): RequestHandler => {
    return (req, res, next) => {
      const handlers = getMigrate()
      const fn = handlers?.[handler]
      if (typeof fn !== 'function') {
        res.sendStatus(404)
        return
      }
      return fn(req, res, next)
    }
  }

  router.post('/checkDataForMigrateFromLowDb', lazyMigrate('checkDataForMigrateFromLowDb'))
  router.post('/cleanLowDb', lazyMigrate('cleanDataLowDb'))
  router.post('/createBackupLowDb', lazyMigrate('createBackupLowDb'))
  router.post('/migrateFromLowDb', lazyMigrate('migrateFromLowDb'))

  const register = (
    method: 'get' | 'post',
    route: string,
    handler: string,
    middleware?: RequestHandler | RequestHandler[],
  ) => {
    const middlewares = Array.isArray(middleware) ? middleware : middleware ? [middleware] : []
    const routeHandler = router[method].bind(router) as Router['post']
    const lazyHandler: RequestHandler = (req: Request, res: Response, next: NextFunction) => {
      const taskHandler = getTask()[handler]
      if (typeof taskHandler !== 'function') {
        res.sendStatus(404)
        return
      }
      return taskHandler(req, res, next)
    }
    routeHandler(route, ...middlewares, lazyHandler)
  }

  /** Heavy streams answer 409 while another client runs a conflicting task; single-item runs pass. */
  const heavyUnlessSingle = (kind: HeavyTaskKind) => requireHeavyTaskSlot(req => isSingleItemRequest(req) ? null : kind)

  register('post', '/convertVideos', 'convertVideos', validateBody(ConvertVideosRequestSchema))
  register('post', '/createTestVideoSegment', 'createTestVideoSegment', validateBody(TestVideoSegmentRequestSchema))
  register('post', '/trimVideo', 'trimVideo', validateBody(TrimVideoRequestSchema))
  register('post', '/trimDeleteOriginal', 'trimDeleteOriginal', validateBody(TrimVideoDeleteOriginalRequestSchema))
  register('get', '/trim/:jobId', 'trimStatus')
  register('post', '/trim/:jobId/cancel', 'cancelTrim')
  register('post', '/upscaleVideos', 'startUpscaleVideos', validateBody(UpscaleVideosRequestSchema))
  register('post', '/upscale/preview-frame', 'upscalePreviewFrame', validateBody(UpscalePreviewFrameRequestSchema))
  register('get', '/upscale', 'upscaleJobs')
  register('get', '/upscale/engine', 'upscaleEngineStatus')
  register('get', '/upscale/models', 'upscaleCustomModels')
  register('post', '/upscale/models/upload', 'uploadUpscaleCustomModel')
  register('post', '/upscale/models/delete', 'deleteUpscaleCustomModel', validateBody(UpscaleCustomModelDeleteRequestSchema))
  register('post', '/upscale/catalog/download', 'downloadUpscaleCatalogModel', validateBody(UpscaleCatalogModelRequestSchema))
  register('post', '/upscale/catalog/delete', 'deleteUpscaleCatalogModel', validateBody(UpscaleCatalogModelRequestSchema))
  register('get', '/upscale/:jobId', 'upscaleStatus')
  register('post', '/upscale/:jobId/cancel', 'cancelUpscale')
  register('get', '/conversion/:jobId', 'conversionStatus')
  register('post', '/conversion/cancel-all', 'cancelAllConversions')
  register('post', '/conversion/:jobId/cancel', 'cancelConversion')

  register('post', '/checkFileExists', 'checkFileExists', validateBody(PathPayloadSchema))
  register('post', '/checkFilesExists', 'checkFilesExists', validateBody(CheckFilesPayloadSchema))
  register('post', '/renameFile', 'renameFile', validateBody(RenameFileRequestSchema))
  register('post', '/openPath', 'openPath', validateBody(OpenPathRequestSchema))
  register('post', '/openInExternalPlayer', 'openInExternalPlayer', validateBody(OpenInExternalPlayerRequestSchema))
  register('post', '/getFileList', 'getFileList', validateBody(GetFileListRequestSchema))

  register('post', '/addMedia', 'addMedia', validateBody(AddMediaRequestSchema))
  register('post', '/addMediaBulk', 'addMediaBulk', validateBody(AddMediaBulkRequestSchema))
  register('post', '/addMediaVideo', 'addMediaVideo', validateBody(AddMediaRequestSchema))
  register('post', '/addMediaImage', 'addMediaImage', validateBody(AddMediaRequestSchema))
  register('post', '/addMediaAudio', 'addMediaAudio', validateBody(AddMediaRequestSchema))
  register('post', '/addMediaText', 'addMediaText', validateBody(AddMediaRequestSchema))

  register('post', '/updateMediaInfo', 'updateMediaInfo', validateBody(UpdateMediaInfoRequestSchema))
  register('post', '/ensureImageDimensions', 'ensureImageDimensions', validateBody(UpdateMediaInfoRequestSchema))
  register('post', '/ensureMediaMetadataBulk', 'ensureMediaMetadataBulk', validateBody(EnsureMediaMetadataBulkRequestSchema))
  register('post', '/createThumbForVideo', 'createThumbForVideo', validateBody(VideoPreviewTaskRequestSchema))
  register('post', '/createThumb', 'createThumb', validateBody(CreateThumbRequestSchema))
  register('post', '/createMarkThumbForMark', 'createMarkThumbForMark', validateBody(CreateMarkThumbRequestSchema))
  register('post', '/createGrid', 'createGrid', validateBody(VideoPreviewTaskRequestSchema))
  register('post', '/createTimeline', 'createTimeline', validateBody(VideoPreviewTaskRequestSchema))

  register('get', '/getConfig', 'getConfig')
  register('get', '/getMachineId', 'getMachineId')

  register('post', '/createImage', 'createImage', validateBody(CreateImageRequestSchema))
  register('post', '/deleteFile', 'deleteFile', validateBody(PathPayloadSchema))
  register('post', '/deleteDuplicateFile', 'deleteDuplicateFile', validateBody(DeleteDuplicateFileRequestSchema))
  register('post', '/deleteDb', 'deleteDb', validateBody(DeleteDbRequestSchema))
  register('post', '/duplicateDb', 'duplicateDb', validateBody(DuplicateDbRequestSchema))
  register('post', '/streamMergeLibrary', 'streamMergeLibrary', validateBody(MergeLibraryRequestSchema))
  register('post', '/getDatabaseSizes', 'getDatabaseSizes', validateBody(DatabaseSizesRequestSchema))
  register('post', '/compactDatabase', 'compactDatabase', validateBody(CompactDatabaseRequestSchema))
  register('post', '/getFolderSize', 'getFolderSize', validateBody(FolderSizeRequestSchema))
  register('post', '/clearData', 'clearData', validateBody(ClearDataRequestSchema))
  register('post', '/searchMediaByPath', 'searchMediaByPath', validateBody(SearchMediaByPathRequestSchema))
  register('post', '/updateMediaMultiple', 'updateMediaMultiple', validateBody(UpdateMediaMultipleRequestSchema))

  register('get', '/getMostPopularWordsFromMedia', 'getMostPopularWordsFromMedia')
  register('get', '/suggestTagsFromPaths', 'suggestTagsFromPaths', validateQuery(SuggestTagsRequestSchema))
  register('post', '/suggestTagsFromPaths', 'suggestTagsFromPaths', validateBody(SuggestTagsRequestSchema))
  register('get', '/clipModelStatus', 'clipModelStatus')
  register('post', '/downloadClipModel', 'downloadClipModel', validateBody(BackupNameRequestSchema))

  register('get', '/faceModelStatus', 'faceModelStatus')
  register('post', '/downloadFaceModel', 'downloadFaceModel', validateBody(BackupNameRequestSchema))
  register('get', '/faceEmbedModelStatus', 'faceEmbedModelStatus')
  register('post', '/downloadFaceEmbedModel', 'downloadFaceEmbedModel', validateBody(BackupNameRequestSchema))
  register('get', '/faceDetectionStatus', 'faceDetectionStatus')
  register('get', '/faceMatchStatus', 'faceMatchStatus')
  register('get', '/facesForMedia', 'facesForMedia', validateQuery(FaceMediaIdRequestSchema))
  register('post', '/detectFacesForMedia', 'detectFacesForMedia', validateBody(FaceMediaIdRequestSchema))
  register('post', '/matchFacesForMedia', 'matchFacesForMedia', validateBody(FaceMediaIdRequestSchema))
  register('post', '/assignFacePerformer', 'assignFacePerformer', validateBody(FaceAssignRequestSchema))
  register('post', '/clearFacePerformer', 'clearFacePerformer', validateBody(FaceClearRequestSchema))
  register('get', '/enrollmentQualityForTag', 'enrollmentQualityForTag', validateQuery(FaceTagIdQuerySchema))
  register('post', '/enrollTagFaces', 'enrollTagFacesForTag', validateBody(FaceTagIdRequestSchema))
  register('post', '/streamEnrollmentQualityReport', 'streamEnrollmentQualityReport', validateBody(FaceEnrollmentQualityReportRequestSchema))
  register('post', '/streamFaceDetection', 'streamFaceDetection', [validateBody(FaceStreamDetectionRequestSchema), heavyUnlessSingle('faceDetection')])
  register('post', '/streamFaceEnrollment', 'streamFaceEnrollment', [validateBody(FaceStreamEnrollmentRequestSchema), requireHeavyTaskSlot('faceDetection')])
  register('post', '/streamFaceMatching', 'streamFaceMatching', [validateBody(FaceStreamMatchingRequestSchema), heavyUnlessSingle('faceDetection')])

  register('post', '/parsePathTags', 'parsePathTags', validateBody(ParsePathTagsRequestSchema))
  register('get', '/parseLibraryTagsStatus', 'parseLibraryTagsStatus')
  register('post', '/streamParseLibraryTagsPreview', 'streamParseLibraryTagsPreview', requireHeavyTaskSlot('parseLibraryTags'))
  register('post', '/applyParseLibraryTags', 'applyParseLibraryTagsPreview', validateBody(ApplyParseLibraryTagsRequestSchema))

  register('get', '/parserStatus', 'parserStatus')
  register('post', '/downloadParserModel', 'downloadParserModel', validateBody(BackupNameRequestSchema))

  register('get', '/contentHashBackfillStatus', 'contentHashBackfillStatus')
  register('post', '/streamContentHashBackfill', 'streamContentHashBackfill', requireHeavyTaskSlot('backfill:contentHash'))
  register('get', '/oshashBackfillStatus', 'oshashBackfillStatus')
  register('post', '/streamOshashBackfill', 'streamOshashBackfill', requireHeavyTaskSlot('backfill:oshash'))
  register('get', '/fingerprintBackfillStatus', 'fingerprintBackfillStatus')
  register('post', '/streamFingerprintBackfill', 'streamFingerprintBackfill', requireHeavyTaskSlot('backfill:fingerprint'))
  register('get', '/visualHashBackfillStatus', 'visualHashBackfillStatus')
  register('post', '/streamVisualHashBackfill', 'streamVisualHashBackfill', requireHeavyTaskSlot('backfill:visualHash'))
  register('get', '/clipEmbeddingBackfillStatus', 'clipEmbeddingBackfillStatus')
  register('post', '/streamClipEmbeddingBackfill', 'streamClipEmbeddingBackfill', requireHeavyTaskSlot('backfill:clipEmbedding'))
  register('get', '/videoCodecBackfillStatus', 'videoCodecBackfillStatus')
  register('post', '/streamVideoCodecBackfill', 'streamVideoCodecBackfill', requireHeavyTaskSlot('backfill:videoCodec'))
  register('get', '/mediaCreatedBackfillStatus', 'mediaCreatedBackfillStatus')
  register('post', '/streamMediaCreatedBackfill', 'streamMediaCreatedBackfill', requireHeavyTaskSlot('backfill:mediaCreated'))
  register('get', '/videoImagesGenerationStatus', 'videoImagesGenerationStatus')
  register('post', '/streamVideoImagesGeneration', 'streamVideoImagesGeneration', heavyUnlessSingle('videoImages'))
  register('get', '/visualSearchQuickSample', 'visualSearchQuickSample')
  register('get', '/autoChapterGenerationStatus', 'autoChapterGenerationStatus')
  register('post', '/generateAutoChapters', 'generateAutoChapters', validateBody(GenerateAutoChaptersRequestSchema))
  register('post', '/streamAutoChapterGeneration', 'streamAutoChapterGeneration', [validateBody(AutoChapterStreamRequestSchema), heavyUnlessSingle('autoChapters')])
  register('get', '/imageThumbsGenerationStatus', 'imageThumbsGenerationStatus')
  register('post', '/streamImageThumbsGeneration', 'streamImageThumbsGeneration', heavyUnlessSingle('videoImages'))
  register('get', '/tagImageAiUpscaleStatus', 'tagImageAiUpscaleStatus')
  register('post', '/streamTagImageAiUpscale', 'streamTagImageAiUpscale', requireHeavyTaskSlot('tagImageUpscale'))
  register('post', '/previewLibraryAction', 'previewLibraryAction', validateBody(LibraryActionPreviewRequestSchema))
  register('post', '/applyLibraryAction', 'applyLibraryAction', validateBody(LibraryActionApplyRequestSchema))
  register('get', '/missingMediaStatus', 'missingMediaStatus')
  register('post', '/streamFileAvailability', 'streamFileAvailability', requireHeavyTaskSlot('findMissing'))
  register('post', '/streamFindMissingMedia', 'streamFindMissingMedia', requireHeavyTaskSlot('findMissing'))
  register('post', '/relinkMissingMedia', 'relinkMissingMedia')
  register('post', '/streamScanFolderDuplicates', 'streamScanFolderDuplicates', requireHeavyTaskSlot('mediaAdding'))
  register('post', '/exportMarkClips', 'exportMarkClips', [validateBody(ExportMarkClipsRequestSchema), requireHeavyTaskSlot('markClipsExport')])

  app.use('/api/Task', router)
}
