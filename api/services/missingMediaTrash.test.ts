// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import type {ApiDb} from '../types/db'
import {iterateFileAvailability} from './fileAvailability'
import {iterateMissingMediaSearch} from './missingMediaFinder'
import {getMissingMediaCardStatus, restoreMissingMedia, trashMissingMedia} from './missingMediaTrash'
import {createDisconnectedDriveLookup, missingMediaLibraryToken} from './missingMediaVolumes'
import {applyMediaRelinks} from './mediaRelink'
import {attachLocalMediaCopy} from './mediaSources/copies'
import {softDeleteMedia} from './mediaTrash'
import {withMissingMediaCards, type FileAvailabilityReport} from '../../shared/fileAvailability'

describe('missing media cleanup', () => {
  let fixture: TestDb
  let db: ApiDb
  let directory: string

  beforeEach(() => {
    fixture = createTestDb('missing-media-trash')
    db = {...fixture}
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-missing-trash-'))
    fixture.sqlite.exec("INSERT INTO mediaTypes (id,type,name,extensions,createdAt,updatedAt) VALUES (1,'video','Videos','mp4','2026','2026')")
  })

  afterEach(() => {
    closeTestDb(fixture)
    fs.rmSync(directory, {recursive: true, force: true})
  })

  const add = (filePath: string) => {
    const card = createMediaRepository(db.drizzle).create({
      path: filePath, name: path.basename(filePath), mediaTypeId: 1,
    })
    fixture.sqlite.prepare('UPDATE media SET rating = 4 WHERE id = ?').run(card.id)
    return card
  }
  const row = (id: number) => fixture.sqlite.prepare(
    'SELECT path, deletedAt, trashPurgeFile, rating FROM media WHERE id = ?',
  ).get(id) as {path: string; deletedAt: string | null; trashPurgeFile: number; rating: number}
  const library = () => missingMediaLibraryToken(db)

  it('reports every missing card and distinguishes disconnected drives', async () => {
    const local = Array.from({length: 7}, (_, i) => add(path.join(directory, `missing-${i}.mp4`)))
    const offline = add('/Volumes/MediaChipsTestOffline/a.mp4')
    const connected = add('/Volumes/MediaChipsTestOnline/b.mp4')
    const probe = async (root: string) => root !== '/Volumes/MediaChipsTestOffline'
    let report: FileAvailabilityReport | undefined
    for await (const event of iterateFileAvailability(db, {
      includeCards: true,
      pathExists: async () => false,
      disconnectedDrive: createDisconnectedDriveLookup(db, probe),
    })) {
      if (event.type === 'complete') report = event
      if (event.type === 'progress') expect(event).not.toHaveProperty('missingCards')
    }
    expect(report?.missingCards).toHaveLength(9)
    expect(report?.missingCards).toContainEqual({
      id: offline.id, path: offline.path, disconnectedDrive: '/Volumes/MediaChipsTestOffline',
    })
    expect(report?.missingCards).toContainEqual({id: connected.id, path: connected.path})
    expect(report?.disconnectedDrives).toEqual([{drive: '/Volumes/MediaChipsTestOffline', count: 1}])
    expect(report?.library).toBe(library())

    const updated = withMissingMediaCards(report!, report!.missingCards!.filter(card => card.id !== offline.id))
    expect(updated.missing).toBe(8)
    expect(updated.disconnectedDrives).toEqual([])
    expect(updated.missingCards?.map(card => card.id)).toEqual([...local.map(card => card.id), connected.id])
  })

  it('includes missing cards in the relocation search when requested', async () => {
    const missing = add(path.join(directory, 'missing.mp4'))
    const events: Array<{type: string}> = []
    for await (const event of iterateMissingMediaSearch(db, {
      folders: [directory], originalFolder: directory, includeMissingCards: true,
    })) events.push(event)
    expect(events).toContainEqual({
      type: 'missing',
      cards: [{id: missing.id, path: missing.path}],
      disconnectedDrives: [],
      library: library(),
    })
  })

  it('moves selected missing cards to Trash and restores their metadata', async () => {
    const first = add(path.join(directory, 'first.mp4'))
    const second = add(path.join(directory, 'second.mp4'))
    fixture.sqlite.prepare('INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?, 10, 20)').run(first.id)
    fixture.sqlite.prepare("INSERT INTO marks (mediaId, type, time) VALUES (?, 'bookmark', 20)").run(first.id)

    const result = await trashMissingMedia(db, {library: library(), items: [{id: first.id, path: first.path!}]})
    expect(result.trashed.map(item => item.id)).toEqual([first.id])
    expect(row(first.id).deletedAt).toBeTruthy()
    expect(row(first.id).trashPurgeFile).toBe(0)
    expect(row(second.id).deletedAt).toBeNull()

    expect(restoreMissingMedia(db, {library: library(), items: result.trashed})).toEqual({restoredIds: [first.id]})
    expect(row(first.id)).toMatchObject({path: first.path, deletedAt: null, rating: 4})
    expect(fixture.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId = ?').all(first.id)).toEqual([{tagId: 10}])
    expect(fixture.sqlite.prepare('SELECT time FROM marks WHERE mediaId = ?').all(first.id)).toEqual([{time: 20}])
  })

  it('keeps cards whose files returned, whose copies exist, or whose paths changed', async () => {
    const returned = add(path.join(directory, 'returned.mp4'))
    fs.writeFileSync(returned.path!, 'returned')
    const changed = add(path.join(directory, 'changed.mp4'))
    const original = path.join(directory, 'original.mp4')
    const copy = path.join(directory, 'copy.mp4')
    fs.writeFileSync(original, 'same contents')
    fs.writeFileSync(copy, 'same contents')
    const copied = createMediaRepository(db.drizzle).create({
      path: original, name: 'Copied', filesize: fs.statSync(original).size, mediaTypeId: 1,
    })
    await attachLocalMediaCopy(db, copied.id, copy, new AbortController().signal)
    fs.unlinkSync(original)

    const result = await trashMissingMedia(db, {
      library: library(),
      items: [
        {id: returned.id, path: returned.path!},
        {id: changed.id, path: path.join(directory, 'old.mp4')},
        {id: copied.id, path: original},
      ],
    })
    expect(result.trashed).toEqual([])
    expect(result.skipped).toHaveLength(3)
    for (const id of [returned.id, changed.id, copied.id]) expect(row(id).deletedAt).toBeNull()
    expect(fs.existsSync(returned.path!)).toBe(true)
  })

  it('requires confirmation before trashing cards on a disconnected drive', async () => {
    const drive = '/Volumes/MediaChipsTestOffline'
    const card = add(`${drive}/movie.mp4`)
    const options = {
      disconnectedDrive: createDisconnectedDriveLookup(db, async () => false),
    }
    expect(await getMissingMediaCardStatus(db, card.id, card.path!, options)).toMatchObject({
      state: 'missing', disconnectedDrive: drive,
    })
    const input = {library: library(), items: [{id: card.id, path: card.path!}]}
    const skipped = await trashMissingMedia(db, input, options)
    expect(skipped.trashed).toEqual([])
    expect(skipped.skipped).toEqual([{id: card.id, path: card.path, disconnectedDrive: drive}])

    const confirmed = await trashMissingMedia(db, {...input, confirmedDrives: [drive]}, options)
    expect(confirmed.trashed.map(item => item.id)).toEqual([card.id])

    const local = add(path.join(directory, 'local.mp4'))
    expect((await getMissingMediaCardStatus(db, local.id, local.path!)).disconnectedDrive).toBeUndefined()
  })

  it('rejects operations from another library and does not undo a later deletion', async () => {
    const card = add(path.join(directory, 'missing.mp4'))
    await expect(trashMissingMedia(db, {
      library: 'another-library', items: [{id: card.id, path: card.path!}],
    })).rejects.toMatchObject({status: 409})
    expect(row(card.id).deletedAt).toBeNull()

    const result = await trashMissingMedia(db, {library: library(), items: [{id: card.id, path: card.path!}]})
    expect(() => restoreMissingMedia(db, {library: 'another-library', items: result.trashed})).toThrow()
    restoreMissingMedia(db, {library: library(), items: result.trashed})
    softDeleteMedia(db, card.id)
    fixture.sqlite.prepare("UPDATE media SET deletedAt = '2030-01-01T00:00:00.000Z' WHERE id = ?").run(card.id)
    expect(restoreMissingMedia(db, {library: library(), items: result.trashed})).toEqual({restoredIds: []})
    expect(row(card.id).deletedAt).toBeTruthy()
  })

  it('preserves tags, rating and markers when linking a moved file', async () => {
    const oldPath = path.join(directory, 'old.mp4')
    const newPath = path.join(directory, 'new.mp4')
    fs.writeFileSync(oldPath, 'video contents')
    const card = add(oldPath)
    fixture.sqlite.prepare('INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?, 10, 20)').run(card.id)
    fixture.sqlite.prepare("INSERT INTO marks (mediaId, type, time) VALUES (?, 'bookmark', 20)").run(card.id)
    fs.renameSync(oldPath, newPath)

    expect((await getMissingMediaCardStatus(db, card.id, oldPath)).state).toBe('missing')
    await applyMediaRelinks(db, [{id: card.id, oldPath, newPath, confirmedOriginal: true}])
    expect(row(card.id)).toMatchObject({path: newPath, rating: 4, deletedAt: null})
    expect(fixture.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId = ?').all(card.id)).toEqual([{tagId: 10}])
    expect(fixture.sqlite.prepare('SELECT time FROM marks WHERE mediaId = ?').all(card.id)).toEqual([{time: 20}])
    expect((await getMissingMediaCardStatus(db, card.id, oldPath)).state).toBe('changed')
  })
})
