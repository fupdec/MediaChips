import Database from 'better-sqlite3'
import {describe, expect, it} from 'vitest'
import {registerTextFunctions} from '../db/textFunctions'
import {
  buildDateComparison,
  buildStringComparison,
  compareNumberSql,
  stringFilterValue,
} from './filterSqlCompare'

// Day comparisons use the process time zone; pin it so results do not depend on the machine.
process.env.TZ = 'UTC'

describe('filterSqlCompare', () => {
  it('builds number comparisons', () => {
    expect(compareNumberSql('media.rating', '>', ':v')).toBe(
      'CAST(media.rating AS REAL) > CAST(:v AS REAL)',
    )
    expect(compareNumberSql('media.rating', 'bogus' as never, ':v')).toBeNull()
  })

  it('builds date comparisons with binder', () => {
    const params: unknown[] = []
    const nextParam = (value: unknown) => {
      params.push(value)
      return `:p${params.length}`
    }
    expect(buildDateComparison('media.createdAt', '>=', '2024-01-01', nextParam)).toBe(
      "date(media.createdAt, CASE WHEN length(media.createdAt) > 10 THEN 'localtime' ELSE '+0 days' END) >= date(:p1)",
    )
    expect(buildDateComparison('media.createdAt', '>', '2024-01-01T10:00:00Z', nextParam)).toBe(
      "CAST(strftime('%s', media.createdAt) AS INTEGER) > CAST(strftime('%s', :p2) AS INTEGER)",
    )
    expect(params).toEqual(['2024-01-01', '2024-01-01T10:00:00Z'])
  })

  it('normalizes string filter values and comparisons', () => {
    expect(stringFilterValue(['Abc', 'x'])).toBe('Abc')
    expect(stringFilterValue(null)).toBe('')

    const params: unknown[] = []
    const nextParam = (value: unknown) => {
      params.push(value)
      return `:p${params.length}`
    }
    expect(buildStringComparison('media.name', 'equal', 'Hi', nextParam)).toBe(
      'mc_lower(media.name) = mc_lower(:p1)',
    )
    expect(buildStringComparison('media.name', 'is null', null, nextParam)).toBe(
      "(media.name IS NULL OR media.name = '')",
    )
    expect(buildStringComparison('media.name', 'includes', 'Clip', nextParam)).toBe(
      "(media.name != '' AND mc_lower(media.name) LIKE :p2 ESCAPE '\\')",
    )
    expect(params).toEqual(['Hi', '%clip%'])
  })

  it('preserves string predicate truth values when scalar lookups are read once', () => {
    const db = new Database(':memory:')
    try {
      registerTextFunctions(db)
      const values = [null, '', ' ', 'Clip', 'Отпуск', 'clip_50%\\end', 'before\0after']
      const queries = ['', '  ', 'clip', 'CLIP', 'ОТП', '_', '%', '\\', 'missing', '\0', 'clip\0']
      const conditions = ['is null', 'not null', '=', 'equal', '!==', 'not equal',
        'like', 'includes', 'not like', 'excludes', 'starts with']
      for (const cond of conditions) {
        for (const query of queries) {
          const params: Record<string, unknown> = {}
          const binder = (value: unknown) => {
            const key = `p${Object.keys(params).length}`
            params[key] = value
            return `:${key}`
          }
          const reference = buildStringComparison(':value', cond, query, binder)
          const optimized = buildStringComparison(':value', cond, query, binder, {singleRead: true})
          const statement = db.prepare(`SELECT ${reference} AS reference, ${optimized} AS optimized`)
          for (const value of values) {
            // Bind only parameters present in the SQL (empty conditions use none).
            const bindings = Object.fromEntries(Object.entries({...params, value}).filter(([key]) => statement.source.includes(`:${key}`)))
            const row = statement.get(bindings) as {reference: number | null; optimized: number | null}
            expect(row.optimized).toBe(row.reference)
          }
        }
      }
    } finally {
      db.close()
    }
  })
})

for (const cond of ['=', 'equal', '!==', 'not equal'] as const) {
  it(`matches the entire selected date with ${cond}`, () => {
    const db = new Database(':memory:')
    try {
      const clause = buildDateComparison('value', cond, '2026-12-04', () => ':day')
      const matches = db.prepare(`SELECT ${clause} AS matches FROM (SELECT :value AS value)`)
      for (const value of ['2026-12-04', '2026-12-04T00:00:00Z', '2026-12-04T14:30:00Z', '2026-12-04T23:59:59.999Z']) {
        expect(matches.get({value, day: '2026-12-04'})).toEqual({matches: cond === '=' || cond === 'equal' ? 1 : 0})
      }
      for (const value of ['2026-12-03T23:59:59Z', '2026-12-05T00:00:00Z']) {
        expect(matches.get({value, day: '2026-12-04'})).toEqual({matches: cond === '=' || cond === 'equal' ? 0 : 1})
      }
    } finally {
      db.close()
    }
  })
}

it('treats the selected day as a whole day for range comparisons', () => {
  const db = new Database(':memory:')
  try {
    const sameDayEvening = '2026-12-04T20:07:00Z'
    const nextDay = '2026-12-05T09:00:00Z'
    const prevDay = '2026-12-03T23:59:59Z'
    const expected: Record<string, [number, number, number]> = {
      '>': [0, 1, 0],
      '>=': [1, 1, 0],
      '<': [0, 0, 1],
      '<=': [1, 0, 1],
    }
    for (const [cond, [same, next, prev]] of Object.entries(expected)) {
      const clause = buildDateComparison('value', cond as never, '2026-12-04', () => ':day')
      const matches = db.prepare(`SELECT ${clause} AS matches FROM (SELECT :value AS value)`)
      expect(matches.get({value: sameDayEvening, day: '2026-12-04'})).toEqual({matches: same})
      expect(matches.get({value: nextDay, day: '2026-12-04'})).toEqual({matches: next})
      expect(matches.get({value: prevDay, day: '2026-12-04'})).toEqual({matches: prev})
    }
  } finally {
    db.close()
  }
})

it('takes the local day of stored UTC timestamps, but not of plain dates', () => {
  const previous = process.env.TZ
  process.env.TZ = 'America/New_York'
  const db = new Database(':memory:')
  try {
    const clause = buildDateComparison('value', '=', '2026-12-04', () => ':day')
    const matches = db.prepare(`SELECT ${clause} AS matches FROM (SELECT :value AS value)`)
    // 02:00 UTC on Dec 5 is 21:00 on Dec 4 in New York.
    expect(matches.get({value: '2026-12-05T02:00:00.000Z', day: '2026-12-04'})).toEqual({matches: 1})
    expect(matches.get({value: '2026-12-04T12:00:00.000Z', day: '2026-12-04'})).toEqual({matches: 1})
    expect(matches.get({value: '2026-12-04T03:00:00.000Z', day: '2026-12-04'})).toEqual({matches: 0})
    // A date field value is a calendar day already and must not shift.
    expect(matches.get({value: '2026-12-04', day: '2026-12-04'})).toEqual({matches: 1})
  } finally {
    db.close()
    process.env.TZ = previous
  }
})
