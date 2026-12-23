import {getSortExpression} from '../services/mediaFilterSql'
import Database from 'better-sqlite3'
import {afterEach, describe, expect, it} from 'vitest'
import {buildStringComparison} from '../services/filterSqlCompare'
import {matchesFilterRegex, registerTextFunctions} from './textFunctions'

describe('textFunctions', () => {
  let db: Database.Database | null = null
  afterEach(() => {
    db?.close()
    db = null
  })

  function open() {
    db = new Database(':memory:')
    registerTextFunctions(db)
    registerTextFunctions(db)
    return db
  }

  function matches(cond: string, value: string, filter: string) {
    const params: Record<string, unknown> = {value}
    const clause = buildStringComparison('value', cond as never, filter, (v) => {
      const key = `p${Object.keys(params).length}`
      params[key] = v
      return `:${key}`
    })
    return (open().prepare(`SELECT (${clause}) AS m FROM (SELECT :value AS value)`).get(params) as {m: number}).m
  }

  it('compares non-ASCII text case-insensitively', () => {
    expect(matches('includes', 'Отпуск в Сочи', 'отпуск')).toBe(1)
    expect(matches('equal', 'ÜBER', 'über')).toBe(1)
    expect(matches('starts with', 'Ärger', 'är')).toBe(1)
    expect(matches('excludes', 'Отпуск', 'ОТПУСК')).toBe(0)
  })

  it('treats LIKE wildcards in the filter as literal text', () => {
    expect(matches('includes', 'sale 50% off', '50%')).toBe(1)
    expect(matches('includes', 'sale 500 off', '50%')).toBe(0)
    expect(matches('includes', 'my_clip', 'y_c')).toBe(1)
    expect(matches('includes', 'myXclip', 'y_c')).toBe(0)
    expect(matches('starts with', 'aXb', 'a_')).toBe(0)
  })

  it('provides regexp for the regex condition and REGEXP operator', () => {
    expect(matches('regex', 'Holiday 2024', '^holiday \\d+$')).toBe(1)
    expect(matches('regex', 'Holiday', '[unclosed')).toBe(0)
    expect(open().prepare("SELECT 'abc' REGEXP 'B' AS m").get()).toEqual({m: 1})
  })

  it('never throws on invalid patterns or null values', () => {
    expect(matchesFilterRegex('(', 'text')).toBe(false)
    expect(matchesFilterRegex('a', null)).toBe(false)
  })
  it('reads tag country lists like the JS filter', () => {
    const sqlite = open()
    const has = (stored: string | null, name: string) => (
      sqlite.prepare('SELECT mc_country_has(?, ?) AS m').get(stored, name) as {m: number}
    ).m
    const count = (stored: string | null) => (
      sqlite.prepare('SELECT mc_country_count(?) AS n').get(stored) as {n: number}
    ).n
    expect(has('Korea, Republic of', 'Korea, Republic of')).toBe(1)
    expect(has('Congo, The Democratic Republic of the', 'Congo')).toBe(0)
    expect(has('France\x1EItaly', 'Italy')).toBe(1)
    expect(has('France,Italy', 'Italy')).toBe(1)
    expect(has(null, 'France')).toBe(0)
    expect(count('Korea, Republic of')).toBe(1)
    expect(count('France\x1EItaly')).toBe(2)
    expect(count('')).toBe(0)
    expect(count(null)).toBe(0)
  })
})

it('naturally sorts file names in SQL before pagination, in both directions', () => {
  const db = new Database(':memory:')
  try {
    registerTextFunctions(db)
    db.exec('CREATE TABLE media (name TEXT, basename TEXT)')
    for (const name of ['11.mp4', '2.mp4', '1.mp4', '20.mp4', '10.mp4']) {
      db.prepare('INSERT INTO media VALUES (?, ?)').run(name, name)
    }
    for (const field of ['name', 'basename']) {
      const expression = getSortExpression(field)
      expect(db.prepare(`SELECT name FROM media ORDER BY ${expression} ASC LIMIT 3 OFFSET 1`).all())
        .toEqual([{name: '2.mp4'}, {name: '10.mp4'}, {name: '11.mp4'}])
      expect(db.prepare(`SELECT name FROM media ORDER BY ${expression} DESC LIMIT 2`).all())
        .toEqual([{name: '20.mp4'}, {name: '11.mp4'}])
    }
  } finally {
    db.close()
  }
})
