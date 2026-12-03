import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {Worker} from 'node:worker_threads'
import Database from 'better-sqlite3'

/**
 * SQLite keeps the pages of deleted rows inside the file for reuse, so a library that once held
 * a large history (copy checks, AI vectors) stays large on disk after it is cleaned up. `VACUUM`
 * rewrites the file with only the live data. It runs in one transaction: a crash or power cut
 * leaves the old file as it was, with the same rows. Rows are not changed, only how they are stored.
 */

export type DatabaseSpace = {
  /** Size of the database file. */
  bytes: number
  /** Unused pages inside it, given back to the disk by compacting. */
  freeBytes: number
}

export type CompactionResult = {before: DatabaseSpace; after: DatabaseSpace}

/** Compacting on open happens only when it gives back a lot, relative to the file and in total. */
export const AUTO_COMPACT_MIN_FREE_BYTES = 128 * 1024 * 1024
export const AUTO_COMPACT_MIN_FREE_SHARE = 0.25
/** Compacting copies the live data; above this the startup delay is too long, the button remains. */
export const AUTO_COMPACT_MAX_LIVE_BYTES = 1024 * 1024 * 1024
/** Kept free on top of the space compacting needs, so the disk is never filled. */
export const COMPACT_FREE_SPACE_MARGIN = 512 * 1024 * 1024

export function measureDatabase(file: string): DatabaseSpace | null {
  if (!fs.existsSync(file)) return null
  const sqlite = new Database(file, {readonly: true, fileMustExist: true})
  try {
    const pageSize = Number(sqlite.pragma('page_size', {simple: true}))
    const pages = Number(sqlite.pragma('page_count', {simple: true}))
    const free = Number(sqlite.pragma('freelist_count', {simple: true}))
    return {bytes: pageSize * pages, freeBytes: pageSize * free}
  } finally {
    sqlite.close()
  }
}

export function worthCompactingOnOpen(space: DatabaseSpace): boolean {
  return space.freeBytes >= AUTO_COMPACT_MIN_FREE_BYTES
    && space.freeBytes >= space.bytes * AUTO_COMPACT_MIN_FREE_SHARE
    && space.bytes - space.freeBytes <= AUTO_COMPACT_MAX_LIVE_BYTES
}

function diskFreeBytes(directory: string): number {
  const stats = fs.statfsSync(directory)
  return Number(stats.bavail) * Number(stats.bsize)
}

/**
 * `VACUUM` builds the new database in the temporary folder and then writes it through the WAL
 * next to the library, so both places need room for the live data.
 */
export function hasRoomToCompact(file: string, space: DatabaseSpace, freeBytes: (directory: string) => number = diskFreeBytes): boolean {
  const needed = space.bytes - space.freeBytes + COMPACT_FREE_SPACE_MARGIN
  const directories = new Set([path.dirname(file), os.tmpdir()])
  for (const directory of directories) {
    try {
      if (freeBytes(directory) < needed) return false
    } catch {
      // Free space cannot be read here (some network filesystems); the other checks still apply.
    }
  }
  return true
}

/**
 * Compacts a database file with its own connection. The app's connection may stay open, but
 * nothing may write meanwhile: the caller holds the library or the library is not in use.
 */
export function compactDatabaseFile(file: string): CompactionResult {
  const before = measureDatabase(file)
  if (!before) throw new Error(`Database not found: ${file}`)
  const sqlite = new Database(file, {fileMustExist: true})
  try {
    sqlite.pragma('busy_timeout = 10000')
    sqlite.exec('VACUUM')
    // The rewrite went through the WAL; fold it back so the WAL file does not stay as large.
    sqlite.pragma('wal_checkpoint(TRUNCATE)')
  } finally {
    sqlite.close()
  }
  return {before, after: measureDatabase(file)!}
}

export type OpenCompactionOutcome =
  | {status: 'compacted'; result: CompactionResult}
  | {status: 'skipped'; reason: 'missing' | 'not-worth-it' | 'low-disk-space'}

/** Run before the library is used, so nothing else writes meanwhile. */
export function compactOnOpen(file: string, options: {freeBytes?: (directory: string) => number} = {}): OpenCompactionOutcome {
  const space = measureDatabase(file)
  if (!space) return {status: 'skipped', reason: 'missing'}
  if (!worthCompactingOnOpen(space)) return {status: 'skipped', reason: 'not-worth-it'}
  if (!hasRoomToCompact(file, space, options.freeBytes)) return {status: 'skipped', reason: 'low-disk-space'}
  return {status: 'compacted', result: compactDatabaseFile(file)}
}

function workerScript(): string {
  return path.join(__dirname, '../workers/libraryCompactWorker.js')
}

/** A large library takes seconds to rewrite; a worker keeps the server responsive meanwhile. */
export function compactDatabaseInWorker(file: string): Promise<CompactionResult> {
  const script = workerScript()
  if (!fs.existsSync(script)) return Promise.resolve().then(() => compactDatabaseFile(file))
  return new Promise((resolve, reject) => {
    let started = false
    let settled = false
    const settle = (action: () => void) => {
      if (settled) return
      settled = true
      action()
    }
    // A worker that cannot start (a packaged build that cannot load it) must not cost the compaction.
    const failed = (error: Error) => {
      if (!started && !settled) {
        settled = true
        try { resolve(compactDatabaseFile(file)) } catch (inline) { reject(inline instanceof Error ? inline : new Error(String(inline))) }
      } else settle(() => reject(error))
    }
    let worker: Worker
    try {
      worker = new Worker(script, {workerData: {file}})
    } catch (error) {
      failed(error instanceof Error ? error : new Error(String(error)))
      return
    }
    worker.on('message', (message: {type: string; result?: CompactionResult; message?: string}) => {
      started = true
      if (message.type === 'done' && message.result) settle(() => resolve(message.result!))
      else if (message.type === 'error') settle(() => reject(new Error(message.message)))
    })
    worker.on('error', (error: unknown) => failed(error instanceof Error ? error : new Error(String(error))))
    worker.on('exit', code => failed(new Error(`Compaction worker exited with code ${code}`)))
  })
}
