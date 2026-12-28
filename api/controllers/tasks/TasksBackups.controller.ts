import Database from 'better-sqlite3'
import {installSourceProfiles} from '../../services/sourceProfiles'
import {resolveBackupTarget} from '../../services/backupTarget'
import {withLibraryRestore} from '../../services/libraryMaintenance'
import crypto from 'node:crypto'
import type { Express } from 'express'
import { HttpError, sendAsClientError, sendControllerError, sendOk } from '../../types/errors'
import type { ApiRequest, ApiResponse } from '../../types/http'
import type { BackupEntry } from '@shared/api/responses'
import type { ApiDb } from '../../types/db'
import fs from 'fs'
import path from 'path'
import StreamZip from 'node-stream-zip'
import fse from 'fs-extra'
import {createLibraryBackup, stageLibraryBackup, replaceLibraryFromStage} from '../../services/libraryBackup'
import {isDatabaseOnlyBackup} from '../../services/libraryBackupContents'
import {snapshotBeforeRisk} from '../../services/librarySnapshots'
import {autoBackupFile, isAutoBackupId, listAutoBackups, manualBackupCreatedAt, stageAutoBackup} from '../../services/autoBackups'
import { getDatabaseManager } from '../../../app/server/databaseRegistry'
import createTasksMigrateFromLowDbController from './TasksMigrateFromLowDb.controller'
import { normalizeUserPath } from '../../utils/normalizeUserPath'
import { isPathInside } from '../../utils/isPathInside'
import { isLocalSetupRequest } from '../../utils/requestTrust'
import { registerBackgroundTaskProvider } from '../../services/backgroundTasks'

export function isLowDbSettingsEntry(name: string): boolean {
  const normalized = String(name || '').replace(/\\/g, '/').replace(/^\.\/+/, '')
  return normalized === 'dbs.json' || normalized.endsWith('/dbs.json')
}

export default function (app: Express, db: ApiDb) {
  /** Library roots with a backup being written, shown in every window's Tasks panel. */
  const runningBackups = new Set<string>()
  registerBackgroundTaskProvider(() => [...runningBackups].map(root => ({
    id: `libraryBackup:${path.basename(root)}`,
    kind: 'libraryBackup' as const,
    processed: 0,
    total: null,
    unit: 'items' as const,
  })))

  const targetFor = (req: ApiRequest) => resolveBackupTarget(db, req.query?.databaseId)
  const getBackupsPath = (req: ApiRequest) => path.join(targetFor(req).root, 'backups')
  const archivePath = (req: ApiRequest, value: unknown) => {
    const name = String(value ?? '')
    if (!name || name === '.' || name === '..' || /[\\/]/.test(name)) throw new HttpError(400, 'Invalid backup name')
    return path.join(getBackupsPath(req), name + '.zip')
  }
  /** A ZIP backup by name, or one of the automatic database copies by its list id. */
  const backupFile = (req: ApiRequest, value: unknown) => {
    const name = String(value ?? '')
    if (!isAutoBackupId(name)) return archivePath(req, name)
    const file = autoBackupFile(targetFor(req).root, name)
    if (!file) throw new HttpError(400, 'Backup not found')
    return file
  }

  const createBackup = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const mode = req.query?.databaseOnly
      if (mode !== undefined && mode !== 'true' && mode !== 'false') throw new HttpError(400, 'Invalid backup mode')
      const databaseOnly = mode === 'true'
      const name = new Date().toISOString().replace(/[:]/g, '-') + '-' + crypto.randomUUID()
      const target = targetFor(req)
      if (runningBackups.has(target.root)) throw new HttpError(409, 'A backup of this library is already being created')
      runningBackups.add(target.root)
      try {
        const sqlite = target.active ? db.sqlite : new Database(path.join(target.root, 'db.sqlite'), {readonly: true, fileMustExist: true})
        try {
          await createLibraryBackup(sqlite, target.root, path.join(target.root, 'backups', name + '.zip'), {databaseOnly})
        } finally { if (!target.active) sqlite.close() }
      } finally { runningBackups.delete(target.root) }
      sendOk(res)
    } catch (error) { sendControllerError(res, error, 'Failed to create backup') }
  }

  const getBackups = function (req: ApiRequest, res: ApiResponse) {
    const backups: BackupEntry[] = listAutoBackups(targetFor(req).root)
    const backupsPath = getBackupsPath(req)
    if (!fs.existsSync(backupsPath)) {
      sendOk(res, backups)
      return
    }
    fs.readdirSync(backupsPath).forEach((file) => {
      const fileName = String(file)
      if (path.extname(fileName) !== '.zip') return
      const pathToFile = path.join(backupsPath, fileName)
      const filestats = fs.statSync(pathToFile)
      const info: BackupEntry = {
        date: path.parse(fileName).name,
        name: fileName,
        size: (filestats.size / 1024 / 1024).toFixed(2),
        createdAt: manualBackupCreatedAt(fileName, filestats.mtimeMs),
        kind: 'manual',
        ...(isDatabaseOnlyBackup(pathToFile) ? {databaseOnly: true} : {}),
      }
      backups.push(info)
    })
    sendOk(res, backups)
  };

  const deleteBackup = function (req: ApiRequest, res: ApiResponse) {
    const backupPath = backupFile(req, req.body.name)
    fs.unlink(backupPath, (err: unknown) => {
      if (err) {
        sendControllerError(res, err, 'Failed to delete backup')
      } else sendOk(res)
    })
  }

  const installStage = async (target: ReturnType<typeof targetFor>, stage: string) => {
    const dbPath = target.root
    // A library may be restored before it has been opened by this version.
    if (!target.active && db.path_databases) {
      const filename = path.join(dbPath, 'db.sqlite')
      if (fs.existsSync(filename)) {
        const previous = new Database(filename, {fileMustExist: true})
        try { installSourceProfiles(previous, db.path_databases, path.basename(dbPath)) }
        catch (error) { fs.rmSync(stage, {recursive: true, force: true}); throw error }
        finally { previous.close() }
      }
    }
    await replaceLibraryFromStage(dbPath, stage, {
      close: () => { if (target.active) getDatabaseManager().closeConnection() },
      reload: async () => {
        if (target.active) return getDatabaseManager().reloadCurrentDatabase()
        const check = new Database(path.join(dbPath, 'db.sqlite'), {readonly: true, fileMustExist: true})
        try { if (check.pragma('integrity_check', {simple: true}) !== 'ok') throw new Error('Invalid library database') }
        finally { check.close() }
      },
    })
  }

  const reloadAfterFailure = async (target: ReturnType<typeof targetFor>, error: unknown) => {
    console.error('restoreBackup failed:', error)
    try {
      if (target.active) await getDatabaseManager().reloadCurrentDatabase()
    } catch (reloadErr: unknown) {
      console.error('restoreBackup reload failed:', reloadErr)
    }
  }

  /** Automatic copies hold only the database; the library's pictures stay in place. */
  const restoreAutoBackupLocked = async (req: ApiRequest, file: string) => {
    const target = targetFor(req)
    try {
      const stage = await stageAutoBackup(file, target.root)
      // After staging: a new snapshot may rotate older ones away, the one being restored included.
      await snapshotBeforeRisk(target.root, 'restore')
      await installStage(target, stage)
    } catch (e: unknown) {
      await reloadAfterFailure(target, e)
      throw e
    }
  }

  const restoreBackupLocked = async (req: ApiRequest) => {
    if (isAutoBackupId(String(req.body.name ?? ''))) return restoreAutoBackupLocked(req, backupFile(req, req.body.name))
    const target = targetFor(req)
    const dbPath = target.root
    const backupPath = archivePath(req, req.body.name)
    const zip = new StreamZip.async({
      file: backupPath
    })

    const checkLowDbBackup = () => {
      return new Promise(async (resolve: (value?: unknown) => void, reject: (reason?: unknown) => void) => {
        try {
          const entries = await zip.entries();
          let is_low_db = false;
          for (const entry of Object.values(entries) as Array<{name: string}>) {
            if (isLowDbSettingsEntry(entry.name)) {
              is_low_db = true;
              break
            }
          }
          resolve(is_low_db)
        } catch (e) {
          reject(e)
        }
      })
    }
    try {
      const is_low_db_backup = await checkLowDbBackup()
      if (is_low_db_backup) {
        if (!target.active) throw new HttpError(400, 'Activate this database before restoring a legacy backup')
        await zip.close()
        await snapshotBeforeRisk(dbPath, 'restore')
        getDatabaseManager().closeConnection()
        const tasksLowDb = createTasksMigrateFromLowDbController(db)
        await tasksLowDb.migrateFromLowDb(backupPath)
        await getDatabaseManager().reloadCurrentDatabase()
        return
      }

      await zip.close()
      const stage = await stageLibraryBackup(backupPath, dbPath)
      await snapshotBeforeRisk(dbPath, 'restore')
      await installStage(target, stage)
    } catch (e: unknown) {
      await reloadAfterFailure(target, e)
      throw e
    } finally {
      try {
        await zip.close()
      } catch {
        // archive may already be closed
      }
    }
  };

  const restoreBackup = async (req: ApiRequest, res: ApiResponse) => {
    try {
      await withLibraryRestore(() => restoreBackupLocked(req))
      sendOk(res)
    }
    catch (error) { sendAsClientError(res, error, 'Failed to restore backup') }
  }

  const importBackup = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const fromPath = normalizeUserPath(String(req.body.path ?? ''))
      if (typeof fromPath !== 'string' || !fromPath || !fs.existsSync(fromPath)) {
        throw new HttpError(400, 'File not found')
      }
      if (!isLocalSetupRequest(req) && !isPathInside(getBackupsPath(req), fromPath)) {
        throw new HttpError(403, 'Remote backup import is limited to the library backups folder')
      }
      const archive = path.basename(fromPath)
      const toPath = path.join(getBackupsPath(req), archive)
      fse.copySync(fromPath, toPath, {overwrite: false})
      sendOk(res)
    } catch (err) {
      sendAsClientError(res, err, 'Failed to import backup')
    }
  }

  const exportBackup = async (req: ApiRequest, res: ApiResponse) => {
    try {
      const archiveName = String(req.body.archive ?? '')
      const destDir = String(req.body.path ?? '')
      const fromPath = backupFile(req, archiveName)
      const toPath = path.join(destDir, isAutoBackupId(archiveName) ? path.basename(fromPath) : archiveName + '.zip')

      if (!fs.existsSync(fromPath)) {
        throw new HttpError(400, `Backup not found: ${archiveName}`)
      }
      if (!fs.existsSync(destDir)) {
        throw new HttpError(400, `Destination folder not found: ${destDir}`)
      }
      if (!isLocalSetupRequest(req) && !isPathInside(getBackupsPath(req), destDir)) {
        throw new HttpError(403, 'Remote backup export is limited to the library backups folder')
      }

      await fse.copy(fromPath, toPath, { overwrite: true })
      sendOk(res)
    } catch (err) {
      sendAsClientError(res, err, 'Failed to export backup')
    }
  }

  return {
    createBackup,
    getBackups,
    deleteBackup,
    restoreBackup,
    importBackup,
    exportBackup,
  }
}