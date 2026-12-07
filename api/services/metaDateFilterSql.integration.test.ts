import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {closeTestDb, createTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {queryAll} from '../db/utils/rawQuery'
import {buildDateComparison} from './filterSqlCompare'
import {buildMediaFilterQuery, getMediaFromClause} from './mediaFilterSql'
import {buildTagFilterQuery, getTagFromClause} from './tagFilterSql'

describe('date metadata SQL', () => {
  let db: TestDb
  beforeAll(() => {
    db = createTestDb('meta-date-filters')
    const values = [null, '', 'invalid', '2026-12-04', '2026-12-04T15:30:00Z',
      '2026-12-05T02:00:00Z', '2026-12-04T03:00:00Z', '2026-12-05', '2026-12-03']
    db.sqlite.transaction(() => {
      const media = db.sqlite.prepare('INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES (?, ?, 1, ?, ?)')
      const tags = db.sqlite.prepare('INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (?, ?, 1, ?, ?)')
      const mediaValue = db.sqlite.prepare('INSERT INTO valuesInMedia (mediaId, metaId, value) VALUES (?, 7, ?)')
      const tagValue = db.sqlite.prepare('INSERT INTO valuesInTags (tagId, metaId, value) VALUES (?, 7, ?)')
      for (let id = 1; id <= values.length + 1; id++) {
        media.run(id, `/media/${id}`, '', '')
        tags.run(id, `Tag ${id}`, '', '')
        if (id > 1) {
          mediaValue.run(id, values[id - 2])
          tagValue.run(id, values[id - 2])
        }
      }
    })()
  })
  afterAll(() => closeTestDb(db))

  it.each(['UTC', 'America/New_York', 'Asia/Tbilisi'])('preserves date and timestamp comparisons in %s', (timezone) => {
    const previous = process.env.TZ
    process.env.TZ = timezone
    try {
      for (const entity of ['media', 'tags']) {
        const valueTable = entity === 'media' ? 'valuesInMedia' : 'valuesInTags'
        const idColumn = entity === 'media' ? 'mediaId' : 'tagId'
        for (const val of ['2026-12-04', '2026-12-04T12:00:00Z', 'invalid']) {
          for (const cond of ['=', '!==', '>', '>=', '<', '<=']) {
            const filter = {param: 7, type: 'date', cond, val, active: true}
            const query = entity === 'media'
              ? buildMediaFilterQuery([filter], {mediaTypeId: 1})
              : buildTagFilterQuery([filter], {metaId: 1})
            if (!query.ok) throw new Error(query.reason)
            const from = entity === 'media'
              ? getMediaFromClause(false, query.joinSql)
              : getTagFromClause(query.joinSql)
            const value = `(SELECT v.value FROM ${valueTable} v WHERE v.${idColumn} = ${entity}.id AND v.metaId = 7 LIMIT 1)`
            const reference = buildDateComparison(value, cond, val, () => ':day')
            const expected = queryAll<{id: number}>(db, `SELECT id FROM ${entity} WHERE ${reference} ORDER BY id`, {day: val})
            const select = `SELECT ${entity}.id ${from} WHERE ${query.whereSql} ORDER BY ${entity}.id`
            expect(queryAll(db, select, query.replacements)).toEqual(expected)
            expect(queryAll(db, `${select} LIMIT 2 OFFSET 1`, query.replacements)).toEqual(expected.slice(1, 3))
            expect(queryAll(db, `SELECT COUNT(*) AS total ${from} WHERE ${query.whereSql}`, query.replacements)).toEqual([{total: expected.length}])
            // Preserve NULL truth values as well as which rows pass WHERE.
            const truth = queryAll(db, `SELECT ${entity}.id, ${query.whereSql} AS actual,
              ${reference} AS expected FROM ${entity} ORDER BY ${entity}.id`, {...query.replacements, day: val}) as Array<{actual: number | null; expected: number | null}>
            expect(truth.every(row => row.actual === row.expected)).toBe(true)
            if (val === '2026-12-04' && cond === '=') {
              const plan = queryAll<{detail: string}>(db, `EXPLAIN QUERY PLAN ${select}`, query.replacements)
              expect(plan.filter(row => row.detail.includes('CORRELATED SCALAR SUBQUERY'))).toHaveLength(1)
            }
          }
        }
      }
    } finally {
      if (previous === undefined) delete process.env.TZ
      else process.env.TZ = previous
    }
  })
})
