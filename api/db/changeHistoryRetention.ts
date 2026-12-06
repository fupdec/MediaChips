import type Database from 'better-sqlite3'
import type {HistoryStorage} from '../../shared/changeHistory'

/**
 * Size budget for the change history journal. One row is about 190 bytes with its indexes, so the
 * budget keeps the journal near 100 MB. A single bulk edit can write one row per item and field
 * (replacing 3 tags on 200,000 images writes about 1.2 million rows), so the journal would
 * otherwise grow without bound on large libraries.
 */
export const HISTORY_MAX_ROWS = 500_000
/** Measured size of one journal row including both indexes; used for the size shown in Settings. */
export const HISTORY_ROW_BYTES = 190
/** Prune below the budget so the next few operations do not trigger another pass right away. */
export const HISTORY_PRUNE_TARGET = 0.9
const PRUNE_BATCH = 20_000

type HistoryPlan = {cutoffId: number; keepOperationId: string}

/** Id span last found to hold nothing removable (e.g. one operation larger than the budget). */
const settledSpans = new WeakMap<Database.Database, string>()

/**
 * Picks the oldest whole operations that push the journal over `maxRows`. The newest operation is
 * always kept, even when it alone is larger than the budget, so the latest bulk edit stays undoable.
 * Returns null when nothing has to go.
 */
export function planHistoryPrune(sqlite: Database.Database, maxRows = HISTORY_MAX_ROWS,
  target = HISTORY_PRUNE_TARGET): HistoryPlan | null {
  const bounds = sqlite.prepare('SELECT MIN(id) AS lo, MAX(id) AS hi FROM changeHistory').get() as {lo: number | null; hi: number | null}
  if (bounds.lo === null || bounds.hi === null) return null
  // Ids are AUTOINCREMENT and pruning removes the oldest ones, so the id span is a cheap upper bound.
  if (bounds.hi - bounds.lo + 1 <= maxRows) return null
  const span = `${bounds.lo}:${bounds.hi}:${maxRows}`
  if (settledSpans.get(sqlite) === span) return null
  const settled = () => { settledSpans.set(sqlite, span); return null }
  const {count} = sqlite.prepare('SELECT COUNT(*) AS count FROM changeHistory').get() as {count: number}
  if (count <= maxRows) return settled()

  const keep = Math.max(0, Math.floor(maxRows * target))
  const newest = sqlite.prepare('SELECT operationId FROM changeHistory WHERE id=?').get(bounds.hi) as {operationId: string}
  const overflow = sqlite.prepare('SELECT id, operationId FROM changeHistory ORDER BY id DESC LIMIT 1 OFFSET ?')
    .get(keep) as {id: number; operationId: string} | undefined
  if (!overflow) return settled()

  let cutoffId = overflow.id
  // Never cut an operation in half: drop the one at the boundary completely.
  if (overflow.operationId !== newest.operationId) {
    cutoffId = (sqlite.prepare('SELECT MAX(id) AS id FROM changeHistory WHERE operationId=?')
      .get(overflow.operationId) as {id: number}).id
  }
  const removable = sqlite.prepare('SELECT 1 FROM changeHistory WHERE id <= ? AND operationId != ? LIMIT 1')
    .get(cutoffId, newest.operationId)
  if (!removable) return settled()
  return {cutoffId, keepOperationId: newest.operationId}
}

/** Deletes one bounded batch of the plan (the newest operation is skipped); returns how many rows went. */
export function pruneHistoryBatch(sqlite: Database.Database, plan: HistoryPlan, batch = PRUNE_BATCH): number {
  return sqlite.prepare(`DELETE FROM changeHistory WHERE id IN (
    SELECT id FROM changeHistory WHERE id <= ? AND operationId != ? ORDER BY id LIMIT ?
  )`).run(plan.cutoffId, plan.keepOperationId, batch).changes
}

/**
 * Trims the journal to its budget in small batches, yielding between them so a large backlog
 * (an existing library with millions of rows) never blocks the server for long.
 */
export async function pruneChangeHistory(sqlite: Database.Database, options: {
  maxRows?: number
  batch?: number
  yieldBetween?: () => Promise<void>
} = {}): Promise<number> {
  const yieldBetween = options.yieldBetween ?? (() => new Promise<void>(resolve => setImmediate(resolve)))
  if (!sqlite.open) return 0
  const plan = planHistoryPrune(sqlite, options.maxRows)
  if (!plan) return 0
  let removed = 0
  while (sqlite.open) {
    const changes = pruneHistoryBatch(sqlite, plan, options.batch)
    removed += changes
    if (!changes) break
    await yieldBetween()
  }
  return removed
}

/** Journal size for Settings. Bytes are estimated: measuring pages would read the whole table. */
export function historyStorage(sqlite: Database.Database): HistoryStorage {
  const {count} = sqlite.prepare('SELECT COUNT(*) AS count FROM changeHistory').get() as {count: number}
  return {rows: count, bytes: count * HISTORY_ROW_BYTES, maxRows: HISTORY_MAX_ROWS}
}

/**
 * Removes the whole journal on request, in batches like trimming. Only rows that existed when the
 * request came are removed; changes recorded while it runs stay.
 */
export async function clearChangeHistory(sqlite: Database.Database, options: {
  batch?: number
  yieldBetween?: () => Promise<void>
} = {}): Promise<number> {
  const yieldBetween = options.yieldBetween ?? (() => new Promise<void>(resolve => setImmediate(resolve)))
  const {hi} = sqlite.prepare('SELECT MAX(id) AS hi FROM changeHistory').get() as {hi: number | null}
  if (hi === null) return 0
  const remove = sqlite.prepare(`DELETE FROM changeHistory WHERE id IN (
    SELECT id FROM changeHistory WHERE id <= ? ORDER BY id LIMIT ?
  )`)
  let removed = 0
  while (sqlite.open) {
    const changes = remove.run(hi, options.batch ?? PRUNE_BATCH).changes
    removed += changes
    if (!changes) break
    await yieldBetween()
  }
  return removed
}
