// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import {createMediaRepository} from '../../db/repositories/media'
import type {ApiDb} from '../../types/db'
import {classifyFoundFile} from './foundLocation'
import {attachLocalMediaCopy} from './copies'

describe('classifyFoundFile', () => {
  let fixture: TestDb, db: ApiDb, directory: string
  const file = (name: string, bytes = 'the same media contents') => {
    const filename = path.join(directory, name); fs.writeFileSync(filename, bytes); return filename
  }
  const card = (name: string, bytes?: string) => {
    const filename = file(name, bytes)
    return createMediaRepository(db.drizzle).create({
      path: filename, name, filesize: fs.statSync(filename).size, mediaTypeId: 1,
    })
  }
  beforeEach(() => {
    fixture = createTestDb('found-location'); db = {...fixture}
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-found-'))
    fixture.sqlite.exec("INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026')")
  })
  afterEach(() => {
    closeTestDb(fixture); fs.rmSync(directory, {recursive: true, force: true})
  })

  it('returns copy when the matching card still has a live location', async () => {
    const original = card('original.mp4')
    const copy = file('copy.mp4')
    const result = await classifyFoundFile(db, {path: copy, size: fs.statSync(copy).size})
    expect(result).toMatchObject({outcome: 'copy', mediaId: original.id})
  })

  it('returns moved when the matching card has no live location', async () => {
    const original = card('original.mp4')
    const {computeOshashForPath} = await import('../oshash')
    fixture.sqlite.prepare('UPDATE media SET oshash = ? WHERE id = ?').run(await computeOshashForPath(original.path), original.id)
    fs.unlinkSync(original.path)
    const moved = file('moved.mp4')
    const result = await classifyFoundFile(db, {path: moved, size: fs.statSync(moved).size})
    expect(result.outcome).toBe('moved')
    expect(result.mediaId).toBe(original.id)
    expect(fs.existsSync(moved)).toBe(true)
  })

  it('returns copy when the primary path is dead but a verified copy is live', async () => {
    const original = card('original.mp4')
    const retained = file('retained.mp4')
    await attachLocalMediaCopy(db, original.id, retained, new AbortController().signal)
    fs.unlinkSync(original.path)
    const found = file('found.mp4')
    expect((await classifyFoundFile(db, {path: found, size: fs.statSync(found).size})).outcome).toBe('copy')
  })

  it('returns duplicate-cards when two cards share the same bytes', async () => {
    card('a.mp4'); card('b.mp4')
    const found = file('c.mp4')
    expect((await classifyFoundFile(db, {path: found, size: fs.statSync(found).size})).outcome).toBe('duplicate-cards')
  })

  it('returns ambiguous when a same-size candidate cannot be checked', async () => {
    const live = card('live.mp4')
    const offline = card('offline.mp4')
    fs.unlinkSync(offline.path)
    const found = file('found.mp4')
    const result = await classifyFoundFile(db, {path: found, size: fs.statSync(found).size})
    expect(result.outcome).toBe('ambiguous')
    expect(result.matchingCardIds).toContain(live.id)
  })
})
