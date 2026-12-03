/**
 * @vitest-environment node
 */
import {createHash} from 'crypto'
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {closeTestDb, createTestDb} from '../db/testUtils/createTestDb'
import {createTagPhotosRepository} from '../db/repositories/tagPhotos'
import type {ApiDb} from '../types/db'

vi.mock('./imageMedia', () => ({
  getImageMetadataFromBuffer: vi.fn(async (buffer: Buffer) => {
    const [width, height] = buffer.toString().split('x').map(Number)
    return width > 0 ? {width, height, orientation: 1} : null
  }),
  processAndSaveImage: vi.fn(async ({outputPath, buffer}: {outputPath: string; buffer: Buffer}) => {
    fs.mkdirSync(path.dirname(outputPath), {recursive: true})
    fs.writeFileSync(outputPath, buffer)
    return outputPath
  }),
}))

// The stored "image" is its own description (`WxH` or `WxH:variant`); equal text gives the same hash,
// different text a far-away one, like a real average hash of two different pictures.
vi.mock('./visualHash', () => ({
  computeAHashHex: vi.fn(async (file: string) =>
    createHash('sha256').update(fs.readFileSync(file)).digest('hex').slice(0, 16)),
}))

import {
  addTagPhoto,
  addTagPhotosFromLibrary,
  copyTagPhotos,
  deleteTagPhoto,
  removeTagPhotoFiles,
  tagPhotoFilePath,
  updateTagPhoto,
} from './tagPhotos'

const b64 = (text: string) => Buffer.from(text).toString('base64')

describe('tag photos service', () => {
  let handle: ReturnType<typeof createTestDb>
  let db: ApiDb
  let dir: string

  beforeEach(() => {
    dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tag-photos-'))
    handle = createTestDb('tag-photos-service')
    handle.sqlite.exec(`INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (1, 'Alice', 7, '2024', '2024')`)
    db = {sqlite: handle.sqlite, drizzle: handle.drizzle, path: dir} as unknown as ApiDb
  })

  afterEach(() => {
    closeTestDb({sqlite: handle.sqlite, dbPath: handle.dbPath})
    fs.rmSync(dir, {recursive: true, force: true})
  })

  it('stores an uploaded image under its photo id and fits its size', async () => {
    const row = await addTagPhoto(db, 1, {image: `data:image/png;base64,${b64('3200x2400')}`})

    expect(row).toMatchObject({tagId: 1, width: 1600, height: 1200, source: 'upload', sortOrder: 0})
    expect(fs.existsSync(tagPhotoFilePath(dir, row.id))).toBe(true)
  })

  it('rejects unknown tags, empty input and unreadable images without leaving rows', async () => {
    await expect(addTagPhoto(db, 99, {image: b64('10x10')})).rejects.toMatchObject({status: 404})
    await expect(addTagPhoto(db, 1, {})).rejects.toMatchObject({status: 400})
    await expect(addTagPhoto(db, 1, {image: b64('garbage')})).rejects.toMatchObject({status: 400})
    expect(createTagPhotosRepository(db.drizzle).countByTagId(1)).toBe(0)
  })

  it('deletes the row and the file', async () => {
    const row = await addTagPhoto(db, 1, {image: b64('10x10')})

    expect(deleteTagPhoto(db, 1, row.id)).toBe(true)
    expect(fs.existsSync(tagPhotoFilePath(dir, row.id))).toBe(false)
    expect(deleteTagPhoto(db, 1, row.id)).toBe(false)
  })

  it('copies photos onto another tag with their own files', async () => {
    handle.sqlite.exec(`INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (2, 'Copy', 7, '2024', '2024')`)
    const first = await addTagPhoto(db, 1, {image: b64('10x20')})
    const second = await addTagPhoto(db, 1, {image: b64('30x40')})

    expect(copyTagPhotos(db, 1, 2)).toBe(2)

    const copies = createTagPhotosRepository(db.drizzle).listByTagId(2)
    expect(copies.map((row) => [row.width, row.height])).toEqual([[10, 20], [30, 40]])
    expect(copies.every((row) => fs.existsSync(tagPhotoFilePath(dir, row.id)))).toBe(true)
    expect(copies.map((row) => row.id)).not.toContain(first.id)
    expect(copies.map((row) => row.id)).not.toContain(second.id)
  })

  it('removes every file of a tag', async () => {
    const a = await addTagPhoto(db, 1, {image: b64('10x10')})
    const b = await addTagPhoto(db, 1, {image: b64('11x11')})

    expect(removeTagPhotoFiles(db, 1)).toBe(2)
    expect(fs.existsSync(tagPhotoFilePath(dir, a.id))).toBe(false)
    expect(fs.existsSync(tagPhotoFilePath(dir, b.id))).toBe(false)
  })

  it('edits favorite, caption and year and ignores bad values', async () => {
    const row = await addTagPhoto(db, 1, {image: b64('10x10')})

    const updated = updateTagPhoto(db, 1, row.id, {favorite: true, caption: '  Cannes ', year: 2019})
    expect(updated).toMatchObject({favorite: true, caption: 'Cannes', year: 2019})

    const cleared = updateTagPhoto(db, 1, row.id, {caption: '', year: 'abc'})
    expect(cleared).toMatchObject({favorite: true, caption: null, year: null})
    expect(updateTagPhoto(db, 2, row.id, {favorite: false})).toBeUndefined()
  })

  it('keeps the details when photos are copied to another tag', async () => {
    handle.sqlite.exec(`INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (2, 'Copy', 7, '2024', '2024')`)
    const attribution = {
      provider: 'openverse' as const, identifier: 'image-id', creator: 'Alice', creatorUrl: null,
      sourceUrl: 'https://example.org/photo', license: 'CC0',
      licenseUrl: 'https://creativecommons.org/publicdomain/zero/1.0/', attribution: 'Alice',
    }
    const row = await addTagPhoto(db, 1, {image: b64('10x10'), caption: 'Hi', year: 2020, favorite: true, attribution})

    copyTagPhotos(db, 1, 2)

    const [copy] = createTagPhotosRepository(db.drizzle).listByTagId(2)
    expect(copy).toMatchObject({caption: 'Hi', year: 2020, favorite: true, attribution})
    expect(row.favorite).toBe(true)
  })

  describe('from the library', () => {
    const insertMedia = (id: number, file: string, type = 'image', deleted: string | null = null) => {
      handle.sqlite.prepare(`INSERT OR IGNORE INTO mediaTypes (id, name, type, createdAt, updatedAt) VALUES (1, 'Images', 'image', '2024', '2024')`).run()
      handle.sqlite.prepare(`INSERT OR IGNORE INTO mediaTypes (id, name, type, createdAt, updatedAt) VALUES (2, 'Videos', 'video', '2024', '2024')`).run()
      handle.sqlite.prepare(`INSERT INTO media (id, path, mediaTypeId, deletedAt, createdAt, updatedAt) VALUES (?, ?, ?, ?, '2024', '2024')`)
        .run(id, file, type === 'image' ? 1 : 2, deleted)
    }
    const write = (name: string, content: string) => {
      const file = path.join(dir, name)
      fs.writeFileSync(file, content)
      return file
    }

    it('copies library images, remembers their source and skips repeats and unusable ones', async () => {
      insertMedia(10, write('a.png', '40x30'))
      insertMedia(11, write('b.mp4', '40x30'), 'video')
      insertMedia(12, path.join(dir, 'missing.png'))
      insertMedia(13, write('c.png', '40x30'), 'image', '2024-01-01')

      const first = await addTagPhotosFromLibrary(db, 1, [10, 11, 12, 13, 99])
      expect(first.added.map((photo) => [photo.sourceMediaId, photo.source])).toEqual([[10, 'library']])
      expect(first.skipped).toBe(4)

      const again = await addTagPhotosFromLibrary(db, 1, [10])
      expect(again.added).toHaveLength(0)
      expect(again.duplicates).toBe(1)
      expect(createTagPhotosRepository(db.drizzle).countByTagId(1)).toBe(1)
    })

    it('rejects an unknown tag', async () => {
      await expect(addTagPhotosFromLibrary(db, 99, [1])).rejects.toMatchObject({status: 404})
    })
  })

  it('rejects the same picture twice and leaves no row or file behind', async () => {
    const first = await addTagPhoto(db, 1, {image: b64('10x10')})
    const folder = path.dirname(tagPhotoFilePath(dir, first.id))

    await expect(addTagPhoto(db, 1, {image: b64('10x10')})).rejects.toMatchObject({status: 422, code: 'duplicate'})

    expect(createTagPhotosRepository(db.drizzle).countByTagId(1)).toBe(1)
    expect(fs.readdirSync(folder)).toEqual([`${first.id}.jpg`])
    await expect(addTagPhoto(db, 1, {image: b64('12x12')})).resolves.toBeTruthy()
  })

  it('compares against photos that were added before hashes existed and stores their hash', async () => {
    const old = await addTagPhoto(db, 1, {image: b64('10x10')})
    createTagPhotosRepository(db.drizzle).setPhash(old.id, null)

    await expect(addTagPhoto(db, 1, {image: b64('10x10')})).rejects.toMatchObject({code: 'duplicate'})

    expect(createTagPhotosRepository(db.drizzle).findById(1, old.id)?.phash).toMatch(/^[0-9a-f]{16}$/)
  })

  it('counts library images that duplicate an existing photo instead of skipping them', async () => {
    await addTagPhoto(db, 1, {image: b64('40x30')})
    handle.sqlite.prepare(`INSERT INTO mediaTypes (id, name, type, createdAt, updatedAt) VALUES (1, 'Images', 'image', '2024', '2024')`).run()
    const file = path.join(dir, 'same.png')
    fs.writeFileSync(file, '40x30')
    handle.sqlite.prepare(`INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES (5, ?, 1, '2024', '2024')`).run(file)

    const result = await addTagPhotosFromLibrary(db, 1, [5])

    expect(result).toMatchObject({duplicates: 1, skipped: 0})
    expect(result.added).toHaveLength(0)
  })
})
