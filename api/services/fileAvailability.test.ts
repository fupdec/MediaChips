// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import type {ApiDb} from '../types/db'
import {attachLocalMediaCopy} from './mediaSources/copies'
import {iterateFileAvailability, missingFileFolder} from './fileAvailability'
import type {FileAvailabilityEvent} from '../../shared/fileAvailability'
import {availabilityFileName, availabilityFolderLabel, commonMissingFileFolder} from '../../shared/fileAvailability'

describe('library file availability', () => {
  let fixture: TestDb, db: ApiDb, directory: string

  beforeEach(() => {
    fixture = createTestDb('file-availability')
    db = {...fixture}
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-file-availability-'))
    fixture.sqlite.exec("INSERT INTO mediaTypes (id,type,name,extensions,createdAt,updatedAt) VALUES (1,'video','Videos','mp4','2026','2026')")
  })

  afterEach(() => {
    closeTestDb(fixture)
    fs.rmSync(directory, {recursive: true, force: true})
  })

  const collect = async (options: Parameters<typeof iterateFileAvailability>[1] = {}) => {
    const events: FileAvailabilityEvent[] = []
    for await (const event of iterateFileAvailability(db, options)) events.push(event)
    return events
  }

  it('checks the whole library, respects copies and excludes remote and trashed cards', async () => {
    const repo = createMediaRepository(db.drizzle)
    const present = repo.create({path: path.join(directory, 'present.mp4'), name: 'Present', mediaTypeId: 1})
    fs.writeFileSync(present.path!, 'present')
    const original = path.join(directory, 'original.mp4')
    const copy = path.join(directory, 'copy.mp4')
    fs.writeFileSync(original, 'the same media contents')
    fs.writeFileSync(copy, 'the same media contents')
    const copied = repo.create({path: original, name: 'Copied', filesize: fs.statSync(original).size, mediaTypeId: 1})
    await attachLocalMediaCopy(db, copied.id, copy, new AbortController().signal)
    fs.unlinkSync(original)

    const missing = path.join(directory, 'missing.mp4')
    repo.create({path: missing, name: 'Missing', mediaTypeId: 1})
    const trashed = repo.create({path: path.join(directory, 'trashed.mp4'), name: 'Trashed', mediaTypeId: 1})
    fixture.sqlite.prepare("UPDATE media SET deletedAt = '2026' WHERE id = ?").run(trashed.id)
    repo.create({path: 'gdrive://abcdefghijklmnop123456', name: 'Remote', mediaTypeId: 1})

    const events = await collect()
    expect(events[events.length - 1]).toEqual({
      type: 'complete',
      total: 4,
      processed: 4,
      available: 1,
      availableCopies: 1,
      missing: 1,
      remote: 1,
      folders: [{folder: directory, count: 1, paths: [missing], canRestore: true}],
      folderCount: 1,
      stopped: false,
      restore: {folder: directory},
    })
    expect(repo.findById(copied.id)?.path).toBe(original)
  })

  it('finds a common restore folder across all missing folders, including those beyond the displayed limit', async () => {
    const repo = createMediaRepository(db.drizzle)
    for (let i = 0; i < 101; i++) {
      repo.create({path: `/Volumes/Archive/photos/folder-${i}/a.mp4`, name: `Photo ${i}`, mediaTypeId: 1})
    }
    repo.create({path: '/Volumes/Archive/other/b.mp4', name: 'Other', mediaTypeId: 1})
    const events = await collect({pathExists: async () => false})
    expect(events[events.length - 1]).toMatchObject({
      type: 'complete', folderCount: 102, restore: {folder: '/Volumes/Archive'},
    })
  })

  it('finds common folders on different operating systems', () => {
    const common = (...folders: string[]) => commonMissingFileFolder(folders.map(folder => ({folder, count: 1, paths: [], canRestore: Boolean(folder) && folder !== '/'})))
    expect(common('/media/photos', '/media/photos-old')).toBe('/media')
    expect(common('/media/a', '/media/a')).toBe('/media/a')
    expect(common('/media/a', '/other/b')).toBe('')
    expect(common('C:\\Media\\A', 'C:\\Media\\B', '')).toBe('C:\\Media')
    expect(common('C:\\A', 'C:\\B')).toBe('C:\\')
    expect(common('C:\\A', 'D:\\B')).toBe('')
    expect(common('\\\\server\\share\\a', '\\\\server\\share\\b')).toBe('\\\\server\\share')
    expect(common('', '/')).toBe('')
    expect(availabilityFolderLabel('/Volumes/Archive/photos/A', '/Volumes/Archive')).toEqual({name: 'A', parent: 'photos/'})
    expect(availabilityFolderLabel('/Volumes/Archive', '/Volumes/Archive')).toEqual({name: 'Archive', parent: ''})
    expect(availabilityFileName('/media/book.zip!/page.jpg', '/media')).toBe('book.zip!/page.jpg')
  })

  it('reports an empty library', async () => {
    expect(await collect()).toEqual([expect.objectContaining({type: 'complete', total: 0, processed: 0, stopped: false})])
  })

  it('stops when cancelled', async () => {
    createMediaRepository(db.drizzle).create({path: path.join(directory, 'a.mp4'), name: 'A', mediaTypeId: 1})
    let stop = false
    const events = await collect({
      shouldStop: () => stop,
      pathExists: async () => {
        stop = true
        return false
      },
    })
    expect(events[events.length - 1]).toMatchObject({type: 'complete', processed: 0, missing: 0, stopped: true})
  })

  it('groups files by their original folder', () => {
    expect(missingFileFolder('/Volumes/Archive/a.mp4')).toEqual({folder: '/Volumes/Archive', canRestore: true})
    expect(missingFileFolder('C:\\Media\\a.mp4')).toEqual({folder: 'C:\\Media', canRestore: true})
    expect(missingFileFolder('C:\\a.mp4')).toEqual({folder: 'C:\\', canRestore: true})
    expect(missingFileFolder('/a.mp4')).toEqual({folder: '/', canRestore: false})
    expect(missingFileFolder('/Volumes/Archive/book.zip!/page.jpg')).toEqual({folder: '/Volumes/Archive', canRestore: true})
    expect(missingFileFolder('')).toEqual({folder: '', canRestore: false})
  })
})
