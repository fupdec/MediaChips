// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import type {ApiDb} from '../types/db'
import {attachLocalMediaCopy} from './mediaSources/copies'
import {getMissingMediaStatus} from './missingMediaFinder'
import {iterateScanFolderDuplicates} from './scanFolderDuplicates'

describe('missing cards and folder scan with verified copies', () => {
  let fixture: TestDb, db: ApiDb, directory: string
  const file = (name: string) => {
    const filename = path.join(directory, name); fs.writeFileSync(filename, 'the same media contents'); return filename
  }
  beforeEach(() => {
    fixture = createTestDb('missing-copies'); db = {...fixture}
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-missing-copies-'))
    fixture.sqlite.exec("INSERT INTO mediaTypes (id,type,name,extensions,createdAt,updatedAt) VALUES (1,'video','Videos','mp4','2026','2026')")
  })
  afterEach(() => {
    closeTestDb(fixture); fs.rmSync(directory, {recursive: true, force: true})
  })

  it('does not treat a card as missing when a verified copy is still readable', async () => {
    const original = file('original.mp4'), copy = file('copy.mp4')
    const card = createMediaRepository(db.drizzle).create({path: original, name: 'Keep', filesize: fs.statSync(original).size, mediaTypeId: 1})
    await attachLocalMediaCopy(db, card.id, copy, new AbortController().signal)
    fs.unlinkSync(original)
    expect(await getMissingMediaStatus(db, {full: true})).toMatchObject({missing: 0, recoverable: 1})
  })

  it('still reports a card missing when the live primary has a dead copy', async () => {
    const original = file('original.mp4'), copy = file('copy.mp4')
    const card = createMediaRepository(db.drizzle).create({path: original, name: 'Keep', filesize: fs.statSync(original).size, mediaTypeId: 1})
    await attachLocalMediaCopy(db, card.id, copy, new AbortController().signal)
    fs.unlinkSync(copy)
    expect(await getMissingMediaStatus(db, {full: true})).toMatchObject({missing: 0})
  })

  it('does not offer a verified copy as a new folder import', async () => {
    const original = file('original.mp4'), copy = file('copy.mp4')
    const card = createMediaRepository(db.drizzle).create({path: original, name: 'Keep', filesize: fs.statSync(original).size, mediaTypeId: 1})
    await attachLocalMediaCopy(db, card.id, copy, new AbortController().signal)
    let hits: Array<{path: string; libraryId: number}> = []
    for await (const event of iterateScanFolderDuplicates(db, {paths: [copy], mediaTypeId: 1})) {
      if (event.type === 'complete' && Array.isArray(event.inLibrary)) hits = event.inLibrary
    }
    expect(hits.some(hit => hit.path === copy && hit.libraryId === card.id)).toBe(true)
  })
})
