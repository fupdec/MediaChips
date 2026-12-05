// @vitest-environment node
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import {createMediaTypesRepository} from '../db/repositories/mediaTypes'
import {createSettingsRepository} from '../db/repositories/settings'
import {createVideoDimensionsReprobe, VIDEO_DIMENSIONS_REPROBE_SETTING} from './videoDimensionsReprobe'
import type {ApiDb} from '../types/db'

let fixture: TestDb, db: ApiDb, folder: string
const probe = vi.fn(async (_path: string) => ({width: 3840, height: 2160}) as {width: number; height: number} | null)

beforeEach(() => {
  fixture = createTestDb('video-dimensions-reprobe')
  db = {...fixture, path: fixture.dbPath}
  folder = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-reprobe-'))
  createMediaTypesRepository(db.drizzle).create({type: 'video', name: 'Video'})
  probe.mockClear()
})
afterEach(() => {
  closeTestDb(fixture)
  fs.rmSync(folder, {recursive: true, force: true})
})

function addVideo(name: string, size: {width: number; height: number}, options: {exists?: boolean; remote?: boolean} = {}) {
  const filePath = options.remote ? `nas://share/${name}` : path.join(folder, name)
  if (!options.remote && options.exists !== false) fs.writeFileSync(filePath, 'x')
  const row = createMediaRepository(db.drizzle).create({path: filePath, filesize: 1, mediaTypeId: 1})
  db.sqlite.prepare('INSERT INTO videoMetadata (mediaId, width, height) VALUES (?, ?, ?)').run(row.id, size.width, size.height)
  return row.id
}

const sizeOf = (id: number) => db.sqlite.prepare('SELECT width, height FROM videoMetadata WHERE mediaId = ?').get(id)
const cursor = () => createSettingsRepository(db.drizzle).findByOption(VIDEO_DIMENSIONS_REPROBE_SETTING)?.value

it('fixes stored sizes of local videos once and then stays done', async () => {
  const coverArt = addVideo('cover.mp4', {width: 1280, height: 720})
  const correct = addVideo('ok.mp4', {width: 3840, height: 2160})
  const missing = addVideo('gone.mp4', {width: 640, height: 480}, {exists: false})
  const remote = addVideo('remote.mp4', {width: 640, height: 480}, {remote: true})
  const worker = createVideoDimensionsReprobe(db, {probe})

  await worker.tick()
  expect(sizeOf(coverArt)).toEqual({width: 3840, height: 2160})
  expect(sizeOf(correct)).toEqual({width: 3840, height: 2160})
  expect(sizeOf(missing)).toEqual({width: 640, height: 480})
  expect(sizeOf(remote)).toEqual({width: 640, height: 480})
  expect(probe).toHaveBeenCalledTimes(2)
  expect(cursor()).toBe(String(missing))

  await worker.tick()
  expect(cursor()).toBe('done')
  await worker.tick()
  expect(probe).toHaveBeenCalledTimes(2)
  worker.dispose()
})

it('resumes from the stored cursor and keeps sizes when probing fails', async () => {
  const first = addVideo('a.mp4', {width: 1280, height: 720})
  const second = addVideo('b.mp4', {width: 1920, height: 1080})
  createSettingsRepository(db.drizzle).upsertByOption(VIDEO_DIMENSIONS_REPROBE_SETTING, String(first))
  probe.mockImplementationOnce(async () => { throw new Error('ffprobe crashed') })
  const worker = createVideoDimensionsReprobe(db, {probe})

  await worker.tick()
  expect(probe).toHaveBeenCalledTimes(1)
  expect(sizeOf(first)).toEqual({width: 1280, height: 720})
  expect(sizeOf(second)).toEqual({width: 1920, height: 1080})
  expect(cursor()).toBe(String(second))
  worker.dispose()
})
