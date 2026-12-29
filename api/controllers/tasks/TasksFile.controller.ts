import type { TaskControllerShared } from '../../types/tasks'
import {
  HttpError,
  apiErrorMessage,
  asApiError,
  sendAsClientError,
  sendBadRequest,
  sendControllerError,
  sendNotFound,
  sendOk,
} from '../../types/errors'
import type { ApiRequest, ApiResponse } from '../../types/http'
import {isRemoteMediaPath} from '../../../shared/remoteMedia'
import path from 'path'
import { resolveExistingPath } from '../../services/contentHash'
import {
  openPathInFileManager,
  shouldUseOsOpenCommands,
} from '../../services/openPathInFileManager'
import { checkFilesExist } from '../../services/checkFilesExist'
import { checkAccess } from '../../services/browseOperations'
import { createLibraryPathCheck } from '../../services/libraryPathCheck'
import { isLibraryOrBrowsablePath } from '../../services/servePathAccess'
import { buildExtensionRegexFromParts } from '../../utils/mediaExtensions'
import { normalizeMediaPath } from '../../utils/normalizeUserPath'
import { isRealPathInside } from '../../utils/realPathContainment'
import { isManagedMediaPath } from '../../services/mediaRoots'
import { evaluateFileServe } from '../../services/fileServePolicy'
import { mayLaunchProgram } from '../../services/launchablePath'
import { createRenameAccessCheck } from '../../services/renameAccess'
import { createMediaRepository } from '../../db/repositories/media'
import { lstatSync, unlinkSync } from 'node:fs'
import { deleteDuplicateFile as deleteVerifiedDuplicate } from '../../services/duplicateFileDeletion'
import {
  moveFile,
  prepareRename,
  checkRenameDiskSpace,
} from '../../../app/tasks/moveFile'
import { createMarksRepository } from '../../db/repositories/marks'
import { marksToChapters, resolveMarkChaptersForPath } from '../../services/markChaptersForPath'
import {
  ExternalPlayerError,
  launchExternalPlayer,
  type ExternalPlayerKind,
} from '../../services/externalPlayerLaunch'
import {
  collectFilesWithZipGalleries,
  isVirtualZipPath,
  zipEntryExists,
} from '../../services/zipGallery'

const FILE_LIST_FILTER_MAX = 200

export function compileFileListFilter(raw: unknown): RegExp {
  const parsed = typeof raw === 'string' ? JSON.parse(raw) : raw
  const source = typeof parsed === 'string'
    ? parsed
    : parsed && typeof parsed === 'object' && typeof (parsed as {source?: unknown}).source === 'string'
      ? (parsed as {source: string}).source
      : null
  // The combined media picker can exceed the arbitrary regex limit even with default types.
  if (source && source.length <= 4096 && source.startsWith('.') && source.endsWith('$')) {
    const parts = source.slice(1, -1).split('$|.')
    if (parts.every(part => /^[a-z0-9_-]+$/i.test(part))) {
      return buildExtensionRegexFromParts(parts)
    }
  }
  if (!source || source.length > FILE_LIST_FILTER_MAX) {
    throw new Error('Invalid file filter')
  }
  if (/(\+|\*|\{\d+,?\d*\})\s*(\+|\*|\{)/.test(source) || /\([^)]*[+*][^)]*\)[+*{]/.test(source)) {
    throw new Error('Invalid file filter')
  }
  return new RegExp(source)
}

export default function createTasksFileController(shared: TaskControllerShared) {
  const { db, dbPath } = shared
  const mediaRepo = createMediaRepository(db.drizzle)
  const isLibraryPath = createLibraryPathCheck(db)

  const assertOpenablePath = (target: string) => {
    if (!isLibraryOrBrowsablePath(target, isLibraryPath) && !isRealPathInside(dbPath, target)) {
      throw new HttpError(403, 'Path is outside the library')
    }
  }
  const marksRepo = createMarksRepository(db.drizzle)
  const isRenameAllowed = createRenameAccessCheck(db)

  const checkFileExists = async function (req: ApiRequest, res: ApiResponse) {
    if (isRemoteMediaPath(req.body.path)) {
      sendOk(res, {exists: true})
      return
    }
    const filePath = normalizeMediaPath(req.body.path)
    if (isVirtualZipPath(filePath)) {
      sendOk(res, { exists: await zipEntryExists(filePath) })
      return
    }
    const resolved = filePath ? await resolveExistingPath(filePath) : null
    sendOk(res, { exists: Boolean(resolved) })
  }

  const checkFilesExists = async function (req: ApiRequest, res: ApiResponse) {
    const paths = Array.isArray(req.body.paths) ? req.body.paths : []
    const results = await checkFilesExist(paths)
    sendOk(res, { results })
  }

  const renameFile = async function (req: ApiRequest, res: ApiResponse) {
    const { old_path, new_path } = req.body

    if (isVirtualZipPath(String(old_path || '')) || isVirtualZipPath(String(new_path || ''))) {
      return sendBadRequest(res, 'Files inside ZIP archives are read-only', {
        code: 'ZIP_READONLY',
        fileName: path.basename(String(old_path || new_path || '')),
        folder: path.dirname(String(old_path || new_path || '')),
      })
    }

    // Before prepareRename: it already creates the destination folder.
    if (!isRenameAllowed(old_path, new_path)) {
      return sendBadRequest(res, 'This file cannot be renamed through the API', {
        code: 'ACCESS_DENIED',
        fileName: path.basename(new_path),
        folder: path.dirname(new_path),
      })
    }

    try {
      const prepared = await prepareRename(old_path, new_path)

      if (prepared.error) {
        return sendBadRequest(res, String(prepared.error.code || 'Rename failed'), {
          code: prepared.error.code,
          fileName: prepared.fileName,
          folder: prepared.folder,
        })
      }

      if (prepared.skip) {
        return sendOk(res)
      }

      const diskSpaceError = await checkRenameDiskSpace(prepared)
      if (diskSpaceError) {
        return sendBadRequest(res, 'NO_SPACE', {
          code: 'NO_SPACE',
          required: diskSpaceError.required,
          available: diskSpaceError.available,
          fileName: prepared.fileName,
          folder: prepared.folder,
        })
      }

      await moveFile(old_path, new_path)
      sendOk(res)
    } catch (error: unknown) {
      const apiErr = asApiError(error)
      console.log('ERROR: ' + apiErr.message)
      sendControllerError(
        res,
        new HttpError(400, apiErr.message || 'Failed to rename file', {
          code: apiErr.code || 'UNKNOWN',
          required: apiErr.required,
          available: apiErr.available,
          fileName: path.basename(new_path),
          folder: path.dirname(new_path),
        }),
        'Failed to rename file',
      )
    }
  }

  const openPath = async function (req: ApiRequest, res: ApiResponse) {
    const rawPath = path.normalize(req.body.path)
    if (isVirtualZipPath(String(req.body.path || '')) || isVirtualZipPath(rawPath)) {
      return sendBadRequest(res, 'Cannot open files inside ZIP archives in the system file manager')
    }
    // A relative value could also be read as an option by the OS command ("-a Terminal").
    if (!path.isAbsolute(rawPath)) {
      return sendBadRequest(res, 'An absolute path is required')
    }
    try {
      assertOpenablePath(rawPath)
    } catch (err: unknown) {
      return sendAsClientError(res, err, 'Path is outside the library')
    }
    // Programs, scripts and app bundles are shown in their folder, never launched.
    const revealInFolder = Boolean(req.body.isDir) || mayLaunchProgram(rawPath)
    const entryPath = revealInFolder ? path.dirname(rawPath) : rawPath

    const fail = (message: string) => sendBadRequest(res, message)

    // Prefer Electron shell only in the real Electron process — the API child
    // runs with ELECTRON_RUN_AS_NODE where shell.openPath often returns
    // "Command failed".
    if (!shouldUseOsOpenCommands()) {
      try {
        const electron = await import('electron').catch(() => null)
        if (electron?.shell) {
          if (revealInFolder) {
            electron.shell.showItemInFolder(rawPath)
            return sendOk(res)
          }
          const error = await electron.shell.openPath(entryPath)
          if (error) return fail(error)
          return sendOk(res)
        }
      } catch (_) {
        // Fall through to OS commands
      }
    }

    try {
      await openPathInFileManager(revealInFolder ? rawPath : entryPath, {revealInFolder})
      return sendOk(res)
    } catch (err: unknown) {
      return fail(apiErrorMessage(err) || 'Failed to open path')
    }
  }

  const openInExternalPlayer = async function (req: ApiRequest, res: ApiResponse) {
    const player = String(req.body?.player || '') as ExternalPlayerKind
    const mediaPath = normalizeMediaPath(req.body?.path)
    const mediaIdRaw = req.body?.mediaId
    const mediaId = mediaIdRaw == null || mediaIdRaw === ''
      ? null
      : Number(mediaIdRaw)

    if (player !== 'mpv' && player !== 'iina') {
      sendBadRequest(res, 'player must be mpv or iina')
      return
    }

    if (!mediaPath) {
      sendBadRequest(res, 'path is required')
      return
    }

    try {
      assertOpenablePath(mediaPath)
    } catch (err: unknown) {
      return sendAsClientError(res, err, 'Path is outside the library')
    }

    try {
      let chapters = [] as ReturnType<typeof marksToChapters>
      if (Number.isFinite(mediaId) && mediaId != null && mediaId > 0) {
        chapters = marksToChapters(marksRepo.findAllForVideo(mediaId))
      } else {
        chapters = resolveMarkChaptersForPath(db, mediaPath).chapters
      }

      const result = await launchExternalPlayer({
        player,
        mediaPath,
        chapters,
      })
      sendOk(res, result)
    } catch (err: unknown) {
      if (err instanceof ExternalPlayerError) {
        sendBadRequest(res, err.message, {code: err.code})
        return
      }
      sendAsClientError(res, err, 'Failed to open in external player')
    }
  }

  const getFileList = async function (req: ApiRequest, res: ApiResponse) {
    const entryPath = normalizeMediaPath(req.body.path)
    const excluded = Array.isArray(req.body.excluded) ? req.body.excluded : []
    const expandZips = Boolean(req.body.expandZips)
    const extensions = Array.isArray(req.body.extensions)
      ? req.body.extensions.map((ext: unknown) => String(ext || '').trim().toLowerCase().replace(/^\./, '')).filter(Boolean)
      : []

    let regex: RegExp
    try {
      regex = compileFileListFilter(req.body.filter)
    } catch {
      sendBadRequest(res, 'Invalid file filter')
      return
    }

    // Stop in the import dialog drops the request; do not keep walking a huge folder for nobody.
    let closed = false
    res.once?.('close', () => { closed = true })

    try {
      const {resolved} = await checkAccess(entryPath)
      const { files, skippedZips } = await collectFilesWithZipGalleries({
        entryPath: resolved,
        regex,
        excluded,
        extensions,
        expandZips: expandZips && extensions.length > 0,
        shouldStop: () => closed,
      })
      if (closed) return
      sendOk(res, { files, skippedZips })
    } catch (error: unknown) {
      const message = apiErrorMessage(error) || String(error)
      if (message === 'not directory') {
        sendBadRequest(res, 'not directory')
        return
      }
      sendAsClientError(res, error, 'Failed to list files')
    }
  }

  /**
   * Only files the app owns or manages may be deleted: generated assets in the data
   * folder, files tracked in the library, or files under the configured media roots.
   * Symlinks are resolved so a link cannot smuggle the target outside those places.
   */
  const isDeletableLocalFile = (target: string) => {
    if (!evaluateFileServe(target, {trustedRoots: [dbPath]}).allowed) return false
    if (isRealPathInside(dbPath, target)) return true
    if (mediaRepo.findByPathVariants([target])) return true
    return isManagedMediaPath(target)
  }

  const deleteFile = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (isVirtualZipPath(String(req.body.path || ''))) {
        return sendBadRequest(res, 'Files inside ZIP archives are read-only')
      }

      const raw = req.body.path
      if (typeof raw !== 'string' || !path.isAbsolute(raw) || raw.split(/[\\/]/).includes('..')) {
        return sendBadRequest(res, 'This file cannot be deleted through the API')
      }
      const target = await resolveExistingPath(normalizeMediaPath(raw))
      if (!target) return sendNotFound(res, 'File not found.')
      if (!isDeletableLocalFile(target) || !lstatSync(target).isFile()) {
        return sendBadRequest(res, 'This file cannot be deleted through the API')
      }
      unlinkSync(target)

      sendOk(res, {
        message: 'successfully deleted local file',
      })
    } catch (err) {
      sendAsClientError(res, err, 'Failed to delete file')
    }
  }

  /** Unlike deleteFile, proves first that an identical copy stays. */
  const deleteDuplicateFile = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const {path: filePath, keepPath, mediaId} = req.body
      await deleteVerifiedDuplicate(db, {path: filePath, keepPath, mediaId}, isDeletableLocalFile)
      sendOk(res, {deleted: true})
    } catch (err) {
      sendControllerError(res, err, 'Failed to delete the duplicate file')
    }
  }

  return {
    checkFileExists,
    checkFilesExists,
    renameFile,
    openPath,
    openInExternalPlayer,
    getFileList,
    deleteFile,
    deleteDuplicateFile,
  }
}
