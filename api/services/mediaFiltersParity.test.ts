/**
 * @vitest-environment node
 *
 * Every media filter condition the UI offers, run against a real migrated SQLite
 * library through the SQL loader path, and through the JS fallback (`filterItems`)
 * on the same data. Both must return exactly the expected media.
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
import {buildMediaFilterQuery, getMediaFromClause, requiresMetadataJoinForFilters, resolveMediaFilterQuery} from './mediaFilterSql'
import {filterItems} from './filterItems'
import {bindNamedParameters} from '../db/utils/rawQuery'
import type {ApiDb, FilterLike} from '../types/db'
import type {ApiRequest, ApiResponse} from '../types/http'
import createFilterRowController from '../controllers/FilterRow.controller'
import {createSavedFiltersRepository} from '../db/repositories/savedFilters'
import {getFilteredMediaForSavedFilter} from './savedFilterMedia'
import type {ParsedItem} from '../../app/types/items'

const NOW = '2026-01-01T12:00:00.000Z'
const TAGS_META = 10
const NOTES_META = 11
const SCORE_META = 12
const FLAG_META = 13
const RELEASED_META = 14
const STARS_META = 15

type SeedMedia = {
  id: number
  name: string
  path: string
  ext: string | null
  filesize: number
  rating: number
  favorite: number
  bookmark: string | null
  views: number
  viewedAt: string | null
  deletedAt?: string | null
  video?: {duration: number; width: number; height: number; codec: string | null; fps: number; bitrate: number; time: number | null}
  tags: number[]
  /** Tags inherited from a tagged folder (not in tagsInMedia). */
  folderTags?: number[]
  values: Record<number, string>
}

const MEDIA: SeedMedia[] = [
  {
    id: 1, name: 'Отпуск в Париже', path: '/lib/Trips/paris.mp4', ext: '.mp4', filesize: 1000,
    rating: 5, favorite: 1, bookmark: 'note', views: 3, viewedAt: '2026-07-06T12:00:00.000Z',
    video: {duration: 120, width: 1920, height: 1080, codec: 'h264', fps: 30, bitrate: 5000, time: 10},
    tags: [100, 101],
    values: {[NOTES_META]: 'Hello World', [SCORE_META]: '10', [FLAG_META]: '1', [RELEASED_META]: '2026-07-06', [STARS_META]: '4'},
  },
  {
    id: 2, name: 'beach 50% off', path: '/lib/Trips/Beach/b.MKV', ext: '.mkv', filesize: 2000,
    rating: 3, favorite: 0, bookmark: null, views: 0, viewedAt: null,
    video: {duration: 60, width: 1280, height: 720, codec: 'hevc', fps: 25, bitrate: 2000, time: null},
    tags: [100],
    values: {[NOTES_META]: 'hello', [SCORE_META]: '2.5', [FLAG_META]: 'true', [RELEASED_META]: '2026-07-07', [STARS_META]: '2'},
  },
  {
    id: 3, name: 'a_b clip', path: '/lib/Other/c.mp4', ext: '.mp4', filesize: 500,
    rating: 0, favorite: 0, bookmark: '', views: 1, viewedAt: '2026-07-05T12:00:00.000Z',
    tags: [],
    folderTags: [102],
    values: {[SCORE_META]: ''},
  },
  {
    id: 5, name: 'Trips two', path: '/lib/Trips2/x.avi', ext: '.avi', filesize: 3000,
    rating: 1, favorite: 0, bookmark: null, views: 0, viewedAt: null,
    tags: [102],
    values: {},
  },
  {
    id: 4, name: 'In trash', path: '/lib/Trips/trash.mp4', ext: '.mp4', filesize: 1,
    rating: 5, favorite: 1, bookmark: null, views: 0, viewedAt: null, deletedAt: NOW,
    tags: [100, 101], values: {},
  },
]

const COLUMN_TYPES: Record<string, string> = {
  rating: 'number', favorite: 'boolean', bookmark: 'string', views: 'number', viewedAt: 'date',
  name: 'string', path: 'string', filesize: 'number', ext: 'array',
  duration: 'number', time: 'number', width: 'number', height: 'number', bitrate: 'number', fps: 'number', codec: 'string',
}
const META_TYPES: Record<number, string> = {
  [TAGS_META]: 'array', [NOTES_META]: 'string', [SCORE_META]: 'number',
  [FLAG_META]: 'boolean', [RELEASED_META]: 'date', [STARS_META]: 'rating',
}

let sqlite: Database.Database
let dbPath: string

function seed() {
  const q = (v: unknown) => (v === null || v === undefined ? 'NULL' : typeof v === 'number' ? String(v) : `'${String(v).replace(/'/g, "''")}'`)
  const rows: string[] = [
    `INSERT OR REPLACE INTO mediaTypes (id, name, createdAt, updatedAt) VALUES (1, 'Video', ${q(NOW)}, ${q(NOW)});`,
  ]
  for (const [id, type] of Object.entries(META_TYPES)) {
    rows.push(`INSERT OR REPLACE INTO meta (id, type, name, icon, "order", createdAt, updatedAt) VALUES (${id}, ${q(type)}, 'M${id}', 'tag', ${id}, ${q(NOW)}, ${q(NOW)});`)
  }
  for (const [id, name] of [[100, 'A'], [101, 'B'], [102, 'C']] as const) {
    rows.push(`INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (${id}, ${q(name)}, ${TAGS_META}, ${q(NOW)}, ${q(NOW)});`)
  }
  rows.push(`INSERT INTO folderPaths (id, path, createdAt, updatedAt) VALUES (1, '/lib/Other', ${q(NOW)}, ${q(NOW)});`)
  rows.push(`INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (1, 102, ${TAGS_META});`)
  for (const m of MEDIA) {
    rows.push(`INSERT INTO media (id, path, basename, name, ext, filesize, rating, favorite, bookmark, views, viewedAt, deletedAt, mediaTypeId, createdAt, updatedAt)
      VALUES (${m.id}, ${q(m.path)}, ${q(path.posix.basename(m.path))}, ${q(m.name)}, ${q(m.ext)}, ${m.filesize}, ${m.rating}, ${m.favorite},
      ${q(m.bookmark)}, ${m.views}, ${q(m.viewedAt)}, ${q(m.deletedAt ?? null)}, 1, ${q(NOW)}, ${q(NOW)});`)
    if (m.video) {
      const v = m.video
      rows.push(`INSERT INTO videoMetadata (mediaId, duration, width, height, codec, fps, bitrate, time)
        VALUES (${m.id}, ${v.duration}, ${v.width}, ${v.height}, ${q(v.codec)}, ${v.fps}, ${v.bitrate}, ${q(v.time)});`)
    }
    for (const tagId of m.tags) {
      rows.push(`INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (${m.id}, ${tagId}, ${TAGS_META});`)
    }
    for (const [metaId, value] of Object.entries(m.values)) {
      rows.push(`INSERT INTO valuesInMedia (mediaId, metaId, value) VALUES (${m.id}, ${metaId}, ${q(value)});`)
    }
  }
  sqlite.exec(rows.join('\n'))
}

/** What the legacy loader hands to filterItems: flat columns, effective tags, meta values. */
function jsItems(): ParsedItem[] {
  return MEDIA.filter((m) => !m.deletedAt).map((m) => ({
    id: m.id,
    name: m.name,
    path: m.path,
    ext: m.ext,
    filesize: m.filesize,
    rating: m.rating,
    favorite: m.favorite,
    bookmark: m.bookmark,
    views: m.views,
    viewedAt: m.viewedAt,
    ...(m.video ?? {}),
    tags: [...m.tags, ...(m.folderTags ?? [])].map((tagId) => ({tagId, metaId: TAGS_META})),
    values: Object.entries(m.values).map(([metaId, value]) => ({value, metaId: Number(metaId)})),
  }) as unknown as ParsedItem)
}

function row(param: string | number, cond: string, val: unknown = null): FilterLike {
  const type = typeof param === 'number' ? META_TYPES[param] : COLUMN_TYPES[param]
  return {id: null, param, type, cond, val, active: true} as FilterLike
}

function sqlIds(filters: FilterLike[], filtersJoin: 'and' | 'or' = 'and'): number[] {
  const query = buildMediaFilterQuery(filters, {mediaTypeId: 1, filtersJoin})
  if (!query.ok) throw new Error(query.reason)
  const from = getMediaFromClause(requiresMetadataJoinForFilters(filters), query.joinSql)
  const {text, params} = bindNamedParameters(
    `SELECT DISTINCT media.id AS id ${from} WHERE ${query.whereSql}`,
    query.replacements,
  )
  return (sqlite.prepare(text).all(...params) as Array<{id: number}>).map((r) => r.id).sort((a, b) => a - b)
}

function jsIds(filters: FilterLike[], filtersJoin: 'and' | 'or' = 'and'): number[] {
  return filterItems(filters, 'media', jsItems(), 'id', 'asc', false, 'filesize', null, filtersJoin)
    .map((item) => Number(item.id))
    .sort((a, b) => a - b)
}

function expectBoth(filters: FilterLike[], expected: number[], filtersJoin: 'and' | 'or' = 'and') {
  expect({sql: sqlIds(filters, filtersJoin), js: jsIds(filters, filtersJoin)})
    .toEqual({sql: expected, js: expected})
}

beforeAll(() => {
  dbPath = path.join(os.tmpdir(), `mediachips-filters-parity-${Date.now()}-${Math.random()}.sqlite`)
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

describe('media filters: SQL and JS fallback agree', () => {
  it('no filters returns every media outside the trash', () => {
    expectBoth([], [1, 2, 3, 5])
  })

  it('number columns', () => {
    expectBoth([row('rating', '=', 5)], [1])
    expectBoth([row('rating', '!==', 5)], [2, 3, 5])
    expectBoth([row('rating', '>', 1)], [1, 2])
    expectBoth([row('rating', '<', 3)], [3, 5])
    expectBoth([row('rating', '>=', 3)], [1, 2])
    expectBoth([row('rating', '<=', 0)], [3])
    expectBoth([row('filesize', '>', 999)], [1, 2, 5])
    expectBoth([row('views', '=', 0)], [2, 5])
    expectBoth([row('rating', '=', '')], [])
  })

  it('video metadata columns', () => {
    expectBoth([row('duration', '>', 100)], [1])
    expectBoth([row('duration', '<', 100)], [2])
    expectBoth([row('width', '>=', 1280)], [1, 2])
    expectBoth([row('height', '=', 720)], [2])
    expectBoth([row('fps', '!==', 30)], [2])
    expectBoth([row('bitrate', '<=', 2000)], [2])
    expectBoth([row('time', '>', 0)], [1])
    expectBoth([row('codec', 'like', 'HEV')], [2])
    expectBoth([row('codec', 'not null')], [1, 2])
    expectBoth([row('codec', 'is null')], [3, 5])
  })

  it('boolean column', () => {
    expectBoth([row('favorite', '=')], [1])
    expectBoth([row('favorite', '!=')], [2, 3, 5])
  })

  it('string column conditions', () => {
    expectBoth([row('name', 'like', 'париж')], [1])
    expectBoth([row('name', 'like', '50%')], [2])
    expectBoth([row('name', 'like', 'a_b')], [3])
    expectBoth([row('name', 'not like', 'trips')], [1, 2, 3])
    expectBoth([row('name', 'starts with', 'BEACH')], [2])
    expectBoth([row('name', 'regex', '^a.b')], [3])
    expectBoth([row('name', 'regex', '([')], [])
    expectBoth([row('path', 'under folder', '/lib/Trips')], [1, 2])
    expectBoth([row('path', 'under folder', '/lib/Trips/')], [1, 2])
    expectBoth([row('bookmark', 'is null')], [2, 3, 5])
    expectBoth([row('bookmark', 'not null')], [1])
    expectBoth([row('bookmark', 'not like', 'no')], [2, 3, 5])
  })

  it('date column (calendar days)', () => {
    expectBoth([row('viewedAt', '=', '2026-07-06')], [1])
    expectBoth([row('viewedAt', '>', '2026-07-05')], [1])
    expectBoth([row('viewedAt', '>=', '2026-07-05')], [1, 3])
    expectBoth([row('viewedAt', '<', '2026-07-06')], [3])
    expectBoth([row('viewedAt', '<=', '2026-07-06')], [1, 3])
    expectBoth([row('viewedAt', '!==', '2026-07-06')], [3])
  })

  it('file format', () => {
    expectBoth([row('ext', 'in', ['mp4'])], [1, 3])
    expectBoth([row('ext', 'in', ['.MKV', 'avi'])], [2, 5])
    expectBoth([row('ext', 'not in', ['mp4'])], [2, 5])
    expectBoth([row('ext', 'in all', ['mp4'])], [1, 3])
    expectBoth([row('ext', 'in only', ['mp4'])], [1, 3])
    expectBoth([row('ext', 'not in all', ['mp4'])], [2, 5])
    expectBoth([row('ext', 'not null')], [1, 2, 3, 5])
    expectBoth([row('ext', 'is null')], [])
  })

  it('tag meta (direct and folder-inherited tags)', () => {
    expectBoth([row(TAGS_META, 'in', [100])], [1, 2])
    expectBoth([row(TAGS_META, 'in', [101, 102])], [1, 3, 5])
    expectBoth([row(TAGS_META, 'in all', [100, 101])], [1])
    expectBoth([row(TAGS_META, 'in all', [100])], [1, 2])
    expectBoth([row(TAGS_META, 'in only', [100])], [2])
    expectBoth([row(TAGS_META, 'in only', [102])], [3, 5])
    expectBoth([row(TAGS_META, 'not in', [100])], [3, 5])
    expectBoth([row(TAGS_META, 'not in all', [100, 101])], [2, 3, 5])
    expectBoth([row(TAGS_META, 'is null')], [])
    expectBoth([row(TAGS_META, 'not null')], [1, 2, 3, 5])
    expectBoth([row(TAGS_META, 'in', [])], [])
    expectBoth([row(TAGS_META, 'not in', [])], [1, 2, 3, 5])
  })

  it('string meta', () => {
    expectBoth([row(NOTES_META, 'like', 'hello')], [1, 2])
    expectBoth([row(NOTES_META, 'like', 'WORLD')], [1])
    expectBoth([row(NOTES_META, 'not like', 'world')], [2, 3, 5])
    expectBoth([row(NOTES_META, 'starts with', 'hello w')], [1])
    expectBoth([row(NOTES_META, 'is null')], [3, 5])
    expectBoth([row(NOTES_META, 'not null')], [1, 2])
    expectBoth([row(NOTES_META, 'regex', '^hello$')], [2])
  })

  it('number and rating meta', () => {
    expectBoth([row(SCORE_META, '>', 3)], [1])
    expectBoth([row(SCORE_META, '<', 3)], [2])
    expectBoth([row(SCORE_META, '=', 2.5)], [2])
    expectBoth([row(SCORE_META, '!==', 10)], [2])
    expectBoth([row(STARS_META, '>=', 2)], [1, 2])
    expectBoth([row(STARS_META, '<=', 3)], [2])
  })

  it('boolean meta', () => {
    expectBoth([row(FLAG_META, '=')], [1, 2])
    expectBoth([row(FLAG_META, '!=')], [3, 5])
  })

  it('date meta', () => {
    expectBoth([row(RELEASED_META, '=', '2026-07-06')], [1])
    expectBoth([row(RELEASED_META, '>', '2026-07-06')], [2])
    expectBoth([row(RELEASED_META, '<=', '2026-07-07')], [1, 2])
  })

  it('inactive rows and rows without a condition are ignored', () => {
    expectBoth([{...row('rating', '=', 5), active: false}], [1, 2, 3, 5])
    expectBoth([{...row('rating', '=', 5), active: 0}], [1, 2, 3, 5])
    expectBoth([{...row('rating', null as unknown as string, 5)}], [1, 2, 3, 5])
  })

  it('edge: excludes all of several formats', () => {
    expectBoth([row('ext', 'not in all', ['mp4', 'mkv'])], [5])
  })

  it('edge: empty text value', () => {
    expectBoth([row('bookmark', 'like', '')], [1])
    expectBoth([row('bookmark', 'not like', '')], [2, 3, 5])
  })

  it('combines rows with AND and OR', () => {
    const rows = [row('rating', '>=', 3), row(TAGS_META, 'in', [102])]
    expectBoth(rows, [], 'and')
    expectBoth(rows, [1, 2, 3, 5], 'or')
    const tagRows = [row(TAGS_META, 'in only', [100]), row(TAGS_META, 'not in', [100, 101])]
    expectBoth(tagRows, [], 'and')
    expectBoth(tagRows, [2, 3, 5], 'or')
    expectBoth([row('favorite', '='), row(TAGS_META, 'is null'), row('name', 'like', 'clip')], [1, 3], 'or')
  })
})

describe('saved filters: save rows like the UI, load them back, apply', () => {
  let savedCount = 0

  function apiDb(): ApiDb {
    return {sqlite, drizzle: drizzle(sqlite, {schema})} as unknown as ApiDb
  }

  /** Same request the filters panel sends on Apply / "save view" for every row. */
  function saveRow(db: ApiDb, filterId: number, filter: Record<string, unknown>) {
    const res = {
      statusCode: 200,
      body: undefined as unknown,
      status(code: number) { res.statusCode = code; return res },
      send(payload: unknown) { res.body = payload; return res },
      sendStatus(code: number) { res.statusCode = code; return res },
      json(payload: unknown) { res.body = payload; return res },
    }
    void createFilterRowController(db).create(
      {body: {filter: {id: null, note: null, lock: false, ...filter}, filterId, rowId: null}} as unknown as ApiRequest,
      res as unknown as ApiResponse,
    )
    expect(res.statusCode, JSON.stringify(res.body)).toBe(201)
  }

  async function savedIds(rows: Array<Record<string, unknown>>, filtersJoin: 'and' | 'or' = 'and') {
    const db = apiDb()
    savedCount += 1
    const saved = createSavedFiltersRepository(db.drizzle).create({
      name: `view ${savedCount}`, mediaTypeId: 1, filtersJoin,
    } as never)
    rows.forEach((filter, order) => saveRow(db, Number(saved.id), {active: true, order, ...filter}))
    const result = await getFilteredMediaForSavedFilter(db, Number(saved.id), {
      mediaTypeId: 1, sortBy: 'id', direction: 'asc',
    })
    return (result.items || []).map((item) => Number(item.id)).sort((a, b) => a - b)
  }

  const r = (param: string | number, cond: string, val: unknown = null) => ({
    param, type: COLUMN_TYPES[param] ?? META_TYPES[Number(param)], cond, val,
  })

  it.each([
    ['number', [r('rating', '>=', 3)], [1, 2]],
    ['number typed as text', [r('filesize', '>', '999')], [1, 2, 5]],
    ['boolean', [r('favorite', '!=')], [2, 3, 5]],
    ['text', [r('name', 'like', 'Париж')], [1]],
    ['regex', [r('name', 'regex', '^a.b')], [3]],
    ['under folder', [r('path', 'under folder', '/lib/Trips')], [1, 2]],
    ['empty text', [r('bookmark', 'is null')], [2, 3, 5]],
    ['date', [r('viewedAt', '<=', '2026-07-06')], [1, 3]],
    ['file formats', [r('ext', 'in', ['mkv', '.avi'])], [2, 5]],
    ['file formats excluded', [r('ext', 'not in', ['mp4'])], [2, 5]],
    ['tags', [r(TAGS_META, 'in', [101, 102])], [1, 3, 5]],
    ['tags as string ids', [r(String(TAGS_META), 'in all', ['100', '101'])], [1]],
    ['only tags', [r(TAGS_META, 'in only', [100])], [2]],
    ['excluded tags', [r(TAGS_META, 'not in', [100])], [3, 5]],
    ['no tags', [r(TAGS_META, 'is null')], []],
    ['any tag', [r(TAGS_META, 'not null')], [1, 2, 3, 5]],
    ['text value', [r(NOTES_META, 'like', 'world')], [1]],
    ['number value', [r(SCORE_META, '<', 3)], [2]],
    ['yes/no value', [r(FLAG_META, '=')], [1, 2]],
    ['date value', [r(RELEASED_META, '>', '2026-07-06')], [2]],
    ['rating value', [r(STARS_META, '>=', 3)], [1]],
    ['inactive row', [{...r('rating', '=', 5), active: false}], [1, 2, 3, 5]],
    ['several rows', [r('rating', '>=', 1), r(TAGS_META, 'not in', [101]), r('ext', 'in', ['mp4', 'avi'])], [5]],
  ] as const)('%s', async (_name, rows, expected) => {
    expect(await savedIds(rows as unknown as Array<Record<string, unknown>>)).toEqual(expected)
  })

  it('keeps the OR join of a saved view', async () => {
    expect(await savedIds([r('rating', '=', 5), r(TAGS_META, 'in', [102])], 'or')).toEqual([1, 3, 5])
  })
})

describe('duplicates and catalog filters', () => {
  /** Extra rows live only inside the test. */
  function withRows<T>(sql: string, run: () => T): T {
    sqlite.exec(`SAVEPOINT extra; ${sql}`)
    try {
      return run()
    } finally {
      sqlite.exec('ROLLBACK TO extra; RELEASE extra;')
    }
  }

  function duplicateIds(filters: FilterLike[], duplicatesBy = 'filesize', filtersJoin: 'and' | 'or' = 'and') {
    const query = resolveMediaFilterQuery({
      mediaTypeId: 1, filters, filtersJoin, find_duplicates: true, duplicates_by: duplicatesBy,
    })
    if (!query.ok) throw new Error(query.reason)
    const {text, params} = bindNamedParameters(
      `SELECT DISTINCT media.id AS id ${getMediaFromClause(true, query.joinSql)} WHERE ${query.whereSql}`,
      query.replacements,
    )
    return (sqlite.prepare(text).all(...params) as Array<{id: number}>).map((r) => r.id).sort((a, b) => a - b)
  }

  const EXTRA = `
    INSERT INTO media (id, path, basename, name, ext, filesize, mediaTypeId, createdAt, updatedAt)
      VALUES (6, '/lib/copy/paris.mp4', 'paris.mp4', 'Paris copy', '.mp4', 1000, 1, '${NOW}', '${NOW}');
    INSERT INTO media (id, path, basename, name, ext, filesize, deletedAt, mediaTypeId, createdAt, updatedAt)
      VALUES (7, '/lib/old/beach.mkv', 'beach.mkv', 'Old beach', '.mkv', 2000, '${NOW}', 1, '${NOW}', '${NOW}');
    INSERT INTO media (id, path, basename, name, ext, filesize, mediaTypeId, createdAt, updatedAt)
      VALUES (8, 'nas://0f8fad5b-d9cb-469f-a165-70867728950e/v/x.mp4', 'x.mp4', 'On NAS', '.mp4', 0, 1, '${NOW}', '${NOW}');
    INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (6, 102, ${TAGS_META});
  `

  it('finds duplicates among filtered media only, ignoring the trash', () => {
    withRows(EXTRA, () => {
      expect(duplicateIds([])).toEqual([1, 6])
      expect(duplicateIds([row('ext', 'in', ['mp4'])])).toEqual([1, 6])
      expect(duplicateIds([row(TAGS_META, 'in', [100])])).toEqual([])
      expect(duplicateIds([row(TAGS_META, 'in', [100]), row(TAGS_META, 'in', [102])], 'filesize', 'or')).toEqual([1, 6])
      expect(duplicateIds([], 'path')).toEqual([])
    })
  })

  it('source and availability', () => {
    withRows(EXTRA, () => {
      const source = (cond: string, val: string[]) => ({id: null, param: 'source', type: 'array', cond, val, active: true}) as FilterLike
      const availability = (cond: string, val: string[]) => ({id: null, param: 'availability', type: 'array', cond, val, active: true}) as FilterLike
      expect(sqlIds([source('in', ['nas'])])).toEqual([8])
      expect(sqlIds([source('in', ['connection:0f8fad5b-d9cb-469f-a165-70867728950e'])])).toEqual([8])
      expect(sqlIds([source('not in', ['nas'])])).toEqual([1, 2, 3, 5, 6])
      expect(sqlIds([source('in', ['local'])])).toEqual([1, 2, 3, 5, 6])
      // No availability was ever recorded for these files (local and legacy NAS paths).
      expect(sqlIds([availability('in', ['unknown'])])).toEqual([1, 2, 3, 5, 6, 8])
      expect(sqlIds([availability('in', ['available', 'unavailable'])])).toEqual([])
    })
  })
})
