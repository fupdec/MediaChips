import fs from 'node:fs'
import path from 'node:path'
import Database from 'better-sqlite3'
import type {BackupEntry, LatestBackup} from '../../shared/api/responses'
import {AUTO_SNAPSHOT_DIR} from './librarySnapshots'
import {unpackLibrarySnapshot} from './librarySnapshotWrite'

/**
 * The automatic copies in `<library>/backups/auto` (scheduled snapshots and pre-upgrade copies)
 * as entries of the backups list. They hold only the database; restoring one keeps the library's
 * pictures. Their ids carry a prefix so they never clash with the names of ZIP backups.
 */

export const AUTO_BACKUP_ID_PREFIX = 'auto--'

const AUTO_FILE = /^(?:snapshot-(\d{4}-\d{2}-\d{2})T(\d{2})-(\d{2})-(\d{2})-(\d{3})Z-([a-z]+)\.sqlite\.gz|pre-upgrade-(\d{4}-\d{2}-\d{2})T(\d{2})-(\d{2})-(\d{2})-(\d{3})Z\.sqlite)$/

function parseAutoName(name: string): {createdAt: string; kind: 'snapshot' | 'pre-upgrade'; reason?: string} | null {
  const match = AUTO_FILE.exec(name)
  if (!match) return null
  if (match[1]) {
    const [date, hours, minutes, seconds, ms, reason] = match.slice(1, 7)
    return {createdAt: `${date}T${hours}:${minutes}:${seconds}.${ms}Z`, kind: 'snapshot', reason}
  }
  const [date, hours, minutes, seconds, ms] = match.slice(7, 12)
  return {createdAt: `${date}T${hours}:${minutes}:${seconds}.${ms}Z`, kind: 'pre-upgrade'}
}

function createdAt(name: string): string | null {
  return parseAutoName(name)?.createdAt ?? null
}

/**
 * When a ZIP backup was made. Current names start with the UTC time (`2026-12-03T06-16-09.106Z-…`);
 * older versions used local time (`2026.08.29 23-02-42`); anything else falls back to the file time.
 */
export function manualBackupCreatedAt(name: string, mtimeMs: number): string {
  const iso = /^(\d{4}-\d{2}-\d{2})T(\d{2})-(\d{2})-(\d{2})(?:\.(\d{3}))?Z/.exec(name)
  if (iso) {
    const time = Date.parse(`${iso[1]}T${iso[2]}:${iso[3]}:${iso[4]}.${iso[5] ?? '000'}Z`)
    if (Number.isFinite(time)) return new Date(time).toISOString()
  }
  const legacy = /^(\d{4})\.(\d{2})\.(\d{2}) (\d{2})-(\d{2})-(\d{2})/.exec(name)
  if (legacy) {
    const [year, month, day, hours, minutes, seconds] = legacy.slice(1).map(Number)
    const time = new Date(year, month - 1, day, hours, minutes, seconds)
    if (!Number.isNaN(time.getTime())) return time.toISOString()
  }
  return new Date(mtimeMs).toISOString()
}

export function listAutoBackups(root: string): BackupEntry[] {
  const directory = path.join(root, AUTO_SNAPSHOT_DIR)
  if (!fs.existsSync(directory)) return []
  const entries: BackupEntry[] = []
  for (const name of fs.readdirSync(directory)) {
    const parsed = parseAutoName(name)
    if (!parsed) continue
    const size = fs.statSync(path.join(directory, name)).size
    entries.push({date: AUTO_BACKUP_ID_PREFIX + name, name, size: (size / 1024 / 1024).toFixed(2), auto: true, ...parsed})
  }
  return entries
}

/** How many backups a library has, ZIP archives and automatic copies together, and the newest of them. */
export function summarizeBackups(root: string): {count: number; latest: LatestBackup | null} {
  const directory = path.join(root, 'backups')
  const archives = fs.existsSync(directory)
    ? fs.readdirSync(directory).filter((file) => path.extname(file) === '.zip')
    : []
  const all: LatestBackup[] = [
    ...archives.map((name) => ({
      createdAt: manualBackupCreatedAt(name, fs.statSync(path.join(directory, name)).mtimeMs),
      auto: false,
    })),
    ...listAutoBackups(root).map((entry) => ({createdAt: entry.createdAt ?? '', auto: true})),
  ]
  const latest = all.reduce<LatestBackup | null>(
    (newest, entry) => !newest || entry.createdAt > newest.createdAt ? entry : newest, null)
  return {count: all.length, latest}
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
