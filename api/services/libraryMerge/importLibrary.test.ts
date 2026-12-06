/**
 * @vitest-environment node
 */
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import fs from 'fs'
import os from 'os'
import path from 'path'
import {closeDrizzleClient, createDrizzleClient} from '../../db/client'
import {bootstrapDatabase} from '../../db/migrationRunner'
import {createMediaRepository} from '../../db/repositories/media'
import {createMediaTypesRepository} from '../../db/repositories/mediaTypes'
import {createMetaRepository} from '../../db/repositories/meta'
import {createTagsRepository} from '../../db/repositories/tags'
import {createTagsInMediaRepository} from '../../db/repositories/tagsInMedia'
import {createMarksRepository} from '../../db/repositories/marks'
import {playlists} from '../../db/schema/playlists'
import {mediaInPlaylists} from '../../db/schema/mediaInPlaylists'
import {nowIso} from '../../db/utils/timestamps'
import type {ApiDb} from '../../types/db'
import {importLibraryIntoActive} from './importLibrary'

async function bootstrapLibrary(root: string, id: string) {
  const dir = path.join(root, id)
  fs.mkdirSync(dir, {recursive: true})
  const dbPath = path.join(dir, 'db.sqlite')
  await bootstrapDatabase(dbPath)
  const conn = createDrizzleClient(dbPath)
  return {dir, dbPath, conn}
}

describe('importLibraryIntoActive', () => {
  let root: string
  let source: Awaited<ReturnType<typeof bootstrapLibrary>>
  let target: Awaited<ReturnType<typeof bootstrapLibrary>>
  let targetDb: ApiDb

  beforeEach(async () => {
    root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-library-merge-'))
    source = await bootstrapLibrary(root, 'source')
    target = await bootstrapLibrary(root, 'target')
    targetDb = {
      path: target.dir,
      path_databases: root,
      config: {id: 'target', name: 'Target', active: true},
      drizzle: target.conn.drizzle,
      sqlite: target.conn.sqlite,
    }
  })

  afterEach(() => {
    closeDrizzleClient(source.conn)
    closeDrizzleClient(target.conn)
    fs.rmSync(root, {recursive: true, force: true})
  })

  function seedSharedMetaAndTag(conn: ReturnType<typeof createDrizzleClient>, tagName: string) {
    const metaRepo = createMetaRepository(conn.drizzle)
    const tagsRepo = createTagsRepository(conn.drizzle, conn.sqlite)
    const mediaTypes = createMediaTypesRepository(conn.drizzle).findByType('video')
    const meta = metaRepo.create({
      type: 'array',
      name: 'Performers',
      favorite: true,
    })
    const [tag] = tagsRepo.bulkCreate([{name: tagName, metaId: meta.id}])
    return {meta, tag, videoTypeId: mediaTypes?.id ?? null}
  }

  it('enriches matched media and creates missing media with tags/playlists/marks', async () => {
    const sourceSeed = seedSharedMetaAndTag(source.conn, 'Alice')
    const targetSeed = seedSharedMetaAndTag(target.conn, 'Alice')

    const sourceMedia = createMediaRepository(source.conn.drizzle)
    const targetMedia = createMediaRepository(target.conn.drizzle)
    const stamp = nowIso()

    // Shared path media in both DBs
    const sharedSource = source.conn.drizzle.insert(
      (await import('../../db/schema/media')).media,
    ).values({
      path: '/videos/shared.mp4',
      basename: 'shared.mp4',
      name: 'shared',
      ext: 'mp4',
      filesize: 100,
      oshash: 'hash-shared',
      mediaTypeId: sourceSeed.videoTypeId,
      createdAt: stamp,
      updatedAt: stamp,
    }).returning().get()

    const sharedTarget = target.conn.drizzle.insert(
      (await import('../../db/schema/media')).media,
    ).values({
      path: '/videos/shared.mp4',
      basename: 'shared.mp4',
      name: 'shared',
      ext: 'mp4',
      filesize: 100,
      mediaTypeId: targetSeed.videoTypeId,
      createdAt: stamp,
      updatedAt: stamp,
    }).returning().get()

    createTagsInMediaRepository(source.conn.drizzle).bulkCreate([{
      mediaId: sharedSource.id,
      tagId: sourceSeed.tag.id,
      metaId: sourceSeed.meta.id,
    }])

    createMarksRepository(source.conn.drizzle).bulkCreate([{
      type: 'bookmark',
      text: 'Intro',
      time: 12,
      end: null,
      tagId: sourceSeed.tag.id,
      mediaId: sharedSource.id,
    }])

    // Media only in source → should be created
    const onlySource = source.conn.drizzle.insert(
      (await import('../../db/schema/media')).media,
    ).values({
      path: '/videos/only-source.mp4',
      basename: 'only-source.mp4',
      name: 'only-source',
      ext: 'mp4',
      filesize: 200,
      contentHash: 'content-only',
      mediaTypeId: sourceSeed.videoTypeId,
      createdAt: stamp,
      updatedAt: stamp,
    }).returning().get()

    createTagsInMediaRepository(source.conn.drizzle).bulkCreate([{
      mediaId: onlySource.id,
      tagId: sourceSeed.tag.id,
      metaId: sourceSeed.meta.id,
    }])

    const playlist = source.conn.drizzle.insert(playlists).values({
      name: 'Favorites',
      favorite: true,
      createdAt: stamp,
      updatedAt: stamp,
    }).returning().get()

    source.conn.drizzle.insert(mediaInPlaylists).values({
      mediaId: sharedSource.id,
      playlistId: playlist.id,
      order: 0,
    }).run()
    source.conn.drizzle.insert(mediaInPlaylists).values({
      mediaId: onlySource.id,
      playlistId: playlist.id,
      order: 1,
    }).run()

    // Thumb asset for created media
    const thumbsDir = path.join(source.dir, 'media/videos/thumbs')
    fs.mkdirSync(thumbsDir, {recursive: true})
    fs.writeFileSync(path.join(thumbsDir, `${onlySource.id}.jpg`), 'thumb')

    const result = await importLibraryIntoActive(targetDb, 'source')

    expect(result.ok).toBe(true)
    expect(result.mediaMatched).toBeGreaterThanOrEqual(1)
    expect(result.mediaCreated).toBeGreaterThanOrEqual(1)
    expect(result.tagsCreated).toBe(0) // Alice already exists by name

    const matchedLinks = createTagsInMediaRepository(target.conn.drizzle)
      .findAllByMediaId(sharedTarget.id)
    expect(matchedLinks.some((link) => link.tagId === targetSeed.tag.id)).toBe(true)

    const created = targetMedia.findByPathVariants(['/videos/only-source.mp4'])
    expect(created).toBeTruthy()
    expect(created?.contentHash).toBe('content-only')

    const createdLinks = createTagsInMediaRepository(target.conn.drizzle)
      .findAllByMediaId(created!.id)
    expect(createdLinks.length).toBeGreaterThanOrEqual(1)

    const marks = createMarksRepository(target.conn.drizzle).findAllForVideo(sharedTarget.id)
    expect(marks.some((mark) => mark.text === 'Intro')).toBe(true)

    const targetPlaylists = target.conn.drizzle.select().from(playlists).all()
    expect(targetPlaylists.some((p) => p.name === 'Favorites')).toBe(true)

    const copiedThumb = path.join(target.dir, 'media/videos/thumbs', `${created!.id}.jpg`)
    expect(fs.existsSync(copiedThumb)).toBe(true)

    // unused guard
    void sourceMedia
  })

  it('remaps automatic tag evidence and removed predictions without relabeling target manual assignments', async () => {
    const from = seedSharedMetaAndTag(source.conn, 'Forest')
    const to = seedSharedMetaAndTag(target.conn, 'Forest')
    const paths = ['/new.jpg', '/removed.jpg', '/manual.jpg']
    const ids = paths.map(path => createMediaRepository(source.conn.drizzle).create({path, filesize: 1, mediaTypeId: from.videoTypeId}).id)
    const manual = createMediaRepository(target.conn.drizzle).create({path: paths[2], filesize: 1, mediaTypeId: to.videoTypeId})
    createTagsInMediaRepository(target.conn.drizzle).bulkCreate([{mediaId: manual.id, tagId: to.tag.id, metaId: to.meta.id}])
    for (const id of [ids[0], ids[2]]) {
      createTagsInMediaRepository(source.conn.drizzle).bulkCreate([{mediaId: id, tagId: from.tag.id, metaId: from.meta.id}])
    }
    for (const id of ids) {
      source.conn.sqlite.prepare('INSERT INTO automaticTagAssignments VALUES(?,?,?,?,?)').run(id, from.tag.id, from.meta.id, JSON.stringify([ids[0]]), 'now')
    }
    await importLibraryIntoActive(targetDb, 'source')
    const mapped = paths.map(path => (target.conn.sqlite.prepare('SELECT id FROM media WHERE path=?').get(path) as {id: number}).id)
    const evidence = target.conn.sqlite.prepare('SELECT mediaId, tagId, metaId, neighborIds FROM automaticTagAssignments ORDER BY mediaId').all()
    expect(evidence).toEqual([mapped[0], mapped[1]].sort((a, b) => a - b).map(mediaId => ({mediaId, tagId: to.tag.id, metaId: to.meta.id, neighborIds: JSON.stringify([mapped[0]])})))
    expect(target.conn.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId=?').all(mapped[1])).toEqual([])
    expect(target.conn.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId=?').all(manual.id)).toEqual([{tagId: to.tag.id}])
  })

  it('does not duplicate tags with the same normalized name', async () => {
    seedSharedMetaAndTag(source.conn, 'Bob')
    seedSharedMetaAndTag(target.conn, 'Bob')

    const result = await importLibraryIntoActive(targetDb, 'source')
    expect(result.tagsCreated).toBe(0)

    const tags = createTagsRepository(target.conn.drizzle, target.conn.sqlite).findAllRaw()
      .filter((tag) => tag.name.toLowerCase() === 'bob')
    expect(tags).toHaveLength(1)
  })

  it('stops cleanly when aborted', async () => {
    seedSharedMetaAndTag(source.conn, 'Carol')
    let calls = 0
    const result = await importLibraryIntoActive(
      targetDb,
      'source',
      {},
      undefined,
      () => {
        calls += 1
        return calls > 2
      },
    )
    expect(result.ok).toBe(true)
    expect(result.aborted).toBe(true)
  })

  it('rejects importing the active library into itself', async () => {
    await expect(importLibraryIntoActive(targetDb, 'target')).rejects.toThrow(/itself/i)
  })

  it('matches media across multiple source chunks by path and hash', async () => {
    const sourceSeed = seedSharedMetaAndTag(source.conn, 'Dana')
    const targetSeed = seedSharedMetaAndTag(target.conn, 'Dana')
    const stamp = nowIso()
    const {media} = await import('../../db/schema/media')

    // Target already has path-matched + hash-matched rows (lean index).
    target.conn.drizzle.insert(media).values({
      path: '/videos/path-match.mp4',
      basename: 'path-match.mp4',
      name: 'path-match',
      ext: 'mp4',
      filesize: 10,
      mediaTypeId: targetSeed.videoTypeId,
      createdAt: stamp,
      updatedAt: stamp,
    }).run()

    target.conn.drizzle.insert(media).values({
      path: '/videos/other-name.mp4',
      basename: 'other-name.mp4',
      name: 'other-name',
      ext: 'mp4',
      filesize: 20,
      contentHash: 'hash-across-chunks',
      mediaTypeId: targetSeed.videoTypeId,
      createdAt: stamp,
      updatedAt: stamp,
    }).run()

    // Source: enough rows that mediaChunkSize=2 forces multiple cursor pages.
    for (let i = 0; i < 5; i++) {
      source.conn.drizzle.insert(media).values({
        path: `/videos/extra-${i}.mp4`,
        basename: `extra-${i}.mp4`,
        name: `extra-${i}`,
        ext: 'mp4',
        filesize: 1,
        mediaTypeId: sourceSeed.videoTypeId,
        createdAt: stamp,
        updatedAt: stamp,
      }).run()
    }

    source.conn.drizzle.insert(media).values({
      path: '/videos/path-match.mp4',
      basename: 'path-match.mp4',
      name: 'path-match',
      ext: 'mp4',
      filesize: 10,
      oshash: 'fill-me',
      mediaTypeId: sourceSeed.videoTypeId,
      createdAt: stamp,
      updatedAt: stamp,
    }).run()

    source.conn.drizzle.insert(media).values({
      path: '/videos/hash-source.mp4',
      basename: 'hash-source.mp4',
      name: 'hash-source',
      ext: 'mp4',
      filesize: 20,
      contentHash: 'hash-across-chunks',
      mediaTypeId: sourceSeed.videoTypeId,
      createdAt: stamp,
      updatedAt: stamp,
    }).run()

    const result = await importLibraryIntoActive(targetDb, 'source', {mediaChunkSize: 2})

    expect(result.ok).toBe(true)
    expect(result.aborted).toBeFalsy()
    expect(result.mediaMatched).toBe(2)
    expect(result.mediaCreated).toBe(5)

    const pathMatched = createMediaRepository(target.conn.drizzle)
      .findByPathVariants(['/videos/path-match.mp4'])
    expect(pathMatched?.oshash).toBe('fill-me')
  })

  function dumpTarget() {
    return Object.fromEntries(['mediaTypes', 'meta', 'tags', 'media', 'tagsInMedia', 'marks', 'playlists'].map((table) =>
      [table, target.conn.sqlite.prepare(`SELECT * FROM "${table}" ORDER BY rowid`).all()]))
  }

  async function seedSourceMedia(name: string) {
    const seed = seedSharedMetaAndTag(source.conn, name)
    const stamp = nowIso()
    source.conn.drizzle.insert((await import('../../db/schema/media')).media).values({
      path: `/videos/${name}.mp4`, basename: `${name}.mp4`, name, ext: 'mp4', filesize: 1,
      mediaTypeId: seed.videoTypeId, createdAt: stamp, updatedAt: stamp,
    }).run()
    fs.mkdirSync(path.join(source.dir, 'media/videos/thumbs'), {recursive: true})
  }

  it('leaves the active library as it was when the import is cancelled midway', async () => {
    await seedSourceMedia('Dana')
    const before = dumpTarget()
    let seenTags = false
    const result = await importLibraryIntoActive(targetDb, 'source', {}, (event) => {
      if ((event as {phase?: string}).phase === 'tags') seenTags = true
    }, () => seenTags)
    expect(result.aborted).toBe(true)
    expect(result.metaCreated).toBe(0)
    expect(dumpTarget()).toEqual(before)
    expect(target.conn.sqlite.inTransaction).toBe(false)
  })

  it('rolls back everything written before a failure', async () => {
    await seedSourceMedia('Erin')
    const before = dumpTarget()
    await expect(importLibraryIntoActive(targetDb, 'source', {}, (event) => {
      if ((event as {phase?: string}).phase === 'media') throw new Error('disk gone')
    })).rejects.toThrow('disk gone')
    expect(dumpTarget()).toEqual(before)
    expect(target.conn.sqlite.inTransaction).toBe(false)
  })

  it('holds the library while importing and copies pictures only after the commit', async () => {
    await seedSourceMedia('Fay')
    const {isLibraryRestoring, runLibraryBackgroundTask} = await import('../libraryMaintenance')
    let workerRan = false
    let heldWhileImporting = false
    let inTransactionDuringAssets: boolean | null = null
    const result = await importLibraryIntoActive(targetDb, 'source', {}, (event) => {
      const phase = (event as {phase?: string}).phase
      if (phase === 'tags') {
        heldWhileImporting = isLibraryRestoring()
        void runLibraryBackgroundTask(() => { workerRan = true })
      }
      if (phase === 'assets') inTransactionDuringAssets = target.conn.sqlite.inTransaction
    })
    expect(result.mediaCreated).toBe(1)
    expect(heldWhileImporting).toBe(true)
    expect(workerRan).toBe(false)
    expect(inTransactionDuringAssets).toBe(false)
    expect(isLibraryRestoring()).toBe(false)
  })
})
