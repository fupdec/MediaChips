// @vitest-environment node
import Database from 'better-sqlite3'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {HISTORY_TABLE_SQL} from './changeHistory'
import {HISTORY_MAX_ROWS, HISTORY_ROW_BYTES, clearChangeHistory, historyStorage, planHistoryPrune, pruneChangeHistory} from './changeHistoryRetention'

describe('change history retention', () => {
  let sqlite: Database.Database
  beforeEach(() => {
    sqlite = new Database(':memory:')
    sqlite.exec(HISTORY_TABLE_SQL)
    sqlite.exec('CREATE INDEX change_history_operation_idx ON changeHistory(operationId, id)')
  })
  afterEach(() => { if (sqlite.open) sqlite.close() })

  const insert = (operationId: string, rows: number) => {
    const statement = sqlite.prepare(`INSERT INTO changeHistory
      (operationId, source, occurredAt, entityType, entityId, field, beforeValue, afterValue)
      VALUES (?, 'test', '2026', 'media', ?, 'rating', '1', '2')`)
    sqlite.transaction(() => { for (let i = 1; i <= rows; i++) statement.run(operationId, i) })()
  }
  const counts = () => Object.fromEntries((sqlite.prepare(
    'SELECT operationId, COUNT(*) AS n FROM changeHistory GROUP BY operationId ORDER BY operationId',
  ).all() as {operationId: string; n: number}[]).map(row => [row.operationId, row.n]))
  const prune = (maxRows: number, batch = 1000) => pruneChangeHistory(sqlite, {maxRows, batch, yieldBetween: async () => {}})

  it('leaves a journal within the budget alone', async () => {
    insert('a', 50)
    insert('b', 50)
    expect(planHistoryPrune(sqlite, 100)).toBeNull()
    expect(await prune(100)).toBe(0)
    expect(counts()).toEqual({a: 50, b: 50})
  })

  it('drops the oldest whole operations down to the target, never half an operation', async () => {
    insert('a', 40)
    insert('b', 40)
    insert('c', 40)
    insert('d', 40)
    // 160 rows, budget 100, target 90: the boundary falls inside "b", which goes completely.
    expect(await prune(100, 7)).toBe(80)
    expect(counts()).toEqual({c: 40, d: 40})
  })

  it('keeps the newest operation even when it alone exceeds the budget', async () => {
    insert('old', 30)
    insert('huge', 300)
    expect(await prune(100)).toBe(30)
    expect(counts()).toEqual({huge: 300})
    expect(planHistoryPrune(sqlite, 100)).toBeNull()
  })

  it('does not touch rows of the newest operation interleaved with older ones', async () => {
    insert('old', 60)
    insert('newest', 5)
    insert('older-tail', 60)
    insert('newest', 5)
    expect(await prune(50)).toBe(120)
    expect(counts()).toEqual({newest: 10})
  })

  it('stops when the library connection closes between batches', async () => {
    insert('a', 100)
    insert('b', 10)
    let batches = 0
    const removed = await pruneChangeHistory(sqlite, {maxRows: 50, batch: 10, yieldBetween: async () => {
      if (++batches === 2) sqlite.close()
    }})
    expect(removed).toBe(20)
  })

  it('reports the journal size for Settings', () => {
    expect(historyStorage(sqlite)).toEqual({rows: 0, bytes: 0, maxRows: HISTORY_MAX_ROWS})
    insert('a', 25)
    expect(historyStorage(sqlite)).toEqual({rows: 25, bytes: 25 * HISTORY_ROW_BYTES, maxRows: HISTORY_MAX_ROWS})
  })

  it('clears the whole journal in batches but keeps changes recorded meanwhile', async () => {
    insert('a', 25)
    insert('b', 25)
    let batches = 0
    const removed = await clearChangeHistory(sqlite, {batch: 10, yieldBetween: async () => {
      if (++batches === 1) insert('during', 3)
    }})
    expect(removed).toBe(50)
    expect(counts()).toEqual({during: 3})
    expect(await clearChangeHistory(sqlite)).toBe(3)
    expect(await clearChangeHistory(sqlite)).toBe(0)
  })
})
