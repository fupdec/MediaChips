import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {closeTestDb, createTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {countryListHas} from '../db/textFunctions'
import {queryAll} from '../db/utils/rawQuery'
import type {FilterLike} from '../types/db'
import {COUNTRY_DELIMITER} from '../utils/country'
import {buildMediaFilterQuery, getMediaFromClause} from './mediaFilterSql'

describe('media country SQL', () => {
  let db: TestDb
  beforeAll(() => {
    db = createTestDb('media-country-filters')
    const countries = ['France', 'Italy', `France${COUNTRY_DELIMITER}Italy`, 'Korea, Republic of',
      'Congo, The Democratic Republic of the', null, '', 'France', `France${COUNTRY_DELIMITER}Japan`]
    db.sqlite.transaction(() => {
      const insertTag = db.sqlite.prepare('INSERT INTO tags (id, name, country, metaId, createdAt, updatedAt) VALUES (?, ?, ?, 1, ?, ?)')
      countries.forEach((country, index) => insertTag.run(index + 10, `Tag ${index}`, country, '', ''))
      const insertMedia = db.sqlite.prepare('INSERT INTO media (id, path, name, mediaTypeId, rating, createdAt, updatedAt) VALUES (?, ?, ?, 1, ?, ?, ?)')
      for (let id = 1; id <= 8; id++) insertMedia.run(id, `/media/${id}.mp4`, `Media ${id}`, [1, 6].includes(id) ? 5 : 0, '', '')
      db.sqlite.exec(`INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
        (1, 10, 1), (1, 11, 1), (2, 12, 1), (3, 13, 1), (4, 14, 1),
        (5, 15, 1), (5, 16, 1), (7, 10, 1), (7, 10, 2), (7, 17, 1), (8, 18, 1)`)
    })()
  })
  afterAll(() => closeTestDb(db))

  const countryFilter = (cond: string, val: string[]): FilterLike => ({
    param: 'country', type: 'array', cond, val, active: true,
  })

  function sqlParts(filters: FilterLike[], filtersJoin: 'and' | 'or' = 'and') {
    const query = buildMediaFilterQuery(filters, {mediaTypeId: 1, filtersJoin})
    if (!query.ok) throw new Error(query.reason)
    return {
      from: `${getMediaFromClause(false, query.joinSql)} WHERE ${query.whereSql}`,
      replacements: query.replacements,
    }
  }

  it.each([
    {cond: 'in', val: ['France'], ids: [1, 2, 7, 8]},
    {cond: 'not in', val: ['France'], ids: [3, 4, 5, 6]},
    {cond: 'in all', val: ['France', 'Italy'], ids: [1, 2]},
    {cond: 'not in all', val: ['France', 'Italy'], ids: [3, 4, 5, 6, 7, 8]},
    {cond: 'in only', val: ['France'], ids: [7]},
    {cond: 'in only', val: ['France', 'Italy'], ids: [1, 2]},
    {cond: 'in all', val: ['France', 'Japan'], ids: [8]},
    {cond: 'is null', val: [], ids: [5, 6]},
    {cond: 'not null', val: [], ids: [1, 2, 3, 4, 7, 8]},
    {cond: 'in', val: ['Korea, Republic of'], ids: [3]},
    {cond: 'in only', val: ['Korea, Republic of'], ids: [3]},
    {cond: 'in', val: ['Congo'], ids: []},
    {cond: 'in', val: ['Congo, The Democratic Republic of the'], ids: [4]},
    {cond: 'in', val: [], ids: []},
    {cond: 'not in', val: [], ids: [1, 2, 3, 4, 5, 6, 7, 8]},
    {cond: 'not in all', val: [], ids: [1, 2, 3, 4, 7, 8]},
  ])('preserves $cond $val for lists, counts and pagination', ({cond, val, ids}) => {
    const {from, replacements} = sqlParts([countryFilter(cond, val)])
    expect(queryAll<{id: number}>(db, `SELECT media.id ${from} ORDER BY media.id`, replacements).map(row => row.id)).toEqual(ids)
    expect(queryAll(db, `SELECT COUNT(*) AS total ${from}`, replacements)).toEqual([{total: ids.length}])
    expect(queryAll<{id: number}>(db, `SELECT media.id ${from} ORDER BY media.id LIMIT 2 OFFSET 1`, replacements).map(row => row.id)).toEqual(ids.slice(1, 3))
  })

  it.each([
    {join: 'and' as const, ids: [1]},
    {join: 'or' as const, ids: [1, 2, 6, 7, 8]},
  ])('composes country membership with $join filters', ({join, ids}) => {
    const {from, replacements} = sqlParts([
      countryFilter('in', ['France']),
      {param: 'rating', type: 'number', cond: '>=', val: 5, active: true},
    ], join)
    expect(queryAll<{id: number}>(db, `SELECT media.id ${from} ORDER BY media.id`, replacements).map(row => row.id)).toEqual(ids)
  })

  it('checks a shared country tag once instead of once per linked media', () => {
    let calls = 0
    db.sqlite.function('mc_country_has', {deterministic: true}, (stored: unknown, name: unknown) => {
      calls += 1
      return countryListHas(stored, name) ? 1 : 0
    })
    db.sqlite.exec('SAVEPOINT repeated_country_tag')
    try {
      db.sqlite.exec(`WITH RECURSIVE n(id) AS (VALUES(100) UNION ALL SELECT id + 1 FROM n WHERE id < 1099)
        INSERT INTO media (id, path, name, mediaTypeId, createdAt, updatedAt)
        SELECT id, '/repeat/' || id, 'Repeat ' || id, 1, '', '' FROM n;
        INSERT INTO tagsInMedia SELECT id, 10, 1 FROM media WHERE id >= 100`)
      const {from, replacements} = sqlParts([countryFilter('in', ['France'])])
      expect(queryAll(db, `SELECT COUNT(*) AS total ${from}`, replacements)).toEqual([{total: 1004}])
      expect(calls).toBe(4)
    } finally {
      db.sqlite.exec('ROLLBACK TO repeated_country_tag; RELEASE repeated_country_tag')
      db.sqlite.function('mc_country_has', {deterministic: true}, (stored: unknown, name: unknown) => countryListHas(stored, name) ? 1 : 0)
    }
  })
})
