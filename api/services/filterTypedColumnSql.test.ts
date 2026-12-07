import {describe, expect, it} from 'vitest'
import Database from 'better-sqlite3'
import {
  buildBooleanEntityColumnClause,
  buildBooleanMetaValueClause,
  buildTypedEntityColumnClause,
  buildTypedMetaValueClause,
} from './filterTypedColumnSql'

describe('filterTypedColumnSql', () => {
  it('builds boolean clauses with correct empty defaults', () => {
    expect(buildBooleanMetaValueClause('v', '=')).toContain("COALESCE(v, '')")
    expect(buildBooleanEntityColumnClause('media.favorite', '!=')).toContain('COALESCE(media.favorite, 0)')
  })

  it('builds typed number/string meta clauses', () => {
    const params: unknown[] = []
    const nextParam = (value: unknown) => {
      params.push(value)
      return `:p${params.length}`
    }
    expect(buildTypedMetaValueClause('v', {type: 'number', cond: '>', val: 3} as never, nextParam))
      .toContain("CAST(NULLIF(v, '') AS REAL)")
    expect(buildTypedEntityColumnClause('media.name', {type: 'string', cond: 'equal', val: 'Hi'} as never, nextParam))
      .toContain('mc_lower(media.name)')
  })

  it('falls back unknown types to string comparisons', () => {
    const params: unknown[] = []
    const nextParam = (value: unknown) => {
      params.push(value)
      return `:p${params.length}`
    }
    expect(buildTypedMetaValueClause('v', {type: 'text', cond: 'includes', val: 'x'} as never, nextParam))
      .toContain('mc_lower(v) LIKE')
    expect(buildTypedEntityColumnClause('media.oshash', {type: 'url', cond: 'equal', val: 'abc'} as never, nextParam))
      .toContain('mc_lower(media.oshash) = mc_lower')
    expect(params).toEqual(['%x%', 'abc'])
  })

  it.each([
    {conditions: ['=', 'equal'], ids: [4, 8, 9]},
    {conditions: ['!==', 'not equal'], ids: [5, 6, 7, 10]},
    {conditions: ['>', 'greater than'], ids: [6, 7, 10]},
    {conditions: ['<', 'less than'], ids: [5]},
    {conditions: ['>=', 'greater than or equal'], ids: [4, 6, 7, 8, 9, 10]},
    {conditions: ['<=', 'less than or equal'], ids: [4, 5, 8, 9]},
  ])('preserves numeric metadata comparisons for $conditions', ({conditions, ids}) => {
    const db = new Database(':memory:')
    try {
      db.exec(`CREATE TABLE entities (id INTEGER PRIMARY KEY);
        CREATE TABLE metaValues (entityId INTEGER PRIMARY KEY, value TEXT);
        INSERT INTO entities VALUES (1), (2), (3), (4), (5), (6), (7), (8), (9), (10);
        INSERT INTO metaValues VALUES
          (2, NULL), (3, ''), (4, '0'), (5, '-2.5'), (6, '1.5'),
          (7, '100'), (8, ' '), (9, 'legacy'), (10, '12px')`)
      for (const type of ['number', 'rating']) {
        for (const cond of conditions) {
          const clause = buildTypedMetaValueClause(
            '(SELECT value FROM metaValues WHERE entityId = entities.id LIMIT 1)',
            {type, cond, val: 0}, () => ':threshold',
          )
          const rows = db.prepare(`SELECT entities.id FROM entities WHERE ${clause} ORDER BY entities.id`).all({threshold: 0})
          expect(rows).toEqual(ids.map(id => ({id})))
          // Missing values are false, including when the predicate is negated.
          expect(db.prepare(`SELECT NOT (${clause}) AS excluded FROM entities WHERE id = 1`).get({threshold: 0})).toEqual({excluded: 1})
        }
      }
    } finally {
      db.close()
    }
  })

  it('reads populated numeric metadata only once per comparison', () => {
    const db = new Database(':memory:')
    let reads = 0
    db.function('read_meta', () => {
      reads += 1
      return '2'
    })
    try {
      const clause = buildTypedMetaValueClause('read_meta()', {type: 'number', cond: '>=', val: 1}, () => ':threshold')
      expect(db.prepare(`SELECT ${clause} AS matched`).get({threshold: 1})).toEqual({matched: 1})
      expect(reads).toBe(1)
    } finally {
      db.close()
    }
  })

  it.each([
    {cond: 'is null', val: '', matched: 0},
    {cond: 'not null', val: '', matched: 1},
    {cond: '!==', val: 'Other', matched: 1},
    {cond: 'includes', val: 'mixed', matched: 1},
    {cond: 'includes', val: '', matched: 1},
    {cond: 'excludes', val: 'missing', matched: 1},
    {cond: 'excludes', val: '', matched: 0},
  ])('reads string metadata once for $cond "$val"', ({cond, val, matched}) => {
    const db = new Database(':memory:')
    let reads = 0
    db.function('read_meta', () => {
      reads += 1
      return 'Mixed value'
    })
    db.function('mc_lower', (value: unknown) => value == null ? null : String(value).toLowerCase())
    try {
      const params: Record<string, unknown> = {}
      const clause = buildTypedMetaValueClause('read_meta()', {type: 'string', cond, val}, (value) => {
        const key = `p${Object.keys(params).length}`
        params[key] = value
        return `:${key}`
      })
      const statement = db.prepare(`SELECT ${clause} AS matched`)
      const bindings = Object.fromEntries(Object.entries(params).filter(([key]) => statement.source.includes(`:${key}`)))
      expect(statement.get(bindings)).toEqual({matched})
      expect(reads).toBe(1)
    } finally {
      db.close()
    }
  })
})
