import { describe, it, expect, beforeEach, afterEach } from 'vitest'
import Database from 'better-sqlite3'
import fs from 'fs'
import os from 'os'
import path from 'path'
import { repairSchemaColumns, repairMissingTables, repairMissingIndexes, repairOrphanedWatchedFolderLinks } from './schemaRepair'

describe('schemaRepair', () => {
  let tempDir: string
  let dbPath: string
  let sqlite: Database.Database

  beforeEach(() => {
    tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-schema-repair-'))
    dbPath = path.join(tempDir, 'db.sqlite')
    sqlite = new Database(dbPath)
    sqlite.exec(`
      CREATE TABLE meta (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        type text,
        name text,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
    `)
  })

  afterEach(() => {
    sqlite?.close()
    fs.rmSync(tempDir, {recursive: true, force: true})
  })

  it('adds missing media.mediaCreatedAt column for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE media (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        path text NOT NULL,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
    `)

    const repaired = repairSchemaColumns(sqlite)

    expect(repaired).toContain('media.mediaCreatedAt')
    const columns = sqlite.pragma('table_info(media)') as Array<{name: string}>
    expect(columns.some((column) => column.name === 'mediaCreatedAt')).toBe(true)
  })

  it('adds missing meta.measurementUnit column for legacy databases', () => {
    const repaired = repairSchemaColumns(sqlite)

    expect(repaired).toContain('meta.measurementUnit')
    const columns = sqlite.pragma('table_info(meta)') as Array<{name: string}>
    expect(columns.some((column) => column.name === 'measurementUnit')).toBe(true)
  })

  it('adds missing meta.tagPageDesign column for legacy databases', () => {
    const repaired = repairSchemaColumns(sqlite)

    expect(repaired).toContain('meta.tagPageDesign')
    const columns = sqlite.pragma('table_info(meta)') as Array<{name: string}>
    const column = columns.find((entry) => entry.name === 'tagPageDesign')
    expect(column).toBeTruthy()
  })

  it('adds missing savedFilters.icon column for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE savedFilters (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        name text,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
    `)

    const repaired = repairSchemaColumns(sqlite)

    expect(repaired).toContain('savedFilters.icon')
    expect(repaired).toContain('savedFilters.quickFilters')
    const columns = sqlite.pragma('table_info(savedFilters)') as Array<{name: string}>
    expect(columns.some((column) => column.name === 'icon')).toBe(true)
    expect(columns.some((column) => column.name === 'quickFilters')).toBe(true)
  })

  it('adds missing meta.synonyms column for legacy databases', () => {
    const repaired = repairSchemaColumns(sqlite)

    expect(repaired).toContain('meta.synonyms')
    const columns = sqlite.pragma('table_info(meta)') as Array<{name: string}>
    expect(columns.some((column) => column.name === 'synonyms')).toBe(true)
  })

  it('creates imageMetadata and migrates legacy pinnedMeta into pinnedMetas', () => {
    sqlite.exec(`
      CREATE TABLE pinnedMeta (
        scraper text,
        show integer DEFAULT 1,
        "order" integer,
        metaId integer,
        pinnedMetaId integer
      );
      INSERT INTO pinnedMeta (metaId, pinnedMetaId, scraper, show, "order")
      VALUES (1, 2, 'test', 1, 3);
    `)

    const repaired = repairMissingTables(sqlite)

    expect(repaired).toContain('imageMetadata')
    expect(repaired).toContain('pinnedMetas')
    expect(repaired).toContain('pinnedMeta→pinnedMetas')

    const pinnedRows = sqlite.prepare('SELECT metaId, pinnedMetaId, scraper FROM pinnedMetas').all()
    expect(pinnedRows).toEqual([{metaId: 1, pinnedMetaId: 2, scraper: 'test'}])
  })

  it('adds unique index on videoMetadata.mediaId for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE videoMetadata (
        duration INTEGER DEFAULT 0,
        codec TEXT,
        mediaId INTEGER
      );
      INSERT INTO videoMetadata (mediaId, codec) VALUES (1, 'h264'), (2, NULL);
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired).toContain('video_metadata_media_id_idx')
    expect(repairMissingIndexes(sqlite)).toEqual([])

    const index = sqlite.prepare(
      `SELECT sql FROM sqlite_master WHERE type = 'index' AND name = 'video_metadata_media_id_idx'`,
    ).get() as {sql: string}
    expect(index.sql).toMatch(/UNIQUE/i)
  })

  it('renames duplicate tag names and adds normalized unique index', () => {
    sqlite.exec(`
      CREATE TABLE tags (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        metaId INTEGER,
        updatedAt TEXT DEFAULT CURRENT_TIMESTAMP
      );
      INSERT INTO meta (id, type, name, createdAt, updatedAt) VALUES
        (1, 'array', 'Tags', 't', 't'),
        (2, 'array', 'People', 't', 't');
      INSERT INTO tags (id, name, metaId) VALUES
        (1, 'Alice', 1),
        (2, 'alice', 2);
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired).toContain('tags_name_normalized_unique')
    const names = sqlite.prepare('SELECT id, name FROM tags ORDER BY id').all() as Array<{id: number; name: string}>
    expect(names).toEqual([
      {id: 1, name: 'Alice'},
      {id: 2, name: 'alice (People)'},
    ])
    expect(repairMissingIndexes(sqlite)).not.toContain('tags_name_normalized_unique')
  })

  it('upgrades a full tag-name unique index to ignore soft-deleted rows', () => {
    sqlite.exec(`
      CREATE TABLE tags (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        metaId INTEGER,
        updatedAt TEXT DEFAULT CURRENT_TIMESTAMP
      );
      CREATE UNIQUE INDEX tags_name_normalized_unique ON tags (lower(trim(name)));
      INSERT INTO tags (id, name, metaId) VALUES (1, 'Alice', 1);
    `)

    repairSchemaColumns(sqlite)
    sqlite.prepare(`UPDATE tags SET deletedAt = ? WHERE id = 1`).run('2024-01-01')

    const repaired = repairMissingIndexes(sqlite)
    expect(repaired).toContain('tags_name_normalized_unique')

    const index = sqlite.prepare(
      `SELECT sql FROM sqlite_master WHERE type = 'index' AND name = 'tags_name_normalized_unique'`,
    ).get() as {sql: string}
    expect(index.sql).toMatch(/deletedAt/i)

    sqlite.prepare(`INSERT INTO tags (id, name, metaId, updatedAt) VALUES (2, 'Alice', 1, 't')`).run()
    expect(
      sqlite.prepare('SELECT name FROM tags WHERE id = 2').get() as {name: string},
    ).toEqual({name: 'Alice'})
  })

  it('adds folder/media tag filter indexes for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE tagsInFolders (
        folderId INTEGER NOT NULL,
        tagId INTEGER NOT NULL,
        metaId INTEGER NOT NULL,
        PRIMARY KEY (folderId, tagId, metaId)
      );
      CREATE TABLE tagsInMedia (
        mediaId INTEGER NOT NULL,
        tagId INTEGER NOT NULL,
        metaId INTEGER NOT NULL,
        PRIMARY KEY (mediaId, tagId, metaId)
      );
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired).toContain('tags_in_folders_meta_tag_idx')
    expect(repaired).toContain('tags_in_media_meta_media_idx')
    expect(repairMissingIndexes(sqlite)).toEqual([])
  })

  it('adds media favorite+id index for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE media (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL,
        favorite INTEGER DEFAULT 0,
        mediaTypeId INTEGER,
        visualHash TEXT,
        createdAt TEXT NOT NULL,
        updatedAt TEXT NOT NULL
      );
    `)

    const repaired = repairMissingIndexes(sqlite)
    expect(repaired).toContain('media_favorite_id_idx')
    expect(repairMissingIndexes(sqlite)).toEqual([])
  })

  it('dedupes tagsInTags and adds a unique index for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE tagsInTags (
        parentTagId INTEGER,
        tagId INTEGER,
        metaId INTEGER
      );
      INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES
        (1, 10, 2),
        (1, 10, 2),
        (1, 10, 2),
        (1, 11, 2);
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired.some((entry) => entry.startsWith('tags_in_tags_unique_idx'))).toBe(true)
    const rows = sqlite.prepare(
      'SELECT parentTagId, tagId, metaId, COUNT(*) AS c FROM tagsInTags GROUP BY 1,2,3',
    ).all() as Array<{parentTagId: number; tagId: number; metaId: number; c: number}>
    expect(rows).toEqual([
      {parentTagId: 1, tagId: 10, metaId: 2, c: 1},
      {parentTagId: 1, tagId: 11, metaId: 2, c: 1},
    ])
    expect(repairMissingIndexes(sqlite)).toEqual([])
  })

  it('adds missing marks lookup indexes for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE marks (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        type text,
        time integer,
        tagId integer,
        mediaId integer
      );
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired).toContain('marks_media_id_time_idx')
    expect(repaired).toContain('marks_tag_id_idx')
    const again = repairMissingIndexes(sqlite)
    expect(again).not.toContain('marks_media_id_time_idx')
    expect(again).not.toContain('marks_tag_id_idx')
  })

  it('adds missing faces_tag_id_idx for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE faces (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        mediaId integer NOT NULL,
        tagId integer,
        createdAt text NOT NULL
      );
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired).toContain('faces_tag_id_idx')
    expect(repairMissingIndexes(sqlite)).not.toContain('faces_tag_id_idx')
  })

  it('adds missing list-path and 0001 sort indexes for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE media (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        path text NOT NULL,
        name text,
        ext text,
        mediaTypeId integer,
        mediaCreatedAt text,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
      CREATE TABLE videoMetadata (
        mediaId integer PRIMARY KEY NOT NULL,
        duration integer DEFAULT 0
      );
      CREATE TABLE tags (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        name text NOT NULL,
        metaId integer,
        rating integer DEFAULT 0,
        favorite integer DEFAULT 0,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired).toContain('media_media_type_id_id_idx')
    expect(repaired).toContain('media_media_type_id_name_idx')
    expect(repaired).toContain('media_media_type_id_path_idx')
    expect(repaired).toContain('video_metadata_duration_idx')
    expect(repaired).toContain('tags_meta_id_id_idx')
    expect(repaired).toContain('tags_meta_id_name_idx')
    expect(repairMissingIndexes(sqlite)).not.toContain('media_media_type_id_name_idx')
  })

  it('adds missing basename/filesize and oshash indexes for legacy media tables', () => {
    sqlite.exec(`
      CREATE TABLE media (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        path text NOT NULL,
        basename text,
        filesize integer,
        oshash text,
        mediaTypeId integer,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
    `)

    const repaired = repairMissingIndexes(sqlite)

    expect(repaired).toContain('media_media_type_id_basename_filesize_idx')
    expect(repaired).toContain('media_media_type_id_oshash_idx')
    expect(repairMissingIndexes(sqlite)).not.toContain('media_media_type_id_basename_filesize_idx')
    expect(repairMissingIndexes(sqlite)).not.toContain('media_media_type_id_oshash_idx')
  })

  it('adds missing mediaTypes.imageAspectRatio without rewriting existing types', () => {
    sqlite.exec(`
      CREATE TABLE mediaTypes (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        name text,
        extensions text,
        custom integer,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
      INSERT INTO mediaTypes (id, name, extensions, custom, createdAt, updatedAt)
      VALUES (50, 'Apps', 'dmg', 1, 't', 't');
    `)

    const repaired = repairSchemaColumns(sqlite)

    expect(repaired).toContain('mediaTypes.imageAspectRatio')
    expect(sqlite.prepare('SELECT name, extensions, custom, imageAspectRatio FROM mediaTypes WHERE id = 50').get())
      .toEqual({name: 'Apps', extensions: 'dmg', custom: 1, imageAspectRatio: null})
    expect(repairSchemaColumns(sqlite)).not.toContain('mediaTypes.imageAspectRatio')
  })

  it('adds missing filterRows.order column for legacy databases', () => {
    sqlite.exec(`
      CREATE TABLE filterRows (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        param text,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
    `)

    const repaired = repairSchemaColumns(sqlite)

    expect(repaired).toContain('filterRows.order')
    const columns = sqlite.pragma('table_info(filterRows)') as Array<{name: string}>
    expect(columns.some((column) => column.name === 'order')).toBe(true)
  })

  it('removes orphaned mediaTypesInWatchedFolders rows', () => {
    sqlite.exec(`
      CREATE TABLE mediaTypes (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        name text,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
      CREATE TABLE watchedFolders (
        id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
        path text,
        name text,
        createdAt text NOT NULL,
        updatedAt text NOT NULL
      );
      CREATE TABLE mediaTypesInWatchedFolders (
        folderId integer NOT NULL,
        mediaTypeId integer NOT NULL,
        PRIMARY KEY (folderId, mediaTypeId)
      );
    `)
    sqlite.prepare(
      `INSERT INTO mediaTypes (id, name, createdAt, updatedAt) VALUES (1, 'Videos', 't', 't')`,
    ).run()
    sqlite.prepare(
      `INSERT INTO watchedFolders (id, path, name, createdAt, updatedAt) VALUES (1, '/media', 'Media', 't', 't')`,
    ).run()
    sqlite.prepare(
      `INSERT INTO mediaTypesInWatchedFolders (folderId, mediaTypeId) VALUES (1, 1), (99, 1), (1, 99)`,
    ).run()

    expect(repairOrphanedWatchedFolderLinks(sqlite)).toBe(2)
    expect(
      sqlite.prepare('SELECT folderId, mediaTypeId FROM mediaTypesInWatchedFolders').all(),
    ).toEqual([{folderId: 1, mediaTypeId: 1}])
    expect(repairOrphanedWatchedFolderLinks(sqlite)).toBe(0)
  })
})
