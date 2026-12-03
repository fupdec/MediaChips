import type Database from 'better-sqlite3'
import type {CopyDiscoveryItemState} from '../../../shared/copyDiscovery'

/**
 * Every copy check stores one row per file it listed. Automatic checks rescan whole folders after
 * imports, so a few weeks of them left millions of rows behind (most of a library database). A
 * finished job only needs the rows a person can still act on; files that matched nothing or were
 * already known are reduced to counts, and only the jobs the UI lists are kept.
 */

/** Rows of a finished job that nobody acts on; the job keeps their counts. */
export const PRUNABLE_COPY_ITEM_STATES = ['unmatched', 'existing'] as const satisfies readonly CopyDiscoveryItemState[]

/** The jobs list shows the 20 newest jobs; older finished ones are not reachable from the UI. */
export const KEPT_FINISHED_COPY_JOBS = 20

const FINISHED_STATES = "('completed','cancelled','failed')"

export type PrunedCopyCounts = Partial<Record<(typeof PRUNABLE_COPY_ITEM_STATES)[number], number>>

export function parsePrunedCopyCounts(value: string | null | undefined): PrunedCopyCounts {
  if (!value) return {}
  try {
    const parsed = JSON.parse(value) as Record<string, unknown>
    const counts: PrunedCopyCounts = {}
    for (const state of PRUNABLE_COPY_ITEM_STATES) {
      const n = Number(parsed[state])
      if (Number.isFinite(n) && n > 0) counts[state] = Math.trunc(n)
    }
    return counts
  } catch {
    return {}
  }
}

/** Reduces a finished job's listing to counts. Returns the number of rows removed. */
export function compactFinishedCopyJob(sqlite: Database.Database, jobId: string): number {
  return sqlite.transaction(() => {
    const job = sqlite.prepare(`SELECT prunedCounts FROM copyDiscoveryJobs WHERE id = ? AND state IN ${FINISHED_STATES}`)
      .get(jobId) as {prunedCounts: string | null} | undefined
    if (!job) return 0
    const counts = parsePrunedCopyCounts(job.prunedCounts)
    let removed = 0
    for (const state of PRUNABLE_COPY_ITEM_STATES) {
      const result = sqlite.prepare('DELETE FROM copyDiscoveryItems WHERE jobId = ? AND state = ?').run(jobId, state)
      if (result.changes) counts[state] = (counts[state] ?? 0) + result.changes
      removed += result.changes
    }
    if (removed) sqlite.prepare('UPDATE copyDiscoveryJobs SET prunedCounts = ? WHERE id = ?').run(JSON.stringify(counts), jobId)
    return removed
  })()
}

/** Finished jobs beyond the newest ones the UI lists, oldest first. */
export function listExpiredCopyJobs(sqlite: Database.Database, keep = KEPT_FINISHED_COPY_JOBS): string[] {
  return (sqlite.prepare(`SELECT id FROM copyDiscoveryJobs WHERE state IN ${FINISHED_STATES}
    AND id NOT IN (SELECT id FROM copyDiscoveryJobs ORDER BY rowid DESC LIMIT ?) ORDER BY rowid`).all(keep) as {id: string}[])
    .map((row) => row.id)
}

/** Deletes one finished job with its rows (explicitly, so it does not depend on foreign keys being on). */
export function deleteFinishedCopyJob(sqlite: Database.Database, jobId: string): boolean {
  return sqlite.transaction(() => {
    const job = sqlite.prepare(`SELECT 1 FROM copyDiscoveryJobs WHERE id = ? AND state IN ${FINISHED_STATES}`).get(jobId)
    if (!job) return false
    sqlite.prepare('DELETE FROM copyDiscoveryItems WHERE jobId = ?').run(jobId)
    sqlite.prepare('DELETE FROM copyDiscoveryJobs WHERE id = ?').run(jobId)
    return true
  })()
}

/** Finished jobs that still hold prunable rows, oldest first. */
export function listUncompactedCopyJobs(sqlite: Database.Database): string[] {
  const placeholders = PRUNABLE_COPY_ITEM_STATES.map(() => '?').join(',')
  return (sqlite.prepare(`SELECT j.id FROM copyDiscoveryJobs j WHERE j.state IN ${FINISHED_STATES}
    AND EXISTS (SELECT 1 FROM copyDiscoveryItems i WHERE i.jobId = j.id AND i.state IN (${placeholders}))
    ORDER BY j.rowid`).all(...PRUNABLE_COPY_ITEM_STATES) as {id: string}[]).map((row) => row.id)
}

/**
 * Keeps the history small: drops finished jobs the UI no longer lists, then compacts the rest.
 * One job per step, so even a large backlog never holds the database for long.
 */
export async function compactCopyDiscoveryHistory(
  sqlite: Database.Database,
  options: {yieldBetween?: () => Promise<void>; isCancelled?: () => boolean} = {},
): Promise<{jobsDeleted: number; rowsRemoved: number}> {
  const yieldBetween = options.yieldBetween ?? (() => new Promise<void>((resolve) => setImmediate(resolve)))
  let jobsDeleted = 0
  let rowsRemoved = 0
  for (const id of listExpiredCopyJobs(sqlite)) {
    if (options.isCancelled?.()) return {jobsDeleted, rowsRemoved}
    if (deleteFinishedCopyJob(sqlite, id)) jobsDeleted += 1
    await yieldBetween()
  }
  for (const id of listUncompactedCopyJobs(sqlite)) {
    if (options.isCancelled?.()) break
    rowsRemoved += compactFinishedCopyJob(sqlite, id)
    await yieldBetween()
  }
  return {jobsDeleted, rowsRemoved}
}
