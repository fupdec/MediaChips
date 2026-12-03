import fs from 'node:fs'
import path from 'node:path'
import zlib from 'node:zlib'
import {pipeline} from 'node:stream/promises'
import Database from 'better-sqlite3'

/**
 * Rows that can be rebuilt and would make every snapshot several times larger: copy-check
 * listings and AI search vectors. A restored snapshot keeps the tables, empty.
 */
export const SNAPSHOT_SKIPPED_TABLES = ['copyDiscoveryItems', 'mediaClipEmbeddings'] as const

export type SnapshotWriteResult = {status: 'created'; bytes: number} | {status: 'corrupt'; detail: string}

function fsyncPath(target: string, flags: string) {
  let fd: number | undefined
  try {
    fd = fs.openSync(target, flags)
    fs.fsyncSync(fd)
  } catch (error) {
    // Directories cannot be opened for fsync on Windows; the rename is still atomic there.
    if (flags === 'r+' || process.platform !== 'win32') throw error
  } finally {
    if (fd !== undefined) fs.closeSync(fd)
  }
}

/**
 * Deleting millions of rows one by one takes minutes; dropping the table frees its pages at once.
 * The table, its indexes and triggers are created again from their stored SQL, so the copy keeps
 * the same schema.
 */
function emptyTable(copy: Database.Database, table: string) {
  const objects = copy.prepare(`SELECT type, sql FROM sqlite_master WHERE tbl_name = ? AND sql IS NOT NULL
    ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'index' THEN 1 ELSE 2 END`).all(table) as {type: string; sql: string}[]
  if (!objects.some(object => object.type === 'table')) return
  copy.transaction(() => {
    copy.exec(`DROP TABLE "${table}"`)
    for (const object of objects) copy.exec(object.sql)
  })()
}

/**
 * Writes a compressed copy of the library database to `file`:
 * `VACUUM INTO` a working copy (the live database is only read), the skipped tables emptied,
 * `VACUUM INTO` a compact file, a quick integrity check, gzip, fsync, rename.
 * `onCopied` fires once the live database has been read, so a caller about to change it can go on.
 * A copy that fails the integrity check is not kept: the caller must not rotate older snapshots away.
 */
export async function writeLibrarySnapshot(dbPath: string, file: string, onCopied: () => void = () => {}): Promise<SnapshotWriteResult> {
  const raw = `${file}.raw.tmp`
  const compact = `${file}.compact.tmp`
  const partial = `${file}.partial`
  let copied = false
  try {
    // One read transaction: unlike the online backup API, writes by the app's own connection
    // meanwhile do not restart it, and it includes committed WAL pages.
    const source = new Database(dbPath, {readonly: true, fileMustExist: true})
    try { source.prepare('VACUUM INTO ?').run(raw) } finally { source.close() }
    copied = true
    onCopied()

    const copy = new Database(raw)
    try {
      // A throwaway working copy: no journal, no syncs.
      copy.pragma('journal_mode = OFF')
      copy.pragma('synchronous = OFF')
      copy.pragma('foreign_keys = OFF')
      for (const table of SNAPSHOT_SKIPPED_TABLES) emptyTable(copy, table)
      copy.prepare('VACUUM INTO ?').run(compact)
    } finally { copy.close() }
    fs.rmSync(raw, {force: true})

    const check = new Database(compact, {readonly: true, fileMustExist: true})
    let verdict: unknown
    try { verdict = check.pragma('quick_check', {simple: true}) } finally { check.close() }
    if (verdict !== 'ok') return {status: 'corrupt', detail: String(verdict)}

    await pipeline(fs.createReadStream(compact), zlib.createGzip({level: 6}), fs.createWriteStream(partial, {flags: 'wx'}))
    fsyncPath(partial, 'r+')
    fs.renameSync(partial, file)
    fsyncPath(path.dirname(file), 'r')
    return {status: 'created', bytes: fs.statSync(file).size}
  } finally {
    if (!copied) onCopied()
    for (const leftover of [raw, compact, partial]) fs.rmSync(leftover, {force: true})
  }
}

/** Unpacks a snapshot into a plain database file, written under a temporary name first. */
export async function unpackLibrarySnapshot(file: string, destination: string): Promise<void> {
  const partial = `${destination}.partial`
  try {
    await pipeline(fs.createReadStream(file), zlib.createGunzip(), fs.createWriteStream(partial, {flags: 'wx'}))
    fsyncPath(partial, 'r+')
    fs.renameSync(partial, destination)
  } finally {
    fs.rmSync(partial, {force: true})
  }
}
