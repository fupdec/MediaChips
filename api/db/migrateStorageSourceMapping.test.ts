// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb} from './testUtils/createTestDb'
import {runDrizzleMigrations} from './drizzleMigrations'

describe('storage source mapping migration', () => {
  it('adds mapping tables without rewriting existing cards', () => {
    const handle = createTestDb('storage-mapping-upgrade', '0058_local_volume_identity')
    try {
      handle.sqlite.exec(`
        INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026');
        INSERT INTO media (id,path,name,createdAt,updatedAt) VALUES (7,'/Volumes/Media/film.mp4','Keep me','2026','2026');
      `)
      runDrizzleMigrations(handle.dbPath)
      expect(handle.sqlite.prepare('SELECT path, name FROM media WHERE id=7').get())
        .toEqual({path: '/Volumes/Media/film.mp4', name: 'Keep me'})
      expect(handle.sqlite.prepare("SELECT name FROM sqlite_master WHERE name='storageSources'").get()).toBeDefined()
      expect(handle.sqlite.prepare("SELECT name FROM sqlite_master WHERE name='storageSourceAliases'").get()).toBeDefined()
      expect(handle.sqlite.prepare("SELECT name FROM sqlite_master WHERE name='storageSourceSuggestions'").get()).toBeDefined()
      runDrizzleMigrations(handle.dbPath)
      expect(handle.sqlite.prepare('SELECT count(*) AS n FROM media WHERE id=7').get()).toEqual({n: 1})
    } finally { closeTestDb(handle) }
  })
})
