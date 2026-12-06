/**
 * @vitest-environment node
 *
 * Marks of one video / one tag are looked up on player open, chapter detection,
 * media delete (once per deleted video) and tag delete: they must not scan the table.
 */
import {describe, it, expect, beforeEach, afterEach} from 'vitest'
import {and, asc, eq, isNull, or} from 'drizzle-orm'
import {createTestDb, closeTestDb, type TestDb} from './testUtils/createTestDb'
import {marks} from './schema'

function explainPlan(db: TestDb, sql: string, params: unknown[]): string {
  const rows = db.sqlite.prepare(`EXPLAIN QUERY PLAN ${sql}`).all(...params) as Array<{detail?: string}>
  return rows.map((row) => String(row.detail || '')).join('\n')
}

const notDeleted = or(isNull(marks.deletedAt), eq(marks.deletedAt, ''))

describe('marks lookup indexes', () => {
  let db: TestDb

  beforeEach(() => {
    db = createTestDb('marks-indexes')
  })

  afterEach(() => {
    closeTestDb(db)
  })

  it('finds the marks of a video through the index, already in time order', () => {
    const query = db.drizzle.select().from(marks)
      .where(and(eq(marks.mediaId, 42), notDeleted))
      .orderBy(asc(marks.time))
      .toSQL()
    const plan = explainPlan(db, query.sql, query.params)

    expect(plan).toMatch(/USING INDEX marks_media_id_time_idx/)
    expect(plan).not.toMatch(/TEMP B-TREE/)
  })

  it('finds the marks of a tag through the index', () => {
    const query = db.drizzle.select({id: marks.id}).from(marks)
      .where(and(eq(marks.tagId, 7), notDeleted))
      .toSQL()

    expect(explainPlan(db, query.sql, query.params)).toMatch(/USING (?:COVERING )?INDEX marks_tag_id_idx/)
  })
})
