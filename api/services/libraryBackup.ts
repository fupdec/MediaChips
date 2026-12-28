import fs from 'node:fs'
import path from 'node:path'
import os from 'node:os'
import {randomUUID} from 'node:crypto'
import type {Readable} from 'node:stream'
import {pipeline} from 'node:stream/promises'
import type Database from 'better-sqlite3'
import {validateLibraryBackup} from '../db/validateLibraryBackup'
import archiver from 'archiver'
import StreamZip from 'node-stream-zip'

/** SQLite's online backup includes committed WAL pages without copying live sidecars. */
export async function createLibraryBackup(sqlite: Database.Database, root: string, destination: string, options: {databaseOnly?: boolean} = {}) {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-backup-'))
  const partial = `${destination}.${randomUUID()}.partial`
  try {
    await sqlite.backup(path.join(temporary, 'db.sqlite'))
    fs.mkdirSync(path.dirname(destination), {recursive: true})
    const archive = archiver('zip')
    const completed = pipeline(archive as unknown as Readable, fs.createWriteStream(partial, {flags: 'wx'}))
    for (const name of options.databaseOnly ? [] : ['media', 'meta']) {
      if (fs.existsSync(path.join(root, name))) archive.directory(path.join(root, name), name, entry => {
        const secret = entry.name.split(/[\\/]/).some(part =>
          /^(?:nas-secrets|.*\.vault|master\.key|(?:drive-oauth-)?tokens\.json|[a-f0-9-]{36}\.enc)$/i.test(part))
        return secret ? false : entry
      })
    }
    archive.file(path.join(temporary, 'db.sqlite'), {name: 'db.sqlite'})
    await Promise.all([archive.finalize(), completed])
    fs.renameSync(partial, destination)
  } finally {
    fs.rmSync(partial, {force: true})
    fs.rmSync(temporary, {recursive: true, force: true})
  }
}

/** Extract and validate before the caller closes any live connection. */
export async function stageLibraryBackup(archive: string, parent: string): Promise<string> {
  const stage = fs.mkdtempSync(path.join(parent, '.restore-'))
  const zip = new StreamZip.async({file: archive})
  try {
    const entries = Object.values(await zip.entries())
    if (entries.length > 250_000) throw new Error('Backup archive has too many files')
    let unpacked = 0
    for (const entry of entries) {
      const parts = entry.name.replace(/\\/g, '/').split('/')
      if (parts.some(p => p === '..') || !['db.sqlite', 'media', 'meta'].includes(parts[0])
        || (parts[0] === 'db.sqlite' && parts.length !== 1)) throw new Error('Unexpected backup entry')
      unpacked += Number(entry.size) || 0
      if (unpacked > 64 * 1024 * 1024 * 1024) throw new Error('Backup archive is too large')
    }
    await zip.extract(null, stage)
    validateLibraryBackup(path.join(stage, 'db.sqlite'))
    return stage
  } catch (error) {
    fs.rmSync(stage, {recursive: true, force: true})
    throw error
  } finally { await zip.close() }
}

const RESTORE_PREVIOUS_PREFIX = '.restore-previous-'
const RESTORE_STAGE_PREFIX = '.restore-'

export type RestoreRecovery = {putBack: string[]; kept: string[]; stagesRemoved: number}

/**
 * Runs before a library is opened. A restore moves the current files aside, then moves the backup
 * in. If the app died in between there is no `db.sqlite`, and opening the library would create an
 * empty one; the set-aside files are put back instead. When a database is already in place the
 * set-aside copy is kept (and logged) for manual recovery. Leftover staging folders are only
 * unpacked copies of an archive that still exists, so they are removed.
 */
export function recoverInterruptedRestore(root: string): RestoreRecovery {
  const result: RestoreRecovery = {putBack: [], kept: [], stagesRemoved: 0}
  if (!fs.existsSync(root)) return result
  for (const entry of fs.readdirSync(root, {withFileTypes: true})) {
    if (!entry.isDirectory()) continue
    const dir = path.join(root, entry.name)
    if (entry.name.startsWith(RESTORE_PREVIOUS_PREFIX)) {
      if (!fs.existsSync(path.join(root, 'db.sqlite')) && fs.existsSync(path.join(dir, 'db.sqlite'))) {
        for (const name of fs.readdirSync(dir)) {
          if (fs.existsSync(path.join(root, name))) continue
          fs.renameSync(path.join(dir, name), path.join(root, name))
          result.putBack.push(name)
        }
      }
      if (fs.readdirSync(dir).length === 0) fs.rmdirSync(dir)
      else result.kept.push(dir)
    } else if (entry.name.startsWith(RESTORE_STAGE_PREFIX)) {
      fs.rmSync(dir, {recursive: true, force: true})
      result.stagesRemoved += 1
    }
  }
  return result
}

/** Never stops a library from opening: a failed recovery is logged and the files stay where they are. */
export function recoverInterruptedRestoreBeforeOpen(root: string): void {
  try {
    const result = recoverInterruptedRestore(root)
    if (result.putBack.length) console.warn(`⚠️ A library restore was interrupted; put the previous files back: ${result.putBack.join(', ')}`)
    for (const dir of result.kept) console.warn(`⚠️ Files set aside by an interrupted restore are kept for manual recovery: ${dir}`)
  } catch (error) {
    console.warn('⚠️ Could not check for an interrupted restore:', error instanceof Error ? error.message : String(error))
  }
}

/** Keep the previous files until the restored database has opened successfully. */
export async function replaceLibraryFromStage(root: string, stage: string, lifecycle: {
  close: () => void; reload: () => Promise<unknown>
}) {
  const rollback = fs.mkdtempSync(path.join(root, RESTORE_PREVIOUS_PREFIX))
  // Only what the stage replaces is set aside: a database-only copy keeps the current pictures.
  const replaced = ['db.sqlite', 'media', 'meta'].filter(name => fs.existsSync(path.join(stage, name)))
  const names = replaced.flatMap(name => name === 'db.sqlite' ? ['db.sqlite', 'db.sqlite-wal', 'db.sqlite-shm'] : [name])
  const moved: string[] = [], installed: string[] = []
  lifecycle.close()
  try {
    for (const name of names) if (fs.existsSync(path.join(root, name))) {
      fs.renameSync(path.join(root, name), path.join(rollback, name)); moved.push(name)
    }
    for (const name of replaced) {
      fs.renameSync(path.join(stage, name), path.join(root, name)); installed.push(name)
    }
    await lifecycle.reload()
  } catch (error) {
    lifecycle.close()
    for (const name of new Set([...installed, ...(installed.includes('db.sqlite') ? ['db.sqlite-wal', 'db.sqlite-shm'] : [])])) fs.rmSync(path.join(root, name), {recursive: true, force: true})
    for (const name of moved) fs.renameSync(path.join(rollback, name), path.join(root, name))
    await lifecycle.reload()
    throw error
  } finally {
    fs.rmSync(stage, {recursive: true, force: true})
    // A process crash leaves this directory behind; recoverInterruptedRestore handles it on the next start.
    if (fs.readdirSync(rollback).length === 0) fs.rmSync(rollback, {recursive: true, force: true})
  }
  fs.rmSync(rollback, {recursive: true, force: true})
}
