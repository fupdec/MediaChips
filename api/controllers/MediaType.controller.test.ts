/** @vitest-environment node */
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {closeTestDb, createTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaTypesRepository} from '../db/repositories/mediaTypes'
import type {ApiDb} from '../types/db'
import type {ApiRequest, ApiResponse} from '../types/http'
import createMediaTypeController from './MediaType.controller'

let fixture: TestDb
let typeId: number
const at = "'2026', '2026'"
const count = (table: string, where: string) =>
  (fixture.sqlite.prepare(`SELECT COUNT(*) AS n FROM ${table} WHERE ${where}`).get() as {n: number}).n

function request(id: number, action: 'deleteOne' | 'create' | 'update' = 'deleteOne', body = {}) {
  const res = {statusCode: 200, body: undefined as unknown,
    status(code: number) { res.statusCode = code; return res },
    send(body: unknown) { res.body = body; return res },
    sendStatus(code: number) { res.statusCode = code; return res }}
  const controller = createMediaTypeController({...fixture, path: fixture.dbPath} as unknown as ApiDb)
  controller[action]({body, params: {id: String(id)}} as unknown as ApiRequest, res as unknown as ApiResponse)
  return res
}

beforeEach(() => {
  fixture = createTestDb('media-type-delete')
  typeId = createMediaTypesRepository(fixture.drizzle).create({name: 'Comics', extensions: 'cbz'}).id
})
afterEach(() => { closeTestDb(fixture); vi.restoreAllMocks() })

it('deletes an unused custom type with its settings and moves its saved views to Trash', () => {
  const other = typeId + 1000
  for (const id of [typeId, other]) {
    fixture.sqlite.exec(`
      INSERT INTO pageSettings (mediaTypeId) VALUES (${id});
      INSERT INTO tabs (name, mediaTypeId, createdAt, updatedAt) VALUES ('Tab', ${id}, ${at});
      INSERT INTO savedFilters (name, mediaTypeId, createdAt, updatedAt) VALUES ('View', ${id}, ${at});
    `)
  }
  expect(request(typeId).statusCode).toBeLessThan(300)
  expect(count('mediaTypes', `id = ${typeId}`)).toBe(0)
  for (const table of ['pageSettings', 'tabs']) {
    expect(count(table, `mediaTypeId = ${typeId}`)).toBe(0)
    expect(count(table, `mediaTypeId = ${other}`)).toBe(1)
  }
  expect(count('savedFilters', `mediaTypeId = ${typeId} AND deletedAt IS NOT NULL`)).toBe(1)
  expect(count('savedFilters', `mediaTypeId = ${other} AND deletedAt IS NULL`)).toBe(1)
})

it.each([['active', 'NULL'], ['trashed', "'2026'"]])('keeps a type that still has %s media', (_name, deletedAt) => {
  vi.spyOn(console, 'error').mockImplementation(() => {})
  fixture.sqlite.exec(`INSERT INTO media (path, mediaTypeId, deletedAt, createdAt, updatedAt) VALUES ('/a.cbz', ${typeId}, ${deletedAt}, ${at})`)
  const res = request(typeId)
  expect(res.statusCode).toBe(409)
  expect(res.body).toMatchObject({code: 'media_type_in_use', mediaCount: 1})
  expect(count('mediaTypes', `id = ${typeId}`)).toBe(1)
  expect(count('media', `mediaTypeId = ${typeId}`)).toBe(1)
})

it('refuses built-in and unknown types', () => {
  vi.spyOn(console, 'error').mockImplementation(() => {})
  const builtIn = createMediaTypesRepository(fixture.drizzle).create({name: 'Video', type: 'video', custom: false}).id
  expect(request(builtIn).statusCode).toBe(403)
  expect(count('mediaTypes', `id = ${builtIn}`)).toBe(1)
  expect(request(99999).statusCode).toBe(404)
})

it('requires a kind and reserves built-in lookup for seeds', () => {
  vi.spyOn(console, 'error').mockImplementation(() => {})
  const body = {name: 'Movies', extensions: 'mov', custom: false}
  expect(request(0, 'create', body).statusCode).toBe(400)
  expect(request(0, 'create', {...body, type: 'video'}).statusCode).toBe(201)
  const repo = createMediaTypesRepository(fixture.drizzle)
  expect(repo.findAll().find(row => row.name === 'Movies')).toMatchObject({custom: true, order: 1})
  const seed = repo.create({type: 'video', custom: false})
  expect(repo.findByType('video')?.id).toBe(seed.id)
  expect(request(seed.id, 'update', {type: 'file'}).statusCode).toBe(403)
})

it('allows changing a legacy kind only before media is added', () => {
  vi.spyOn(console, 'error').mockImplementation(() => {})
  expect(request(typeId, 'update', {type: 'comic', custom: false}).statusCode).toBeLessThan(300)
  fixture.sqlite.exec(`INSERT INTO media (path, mediaTypeId, createdAt, updatedAt) VALUES ('/a.cbz', ${typeId}, ${at})`)
  expect(request(typeId, 'update', {type: 'file'}).statusCode).toBe(409)
  expect(createMediaTypesRepository(fixture.drizzle).findById(typeId)).toMatchObject({type: 'comic', custom: true})
})

it('stores, keeps and clears the card picture ratio', () => {
  const ratio = () => createMediaTypesRepository(fixture.drizzle).findById(typeId)?.imageAspectRatio
  expect(ratio()).toBeNull()
  request(typeId, 'update', {imageAspectRatio: 2 / 3})
  expect(ratio()).toBeCloseTo(2 / 3)
  request(typeId, 'update', {name: 'Covers'})
  expect(ratio()).toBeCloseTo(2 / 3)
  request(typeId, 'update', {imageAspectRatio: null})
  expect(ratio()).toBeNull()
  expect(request(0, 'create', {name: 'Apps', extensions: 'dmg', type: 'file', imageAspectRatio: 1}).body)
    .toMatchObject({imageAspectRatio: 1})
})
