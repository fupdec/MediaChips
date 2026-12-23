/** @vitest-environment node */
import {afterEach, beforeEach, expect, it} from 'vitest'
import type {ApiRequest, ApiResponse} from '../types/http'
import type {ApiDb} from '../types/db'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMetaRepository} from '../db/repositories/meta'
import createMetaController from './Meta.controller'

let fixture: TestDb
beforeEach(() => { fixture = createTestDb('meta-unit-change') })
afterEach(() => closeTestDb(fixture))

function response() {
  const res = {statusCode: 200, headersSent: false} as Record<string, unknown>
  for (const name of ['send', 'json', 'setHeader', 'end']) res[name] = () => res
  res.status = (code: number) => { res.statusCode = code; return res }
  return res as unknown as ApiResponse
}

it('keeps every value and the old unit when the unit change fails halfway', () => {
  const meta = createMetaRepository(fixture.drizzle).create({name: 'Height', type: 'number', measurementUnit: 'cm'} as never)
  const insert = fixture.sqlite.prepare('INSERT INTO valuesInMedia (mediaId, metaId, value) VALUES (?, ?, ?)')
  for (const mediaId of [1, 2, 3]) insert.run(mediaId, meta.id, '254')
  const state = () => ({
    unit: fixture.sqlite.prepare('SELECT measurementUnit FROM meta WHERE id = ?').get(meta.id),
    values: fixture.sqlite.prepare('SELECT value FROM valuesInMedia WHERE metaId = ? ORDER BY mediaId').all(meta.id),
  })
  const before = state()
  const controller = createMetaController({...fixture, path: fixture.dbPath} as unknown as ApiDb)
  const update = () => {
    const res = response()
    controller.update({params: {id: String(meta.id)}, body: {measurementUnit: 'in'}} as unknown as ApiRequest, res)
    return (res as unknown as {statusCode: number}).statusCode
  }

  fixture.sqlite.exec("CREATE TRIGGER fail_third BEFORE UPDATE ON valuesInMedia WHEN NEW.mediaId = 3 BEGIN SELECT RAISE(ABORT, 'disk'); END")
  expect(update()).toBeGreaterThanOrEqual(400)
  expect(state()).toEqual(before)

  fixture.sqlite.exec('DROP TRIGGER fail_third')
  expect(update()).toBe(200)
  expect(state()).not.toEqual(before)
})
