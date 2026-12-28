// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import {createMediaRepository} from '../../db/repositories/media'
import type {ApiDb} from '../../types/db'
import {createLocalOriginalPathCheck} from './localPathAccess'

let fixture: TestDb
let db: ApiDb
let directory: string
let original: string

beforeEach(() => {
  fixture = createTestDb('original-path')
  db = {...fixture, path: fixture.dbPath}
  directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-original-path-'))
  original = path.join(directory, 'clip.mp4')
  fs.writeFileSync(original, 'bytes')
  createMediaRepository(db.drizzle).create({path: original, name: 'Clip'})
})

afterEach(() => {
  closeTestDb(fixture)
  fs.rmSync(directory, {recursive: true, force: true})
})

describe('local original path confinement', () => {
  it('allows the library file and a sibling folder, and refuses an unrelated path', () => {
    const allowed = createLocalOriginalPathCheck(db)
    expect(allowed(original)).toBe(true)
    expect(allowed(path.join(directory, 'Travel', 'clip.mp4'))).toBe(true)
    const nested = path.join(directory, 'from', 'clip.mp4')
    fs.mkdirSync(path.dirname(nested))
    fs.renameSync(original, nested)
    createMediaRepository(db.drizzle).updateById(
      (db.sqlite.prepare('SELECT id FROM media LIMIT 1').get() as {id: number}).id,
      {path: nested},
    )
    expect(createLocalOriginalPathCheck(db)(path.join(directory, 'Travel', 'clip.mp4'))).toBe(true)
    expect(allowed(path.join(fs.realpathSync(os.tmpdir()), 'outside-mediachips-originals', 'clip.mp4'))).toBe(false)
    expect(allowed('/etc/passwd')).toBe(false)
  })
})
