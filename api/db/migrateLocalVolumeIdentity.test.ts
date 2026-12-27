// @vitest-environment node
import {afterEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from './testUtils/createTestDb'
import {runDrizzleMigrations} from './drizzleMigrations'
import {repairSchemaColumns, repairMissingTables, repairMissingIndexes} from './schemaRepair'

describe('local volume identity migration', () => {
  let fixture: TestDb | undefined
  afterEach(() => { if (fixture) closeTestDb(fixture) })

  it('adds volume identity without rewriting existing copy paths', () => {
    fixture = createTestDb('volume-upgrade', '0057_saved_filter_quick_filters')
    const {sqlite, dbPath} = fixture
    sqlite.exec(`
      INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026');
      INSERT INTO media (id,path,name,createdAt,updatedAt) VALUES (7,'/Volumes/Archive/film.mp4','Keep me','2026','2026');
      INSERT INTO verifiedMediaCopies (id,mediaId,path,version,sha256,size,contentType,verifiedAt)
      VALUES ('copy',7,'/Volumes/Archive/copy.mp4','v','hash',12,'video/mp4','now');
    `)
    expect((sqlite.prepare('PRAGMA table_info(media)').all() as Array<{name: string}>).some(column => column.name === 'volumeId')).toBe(false)
    runDrizzleMigrations(dbPath)
    repairSchemaColumns(sqlite); repairMissingTables(sqlite); repairMissingIndexes(sqlite)
    expect(sqlite.prepare('SELECT path, name, volumeId, relativePath FROM media WHERE id = 7').get())
      .toEqual({path: '/Volumes/Archive/film.mp4', name: 'Keep me', volumeId: null, relativePath: null})
    expect(sqlite.prepare('SELECT path, volumeId, relativePath FROM verifiedMediaCopies WHERE id = ?').get('copy'))
      .toEqual({path: '/Volumes/Archive/copy.mp4', volumeId: null, relativePath: null})
    expect(sqlite.prepare("SELECT name FROM sqlite_master WHERE name = 'localVolumes'").get()).toBeDefined()
    runDrizzleMigrations(dbPath)
    expect(sqlite.prepare('SELECT COUNT(*) AS n FROM verifiedMediaCopies').get()).toEqual({n: 1})
  })
})
