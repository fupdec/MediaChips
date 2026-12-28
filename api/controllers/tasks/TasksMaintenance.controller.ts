import {iterateFileAvailability} from '../../services/fileAvailability'
import {createRequestAbortSignal} from '../../services/requestAbortSignal'
import type { TaskControllerShared } from '../../types/tasks'
import { sendControllerError, sendOk } from '../../types/errors'
import type { ApiRequest, ApiResponse } from '../../types/http'
import { runNdjsonAsyncGenerator } from './ndjsonStreamRunner'
import {applyMediaRelinks} from '../../services/mediaRelink'
import {
  getContentHashBackfillStatus,
  getFingerprintBackfillStatus,
  getOshashBackfillStatus,
  iterateContentHashBackfill,
  iterateFingerprintBackfill,
  iterateOshashBackfill,
} from '../../services/mediaFingerprintBackfill'
import {
  getVideoCodecBackfillStatus,
  iterateVideoCodecBackfill,
} from '../../services/videoCodecBackfill'
import {
  getMediaCreatedBackfillStatus,
  iterateMediaCreatedBackfill,
} from '../../services/mediaCreatedBackfill'
import {
  getMissingMediaStatus,
  iterateMissingMediaSearch,
} from '../../services/missingMediaFinder'
import {
  getImageThumbsGenerationStatus,
  iterateImageThumbsGeneration,
} from '../../services/imageThumbsGeneration'
import { iterateScanFolderDuplicates } from '../../services/scanFolderDuplicates'
import {
  getTagImageAiUpscaleStatus,
  iterateTagImageAiUpscale,
} from '../../services/tagImageAiUpscale'
import {
  getVisualHashBackfillStatus,
  iterateVisualHashBackfill,
} from '../../services/visualHashBackfill'
import {
  getClipEmbeddingBackfillStatus,
  iterateClipEmbeddingBackfill,
  listVisualSearchQuickSampleIds,
} from '../../services/mediaClipEmbeddings'
import {clampVisualSearchQuickSampleSize} from '../../../shared/visualSearchQuick'
import {
  generateAutoChaptersForMedia,
  getAutoChapterGenerationStatus,
  iterateAutoChapterGeneration,
} from '../../services/autoChapterDetect'
import {iterateMarkClipsExport} from '../../services/markClipsExport'

export default function createTasksMaintenanceController(shared: TaskControllerShared) {
  const {
    db,
    getDbPath,
    getVideoImagesGeneration,
    getImageMedia,
  } = shared


  const contentHashBackfillStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getContentHashBackfillStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while checking content hash status.")
    }
  }

  const oshashBackfillStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getOshashBackfillStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking oshash status.')
    }
  }

  const fingerprintBackfillStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getFingerprintBackfillStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking fingerprint status.')
    }
  }

  const videoCodecBackfillStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getVideoCodecBackfillStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking video codec status.')
    }
  }

  const streamVideoCodecBackfill = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while backfilling video codecs.',
      iterate: (shouldStop) => iterateVideoCodecBackfill(db, {
        shouldStop,
        force: String(req.query.force || '').toLowerCase() === 'true',
      }),
    })
  }

  const mediaCreatedBackfillStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getMediaCreatedBackfillStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking media created date status.')
    }
  }

  const streamMediaCreatedBackfill = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while backfilling media created dates.',
      iterate: (shouldStop) => iterateMediaCreatedBackfill(db, {
        shouldStop,
        force: String(req.query.force || '').toLowerCase() === 'true',
      }),
    })
  }

  const imageThumbsGenerationStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getImageThumbsGenerationStatus(db, getDbPath() ?? '')
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking image thumbnails generation status.')
    }
  }

  const streamImageThumbsGeneration = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while generating image thumbnails.',
      iterate: (shouldStop) => iterateImageThumbsGeneration(db, getDbPath() ?? '', getImageMedia() as unknown as {
        getImageMetadata: (path: string) => Promise<unknown>
        createImageThumb: (path: string, id: unknown, dbPath: string) => Promise<void>
      }, {
        shouldStop,
        force: String(req.query.force || '').toLowerCase() === 'true',
      }),
    })
  }

  const videoImagesGenerationStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getVideoImagesGeneration().getVideoImagesGenerationStatus(db, getDbPath())
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking video images generation status.')
    }
  }

  const streamVideoImagesGeneration = async (req: ApiRequest, res: ApiResponse) => {
    const imageType = String(req.query.type || '').toLowerCase()
    const mediaIds = Array.isArray(req.body?.mediaIds) ? req.body.mediaIds : undefined
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while generating video images.',
      iterate: (shouldStop) => getVideoImagesGeneration().iterateVideoImagesGeneration(db, getDbPath(), imageType, {
        shouldStop,
        force: String(req.query.force || '').toLowerCase() === 'true'
          || Boolean(req.body?.force),
        mediaIds,
      }),
    })
  }

  const visualSearchQuickSample = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const limit = clampVisualSearchQuickSampleSize(
        req.query?.limit != null ? Number(req.query.limit) : undefined,
      )
      const ids = listVisualSearchQuickSampleIds(db, limit)
      sendOk(res, {ids, limit, count: ids.length})
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while building visual search sample.')
    }
  }

  const autoChapterGenerationStatus = async (_req: ApiRequest, res: ApiResponse) => {
    try {
      sendOk(res, getAutoChapterGenerationStatus(db))
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking auto chapter status.')
    }
  }

  const generateAutoChapters = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const mediaId = Number(req.body?.mediaId)
      if (!Number.isFinite(mediaId) || mediaId <= 0) {
        sendControllerError(res, new Error('mediaId is required'), 'mediaId is required')
        return
      }
      const result = await generateAutoChaptersForMedia(db, mediaId, {
        force: Boolean(req.body?.force),
        threshold: req.body?.threshold != null ? Number(req.body.threshold) : undefined,
        minGapSec: req.body?.minGapSec != null ? Number(req.body.minGapSec) : undefined,
        maxChapters: req.body?.maxChapters != null ? Number(req.body.maxChapters) : undefined,
        useSilence: req.body?.useSilence != null ? Boolean(req.body.useSilence) : true,
        locale: req.body?.locale != null ? String(req.body.locale) : undefined,
      })
      sendOk(res, result)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while generating auto chapters.')
    }
  }

  const streamAutoChapterGeneration = async (req: ApiRequest, res: ApiResponse) => {
    const force = Boolean(req.body?.force) || String(req.query.force || '').toLowerCase() === 'true'
    const mediaIds = Array.isArray(req.body?.mediaIds) ? req.body.mediaIds : undefined
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while generating auto chapters.',
      iterate: (shouldStop) => iterateAutoChapterGeneration(db, {
        shouldStop,
        force,
        mediaIds,
        threshold: req.body?.threshold != null ? Number(req.body.threshold) : undefined,
        minGapSec: req.body?.minGapSec != null ? Number(req.body.minGapSec) : undefined,
        maxChapters: req.body?.maxChapters != null ? Number(req.body.maxChapters) : undefined,
        useSilence: req.body?.useSilence != null ? Boolean(req.body.useSilence) : true,
        locale: req.body?.locale != null ? String(req.body.locale) : undefined,
      }),
    })
  }

  const streamContentHashBackfill = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while backfilling content hashes.',
      iterate: (shouldStop) => iterateContentHashBackfill(db, {
        shouldStop,
        force: String(req.query.force || '').toLowerCase() === 'true',
      }),
    })
  }

  const streamOshashBackfill = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while backfilling oshash values.',
      iterate: (shouldStop) => iterateOshashBackfill(db, {
        shouldStop,
        signal: createRequestAbortSignal(req, res),
        force: String(req.query.force || '').toLowerCase() === 'true',
      }),
    })
  }

  const streamFingerprintBackfill = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while backfilling fingerprints.',
      iterate: (shouldStop) => iterateFingerprintBackfill(db, {
        shouldStop,
        signal: createRequestAbortSignal(req, res),
        force: String(req.query.force || '').toLowerCase() === 'true',
      }),
    })
  }

  const visualHashBackfillStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getVisualHashBackfillStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking visual hash status.')
    }
  }

  const streamVisualHashBackfill = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while backfilling visual hashes.',
      iterate: (shouldStop) => iterateVisualHashBackfill(db, {
        shouldStop,
        force: String(req.query.force || '').toLowerCase() === 'true',
      }),
    })
  }

  const clipEmbeddingBackfillStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getClipEmbeddingBackfillStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking CLIP embedding status.')
    }
  }

  const streamClipEmbeddingBackfill = async (req: ApiRequest, res: ApiResponse) => {
    const mediaIds = Array.isArray(req.body?.mediaIds) ? req.body.mediaIds : undefined
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while backfilling CLIP embeddings.',
      iterate: (shouldStop) => iterateClipEmbeddingBackfill(db, {
        shouldStop,
        force: Boolean(req.body?.force) || String(req.query.force || '').toLowerCase() === 'true',
        mediaIds,
      }),
    })
  }

  const missingMediaStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const full = String(req.query?.full || '').toLowerCase() === 'true'
      const status = await getMissingMediaStatus(db, {full})
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while checking missing media status.")
    }
  }

  const streamFindMissingMedia = async (req: ApiRequest, res: ApiResponse) => {
    const folders = Array.isArray(req.body?.folders) ? req.body.folders : []
    const originalFolder = req.body?.originalFolder
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while searching for missing media.',
      iterate: (shouldStop) => iterateMissingMediaSearch(db, {
        folders,
        originalFolder: originalFolder === undefined || typeof originalFolder === 'string' ? originalFolder : '',
        includeMissingCards: req.body?.includeMissingCards === true,
        shouldStop,
      }),
    })
  }

  const streamFileAvailability = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while checking file availability.',
      iterate: (shouldStop) => iterateFileAvailability(db, {shouldStop, includeCards: req.body?.includeCards === true}),
    })
  }

  const streamScanFolderDuplicates = async (req: ApiRequest, res: ApiResponse) => {
    const folders = Array.isArray(req.body?.folders) ? req.body.folders : []
    const paths = Array.isArray(req.body?.paths) ? req.body.paths : []
    const excluded = Array.isArray(req.body?.excluded) ? req.body.excluded : []
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while scanning folder duplicates.',
      iterate: (shouldStop) => iterateScanFolderDuplicates(db, {
        folders,
        paths,
        excluded,
        mediaTypeId: req.body?.mediaTypeId ?? req.body?.type?.id ?? null,
        shouldStop,
      }),
    })
  }

  const relinkMissingMedia = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const matches = Array.isArray(req.body?.matches) ? req.body.matches : []
      sendOk(res, await applyMediaRelinks(db, matches.map((item: Record<string, unknown>) => ({
        id: Number(item.id),
        oldPath: String(item.oldPath || ''),
        newPath: String(item.newPath || item.path || ''),
        confirmedOriginal: item.confirmedOriginal === true,
      }))))
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while relinking missing media.")
    }
  }

  const tagImageAiUpscaleStatus = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const status = await getTagImageAiUpscaleStatus(db)
      sendOk(res, status)
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while checking tag image AI upscale status.')
    }
  }

  const streamTagImageAiUpscale = async (req: ApiRequest, res: ApiResponse) => {
    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while upscaling tag images.',
      iterate: (shouldStop) => iterateTagImageAiUpscale(db, {shouldStop}),
    })
  }

  const exportMarkClips = async (req: ApiRequest, res: ApiResponse) => {
    const markIds = Array.isArray(req.body?.markIds)
      ? req.body.markIds.map(Number).filter((id: number) => Number.isFinite(id) && id > 0)
      : []
    const outputPath = typeof req.body?.outputPath === 'string' ? req.body.outputPath : undefined
    const sort = req.body?.sort === 'shuffle'
      ? 'shuffle' as const
      : req.body?.sort === 'selection'
        ? 'selection' as const
        : 'time' as const
    const mode = req.body?.mode === 'folder' ? 'folder' as const : 'concat' as const

    await runNdjsonAsyncGenerator(req, res, {
      errorMessage: 'Some error occurred while exporting mark clips.',
      iterate: (shouldStop) => iterateMarkClipsExport(db, {
        markIds,
        outputPath,
        sort,
        mode,
        shouldStop,
      }),
    })
  }

  return {
    contentHashBackfillStatus,
    oshashBackfillStatus,
    fingerprintBackfillStatus,
    streamContentHashBackfill,
    streamOshashBackfill,
    streamFingerprintBackfill,
    visualHashBackfillStatus,
    streamVisualHashBackfill,
    clipEmbeddingBackfillStatus,
    streamClipEmbeddingBackfill,
    videoCodecBackfillStatus,
    streamVideoCodecBackfill,
    mediaCreatedBackfillStatus,
    streamMediaCreatedBackfill,
    imageThumbsGenerationStatus,
    streamImageThumbsGeneration,
    videoImagesGenerationStatus,
    streamVideoImagesGeneration,
    visualSearchQuickSample,
    autoChapterGenerationStatus,
    generateAutoChapters,
    streamAutoChapterGeneration,
    missingMediaStatus,
    streamFileAvailability,
    streamFindMissingMedia,
    streamScanFolderDuplicates,
    relinkMissingMedia,
    tagImageAiUpscaleStatus,
    streamTagImageAiUpscale,
    exportMarkClips,
  }
}
