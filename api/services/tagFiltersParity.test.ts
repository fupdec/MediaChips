/**
 * @vitest-environment node
 *
 * Tag list filters (a category page) against a real migrated SQLite library through
 * the SQL path, and through the JS fallback (`filterItems`) on the same data.
 */
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import Database from 'better-sqlite3'
import {drizzle} from 'drizzle-orm/better-sqlite3'
import * as schema from '../db/schema'
import {runDrizzleMigrations} from '../db/drizzleMigrations'
import {runPostMigrations} from '../db/postMigrations'
import {registerTextFunctions} from '../db/textFunctions'
import {buildTagFilterQuery, getTagFromClause} from './tagFilterSql'
import {filterItems} from './filterItems'
import {bindNamedParameters} from '../db/utils/rawQuery'
import {COUNTRY_DELIMITER} from '../utils/country'
import type {ApiDb, FilterLike} from '../types/db'
import type {ApiRequest, ApiResponse} from '../types/http'
import createFilterRowController from '../controllers/FilterRow.controller'
import {createSavedFiltersRepository} from '../db/repositories/savedFilters'
import {loadSavedFilterRows} from './savedFilterMedia'
import type {ParsedItem} from '../../app/types/items'

const NOW = '2026-01-01T12:00:00.000Z'
const PEOPLE_META = 20
const LABELS_META = 21
const NOTES_META = 22
const HEIGHT_META = 23

type SeedTag = {
  id: number
  name: string
  synonyms: string | null
  country: string | null
  color: string | null
  rating: number
  favorite: number
  views: number
  viewedAt: string | null
  deletedAt?: string | null
  labels: number[]
  values: Record<number, string>
}

const TAGS: SeedTag[] = [
  {
    id: 200, name: 'Alice', synonyms: 'Ally, Alicia', country: `France${COUNTRY_DELIMITER}Italy`, color: '#ff0000',
    rating: 5, favorite: 1, views: 4, viewedAt: '2026-07-06T12:00:00.000Z',
    labels: [300, 301], values: {[NOTES_META]: 'Tall', [HEIGHT_META]: '170'},
  },
  {
    id: 201, name: 'Bob', synonyms: null, country: 'France', color: null,
    rating: 2, favorite: 0, views: 0, viewedAt: null,
    labels: [300], values: {[NOTES_META]: 'short', [HEIGHT_META]: '185'},
  },
  {
    id: 202, name: 'Карина', synonyms: 'Карина Б', country: null, color: null,
    rating: 0, favorite: 0, views: 1, viewedAt: '2026-07-05T12:00:00.000Z',
    labels: [], values: {},
  },
  {
    id: 203, name: 'Min-ji', synonyms: null, country: 'Korea, Republic of', color: null,
    rating: 3, favorite: 0, views: 0, viewedAt: null,
    labels: [], values: {},
  },
  {
    id: 204, name: 'Amani', synonyms: null, country: 'Congo, The Democratic Republic of the', color: null,
    rating: 1, favorite: 0, views: 0, viewedAt: null,
    labels: [], values: {},
  },
  {
    id: 205, name: 'Deleted', synonyms: null, country: 'France', color: null,
    rating: 5, favorite: 1, views: 0, viewedAt: null, deletedAt: NOW,
    labels: [300], values: {},
  },
]

const COLUMN_TYPES: Record<string, string> = {
  name: 'string', synonyms: 'string', country: 'array', color: 'string',
  rating: 'number', favorite: 'boolean', views: 'number', viewedAt: 'date',
}
const META_TYPES: Record<number, string> = {
  [PEOPLE_META]: 'array', [LABELS_META]: 'array', [NOTES_META]: 'string', [HEIGHT_META]: 'number',
}

let sqlite: Database.Database
let dbPath: string

function seed() {
  const q = (v: unknown) => (v === null || v === undefined ? 'NULL' : typeof v === 'number' ? String(v) : `'${String(v).replace(/'/g, "''")}'`)
  const rows: string[] = []
  for (const [id, type] of Object.entries(META_TYPES)) {
    rows.push(`INSERT OR REPLACE INTO meta (id, type, name, icon, "order", createdAt, updatedAt) VALUES (${id}, ${q(type)}, 'M${id}', 'tag', ${id}, ${q(NOW)}, ${q(NOW)});`)
  }
  for (const [id, name] of [[300, 'X'], [301, 'Y']] as const) {
    rows.push(`INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (${id}, ${q(name)}, ${LABELS_META}, ${q(NOW)}, ${q(NOW)});`)
  }
  for (const t of TAGS) {
    rows.push(`INSERT INTO tags (id, name, synonyms, country, color, rating, favorite, views, viewedAt, deletedAt, metaId, createdAt, updatedAt)
      VALUES (${t.id}, ${q(t.name)}, ${q(t.synonyms)}, ${q(t.country)}, ${q(t.color)}, ${t.rating}, ${t.favorite}, ${t.views},
      ${q(t.viewedAt)}, ${q(t.deletedAt ?? null)}, ${PEOPLE_META}, ${q(NOW)}, ${q(NOW)});`)
    for (const tagId of t.labels) {
      rows.push(`INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES (${t.id}, ${tagId}, ${LABELS_META});`)
    }
    for (const [metaId, value] of Object.entries(t.values)) {
      rows.push(`INSERT INTO valuesInTags (tagId, metaId, value) VALUES (${t.id}, ${metaId}, ${q(value)});`)
    }
  }
  sqlite.exec(rows.join('\n'))
}

function jsItems(): ParsedItem[] {
  return TAGS.filter((t) => !t.deletedAt).map((t) => ({
    id: t.id,
    name: t.name,
    synonyms: t.synonyms,
    country: t.country,
    color: t.color,
    rating: t.rating,
    favorite: t.favorite,
    views: t.views,
    viewedAt: t.viewedAt,
    tags: t.labels.map((tagId) => ({tagId, metaId: LABELS_META})),
    values: Object.entries(t.values).map(([metaId, value]) => ({value, metaId: Number(metaId)})),
  }) as unknown as ParsedItem)
}

function row(param: string | number, cond: string, val: unknown = null): FilterLike {
  const type = typeof param === 'number' ? META_TYPES[param] : COLUMN_TYPES[param]
  return {id: null, param, type, cond, val, active: true} as FilterLike
}

function sqlIds(filters: FilterLike[], filtersJoin: 'and' | 'or' = 'and'): number[] {
  const query = buildTagFilterQuery(filters, {metaId: PEOPLE_META, filtersJoin})
  if (!query.ok) throw new Error(query.reason)
  const {text, params} = bindNamedParameters(
    `SELECT DISTINCT tags.id AS id ${getTagFromClause(query.joinSql)} WHERE ${query.whereSql}`,
    query.replacements,
  )
  return (sqlite.prepare(text).all(...params) as Array<{id: number}>).map((r) => r.id).sort((a, b) => a - b)
}

function jsIds(filters: FilterLike[], filtersJoin: 'and' | 'or' = 'and'): number[] {
  return filterItems(filters, 'tags', jsItems(), 'id', 'asc', false, 'filesize', null, filtersJoin)
    .map((item) => Number(item.id))
    .sort((a, b) => a - b)
}

function expectBoth(filters: FilterLike[], expected: number[], filtersJoin: 'and' | 'or' = 'and') {
  expect({sql: sqlIds(filters, filtersJoin), js: jsIds(filters, filtersJoin)})
    .toEqual({sql: expected, js: expected})
}

beforeAll(() => {
  dbPath = path.join(os.tmpdir(), `mediachips-tag-filters-parity-${Date.now()}-${Math.random()}.sqlite`)
  runDrizzleMigrations(dbPath)
  runPostMigrations(dbPath)
  sqlite = new Database(dbPath)
  registerTextFunctions(sqlite)
  seed()
})

afterAll(() => {
  sqlite?.close()
  for (const suffix of ['', '-wal', '-shm']) fs.rmSync(`${dbPath}${suffix}`, {force: true})
})

const ALL = [200, 201, 202, 203, 204]

describe('tag filters: SQL and JS fallback agree', () => {
  it('no filters returns every tag of the category outside the trash', () => {
    expectBoth([], ALL)
  })

  it('tag columns', () => {
    expectBoth([row('rating', '>=', 2)], [200, 201, 203])
    expectBoth([row('rating', '!==', 0)], [200, 201, 203, 204])
    expectBoth([row('views', '=', 0)], [201, 203, 204])
    expectBoth([row('favorite', '=')], [200])
    expectBoth([row('favorite', '!=')], [201, 202, 203, 204])
    expectBoth([row('name', 'like', 'КАР')], [202])
    expectBoth([row('name', 'starts with', 'a')], [200, 204])
    expectBoth([row('name', 'not like', 'i')], [201, 202])
    expectBoth([row('name', 'regex', '^b')], [201])
    expectBoth([row('synonyms', 'like', 'alicia')], [200])
    expectBoth([row('synonyms', 'is null')], [201, 203, 204])
    expectBoth([row('synonyms', 'not null')], [200, 202])
    expectBoth([row('color', 'not null')], [200])
    expectBoth([row('viewedAt', '>=', '2026-07-05')], [200, 202])
    expectBoth([row('viewedAt', '=', '2026-07-06')], [200])
  })

  it('country', () => {
    expectBoth([row('country', 'in', ['Italy'])], [200])
    expectBoth([row('country', 'in', ['France'])], [200, 201])
    expectBoth([row('country', 'in all', ['France', 'Italy'])], [200])
    expectBoth([row('country', 'in only', ['France'])], [201])
    expectBoth([row('country', 'in only', ['France', 'Italy'])], [200])
    expectBoth([row('country', 'not in', ['France'])], [202, 203, 204])
    expectBoth([row('country', 'not in all', ['France', 'Italy'])], [201, 202, 203, 204])
    expectBoth([row('country', 'is null')], [202])
    expectBoth([row('country', 'not null')], [200, 201, 203, 204])
  })

  it('country names that contain a comma', () => {
    expectBoth([row('country', 'in', ['Korea, Republic of'])], [203])
    expectBoth([row('country', 'in only', ['Korea, Republic of'])], [203])
    expectBoth([row('country', 'in', ['Congo'])], [])
    expectBoth([row('country', 'in', ['Congo, The Democratic Republic of the'])], [204])
    expectBoth([row('country', 'not in', ['Congo'])], ALL)
  })

  it('related tags of another category', () => {
    expectBoth([row(LABELS_META, 'in', [301])], [200])
    expectBoth([row(LABELS_META, 'in', [300, 301])], [200, 201])
    expectBoth([row(LABELS_META, 'in all', [300, 301])], [200])
    expectBoth([row(LABELS_META, 'in only', [300])], [201])
    expectBoth([row(LABELS_META, 'not in', [301])], [201, 202, 203, 204])
    expectBoth([row(LABELS_META, 'not in all', [300, 301])], [201, 202, 203, 204])
    expectBoth([row(LABELS_META, 'is null')], [202, 203, 204])
    expectBoth([row(LABELS_META, 'not null')], [200, 201])
  })

  it('values of the tag', () => {
    expectBoth([row(NOTES_META, 'like', 'TALL')], [200])
    expectBoth([row(NOTES_META, 'is null')], [202, 203, 204])
    expectBoth([row(HEIGHT_META, '>', 175)], [201])
    expectBoth([row(HEIGHT_META, '<=', 170)], [200])
  })

  it('combines rows with AND and OR', () => {
    const rows = [row('favorite', '='), row(LABELS_META, 'in only', [300])]
    expectBoth(rows, [], 'and')
    expectBoth(rows, [200, 201], 'or')
    expectBoth([row('country', 'in', ['France']), row(LABELS_META, 'is null')], [], 'and')
    expectBoth([row('country', 'in', ['France']), row(LABELS_META, 'is null')], ALL, 'or')
  })
})

describe('saved tag views: rows saved like the UI load back to the same result', () => {
  let savedCount = 0

  async function roundTrip(filters: FilterLike[]): Promise<FilterLike[]> {
    const db = {sqlite, drizzle: drizzle(sqlite, {schema})} as unknown as ApiDb
    savedCount += 1
    const saved = createSavedFiltersRepository(db.drizzle).create({name: `tags ${savedCount}`, metaId: PEOPLE_META} as never)
    filters.forEach((filter, order) => {
      const res = {
        statusCode: 200,
        body: undefined as unknown,
        status(code: number) { res.statusCode = code; return res },
        send(payload: unknown) { res.body = payload; return res },
        sendStatus(code: number) { res.statusCode = code; return res },
      }
      void createFilterRowController(db).create(
        {body: {filter: {...filter, order}, filterId: saved.id, rowId: null}} as unknown as ApiRequest,
        res as unknown as ApiResponse,
      )
      expect(res.statusCode, JSON.stringify(res.body)).toBe(201)
    })
    return loadSavedFilterRows(db, Number(saved.id))
  }

  it.each([
    [[row('country', 'in', ['Italy'])], [200]],
    [[row('country', 'in only', ['France', 'Italy'])], [200]],
    [[row('country', 'in only', ['Korea, Republic of'])], [203]],
    [[row('country', 'in', ['Korea, Republic of', 'Congo, The Democratic Republic of the'])], [203, 204]],
    [[row('country', 'not in', ['France'])], [202, 203, 204]],
    [[row('country', 'is null')], [202]],
    [[row(LABELS_META, 'in all', [300, 301])], [200]],
    [[row(LABELS_META, 'not in', [301])], [201, 202, 203, 204]],
    [[row('name', 'starts with', 'a'), row('rating', '>', 0)], [200, 204]],
    [[row('viewedAt', '>=', '2026-07-05')], [200, 202]],
    [[row(HEIGHT_META, '>', '175')], [201]],
  ])('%j', async (filters, expected) => {
    expect(sqlIds(await roundTrip(filters))).toEqual(expected)
  })
})
