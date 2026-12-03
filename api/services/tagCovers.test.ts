/**
 * @vitest-environment node
 */
import {createHash} from 'crypto'
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {closeTestDb, createTestDb} from '../db/testUtils/createTestDb'
import {createTagImageSlotsRepository} from '../db/repositories/tagImageSlots'
import {createTagPhotosRepository} from '../db/repositories/tagPhotos'
import type {ApiDb} from '../types/db'

const crops: Array<{rect: unknown; size: unknown}> = []

vi.mock('./imageMedia', () => ({
  getImageMetadataFromBuffer: vi.fn(async (buffer: Buffer) => {
    const [width, height] = buffer.toString().split('x').map((part) => Number.parseInt(part, 10))
    return width > 0 ? {width, height, orientation: 1} : null
  }),
  processAndSaveImage: vi.fn(async ({outputPath, buffer}: {outputPath: string; buffer: Buffer}) => {
    fs.mkdirSync(path.dirname(outputPath), {recursive: true})
    fs.writeFileSync(outputPath, buffer)
    return outputPath
  }),
  cropAndSaveImage: vi.fn(async ({outputPath, rect, size}: {outputPath: string; rect: unknown; size: unknown}) => {
    crops.push({rect, size})
    fs.mkdirSync(path.dirname(outputPath), {recursive: true})
    fs.writeFileSync(outputPath, 'rendered')
    return outputPath
  }),
}))

vi.mock('./visualHash', () => ({
  computeAHashHex: vi.fn(async (file: string) =>
    createHash('sha256').update(fs.readFileSync(file)).digest('hex').slice(0, 16)),
}))

import {clearTagImageSlot, rerenderCategorySlots, setTagImageFromPhoto, setTagImageFromSource, tagImageSlotFilePath} from './tagCovers'
import {migrateTagSlotsToPhotos} from './tagSlotMigration'
import {copyTagPhotos, deleteTagPhoto} from './tagPhotos'

const b64 = (text: string) => Buffer.from(text).toString('base64')

describe('tag covers', () => {
  let handle: ReturnType<typeof createTestDb>
  let db: ApiDb
  let dir: string

  beforeEach(() => {
    crops.length = 0
    dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tag-covers-'))
    handle = createTestDb('tag-covers')
    handle.sqlite.exec(`
      INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (1, 'Alice', 7, '2024', '2024'), (2, 'Bob', 7, '2024', '2024');
      UPDATE meta SET imageAspectRatio = 0.5 WHERE id = 7;
    `)
    handle.sqlite.exec(`INSERT OR IGNORE INTO meta (id, name, imageAspectRatio, createdAt, updatedAt) VALUES (7, 'People', 0.5, '2024', '2024')`)
    db = {sqlite: handle.sqlite, drizzle: handle.drizzle, path: dir} as unknown as ApiDb
  })

  afterEach(() => {
    closeTestDb({sqlite: handle.sqlite, dbPath: handle.dbPath})
    fs.rmSync(dir, {recursive: true, force: true})
  })

  it('renders the main image from a photo in the shape of the category', async () => {
    const {photoId} = await setTagImageFromSource(db, 1, 'main', {image: b64('1000x1000')})
    const info = createTagImageSlotsRepository(db.drizzle).find(1, 'main')

    expect(info).toMatchObject({photoId, cropX: null})
    expect(fs.existsSync(tagImageSlotFilePath(dir, 7, 1, 'main'))).toBe(true)
    expect(crops[0]).toEqual({rect: {x: 250, y: 0, w: 500, h: 1000}, size: {width: 600, height: 1200}})
  })

  it('uses a hand-made crop and renders the avatar square', async () => {
    const {photoId} = await setTagImageFromSource(db, 1, 'main', {image: b64('1000x1000')})
    await setTagImageFromPhoto(db, 1, 'avatar', photoId, {x: 0, y: 0, w: 0.5, h: 0.5})

    expect(crops[1]).toEqual({rect: {x: 0, y: 0, w: 500, h: 500}, size: {width: 320, height: 320}})
    expect(createTagImageSlotsRepository(db.drizzle).find(1, 'avatar')).toMatchObject({cropW: 0.5})
  })

  it('reuses a picture that already is a photo instead of failing', async () => {
    const first = await setTagImageFromSource(db, 1, 'main', {image: b64('800x800')})
    const second = await setTagImageFromSource(db, 1, 'avatar', {image: b64('800x800')})

    expect(second).toMatchObject({photoId: first.photoId, created: false})
    expect(createTagPhotosRepository(db.drizzle).countByTagId(1)).toBe(1)
  })

  it('rejects photos of other tags', async () => {
    const {photoId} = await setTagImageFromSource(db, 1, 'main', {image: b64('800x800')})
    await expect(setTagImageFromPhoto(db, 2, 'main', photoId)).rejects.toMatchObject({status: 404})
  })

  it('keeps the rendered image when its photo is deleted', async () => {
    const {photoId} = await setTagImageFromSource(db, 1, 'main', {image: b64('800x800')})
    deleteTagPhoto(db, 1, photoId)

    expect(createTagImageSlotsRepository(db.drizzle).find(1, 'main')).toMatchObject({photoId: null})
    expect(fs.existsSync(tagImageSlotFilePath(dir, 7, 1, 'main'))).toBe(true)
  })

  it('clears a slot with its file', async () => {
    await setTagImageFromSource(db, 1, 'main', {image: b64('800x800')})
    clearTagImageSlot(db, 1, 'main')

    expect(createTagImageSlotsRepository(db.drizzle).find(1, 'main')).toBeUndefined()
    expect(fs.existsSync(tagImageSlotFilePath(dir, 7, 1, 'main'))).toBe(false)
  })

  it('renders covers again after the card shape changed', async () => {
    await setTagImageFromSource(db, 1, 'main', {image: b64('1000x1000')})
    handle.sqlite.exec('UPDATE meta SET imageAspectRatio = 1 WHERE id = 7')
    crops.length = 0

    expect(await rerenderCategorySlots(db, 7)).toBe(1)
    expect(crops[0]).toEqual({rect: {x: 0, y: 0, w: 1000, h: 1000}, size: {width: 600, height: 600}})
  })

  it('points the copy of a tag at the copied photos', async () => {
    const {photoId} = await setTagImageFromSource(db, 1, 'main', {image: b64('800x800')}, {x: 0, y: 0, w: 0.5, h: 0.5})
    copyTagPhotos(db, 1, 2)

    const copy = createTagImageSlotsRepository(db.drizzle).find(2, 'main')
    expect(copy?.photoId).toBeTruthy()
    expect(copy?.photoId).not.toBe(photoId)
    expect(copy?.cropW).toBe(0.5)
  })
})

describe('moving old tag images to photos', () => {
  let handle: ReturnType<typeof createTestDb>
  let db: ApiDb
  let dir: string
  const metaDir = () => path.join(dir, 'meta', '7')
  const write = (name: string, text: string) => {
    fs.mkdirSync(metaDir(), {recursive: true})
    fs.writeFileSync(path.join(metaDir(), name), text)
  }

  beforeEach(() => {
    dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tag-slots-'))
    handle = createTestDb('tag-slots')
    handle.sqlite.exec(`
      INSERT OR IGNORE INTO meta (id, name, imageAspectRatio, createdAt, updatedAt) VALUES (7, 'People', 1, '2024', '2024');
      INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (1, 'Alice', 7, '2024', '2024');
    `)
    db = {sqlite: handle.sqlite, drizzle: handle.drizzle, path: dir} as unknown as ApiDb
  })

  afterEach(() => {
    closeTestDb({sqlite: handle.sqlite, dbPath: handle.dbPath})
    fs.rmSync(dir, {recursive: true, force: true})
  })

  it('makes photos of alt and extra images, links main and keeps the order', async () => {
    write('1_main.jpg', '600x900:a')
    write('1_alt.jpg', '600x900:b')
    write('1_custom2.jpg', '600x900:c')
    write('1_avatar.jpg', '320x320')

    const result = await migrateTagSlotsToPhotos(db)
    const photos = createTagPhotosRepository(db.drizzle).listByTagId(1)

    expect(result).toMatchObject({tags: 1, imported: 3, matched: 0, removed: 2, failed: 0})
    expect(photos).toHaveLength(3)
    expect(photos.every((photo) => photo.source === 'import')).toBe(true)
    expect(createTagImageSlotsRepository(db.drizzle).find(1, 'main')?.photoId).toBe(photos[0].id)
    // main is the first photo, then alt, then custom2
    expect(fs.readFileSync(path.join(dir, 'media/tag-photos', `${photos[1].id}.jpg`), 'utf8')).toBe('600x900:b')
    expect(fs.existsSync(path.join(metaDir(), '1_alt.jpg'))).toBe(false)
    expect(fs.existsSync(path.join(metaDir(), '1_custom2.jpg'))).toBe(false)
    // never deleted: set aside next to the folder
    expect(fs.readFileSync(path.join(metaDir(), '.migrated', '1_alt.jpg'), 'utf8')).toBe('600x900:b')
    expect(fs.readFileSync(path.join(metaDir(), '.migrated', '1_custom2.jpg'), 'utf8')).toBe('600x900:c')
    // the rendered cover and the avatar are left alone
    expect(fs.existsSync(path.join(metaDir(), '1_main.jpg'))).toBe(true)
    expect(fs.existsSync(path.join(metaDir(), '1_avatar.jpg'))).toBe(true)
  })

  it('does not create a photo twice and can run again', async () => {
    write('1_main.jpg', '600x900:a')
    write('1_alt.jpg', '600x900:a')

    const first = await migrateTagSlotsToPhotos(db)
    const second = await migrateTagSlotsToPhotos(db)

    expect(first).toMatchObject({imported: 1, matched: 1})
    expect(second).toMatchObject({tags: 0, imported: 0})
    expect(createTagPhotosRepository(db.drizzle).countByTagId(1)).toBe(1)
  })

  it('does not treat a photo whose file is missing as a copy (crash during an earlier run)', async () => {
    write('1_alt.jpg', '600x900:b')
    // An earlier run died after saving the row but before its file was written.
    const hash = createHash('sha256').update('600x900:b').digest('hex').slice(0, 16)
    const orphan = createTagPhotosRepository(db.drizzle).insert({tagId: 1, source: 'import', width: 600, height: 900, phash: hash})

    const result = await migrateTagSlotsToPhotos(db)

    expect(result).toMatchObject({imported: 1, matched: 0, removed: 1, failed: 0})
    const photos = createTagPhotosRepository(db.drizzle).listByTagId(1).filter((photo) => photo.id !== orphan.id)
    expect(fs.readFileSync(path.join(dir, 'media/tag-photos', `${photos[0].id}.jpg`), 'utf8')).toBe('600x900:b')
    expect(fs.readFileSync(path.join(metaDir(), '.migrated', '1_alt.jpg'), 'utf8')).toBe('600x900:b')
  })

  it('keeps an earlier set-aside file of the same name', async () => {
    fs.mkdirSync(path.join(metaDir(), '.migrated'), {recursive: true})
    fs.writeFileSync(path.join(metaDir(), '.migrated', '1_alt.jpg'), 'older')
    write('1_alt.jpg', '600x900:b')

    await migrateTagSlotsToPhotos(db)

    const kept = fs.readdirSync(path.join(metaDir(), '.migrated')).map((name) => fs.readFileSync(path.join(metaDir(), '.migrated', name), 'utf8'))
    expect(kept.sort()).toEqual(['600x900:b', 'older'])
  })

  it('leaves the old file in place when it cannot be read as an image', async () => {
    write('1_alt.jpg', 'garbage')

    const result = await migrateTagSlotsToPhotos(db)

    expect(result).toMatchObject({failed: 1, removed: 0})
    expect(fs.existsSync(path.join(metaDir(), '1_alt.jpg'))).toBe(true)
    expect(createTagPhotosRepository(db.drizzle).countByTagId(1)).toBe(0)
  })

  it('can be limited to one tag', async () => {
    handle.sqlite.exec(`INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (2, 'Bob', 7, '2024', '2024')`)
    write('1_alt.jpg', '600x900:a')
    write('2_alt.jpg', '600x900:b')

    await migrateTagSlotsToPhotos(db, 2)

    expect(createTagPhotosRepository(db.drizzle).countByTagId(1)).toBe(0)
    expect(createTagPhotosRepository(db.drizzle).countByTagId(2)).toBe(1)
  })
})
