// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import {createMediaRepository} from '../../db/repositories/media'
import type {ApiDb} from '../../types/db'
import {decideImportLocation} from './importLocation'
import {runMediaBulkLiteImport} from '../mediaBulkLiteImport'

describe('import location decisions', () => {
  let fixture: TestDb, db: ApiDb, directory: string
  const file = (name: string, bytes = 'the same media contents') => {
    const filename = path.join(directory, name); fs.writeFileSync(filename, bytes); return filename
  }
  beforeEach(() => {
    fixture = createTestDb('import-location'); db = {...fixture}
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-import-loc-'))
    fixture.sqlite.exec("INSERT INTO mediaTypes (id,type,name,extensions,createdAt,updatedAt) VALUES (1,'video','Videos','mp4','2026','2026')")
  })
  afterEach(() => {
    closeTestDb(fixture); fs.rmSync(directory, {recursive: true, force: true})
  })

  it('imports a local comic when only an unreadable ZIP image has the same size', async () => {
    fixture.sqlite.exec(`INSERT INTO mediaTypes (id,type,name,extensions,createdAt,updatedAt)
      VALUES (2,'image','Images','jpg','2026','2026'), (3,'comic','Comics','cbz','2026','2026')`)
    const comic = file('book.cbz')
    const size = fs.statSync(comic).size
    const image = path.join(directory, 'missing.zip!/051.jpg')
    createMediaRepository(db.drizzle).create({path: image, name: 'Image', filesize: size, mediaTypeId: 2})
    expect(await decideImportLocation(db, {
      path: comic, size, mapped: {kind: 'local', resourceKey: comic, size},
    })).toEqual({action: 'create'})
    const imported = await runMediaBulkLiteImport(db, {
      mediaType: {id: 3, type: 'comic', extensions: 'cbz'}, files: [comic],
    })
    expect(imported.inserted).toBe(1)
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM media').get()).toEqual({n: 2})
  })

  it('does not create a second card when the same bytes appear under another path', async () => {
    const original = file('original.mp4')
    const card = createMediaRepository(db.drizzle).create({path: original, name: 'Keep', filesize: fs.statSync(original).size, mediaTypeId: 1})
    const copy = file('other-name.mp4')
    expect(await decideImportLocation(db, {path: copy, size: fs.statSync(copy).size})).toMatchObject({action: 'copy', mediaId: card.id})
    const imported = await runMediaBulkLiteImport(db, {mediaType: {id: 1, type: 'video', extensions: 'mp4'}, files: [copy]})
    expect(imported.inserted).toBe(0)
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM media').get()).toEqual({n: 1})
    expect(fs.existsSync(copy)).toBe(true)
  })

  it('asks for relink instead of creating a card when the original path is gone', async () => {
    const original = file('original.mp4')
    const card = createMediaRepository(db.drizzle).create({path: original, name: 'Keep', filesize: fs.statSync(original).size, mediaTypeId: 1})
    const {computeOshashForPath} = await import('../oshash')
    fixture.sqlite.prepare('UPDATE media SET oshash = ? WHERE id = ?').run(await computeOshashForPath(original), card.id)
    fs.unlinkSync(original)
    const moved = file('moved.mp4')
    expect(await decideImportLocation(db, {path: moved, size: fs.statSync(moved).size})).toMatchObject({action: 'moved', mediaId: card.id})
    const imported = await runMediaBulkLiteImport(db, {mediaType: {id: 1, type: 'video', extensions: 'mp4'}, files: [moved]})
    expect(imported.inserted).toBe(0)
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(original)
    expect(fs.existsSync(moved)).toBe(true)
  })
})
