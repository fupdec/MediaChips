import fs from 'node:fs'
import path from 'node:path'
import Database from 'better-sqlite3'
import type {BackupEntry} from '../../shared/api/responses'
import {AUTO_SNAPSHOT_DIR} from './librarySnapshots'
import {unpackLibrarySnapshot} from './librarySnapshotWrite'

/**
 * The automatic copies in `<library>/backups/auto` (scheduled snapshots and pre-upgrade copies)
 * as entries of the backups list. They hold only the database; restoring one keeps the library's
 * pictures. Their ids carry a prefix so they never clash with the names of ZIP backups.
 */

export const AUTO_BACKUP_ID_PREFIX = 'auto--'

const AUTO_FILE = /^(?:snapshot-(\d{4}-\d{2}-\d{2})T(\d{2})-(\d{2})-(\d{2})-(\d{3})Z-[a-z]+\.sqlite\.gz|pre-upgrade-(\d{4}-\d{2}-\d{2})T(\d{2})-(\d{2})-(\d{2})-(\d{3})Z\.sqlite)$/

function createdAt(name: string): string | null {
  const match = AUTO_FILE.exec(name)
  if (!match) return null
  const [date, hours, minutes, seconds, ms] = match[1] ? match.slice(1, 6) : match.slice(6, 11)
  return `${date}T${hours}:${minutes}:${seconds}.${ms}Z`
}

export function listAutoBackups(root: string): BackupEntry[] {
  const directory = path.join(root, AUTO_SNAPSHOT_DIR)
  if (!fs.existsSync(directory)) return []
  const entries: BackupEntry[] = []
  for (const name of fs.readdirSync(directory)) {
    const time = createdAt(name)
    if (!time) continue
    const size = fs.statSync(path.join(directory, name)).size
    entries.push({date: AUTO_BACKUP_ID_PREFIX + name, name, size: (size / 1024 / 1024).toFixed(2), auto: true, createdAt: time})
  }
  return entries
}

export function isAutoBackupId(id: string): boolean {
  return id.startsWith(AUTO_BACKUP_ID_PREFIX)
}

/** The file behind an id from the list; null for anything that is not one of the automatic copies. */
export function autoBackupFile(root: string, id: string): string | null {
  if (!isAutoBackupId(id)) return null
  const name = id.slice(AUTO_BACKUP_ID_PREFIX.length)
  if (!createdAt(name)) return null
  const file = path.join(root, AUTO_SNAPSHOT_DIR, name)
  return fs.existsSync(file) ? file : null
}

/** Unpacks an automatic copy next to the library and checks it before anything live is touched. */
export async function stageAutoBackup(file: string, parent: string): Promise<string> {
  const stage = fs.mkdtempSync(path.join(parent, '.restore-'))
  const target = path.join(stage, 'db.sqlite')
  try {
    if (file.endsWith('.gz')) await unpackLibrarySnapshot(file, target)
    else fs.copyFileSync(file, target, fs.constants.COPYFILE_EXCL)
    const check = new Database(target, {readonly: true, fileMustExist: true})
    try {
      if (check.pragma('integrity_check', {simple: true}) !== 'ok'
        || !check.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='media'").get()) {
        throw new Error('Invalid library database')
      }
    } finally { check.close() }
    return stage
  } catch (error) {
    fs.rmSync(stage, {recursive: true, force: true})
    throw error
  }
}
