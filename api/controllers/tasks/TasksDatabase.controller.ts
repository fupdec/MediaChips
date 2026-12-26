import type { TaskControllerShared } from '../../types/tasks'
import { sendAsClientError, sendBadRequest, sendControllerError, sendOk, apiErrorMessage } from '../../types/errors'
import type { ApiRequest, ApiResponse } from '../../types/http'
import type { CompactDatabaseResponse, DatabaseSizesResponse } from '@shared/api/responses'
import fs from 'fs'
import path from 'path'
import { rimraf } from 'rimraf'
import { machineId } from 'node-machine-id'
import { getAppConfigPath } from '../../utils/appConfigPath'
import { loadConfigFile, createDefaultConfig } from '../../../app/server/configFile'
import { getDirectorySize } from '../../services/directorySize'
import { createDirectorySizeCache } from '../../services/directorySizeCache'
import { summarizeBackups } from '../../services/autoBackups'
import { copyDatabaseDirectory } from '../../services/duplicateDatabase'
import { importLibraryIntoActive } from '../../services/libraryMerge'
import { compactDatabaseInWorker, hasRoomToCompact, measureDatabase } from '../../services/libraryCompaction'
import { withExclusiveLibraryOperation } from '../../services/libraryMaintenance'
import { HttpError } from '../../types/errors'
import {
  createStreamAbortSignal,
  setNdjsonStreamHeaders,
  writeNdjson,
} from './ndjsonStreamRunner'

export default function createTasksDatabaseController(shared: TaskControllerShared) {
  const {db, resolveGeneratedFolderPath} = shared
  // Shared by every request of this API process; operations that change library folders forget it.
  const librarySizes = createDirectorySizeCache()

  const rmrf = (folder: string) => rimraf(folder)

  const readBackupSummary = (dbDir: string): ReturnType<typeof summarizeBackups> => {
    try {
      return summarizeBackups(dbDir)
    } catch {
      return {count: 0, latest: null}
    }
  }

  /**
   * Folder of one library inside the databases folder, or null when the id could point anywhere
   * else (`..`, nested paths) or there is no databases folder to resolve it against.
   */
  const resolveDatabaseDir = (id: unknown): string | null => {
    const root = db.path_databases ?? ''
    const key = String(id ?? '')
    if (!root || !key || key === '.' || key === '..' || path.basename(key) !== key) return null
    return path.join(root, key)
  }

  const deleteDb = async function (req: ApiRequest, res: ApiResponse) {
    const dbDir = resolveDatabaseDir(req.body.id)
    if (!dbDir) {
      sendBadRequest(res, 'Invalid database id')
      return
    }
    try {
      await rmrf(dbDir)
      librarySizes.invalidate(dbDir)
      sendOk(res, 'successfully deleted')
    } catch (err) {
      sendAsClientError(res, err, 'Request failed')
    }
  }

  const duplicateDb = async function (req: ApiRequest, res: ApiResponse) {
    const sourceId = String(req.body.id ?? '')
    const databasesPath = db.path_databases ?? ''
    if (!sourceId || !databasesPath) {
      sendBadRequest(res, 'Database id required')
      return
    }

    const sourceDir = path.join(databasesPath, sourceId)
    if (!fs.existsSync(sourceDir)) {
      sendBadRequest(res, 'Source database folder not found')
      return
    }

    const configPath = getAppConfigPath()
    const loaded = loadConfigFile(configPath)
    const config = loaded.config || createDefaultConfig()
    const sourceEntry = (config.databases || []).find((entry) => entry.id === sourceId)
    if (!sourceEntry) {
      sendBadRequest(res, 'Source database not found in config')
      return
    }

    const includeGeneratedCache = req.body.includeGeneratedCache !== false
    const requestedName = typeof req.body.name === 'string' ? req.body.name.trim() : ''
    const name = requestedName || `${sourceEntry.name} (copy)`
    const icon = typeof req.body.icon === 'string' && req.body.icon.trim()
      ? req.body.icon.trim()
      : sourceEntry.icon

    const newId = Date.now().toString(16)
    const destDir = path.join(databasesPath, newId)

    try {
      const isActiveSource = db.config?.id === sourceId || Boolean(sourceEntry.active)
      if (isActiveSource && db.sqlite) {
        try {
          db.sqlite.pragma('wal_checkpoint(TRUNCATE)')
        } catch (error) {
          console.warn('duplicateDb wal_checkpoint failed:', error)
        }
      }

      await copyDatabaseDirectory({
        sourceDir,
        destDir,
        includeGeneratedCache,
      })

      const database = {
        id: newId,
        name,
        active: false,
        createdAt: Date.now(),
        ...(icon ? {icon} : {}),
      }

      sendOk(res, {database})
    } catch (err) {
      sendAsClientError(res, err, 'Failed to duplicate database')
    }
  }

  const getDatabaseSizes = async function (req: ApiRequest, res: ApiResponse) {
    const ids = req.body.ids as Array<string | number>

    try {
      const sizes: DatabaseSizesResponse['sizes'] = {}
      const backupCounts: NonNullable<DatabaseSizesResponse['backupCounts']> = {}
      const latestBackups: NonNullable<DatabaseSizesResponse['latestBackups']> = {}
      const reclaimable: NonNullable<DatabaseSizesResponse['reclaimable']> = {}
      await Promise.all(ids.map(async (id) => {
        const key = String(id)
        const dbDir = resolveDatabaseDir(key)
        // An id that is not a plain folder name never refers to a library: report it as empty.
        sizes![key] = dbDir ? await librarySizes.get(dbDir) : 0
        const backups = dbDir ? readBackupSummary(dbDir) : null
        backupCounts[key] = backups?.count ?? 0
        if (backups?.latest) latestBackups[key] = backups.latest
        reclaimable[key] = dbDir ? reclaimableBytes(path.join(dbDir, 'db.sqlite')) : 0
      }))
      const payload: DatabaseSizesResponse = { sizes, backupCounts, latestBackups, reclaimable }
      sendOk(res, payload)
    } catch (err) {
      sendAsClientError(res, err, 'Request failed')
    }
  }

  /** Reading three pragmas is cheap; a library that cannot be opened just reports nothing to give back. */
  const reclaimableBytes = (file: string): number => {
    try {
      return measureDatabase(file)?.freeBytes ?? 0
    } catch {
      return 0
    }
  }

  /**
   * Rewrites a library database without its unused pages. The active library is held for the
   * duration (other requests get 409 \`library_compacting\`); an inactive one is not open anywhere.
   */
  const compactDatabase = async function (req: ApiRequest, res: ApiResponse) {
    const dbDir = resolveDatabaseDir(req.body.id)
    const file = dbDir ? path.join(dbDir, 'db.sqlite') : ''
    if (!dbDir || !fs.existsSync(file)) {
      sendBadRequest(res, 'Invalid database id')
      return
    }
    try {
      const space = measureDatabase(file)
      if (!space) throw new HttpError(404, 'Database not found')
      if (!hasRoomToCompact(file, space)) {
        throw Object.assign(new HttpError(409, 'Not enough free disk space to compact the library', {code: 'not_enough_space'}), {code: 'not_enough_space'})
      }
      const isActive = Boolean(db.path) && path.resolve(db.path!) === path.resolve(dbDir)
      const result = isActive
        ? await withExclusiveLibraryOperation('compact', () => compactDatabaseInWorker(file))
        : await compactDatabaseInWorker(file)
      librarySizes.invalidate(dbDir)
      const payload: CompactDatabaseResponse = {before: result.before.bytes, after: result.after.bytes}
      sendOk(res, payload)
    } catch (err) {
      sendAsClientError(res, err, 'Failed to compact the library')
    }
  }

  const getFolderSize = async function (req: ApiRequest, res: ApiResponse) {
    const dirPath = resolveGeneratedFolderPath(req.body.folder)
    if (!dirPath) {
      sendBadRequest(res, 'Unknown folder type')
      return
    }

    const size = await getDirectorySize(dirPath)
    sendOk(res, {size})
  }

  const clearData = async function (req: ApiRequest, res: ApiResponse) {
    const imageType = String(req.body.imageType ?? '')
    const delPath = resolveGeneratedFolderPath(imageType)

    if (!delPath) {
      sendBadRequest(res, 'Unknown folder type')
      return
    }

    try {
      await rmrf(delPath)
      if (!fs.existsSync(delPath)) fs.mkdirSync(delPath, {recursive: true})
      if (imageType === 'faces' && db.sqlite) {
        db.sqlite.prepare('DELETE FROM faces').run()
      }
      librarySizes.invalidate()
      sendOk(res)
    } catch (err) {
      sendAsClientError(res, err, 'Request failed')
    }
  }

  const getConfig = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const configPath = getAppConfigPath()
      const result = loadConfigFile(configPath)
      const config_json = result.config || createDefaultConfig()
      sendOk(res, config_json)
    } catch (error) {
      sendControllerError(res, error, 'Failed to read config')
    }
  }

  const getMachineId = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const id = await machineId()
      sendOk(res, id)
    } catch (error) {
      console.error('getMachineId failed:', error)
      sendControllerError(res, error, 'Failed to get machine id')
    }
  }

  const streamMergeLibrary = async function (req: ApiRequest, res: ApiResponse) {
    const writeEvent = (event: Record<string, unknown>) => writeNdjson(res, event)

    try {
      setNdjsonStreamHeaders(res)

      const sourceDatabaseId = String(req.body?.sourceDatabaseId ?? '').trim()
      const databasesPath = db.path_databases ?? ''
      if (!sourceDatabaseId || !databasesPath) {
        writeEvent({type: 'error', message: 'Source database id required'})
        res.end()
        return
      }

      if (db.config?.id && String(db.config.id) === sourceDatabaseId) {
        writeEvent({type: 'error', message: 'Cannot import a library into itself'})
        res.end()
        return
      }

      const configPath = getAppConfigPath()
      const loaded = loadConfigFile(configPath)
      const config = loaded.config || createDefaultConfig()
      const sourceEntry = (config.databases || []).find((entry) => entry.id === sourceDatabaseId)
      if (!sourceEntry) {
        writeEvent({type: 'error', message: 'Source database not found in config'})
        res.end()
        return
      }

      const sourceDir = path.join(databasesPath, sourceDatabaseId)
      const sourceDbFile = path.join(sourceDir, 'db.sqlite')
      if (!fs.existsSync(sourceDbFile)) {
        writeEvent({type: 'error', message: 'Source database file not found'})
        res.end()
        return
      }

      const copyGeneratedAssets = req.body?.copyGeneratedAssets !== false
        && req.body?.copyGeneratedAssets !== 0
        && req.body?.copyGeneratedAssets !== '0'

      const isAborted = createStreamAbortSignal(req, res)

      writeEvent({
        type: 'progress',
        phase: 'starting',
        processed: 0,
        total: 0,
      })

      const result = await importLibraryIntoActive(
        db,
        sourceDatabaseId,
        {copyGeneratedAssets},
        (event) => writeEvent(event as unknown as Record<string, unknown>),
        isAborted,
      )

      librarySizes.invalidate()
      writeEvent({
        type: 'complete',
        ...result,
      })
      res.end()
    } catch (err) {
      const code = err && typeof err === 'object' && 'code' in err ? String((err as {code?: unknown}).code) : undefined
      writeEvent({
        type: 'error',
        message: apiErrorMessage(err) || 'Library merge failed',
        ...(code ? {code} : {}),
      })
      res.end()
    }
  }

  return {
    deleteDb,
    duplicateDb,
    streamMergeLibrary,
    compactDatabase,
    getDatabaseSizes,
    getFolderSize,
    clearData,
    getConfig,
    getMachineId,
  }
}
