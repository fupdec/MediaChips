import {isNasMediaPath} from '../../../shared/remoteMedia'
import {isCloudMediaPath} from '../../../shared/cloudAccounts'
import {isDriveMediaPath} from '../../../shared/cloudDrive'
import type { TaskControllerShared, FfprobeInfo } from '../../types/tasks'
import type { AnyRecord } from '../../types/db'
import {
  HttpError,
  apiErrorMessage,
  sendAsClientError,
  sendControllerError,
  sendCreated,
  sendOk,
} from '../../types/errors'
import type { ApiRequest, ApiResponse } from '../../types/http'
import type { MediaPathFile } from '@shared/api/responses'
import { createMediaRepository } from '../../db/repositories/media'
import { createMediaTypesRepository } from '../../db/repositories/mediaTypes'
import {clearMediaListTotalsCache} from '../../services/mediaListTotalsCache'
import {clearMediaListGroupingCache} from '../../services/mediaListGroupingCache'
import {clearHomeNavCountsCache} from '../../services/homeNavCounts'
import { createMediaPostProcessor } from '../../services/mediaPostProcess'
import path from 'path'
import { stat } from 'fs/promises'
import {parseAudioId3Tags} from '../../services/audioId3Tags'
import {readAudioFileMetadata} from '../../services/audioFileMetadata'
import type {AudioMetadataResult} from '../../types/mediaPostProcess'
import { tokenizeFilePath } from '../../services/pathTokenizer'
import {
  fileExists,
  resolveExistingPath,
} from '../../services/contentHash'
import {isMediaVolumeResponsive} from '../../services/checkFilesExist'
import {getVolumeRoot} from '../../../shared/volumeRoot'
import {
  buildMediaDuplicateKey,
  findRegisteredDuplicate,
  registerDuplicateMedia,
  withDuplicateLookupLock,
} from '../../services/addMediaDedup'
import {
  computeFingerprint,
} from '../../services/mediaFingerprint'
import {
  normalizeMediaPath,
  pathsEquivalent,
  buildPathLookupVariants,
} from '../../utils/normalizeUserPath'
import { applyFolderTagsOnMediaAdd } from '../../services/applyFolderTagsOnMediaAdd'
import {applyMediaRelinks} from '../../services/mediaRelink'
import { runMediaBulkLiteImport } from '../../services/mediaBulkLiteImport'
import { ffprobe, resolveFfprobeDuration } from '../../utils/ffmpeg'
import { isUsableDuration } from '../../utils/ffprobeMath'
import { probeVideoMetadata } from '../../services/videoMetadataProbe'
import { isImageMediaType } from '../../utils/mediaType'
import {requestAutomaticCopyDiscovery} from '../../services/mediaSources/copyDiscoveryTriggers'
import {pinSourceDb} from '../../services/mediaSources/context'
import {attachMappedCopy, mappedImportConflict} from '../../services/mediaSources/sourceRootMapping'
import {applyImportCopy, decideImportLocation, existingImportCard} from '../../services/mediaSources/importLocation'
import {cardHasLiveLocalLocation} from '../../services/mediaSources/cardLocations'
import { mapWithConcurrency } from '../../services/thumbEncoding'

/** Parallel ffprobe / image-meta reads inside one bulk request. */
const ENSURE_MEDIA_METADATA_BULK_CONCURRENCY = 4

export default function createTasksMediaController(shared: TaskControllerShared) {
  const {
    db,
    dbPath,
    withTimeout,
    getParserSettings,
    getImageMedia,
    createThumbMiddle,
    createAudioThumb,
  } = shared

  const mediaRepo = createMediaRepository(db.drizzle)
  const mediaTypesRepo = createMediaTypesRepository(db.drizzle)

  const findMediaByPath = async (pathToFile: string) => {
    const variants = buildPathLookupVariants(pathToFile)

    if (!variants.length) return null

    return mediaRepo.findByPathVariants(variants) ?? null
  }

  const buildDuplicateResponse = (
    existing: {id?: unknown; path?: unknown},
    pathToFile: string,
    parameter: 'path' | 'content_hash' | 'oshash' | 'basename_filesize',
    reason?: 'duplicate' | 'moved',
  ) => ({
    isCreated: false as const,
    duplicate: {
      parameter,
      path: existing.path,
      id: existing.id,
      ...(reason ? {reason, new_path: pathToFile} : {}),
    },
  })

  const findFastDuplicate = (
    basename: string,
    filesize: number,
    mediaType: {id: unknown},
    pathToFile: string,
  ) => {
    const duplicateKey = buildMediaDuplicateKey(mediaType.id, filesize, basename)
    const registeredDuplicate = findRegisteredDuplicate(duplicateKey)

    if (registeredDuplicate && !pathsEquivalent(registeredDuplicate.path, pathToFile)) {
      return {
        duplicate: registeredDuplicate,
        duplicateKey,
        parameter: 'basename_filesize' as const,
      }
    }

    const duplicateByBasename = mediaRepo.findByBasenameFilesizeAndMediaType(
      basename,
      filesize,
      mediaType.id,
    )

    if (duplicateByBasename && !pathsEquivalent(String(duplicateByBasename.path), pathToFile)) {
      return {
        duplicate: duplicateByBasename,
        duplicateKey,
        parameter: 'basename_filesize' as const,
      }
    }

    return null
  }

  const findFingerprintDuplicate = async (
    pathToFile: string,
    resolvedPath: string,
    filesize: number,
    mediaType: {id: unknown; type?: unknown},
  ) => {
    let fingerprint
    try {
      fingerprint = await computeFingerprint({
        path: resolvedPath,
        filesize,
        mediaType: mediaType.type != null ? String(mediaType.type) : undefined,
      })
    } catch (error: unknown) {
      console.error(`Fingerprint failed for ${pathToFile}:`, apiErrorMessage(error))
      return null
    }

    if (!fingerprint) return null

    const existing = mediaRepo.findByOshash(fingerprint.value, mediaType.id)

    if (!existing || pathsEquivalent(String(existing.path), pathToFile)) {
      return {fingerprint, duplicate: null}
    }

    return {
      fingerprint,
      duplicate: existing,
      parameter: 'oshash' as const,
    }
  }

  const addMediaToDb = async (
    rawPathToFile: string,
    mediaType: { id: unknown; type?: unknown },
    is_check_duplicates: boolean,
  ) => {
    const pathToFile = normalizeMediaPath(rawPathToFile)
    const { isVirtualZipPath, getZipEntryInfo } = await import('../../services/zipGallery')
    const virtualZip = isVirtualZipPath(pathToFile)

    let resolvedPath: string | null = null
    let filesize = 0
    let basename = ''
    let storedPath = pathToFile
    let ext = ''

    if (virtualZip) {
      const entryInfo = await getZipEntryInfo(pathToFile)
      if (!entryInfo) {
        throw new Error(`File not found: ${pathToFile}`)
      }
      filesize = entryInfo.filesize
      basename = entryInfo.basename
      ext = entryInfo.ext
      storedPath = pathToFile
      resolvedPath = entryInfo.zipPath
    } else {
      resolvedPath = await resolveExistingPath(pathToFile)

      if (!resolvedPath) {
        const dockerHint = process.env.MEDIA_CHIPS_DATA_DIR
          ? ' In Docker/NAS, mount the host folder and use the in-container path (for example /media/movies/...).'
          : ''
        throw new Error(`File not found: ${pathToFile}.${dockerHint}`)
      }

      const stats = await stat(resolvedPath)
      filesize = stats.size
      basename = path.basename(resolvedPath)
      storedPath = resolvedPath
      ext = path.extname(storedPath)
    }

    const duplicateKey = buildMediaDuplicateKey(mediaType.id, filesize, basename)

    const mediaTypeRow = mediaType.type != null
      ? mediaType
      : (mediaTypesRepo.findById(Number(mediaType.id)) || mediaType)
    const mediaTypeName = mediaTypeRow.type != null ? String(mediaTypeRow.type) : undefined

    const processAdd = async () => {
      const existingByPath = await findMediaByPath(pathToFile)

      if (existingByPath) {
        return buildDuplicateResponse(existingByPath, pathToFile, 'path')
      }

      if (!virtualZip && storedPath) {
        const mapped = mappedImportConflict(db, {kind: 'local', resourceKey: storedPath, size: filesize})
        if (mapped) {
          const mappedCard = mediaRepo.findById(mapped.mediaId)
          if (mappedCard && !mappedCard.deletedAt) {
            if (mapped.status === 'linked') {
              const stats = await stat(storedPath)
              attachMappedCopy(db, mappedCard.id, storedPath, {
                size: stats.size, version: `${stats.dev}:${stats.ino}:${stats.size}:${stats.mtimeMs}:${stats.ctimeMs}`,
                name: basename, contentType: undefined,
              })
            }
            return buildDuplicateResponse(mappedCard, pathToFile, 'path')
          }
        }
      }

      let computedFingerprint: Awaited<ReturnType<typeof computeFingerprint>> = null

      if (!virtualZip && storedPath) {
        const decision = await decideImportLocation(db, {
          path: storedPath, size: filesize,
          mapped: {kind: 'local', resourceKey: storedPath, size: filesize},
        })
        if (decision.action === 'mapped-mismatch' || decision.action === 'occupied') {
          const mapped = mappedImportConflict(db, {kind: 'local', resourceKey: storedPath, size: filesize})
          const mappedCard = mapped ? existingImportCard(db, mapped.mediaId) : null
          if (mappedCard) return buildDuplicateResponse(mappedCard, pathToFile, 'path')
        }
        if (decision.action === 'known' || decision.action === 'copy') {
          const card = existingImportCard(db, decision.mediaId)
          if (card) {
            if (decision.action === 'copy' && card.path !== storedPath) {
              const mapped = mappedImportConflict(db, {kind: 'local', resourceKey: storedPath, size: filesize})
              await applyImportCopy(db, card.id, storedPath, {
                size: filesize, version: '', name: basename,
              }, mapped?.status === 'linked')
            }
            return buildDuplicateResponse(card, pathToFile, 'path')
          }
        }
        if (decision.action === 'moved') {
          const card = existingImportCard(db, decision.mediaId)
          if (card) return buildDuplicateResponse(card, pathToFile, 'oshash', 'moved')
        }
        if (decision.action === 'duplicate-cards' || decision.action === 'ambiguous') {
          const card = existingImportCard(db, decision.mediaIds[0])
          if (card) return buildDuplicateResponse(card, pathToFile, 'oshash', 'duplicate')
        }
      }

      if (is_check_duplicates) {
        const fastDuplicate = findFastDuplicate(basename, filesize, mediaType, pathToFile)
        if (fastDuplicate) {
          const live = await cardHasLiveLocalLocation(db, Number(fastDuplicate.duplicate.id))
          return buildDuplicateResponse(
            fastDuplicate.duplicate,
            pathToFile,
            fastDuplicate.parameter,
            live ? 'duplicate' : 'moved',
          )
        }

        if (!virtualZip && resolvedPath) {
          const fingerprintMatch = await findFingerprintDuplicate(
            pathToFile,
            resolvedPath,
            filesize,
            {id: mediaType.id, type: mediaTypeName},
          )
          computedFingerprint = fingerprintMatch?.fingerprint || null

          if (fingerprintMatch?.duplicate) {
            const live = await cardHasLiveLocalLocation(db, Number(fingerprintMatch.duplicate.id))
            return buildDuplicateResponse(
              fingerprintMatch.duplicate,
              pathToFile,
              fingerprintMatch.parameter,
              live ? 'duplicate' : 'moved',
            )
          }
        }
      }

      const defaults: AnyRecord = {
        filesize: filesize,
        ext,
        basename,
        name: path.parse(basename).name,
        mediaTypeId: mediaType.id,
      }

      const {row: media, created: isCreated} = mediaRepo.findOrCreateByPath(storedPath, defaults)

      if (!isCreated) {
        return {
          media,
          ...buildDuplicateResponse(media, pathToFile, 'path'),
        }
      }

      if (is_check_duplicates) {
        registerDuplicateMedia(duplicateKey, {
          id: Number(media.id),
          path: String(media.path),
        })
      }

      if (!virtualZip && resolvedPath) {
        try {
          const fingerprint = computedFingerprint || await computeFingerprint({
            path: resolvedPath,
            filesize,
            mediaType: mediaTypeName,
          })
          if (fingerprint) {
            mediaRepo.updateById(Number(media.id), fingerprint.patch)
          }
        } catch (error: unknown) {
          console.error(`Fingerprint failed for ${pathToFile}:`, apiErrorMessage(error))
        }
      }

      return {
        media,
        isCreated: true,
        duplicate: false,
      }
    }

    return is_check_duplicates ? withDuplicateLookupLock(duplicateKey, processAdd) : processAdd()
  }

  // ffprobe concurrency is enforced inside api/utils/ffmpeg.
  const getVideoMetadata = (pathToFile: string) => probeVideoMetadata(pathToFile)

  const getAudioMetadata = async (pathToFile: string) => {
    // Read in-process first, without starting an ffprobe process per file.
    // ffprobe stays the fallback for files music-metadata cannot read or gives no duration for.
    try {
      const metadata = await withTimeout(
        readAudioFileMetadata(pathToFile),
        60000,
        'audio metadata',
      ) as AudioMetadataResult | null
      if (metadata) return metadata
    } catch {
      // Fall through to ffprobe.
    }

    try {
      const info = await withTimeout(ffprobe(pathToFile), 60000, 'ffprobe') as FfprobeInfo
      const resolvedDuration = await withTimeout(
        resolveFfprobeDuration(pathToFile, info.format?.duration),
        60000,
        'ffprobe duration',
      )
      if (!isUsableDuration(resolvedDuration)) {
        throw new Error('duration less than 1 sec.')
      }

      const duration = Math.floor(resolvedDuration)

      let codec
      for (const stream of info.streams) {
        if (stream.codec_type !== 'audio') continue
        codec = stream.codec_name
        break
      }

      const id3 = parseAudioId3Tags(info.format?.tags as Record<string, unknown> | undefined)

      return {
        duration,
        bitrate: info.format.bit_rate,
        codec,
        title: id3.title,
        artist: id3.artist,
        album: id3.album,
      }
    } catch (error) {
      console.error(error)
      return false
    }
  }

  const mediaPostProcess = createMediaPostProcessor({
    db,
    dbPath,
    getVideoMetadata,
    getAudioMetadata,
    getImageMedia: getImageMedia as unknown as import('../../types/mediaPostProcess').MediaPostProcessorDeps['getImageMedia'],
    createThumbMiddle,
    createAudioThumb,
    withTimeout,
  })

  const sendAddMediaResponse = (res: ApiResponse, result: AnyRecord) => {
    const {media, isCreated, duplicate} = result
    if (isCreated) {
      // The renderer immediately reloads the current page and sidebar after import.
      clearMediaListTotalsCache()
      clearMediaListGroupingCache()
      clearHomeNavCountsCache()
      sendCreated(res, media)
      return
    }

    sendControllerError(
      res,
      new HttpError(202, 'Media already added.', {duplicate}),
      'Media already added.',
    )
  }

  const addMedia = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const pathToFile = req.body.path
      const mediaType = req.body.type
      const is_check_duplicates = req.body.is_check_duplicates

      const autoTarget = pinSourceDb(db)
      const result = await addMediaToDb(pathToFile, mediaType, is_check_duplicates)

      if (result.isCreated && result.media) {
        await mediaPostProcess.processNewMedia(result.media, mediaType)
        try {
          await applyFolderTagsOnMediaAdd(db, result.media)
        } catch (folderTagError: unknown) {
          console.error(
            'Folder tag apply failed for new media:',
            apiErrorMessage(folderTagError),
          )
        }
      }

      try {
        autoTarget.assertCurrent()
        requestAutomaticCopyDiscovery(autoTarget.db, [{key: ('media' in result ? result.media?.path : undefined) || normalizeMediaPath(pathToFile)}], 'import')
      } catch { /* Ignore a completed import's event after a library switch. */ }
      sendAddMediaResponse(res, result)
    } catch (error) {
      console.error('addMedia failed:', error)
      sendAsClientError(res, error, 'Some error occurred while adding media.')
    }
  }

  const addMediaVideo = addMedia
  const addMediaImage = addMedia
  const addMediaAudio = addMedia
  const addMediaText = addMedia

  const addMediaBulk = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const mediaType = req.body.type
      const files = Array.isArray(req.body.files) ? req.body.files.map(String) : undefined
      const roots = Array.isArray(req.body.roots) ? req.body.roots.map(String) : undefined
      const scannedRoots: string[] = Array.isArray(req.body.scannedRoots) ? req.body.scannedRoots.map(String) : []
      const excluded = Array.isArray(req.body.excluded) ? req.body.excluded.map(String) : undefined
      const expandZips = Boolean(req.body.expandZips)

      if ((!files || !files.length) && (!roots || !roots.length)) {
        throw new HttpError(400, 'Provide files and/or roots')
      }

      const autoTarget = pinSourceDb(db)
      const result = await runMediaBulkLiteImport(db, {
        mediaType: mediaType && typeof mediaType === 'object'
          ? mediaType as {id?: unknown; type?: unknown; extensions?: unknown}
          : {id: mediaType},
        files,
        roots,
        excluded,
        expandZips,
      })

      try {
        autoTarget.assertCurrent()
        requestAutomaticCopyDiscovery(autoTarget.db, [...(roots || []), ...scannedRoots].map((key: string) => ({key, excluded})), 'import', {monitor: true})
        // The scanned folders already cover these files.
        if (!scannedRoots.length) requestAutomaticCopyDiscovery(autoTarget.db, (files || []).map((key: string) => ({key})), 'import')
      } catch { /* A new active library must not receive an old import's event. */ }
      sendOk(res, result)
    } catch (error) {
      console.error('addMediaBulk failed:', error)
      sendAsClientError(res, error, 'Some error occurred while bulk adding media.')
    }
  }

  const updateMediaInfo = async (req: ApiRequest, res: ApiResponse) => {
    const media_id = req.body.id

    try {
      const media = mediaRepo.findById(Number(media_id))

      if (media) {
        const mediaPath = String(media.path || '')
        if (isNasMediaPath(mediaPath)) {
          const {getNasMediaAssets} = await import('../../services/nas/mediaAssets')
          if (req.body.force === true) {
            // "Update file info": the user waits for the new values, so probe now even if the card looks complete.
            await getNasMediaAssets(db).refresh(Number(media_id))
            sendOk(res, 'success')
            return
          }
          // Automatic refreshes (inspector, card backfill): a NAS probe reads the file over the network and can take a
          // minute, so answer now and let the metadata snapshot poll pick the result up. Holding these requests would
          // block the browser's connections to the app.
          getNasMediaAssets(db).request(Number(media_id))
          sendOk(res, 'success')
          return
        }
        if (isCloudMediaPath(mediaPath) || isDriveMediaPath(mediaPath)) {
          const {refreshCloudMediaMetadata} = await import('../../services/cloudAccounts/metadataBackfill')
          await refreshCloudMediaMetadata(db, Number(media_id))
          sendOk(res, 'success')
          return
        }
        // Inspector (and other callers) re-probe on every open — skip quietly when
        // the file is missing so we do not spam ffprobe / fail on statSync.
        if (!mediaPath || !(await fileExists(mediaPath))) {
          sendOk(res, 'success')
          return
        }

        const mediaType = media.mediaTypeId
          ? mediaTypesRepo.findById(media.mediaTypeId)
          : undefined

        await mediaPostProcess.refreshMediaInfo(media, mediaType)

        const {isVirtualZipPath, getZipEntryInfo} = await import('../../services/zipGallery')
        if (!isVirtualZipPath(mediaPath)) {
          const resolved = await resolveExistingPath(mediaPath)
          if (resolved) {
            const stats = await stat(resolved)
            mediaRepo.updateById(Number(media_id), {filesize: stats.size})
          }
        } else {
          const entryInfo = await getZipEntryInfo(mediaPath)
          if (entryInfo?.filesize != null) {
            mediaRepo.updateById(Number(media_id), {filesize: entryInfo.filesize})
          }
        }
      }

      sendOk(res, 'success')
    } catch (error) {
      sendAsClientError(res, error, 'Some error occurred while updating media info.')
    }
  }

  const ensureImageDimensions = async (req: ApiRequest, res: ApiResponse) => {
    const mediaId = Number(req.body.id)

    try {
      const media = mediaRepo.findById(mediaId)
      if (!media) {
        sendOk(res, {width: 0, height: 0})
        return
      }

      const mediaType = media.mediaTypeId
        ? mediaTypesRepo.findById(media.mediaTypeId)
        : undefined
      if (!isImageMediaType(mediaType)) {
        sendOk(res, {width: 0, height: 0})
        return
      }

      const dims = await mediaPostProcess.ensureImageDimensions(media)
      sendOk(res, dims || {width: 0, height: 0})
    } catch (error) {
      sendAsClientError(res, error, 'Some error occurred while reading image dimensions.')
    }
  }

  const ensureMediaMetadataBulk = async (req: ApiRequest, res: ApiResponse) => {
    const rawIds = Array.isArray(req.body.ids) ? req.body.ids as unknown[] : []
    const ids = [...new Set(
      rawIds
        .map((value) => Number(value))
        .filter((id): id is number => Number.isFinite(id) && id > 0),
    )].slice(0, 64)

    try {
      if (!ids.length) {
        sendOk(res, {items: []})
        return
      }

      const mediaById = new Map(
        mediaRepo.findByIds(ids).map((row) => [Number(row.id), row]),
      )
      const typeCache = new Map<number, ReturnType<typeof mediaTypesRepo.findById>>()
      const {isVirtualZipPath, getZipEntryInfo} = await import('../../services/zipGallery')

      const startedAt = Date.now()
      // Quiet backfill for cards on screen: a hung or unplugged network share would hold every file check,
      // stat and probe of it for minutes. Ask each drive once and skip the files of one that does not answer.
      const drives = new Map<string, Promise<boolean>>()
      const driveResponsive = (mediaPath: string) => {
        const root = getVolumeRoot(normalizeMediaPath(mediaPath))
        if (!root) return Promise.resolve(true)
        let pending = drives.get(root)
        if (!pending) { pending = isMediaVolumeResponsive(mediaPath); drives.set(root, pending) }
        return pending
      }
      let skippedOffline = 0

      const items = await mapWithConcurrency(ids, ENSURE_MEDIA_METADATA_BULK_CONCURRENCY, async (mediaId) => {
        const media = mediaById.get(mediaId)
        if (!media) return null

        const mediaPath = String(media.path || '')
        if (isCloudMediaPath(mediaPath) || isDriveMediaPath(mediaPath) || isNasMediaPath(mediaPath)) {
          const {pinSourceDb} = await import('../../services/mediaSources/context')
          const pinned = pinSourceDb(db)
          if (isNasMediaPath(mediaPath)) {
            // Scroll prefetch: reply with what is known, probe in the background (see updateMediaInfo).
            const {getNasMediaAssets} = await import('../../services/nas/mediaAssets')
            getNasMediaAssets(db).request(mediaId)
          } else {
            const {refreshCloudMediaMetadata} = await import('../../services/cloudAccounts/metadataBackfill')
            try { await refreshCloudMediaMetadata(db, mediaId) } catch { /* Keep known metadata while a source is offline. */ }
          }
          pinned.assertCurrent()
          const {readCloudMediaMetadata} = await import('../../services/cloudAccounts/libraryMetadata')
          return readCloudMediaMetadata(pinned.db, mediaId)
        }
        if (!mediaPath) return null
        if (!(await driveResponsive(mediaPath))) { skippedOffline += 1; return null }
        if (!(await fileExists(mediaPath))) return null

        const typeId = Number(media.mediaTypeId) || 0
        let mediaType = typeCache.get(typeId)
        if (mediaType === undefined && typeId) {
          mediaType = mediaTypesRepo.findById(typeId)
          typeCache.set(typeId, mediaType)
        }

        try {
          let filesize = Number(media.filesize) || 0
          if (!isVirtualZipPath(mediaPath)) {
            const resolved = await resolveExistingPath(mediaPath)
            if (resolved) {
              const stats = await stat(resolved)
              filesize = stats.size
              mediaRepo.updateById(mediaId, {filesize})
            }
          } else {
            const entryInfo = await getZipEntryInfo(mediaPath)
            if (entryInfo?.filesize != null) {
              filesize = entryInfo.filesize
              mediaRepo.updateById(mediaId, {filesize})
            }
          }

          const info = await mediaPostProcess.ensureMediaMetadata(
            {...media, filesize},
            mediaType,
          )
          return info
        } catch (error) {
          console.error(`ensureMediaMetadata failed for ${mediaId}:`, error)
          return null
        }
      })

      const elapsed = Date.now() - startedAt
      if (skippedOffline || elapsed >= 5_000) {
        console.log(`[ensureMediaMetadataBulk] ${elapsed}ms ids=${ids.length} skippedOfflineDrive=${skippedOffline}`)
      }
      sendOk(res, {items: items.filter(Boolean)})
    } catch (error) {
      sendAsClientError(res, error, 'Some error occurred while backfilling media metadata.')
    }
  }

  const searchMediaByPath = function (req: ApiRequest, res: ApiResponse) {
    try {
      const data = mediaRepo.searchByPathLike(String(req.body.query || ''))
      sendOk(res, data as unknown as MediaPathFile[])
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while performing query.')
    }
  }

  const updateMediaMultiple = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const mediaFiles = Array.isArray(req.body.mediaFiles) ? req.body.mediaFiles : []
      const matches = mediaFiles.map((item: Record<string, unknown>) => {
        const existing = mediaRepo.findById(Number(item.id))
        return {
          id: Number(item.id),
          oldPath: existing?.path || '',
          newPath: String(item.path || ''),
          confirmedOriginal: item.confirmedOriginal === true,
        }
      })
      sendOk(res, await applyMediaRelinks(db, matches))
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while updating media paths.')
    }
  }

  const getMostPopularWordsFromMedia = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const settings = await getParserSettings()
      const paths = mediaRepo.findPaths()

      const parsed = paths.map((path) => {
        const tokenized = tokenizeFilePath(String(path), {
          folderWeight: settings.folderWeight,
        })
        return {
          folders: tokenized.tokens
            .filter((token) => token.source === 'folder')
            .map((token) => token.token),
          file: tokenized.tokens
            .filter((token) => token.source === 'file')
            .map((token) => token.token)
            .join(' '),
          tokens: tokenized.tokens,
        }
      })

      sendOk(res, parsed)
    } catch (err) {
      sendControllerError(res, err, "Some error occurred while performing query.")
    }
  }

  return {
    addMediaVideo,
    addMediaImage,
    addMediaAudio,
    addMediaText,
    addMedia,
    addMediaBulk,
    updateMediaInfo,
    ensureImageDimensions,
    ensureMediaMetadataBulk,
    searchMediaByPath,
    updateMediaMultiple,
    getMostPopularWordsFromMedia,
  }
}
