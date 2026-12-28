// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import type {AddressInfo} from 'net'
import express from 'express'
import sharp from 'sharp'
import {afterEach, beforeEach, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import registerWebVideo from './WebVideo.routes'

let db: TestDb & {path: string}
let server: ReturnType<express.Express['listen']>
let image: string

beforeEach(async () => {
  db = {...createTestDb('web-video-routes'), path: fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-web-routes-'))}
  const bytes = await sharp({create: {width: 64, height: 36, channels: 3, background: '#345678'}}).jpeg().toBuffer()
  image = `data:image/jpeg;base64,${bytes.toString('base64')}`
  const app = express().use(express.json())
  registerWebVideo(app, db)
  await new Promise<void>(resolve => { server = app.listen(0, '127.0.0.1', () => resolve()) })
})
afterEach(async () => {
  await new Promise(resolve => server.close(resolve))
  closeTestDb(db)
  fs.rmSync(db.path, {recursive: true, force: true})
})

const saveFrame = (id: number) => fetch(`http://127.0.0.1:${(server.address() as AddressInfo).port}/api/web-video/${id}/frame`, {
  method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({image, target: 'poster'}),
})

it('saves a frame for an unavailable local file only when the card has a copy to play', async () => {
  const media = createMediaRepository(db.drizzle)
  const withCopy = media.create({path: '/Volumes/unmounted/a.avi'}).id
  const withoutCopy = media.create({path: '/Volumes/unmounted/b.avi'}).id
  const columns = db.sqlite.prepare('PRAGMA table_info(verifiedMediaCopies)').all() as Array<{name: string; type: string; notnull: number; dflt_value: unknown}>
  const values: Record<string, unknown> = {id: 'copy-1', mediaId: withCopy, path: 'nas://11111111-1111-4111-8111-111111111111/a.avi'}
  for (const column of columns) {
    if (column.notnull && column.dflt_value == null && !(column.name in values)) {
      values[column.name] = /int|real|num/i.test(column.type) ? 1 : '2026-01-01'
    }
  }
  const names = Object.keys(values)
  db.sqlite.prepare(`INSERT INTO verifiedMediaCopies (${names.join(',')}) VALUES (${names.map(() => '?').join(',')})`).run(...Object.values(values))

  expect((await saveFrame(withCopy)).status).toBe(200)
  expect(fs.existsSync(path.join(db.path, 'media/videos/thumbs', `${withCopy}.jpg`))).toBe(true)
  expect((await saveFrame(withoutCopy)).status).toBe(422)
})
