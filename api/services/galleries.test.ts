/**
 * @vitest-environment node
 */
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {closeTestDb, createTestDb} from '../db/testUtils/createTestDb'
import {createGalleriesRepository} from '../db/repositories/galleries'
import type {ApiDb} from '../types/db'
import {applyGalleryTagsToImages, syncGalleries} from './galleries'

describe('galleries', () => {
  let handle: ReturnType<typeof createTestDb>
  let db: ApiDb
  let repo: ReturnType<typeof createGalleriesRepository>

  const addImage = (id: number, path: string, mediaTypeId = 1) =>
    handle.sqlite.prepare(`INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES (?, ?, ?, '2024', '2024')`)
      .run(id, path, mediaTypeId)

  beforeEach(() => {
    handle = createTestDb('galleries')
    db = {sqlite: handle.sqlite, drizzle: handle.drizzle} as unknown as ApiDb
    repo = createGalleriesRepository(handle.drizzle)
    handle.sqlite.exec(`
      INSERT INTO mediaTypes (id, name, type, createdAt, updatedAt) VALUES (1, 'Images', 'image', '2024', '2024'), (2, 'Videos', 'video', '2024', '2024');
      INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (5, 'Alice', 7, '2024', '2024'), (6, 'Bob', 7, '2024', '2024');
    `)
    addImage(1, '/pics/beach/b.jpg')
    addImage(2, '/pics/beach/a.jpg')
    addImage(3, '/pics/single/x.jpg')
    addImage(4, '/pics/set.zip!/01.jpg')
    addImage(5, '/pics/set.zip!/02.jpg')
    addImage(6, '/pics/clips/v1.mp4', 2)
    addImage(7, '/pics/clips/v2.mp4', 2)
  })

  afterEach(() => closeTestDb({sqlite: handle.sqlite, dbPath: handle.dbPath}))

  it('creates folder and zip galleries from images only', () => {
    expect(syncGalleries(db)).toEqual({created: 2, updated: 0, removed: 0, linked: 0})

    const list = repo.list()
    expect(list.map((item) => [item.title, item.kind, item.imageCount]).sort()).toEqual([
      ['beach', 'folder', 2],
      ['set', 'zip', 2],
    ])
    const beach = list.find((item) => item.title === 'beach')!
    expect(beach.coverPath).toBe('/pics/beach/a.jpg')
  })

  it('leaves unchanged galleries alone on a repeated scan', () => {
    syncGalleries(db)
    const before = handle.sqlite.prepare('SELECT galleryId, mediaId, sortOrder FROM galleryImages ORDER BY galleryId, mediaId').all()
    expect(syncGalleries(db)).toEqual({created: 0, updated: 0, removed: 0, linked: 0})
    expect(handle.sqlite.prepare('SELECT galleryId, mediaId, sortOrder FROM galleryImages ORDER BY galleryId, mediaId').all()).toEqual(before)
  })

  it('uses the first image as the cover when none is chosen', () => {
    const manual = repo.create({title: 'picked', kind: 'manual'})
    repo.addImages(manual.id, [5, 2, 4])
    expect(repo.list({kind: 'manual'})[0]).toMatchObject({coverMediaId: 5, coverPath: '/pics/set.zip!/02.jpg', imageCount: 3})
  })

  it('keeps user edits and tags across scans and refreshes the images', () => {
    syncGalleries(db)
    const beach = repo.list().find((item) => item.title === 'beach')!
    repo.update(beach.id, {title: 'Holiday', rating: 4})
    repo.setTags(beach.id, [5])
    addImage(8, '/pics/beach/c.jpg')

    // Only the gallery whose folder changed is rewritten; the zip is untouched.
    expect(syncGalleries(db)).toEqual({created: 0, updated: 1, removed: 0, linked: 0})

    const after = repo.findById(beach.id)!
    expect(after).toMatchObject({title: 'Holiday', rating: 4})
    expect(repo.countImages(beach.id)).toBe(3)
    expect(repo.listTagIds(beach.id)).toEqual([5])
  })

  it('does not bring a hidden gallery back and removes ones that lost their images', () => {
    syncGalleries(db)
    const beach = repo.list().find((item) => item.title === 'beach')!
    repo.update(beach.id, {hidden: true})
    handle.sqlite.exec(`DELETE FROM media WHERE path LIKE '/pics/set.zip%'`)

    expect(syncGalleries(db)).toEqual({created: 0, updated: 0, removed: 1, linked: 0})

    expect(repo.list().map((item) => item.title)).toEqual([])
    expect(repo.list({includeHidden: true}).map((item) => item.title)).toEqual(['beach'])
  })

  it('ignores trashed images', () => {
    handle.sqlite.exec(`UPDATE media SET deletedAt = '2024' WHERE id = 1`)

    syncGalleries(db)

    expect(repo.list().map((item) => item.title)).toEqual(['set'])
  })

  it('filters by tag and title and keeps manual galleries apart from scans', () => {
    syncGalleries(db)
    const manual = repo.create({title: 'Best of', kind: 'manual'})
    repo.addImages(manual.id, [1, 4, 4, 999])
    repo.setTags(manual.id, [5, 6, 404])

    expect(repo.listImages(manual.id).map((row) => row.mediaId)).toEqual([1, 4])
    expect(repo.listTagIds(manual.id).sort()).toEqual([5, 6])
    expect(repo.list({tagId: 5}).map((item) => item.title)).toEqual(['Best of'])
    expect(repo.list({q: 'bea'}).map((item) => item.title)).toEqual(['beach'])
    expect(repo.count({tagId: 6})).toBe(1)

    syncGalleries(db)
    expect(repo.findById(manual.id)).toBeTruthy()
    expect(repo.countImages(manual.id)).toBe(2)
  })

  it('sorts by title, rating, image count and date and filters favorites', () => {
    const a = repo.create({title: 'Beta', kind: 'manual', date: '2020-01-01'})
    const b = repo.create({title: 'alpha', kind: 'manual', date: '2022-05-05'})
    const c = repo.create({title: 'Gamma', kind: 'manual'})
    repo.update(a.id, {rating: 5, favorite: true})
    repo.addImages(b.id, [1, 2, 3])
    repo.addImages(a.id, [1])
    const titles = (sort: Parameters<typeof repo.list>[0]) => repo.list(sort).map((item) => item.title)

    expect(titles({sort: 'title'})).toEqual(['alpha', 'Beta', 'Gamma'])
    expect(titles({sort: 'rating'})[0]).toBe('Beta')
    expect(titles({sort: 'images'})).toEqual(['alpha', 'Beta', 'Gamma'])
    expect(titles({sort: 'date'})).toEqual(['alpha', 'Beta', 'Gamma'])
    expect(titles({favorite: true})).toEqual(['Beta'])
    expect(titles({kind: 'manual'}).sort()).toEqual(['Beta', 'Gamma', 'alpha'])
    expect(titles({kind: 'folder'})).toEqual([])
    expect(repo.count({favorite: true})).toBe(1)
    void c
  })

  it('lists library images for the picker, skipping videos and the trash', () => {
    handle.sqlite.exec(`UPDATE media SET deletedAt = '2024' WHERE id = 3`)

    const all = repo.listImageMedia()
    expect(all.total).toBe(4)
    expect(all.items.map((item) => item.id)).toEqual([5, 4, 2, 1])
    expect(repo.listImageMedia({q: 'beach'}).items.map((item) => item.id)).toEqual([2, 1])
    expect(repo.listImageMedia({q: 'set.zip', limit: 1, offset: 1}).items.map((item) => item.id)).toEqual([4])
    expect(repo.listImageMedia({q: '%'}).total).toBe(0)
  })

  it('lists the library images that carry a tag, skipping videos and the trash', () => {
    handle.sqlite.exec(`
      INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (1, 5, 7), (2, 5, 7), (3, 5, 7), (6, 5, 7), (4, 6, 7);
      UPDATE media SET deletedAt = '2024' WHERE id = 3;
    `)

    expect(repo.listImageMediaIdsByTag(5)).toEqual([2, 1])
    expect(repo.listImageMediaIdsByTag(6)).toEqual([4])
    expect(repo.listImageMediaIdsByTag(99)).toEqual([])
  })

  describe('performer detection', () => {
    beforeEach(() => {
      handle.sqlite.exec(`
        INSERT INTO meta (id, name, type, categoryKind, createdAt, updatedAt) VALUES
          (7, 'Performers', 'array', 'person', '2024', '2024'),
          (8, 'Scenes', 'array', 'generic', '2024', '2024');
        INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (9, 'Outdoor', 8, '2024', '2024'), (10, 'Folder girl', 7, '2024', '2024');
      `)
    })

    it('links a performer who is on most images, never a generic tag or a rare match', () => {
      handle.sqlite.exec(`
        INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
          (1, 5, 7), (2, 5, 7), (1, 9, 8), (2, 9, 8),
          (4, 6, 7);
      `)
      addImage(20, '/pics/many/1.jpg')
      addImage(21, '/pics/many/2.jpg')
      addImage(22, '/pics/many/3.jpg')
      addImage(23, '/pics/many/4.jpg')
      addImage(24, '/pics/many/5.jpg')
      handle.sqlite.exec(`
        INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (20, 5, 7), (21, 5, 7), (22, 5, 7), (23, 5, 7), (24, 6, 7), (20, 6, 7);
      `)

      expect(syncGalleries(db)).toMatchObject({created: 3, linked: 2})

      const beach = repo.list().find((item) => item.title === 'beach')!
      const zip = repo.list().find((item) => item.title === 'set')!
      const many = repo.list().find((item) => item.title === 'many')!
      expect(beach.tagIds).toEqual([5])
      expect(zip.tagIds).toEqual([])
      // 4 of 5 images is 80%: enough. 2 of 5 is not.
      expect(many.tagIds).toEqual([5])
    })

    it('links performers set on the folder or a folder above it', () => {
      handle.sqlite.exec(`
        INSERT INTO folderPaths (id, path, createdAt, updatedAt) VALUES (1, '\\pics\\beach', '2024', '2024');
        INSERT INTO folderPaths (id, path, createdAt, updatedAt) VALUES (2, '/pics', '2024', '2024');
        INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (1, 10, 7), (2, 5, 7);
      `)

      syncGalleries(db)

      expect(repo.list().find((item) => item.title === 'beach')!.tagIds.sort((a, b) => a - b)).toEqual([5, 10])
      expect(repo.list().find((item) => item.title === 'single')).toBeUndefined()
    })

    it('does not bring back a removed performer unless asked, and then only for untagged galleries', () => {
      handle.sqlite.exec(`INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (1, 5, 7), (2, 5, 7)`)
      syncGalleries(db)
      const beach = repo.list().find((item) => item.title === 'beach')!
      repo.setTags(beach.id, [])

      expect(syncGalleries(db)).toMatchObject({linked: 0})
      expect(repo.listTagIds(beach.id)).toEqual([])

      expect(syncGalleries(db, {detect: 'untagged'})).toMatchObject({linked: 1})
      expect(repo.listTagIds(beach.id)).toEqual([5])

      repo.setTags(beach.id, [6])
      expect(syncGalleries(db, {detect: 'untagged'})).toMatchObject({linked: 0})
      expect(repo.listTagIds(beach.id)).toEqual([6])
    })
  })

  it('reorders images of a gallery: listed first, the rest keep their order, strangers are ignored', () => {
    const gallery = repo.create({title: 'G', kind: 'manual'})
    repo.addImages(gallery.id, [1, 2, 3, 4, 5])
    const order = () => repo.listImages(gallery.id).map((row) => row.mediaId)

    repo.reorderImages(gallery.id, [4, 99, 2, 4])
    expect(order()).toEqual([4, 2, 1, 3, 5])

    repo.reorderImages(gallery.id, [5])
    expect(order()).toEqual([5, 4, 2, 1, 3])
    // The cover follows the gallery, not the order.
    expect(repo.findById(gallery.id)?.coverMediaId).toBeNull()
  })

  it('gives gallery images the gallery tags without duplicating or removing anything', () => {
    handle.sqlite.exec(`INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (1, 5, 7), (1, 9, 8)`)
    const gallery = repo.create({title: 'G', kind: 'manual'})
    repo.addImages(gallery.id, [1, 2, 3])
    repo.setTags(gallery.id, [5, 6])

    expect(applyGalleryTagsToImages(db, gallery.id)).toEqual({tagged: 3})

    const rows = handle.sqlite.prepare('SELECT mediaId, tagId FROM tagsInMedia ORDER BY mediaId, tagId').all()
    expect(rows).toEqual([
      {mediaId: 1, tagId: 5}, {mediaId: 1, tagId: 6}, {mediaId: 1, tagId: 9},
      {mediaId: 2, tagId: 5}, {mediaId: 2, tagId: 6},
      {mediaId: 3, tagId: 5}, {mediaId: 3, tagId: 6},
    ])
    // Repeating adds nothing.
    expect(applyGalleryTagsToImages(db, gallery.id)).toEqual({tagged: 0})
  })

  it('can tag only some images and ignores images outside the gallery', () => {
    const gallery = repo.create({title: 'G', kind: 'manual'})
    repo.addImages(gallery.id, [1, 2])
    repo.setTags(gallery.id, [5])

    expect(applyGalleryTagsToImages(db, gallery.id, [2, 3])).toEqual({tagged: 1})
    expect(handle.sqlite.prepare('SELECT mediaId FROM tagsInMedia').all()).toEqual([{mediaId: 2}])
    expect(applyGalleryTagsToImages(db, repo.create({title: 'No tags', kind: 'manual'}).id)).toEqual({tagged: 0})
  })

  it('removes images with their media and tag links with the gallery', () => {
    const gallery = repo.create({title: 'G', kind: 'manual'})
    repo.addImages(gallery.id, [1, 2])
    repo.setTags(gallery.id, [5])

    handle.sqlite.exec('DELETE FROM media WHERE id = 1')
    expect(repo.listImages(gallery.id).map((row) => row.mediaId)).toEqual([2])

    repo.delete(gallery.id)
    expect(repo.listTagIds(gallery.id)).toEqual([])
    expect(repo.countImages(gallery.id)).toBe(0)
  })

  it('moves a tag\'s galleries onto another tag', () => {
    const gallery = repo.create({title: 'G', kind: 'manual'})
    repo.setTags(gallery.id, [5])

    repo.moveTag(5, 6, 7)

    expect(repo.listTagIds(gallery.id)).toEqual([6])
  })
})
