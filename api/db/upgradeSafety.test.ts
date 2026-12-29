import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {expect, it} from 'vitest'
import {projectPath} from '../../shared/projectRoot'
import {bootstrapDatabase} from './migrationRunner'
import {validateLibraryBackup} from './validateLibraryBackup'
import {createLibraryBackup, stageLibraryBackup} from '../services/libraryBackup'
import {installChangeHistory, withChangeOperation} from './changeHistory'

it('keeps a copy of the 1.12.0 database before migrating it, and only once', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-upgrade-copy-'))
  const file = path.join(root, 'db.sqlite')
  const db = new Database(file)
  try {
    db.exec(fs.readFileSync(projectPath('api/db/testUtils/fixtures/v1.12.0.sql'), 'utf8'))
    db.exec("INSERT INTO media(id,path,name,createdAt,updatedAt) VALUES (42,'/a.mp4','Моя карточка','2026','2026')")
    const tablesBefore = db.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name").all()
    db.close()
    await bootstrapDatabase(file)
    await bootstrapDatabase(file)
    const dir = path.join(root, 'backups', 'auto')
    const copies = fs.readdirSync(dir)
    expect(copies).toHaveLength(1)
    const copy = new Database(path.join(dir, copies[0]), {readonly: true})
    try {
      expect(copy.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name").all()).toEqual(tablesBefore)
      expect(copy.prepare('SELECT name FROM media WHERE id = 42').get()).toEqual({name: 'Моя карточка'})
    } finally { copy.close() }
  } finally { if (db.open) db.close(); fs.rmSync(root, {recursive: true, force: true}) }
})

it('upgrades tagged 1.12.0 data and preserves identity and metadata across restart, backup and relocation', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-upgrade-'))
  const file = path.join(root, 'db.sqlite')
  let db = new Database(file)
  const tables = ['media', 'tags', 'tagsInMedia', 'marks', 'playlists', 'mediaInPlaylists']
  const read = () => Object.fromEntries(tables.map(table => [table, db.prepare(`SELECT * FROM "${table}" ORDER BY rowid`).all()]))
  try {
    db.exec(fs.readFileSync(projectPath('api/db/testUtils/fixtures/v1.12.0.sql'), 'utf8'))
    db.exec(`INSERT INTO media(id,path,name,rating,createdAt,updatedAt) VALUES
      (42,'/Медиа/фильм.mp4','Моя карточка',5,'2026','2026'),
      (43,'gdrive://remote-file','Облако',4,'2026','2026');
      INSERT INTO media(id,path,basename,ext,name,createdAt,updatedAt) VALUES(44,'/legacy/noextension','noextension','','Своё название','2026','2026');
      INSERT INTO tags(id,name,createdAt,updatedAt) VALUES(71,'Избранное','2026','2026');
      INSERT INTO tagsInMedia(mediaId,tagId,metaId) VALUES(42,71,7);
      INSERT INTO marks(id,mediaId,time,end,text) VALUES(91,42,12500,15000,'Сцена');
      INSERT INTO playlists(id,name,createdAt,updatedAt) VALUES(81,'Плейлист','2026','2026');
      INSERT INTO mediaInPlaylists(mediaId,playlistId,"order") VALUES(42,81,3);`)
    const before = read()
    db.close()
    await bootstrapDatabase(file)
    db = new Database(file)
    for (const table of tables) {
      const rows = read()[table] as Record<string, unknown>[]
      for (const expected of before[table] as Record<string, unknown>[]) {
        const preserved = {...expected}
        if (table === 'media' && expected.id === 42) {
          delete preserved.basename; delete preserved.ext; delete preserved.updatedAt
        }
        expect(rows).toContainEqual(expect.objectContaining(preserved))
      }
    }
    const location = db.prepare('SELECT * FROM mediaLocations WHERE mediaId=43').get()
    expect(location).toBeTruthy()
    installChangeHistory(db)
    withChangeOperation('upgrade-test', () => db.exec('UPDATE media SET rating=3 WHERE id=42'))
    // The comics type is added to a library created before it existed, hidden and only once.
    expect(db.prepare("SELECT extensions, hidden FROM mediaTypes WHERE custom = 0 AND type = 'comic'").all())
      .toEqual([{extensions: 'cbz,cbr,cb7,cbt', hidden: 1}])
    db.exec(`INSERT INTO comicMetadata(mediaId,format,pageCount,series,currentPage,finished,userDirection,readAt) VALUES(42,'zip',20,'Серия',7,0,'rtl','now');
      INSERT INTO verifiedMediaCopies(id,mediaId,path,version,sha256,size,contentType,verifiedAt)
      VALUES('copy',42,'/Другой компьютер/фильм.mp4','v','hash',100,'video/mp4','now');
      INSERT INTO mediaCopyPreferences(mediaId,copyId) VALUES(42,'copy');
      INSERT INTO tagPhotos(id,tagId,sortOrder,source,width,height,favorite,caption,year,sourceMediaId,phash,createdAt) VALUES(1,71,0,'upload',640,480,1,'Подпись',2019,42,'ffff0000ffff0000','now');
      INSERT INTO tagImageSlots(tagId,slot,photoId,cropX,cropY,cropW,cropH,updatedAt) VALUES(71,'main',1,0.1,0.2,0.5,0.6,'now');
      INSERT INTO galleries(id,title,kind,path,coverMediaId,createdAt,updatedAt) VALUES(1,'Набор','folder','/Медиа',42,'now','now');
      INSERT INTO galleryImages(galleryId,mediaId,sortOrder) VALUES(1,42,0);
      INSERT INTO tagsInGalleries(galleryId,tagId,metaId) VALUES(1,71,7);
      INSERT INTO sceneIdentifications(mediaId,provider,status,sceneId,method,confidence,checkedAt) VALUES(42,'tpdb','matched','scene-1','oshash',1,'now');
      INSERT INTO copyDiscoveryJobs(id,state,method,roots,createdAt,updatedAt) VALUES('job','paused','sha256','[]','now','now');
      INSERT INTO automaticTagAssignments(mediaId,tagId,metaId,neighborIds,createdAt) VALUES(42,71,7,'[43,44]','now');
      INSERT INTO automaticTagScans(mediaId,signature,embeddingUpdatedAt) VALUES(42,'revision','now');`)
    const snapshotTables = [...tables, 'mediaLocations', 'sourceConnections', 'verifiedMediaCopies', 'mediaCopyPreferences', 'sceneIdentifications', 'tagPhotos', 'tagImageSlots', 'galleries', 'galleryImages', 'tagsInGalleries', 'changeHistory', 'copyDiscoveryJobs', 'automaticTagAssignments', 'automaticTagScans', 'comicMetadata', 'mediaTypes']
    const snapshot = () => Object.fromEntries(snapshotTables.map(t => [t, db.prepare(`SELECT * FROM "${t}" ORDER BY rowid`).all()]))
    const upgraded = snapshot()
    const archive = path.join(root, 'upgrade.zip')
    fs.mkdirSync(path.join(root, 'media', 'tokens.json.vault'), {recursive: true})
    fs.writeFileSync(path.join(root, 'media', 'tokens.json.vault', 'secret'), 'test')
    fs.writeFileSync(path.join(root, 'media', 'tokens.json'), 'test')
    await createLibraryBackup(db, root, archive)
    const restored = await stageLibraryBackup(archive, root)
    expect(fs.existsSync(path.join(restored, 'media', 'tokens.json'))).toBe(false)
    expect(fs.existsSync(path.join(restored, 'media', 'tokens.json.vault', 'secret'))).toBe(false)
    const moved = path.join(restored, 'db.sqlite')
    db.close()
    await bootstrapDatabase(moved)
    await bootstrapDatabase(moved)
    db = new Database(moved)
    expect(snapshot()).toEqual(upgraded)
    expect(db.pragma('integrity_check', {simple: true})).toBe('ok')
    expect(db.pragma('foreign_key_check')).toEqual([])
  } finally {
    if (db.open) db.close()
    fs.rmSync(root, {recursive: true, force: true})
  }
})

it('rejects broken references even when SQLite integrity passes', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-invalid-copy-'))
  const file = path.join(root, 'db.sqlite')
  const db = new Database(file)
  try {
    db.pragma('foreign_keys = OFF')
    db.exec('CREATE TABLE media(id INTEGER PRIMARY KEY); CREATE TABLE links(id REFERENCES media(id)); INSERT INTO links VALUES(42)')
    expect(db.pragma('integrity_check', {simple: true})).toBe('ok')
    expect(() => validateLibraryBackup(file)).toThrow('Invalid library database')
  } finally { db.close(); fs.rmSync(root, {recursive: true, force: true}) }
})

it('refuses a future schema before applying migrations or repairs', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-future-schema-'))
  const file = path.join(root, 'db.sqlite')
  const db = new Database(file)
  try {
    db.exec("CREATE TABLE __drizzle_migrations(hash TEXT, created_at NUMERIC); INSERT INTO __drizzle_migrations VALUES('future',9999999999999)")
    expect(() => validateLibraryBackup(file)).toThrow('newer than this application')
    await expect(bootstrapDatabase(file)).rejects.toThrow('newer than this application')
    expect(db.prepare("SELECT name FROM sqlite_master WHERE type='table'").all()).toEqual([{name: '__drizzle_migrations'}])
  } finally { db.close(); fs.rmSync(root, {recursive: true, force: true}) }
})

it('gives existing tag categories the generic kind when upgrading', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-category-kind-'))
  const file = path.join(root, 'db.sqlite')
  let db = new Database(file)
  try {
    db.exec(fs.readFileSync(projectPath('api/db/testUtils/fixtures/v1.12.0.sql'), 'utf8'))
    db.exec(`INSERT INTO meta(id,type,name,createdAt,updatedAt) VALUES(901,'array','Models','2026','2026')`)
    db.close()
    await bootstrapDatabase(file)
    db = new Database(file)
    const row = db.prepare('SELECT type, name, categoryKind, birthDateMetaId FROM meta WHERE id=901').get()
    expect(row).toEqual({type: 'array', name: 'Models', categoryKind: 'generic', birthDateMetaId: null})
  } finally {
    db.close()
    fs.rmSync(root, {recursive: true, force: true})
  }
})

it('adds saved-view quick filters without changing existing views', async () => {
  const {createTestDb, closeTestDb} = await import('./testUtils/createTestDb')
  const {runDrizzleMigrations} = await import('./drizzleMigrations')
  const handle = createTestDb('saved-quick-upgrade', '0056_comic_metadata')
  try {
    handle.sqlite.exec(`
      INSERT INTO savedFilters (id, name, mediaTypeId, sortBy, sortDir, createdAt, updatedAt)
      VALUES (3, 'Keep me', 1, 'rating', 'desc', '2026', '2026');
    `)
    expect((handle.sqlite.prepare('PRAGMA table_info(savedFilters)').all() as Array<{name: string}>)
      .some((column) => column.name === 'quickFilters')).toBe(false)
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT name, sortBy, sortDir, quickFilters FROM savedFilters WHERE id=3').get())
      .toEqual({name: 'Keep me', sortBy: 'rating', sortDir: 'desc', quickFilters: null})
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT count(*) AS n FROM savedFilters').get()).toEqual({n: 1})
  } finally { closeTestDb(handle) }
})

it('adds local volume identity without rewriting existing copy paths', async () => {
  const {createTestDb, closeTestDb} = await import('./testUtils/createTestDb')
  const {runDrizzleMigrations} = await import('./drizzleMigrations')
  const handle = createTestDb('volume-identity-upgrade', '0057_saved_filter_quick_filters')
  try {
    handle.sqlite.exec(`
      INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026');
      INSERT INTO media (id,path,name,createdAt,updatedAt) VALUES (7,'/Volumes/Archive/film.mp4','Keep me','2026','2026');
      INSERT INTO verifiedMediaCopies (id,mediaId,path,version,sha256,size,contentType,verifiedAt)
      VALUES ('copy',7,'/Volumes/Archive/copy.mp4','v','hash',12,'video/mp4','now');
    `)
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT path, name, volumeId FROM media WHERE id=7').get())
      .toEqual({path: '/Volumes/Archive/film.mp4', name: 'Keep me', volumeId: null})
    expect(handle.sqlite.prepare("SELECT path FROM verifiedMediaCopies WHERE id='copy'").get())
      .toEqual({path: '/Volumes/Archive/copy.mp4'})
    expect(handle.sqlite.prepare("SELECT name FROM sqlite_master WHERE name='localVolumes'").get()).toBeDefined()
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT count(*) AS n FROM media WHERE id=7').get()).toEqual({n: 1})
  } finally { closeTestDb(handle) }
})

it('adds storage source mapping without rewriting existing cards or copies', async () => {
  const {createTestDb, closeTestDb} = await import('./testUtils/createTestDb')
  const {runDrizzleMigrations} = await import('./drizzleMigrations')
  const handle = createTestDb('storage-mapping-upgrade-safety', '0058_local_volume_identity')
  try {
    handle.sqlite.exec(`
      INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026');
      INSERT INTO media (id,path,name,createdAt,updatedAt) VALUES (8,'/Volumes/Media/film.mp4','Keep me','2026','2026');
      INSERT INTO verifiedMediaCopies (id,mediaId,path,version,sha256,size,contentType,verifiedAt)
      VALUES ('copy',8,'/Volumes/Media/copy.mp4','v','hash',12,'video/mp4','now');
    `)
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT path, name FROM media WHERE id=8').get())
      .toEqual({path: '/Volumes/Media/film.mp4', name: 'Keep me'})
    expect(handle.sqlite.prepare("SELECT path FROM verifiedMediaCopies WHERE id='copy'").get())
      .toEqual({path: '/Volumes/Media/copy.mp4'})
    expect(handle.sqlite.prepare("SELECT name FROM sqlite_master WHERE name='storageSources'").get()).toBeDefined()
    expect(handle.sqlite.prepare("SELECT name FROM sqlite_master WHERE name='storageSourceSuggestions'").get()).toBeDefined()
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT count(*) AS n FROM media WHERE id=8').get()).toEqual({n: 1})
  } finally { closeTestDb(handle) }
})

it('adds the media type picture ratio without rewriting existing types', async () => {
  const {createTestDb, closeTestDb} = await import('./testUtils/createTestDb')
  const handle = createTestDb('media-type-aspect-upgrade-safety', '0061_media_merge_proposals')
  try {
    handle.sqlite.exec(`
      INSERT INTO mediaTypes (id,type,name,extensions,custom,createdAt,updatedAt)
      VALUES (50,'file','Apps','dmg',1,'2026','2026');
    `)
    await bootstrapDatabase(handle.dbPath)
    await bootstrapDatabase(handle.dbPath)
    const db = new Database(handle.dbPath)
    try {
      expect((db.pragma('table_info(mediaTypes)') as Array<{name: string}>)
        .some((column) => column.name === 'imageAspectRatio')).toBe(true)
      expect(db.prepare('SELECT name, extensions, custom, imageAspectRatio FROM mediaTypes WHERE id = 50').get())
        .toEqual({name: 'Apps', extensions: 'dmg', custom: 1, imageAspectRatio: null})
    } finally { db.close() }
  } finally { closeTestDb(handle) }
})

it('repairs a missing media type picture ratio after migrations are already stamped', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-media-type-aspect-repair-'))
  const file = path.join(root, 'db.sqlite')
  try {
    await bootstrapDatabase(file)
    let db = new Database(file)
    db.exec(`
      INSERT INTO mediaTypes (id,type,name,extensions,custom,createdAt,updatedAt)
      VALUES (50,'file','Apps','dmg',1,'2026','2026');
      ALTER TABLE mediaTypes DROP COLUMN imageAspectRatio;
    `)
    db.close()
    await bootstrapDatabase(file)
    db = new Database(file)
    try {
      expect((db.pragma('table_info(mediaTypes)') as Array<{name: string}>)
        .some((column) => column.name === 'imageAspectRatio')).toBe(true)
      expect(db.prepare('SELECT name, extensions, custom, imageAspectRatio FROM mediaTypes WHERE id = 50').get())
        .toEqual({name: 'Apps', extensions: 'dmg', custom: 1, imageAspectRatio: null})
    } finally { db.close() }
  } finally { fs.rmSync(root, {recursive: true, force: true}) }
})

it('adds merge proposals without rewriting existing cards or copies', async () => {
  const {createTestDb, closeTestDb} = await import('./testUtils/createTestDb')
  const {runDrizzleMigrations} = await import('./drizzleMigrations')
  const handle = createTestDb('merge-proposal-upgrade-safety', '0060_storage_source_suggestions')
  try {
    handle.sqlite.exec(`
      INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026');
      INSERT INTO media (id,path,name,createdAt,updatedAt) VALUES (9,'/keep.mp4','Keep me','2026','2026');
    `)
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT path, name FROM media WHERE id=9').get())
      .toEqual({path: '/keep.mp4', name: 'Keep me'})
    expect(handle.sqlite.prepare("SELECT name FROM sqlite_master WHERE name='mediaMergeProposals'").get()).toBeDefined()
  } finally { closeTestDb(handle) }
})

it('adds photo attribution without changing existing photos on upgrade', async () => {
  const {createTestDb, closeTestDb} = await import('./testUtils/createTestDb')
  const {runDrizzleMigrations} = await import('./drizzleMigrations')
  const handle = createTestDb('photo-attribution-upgrade', '0052_copy_discovery_pruned_counts')
  try {
    handle.sqlite.exec(`
      INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (1, 'Forest', 7, '2026', '2026');
      INSERT INTO tagPhotos (tagId, source, width, height, caption, createdAt) VALUES (1, 'upload', 200, 300, 'Keep this', '2026');
    `)
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT caption, width, height, attribution FROM tagPhotos').get()).toEqual({caption: 'Keep this', width: 200, height: 300, attribution: null})
    runDrizzleMigrations(handle.dbPath)
    expect(handle.sqlite.prepare('SELECT count(*) AS n FROM tagPhotos').get()).toEqual({n: 1})
  } finally { closeTestDb(handle) }
})
