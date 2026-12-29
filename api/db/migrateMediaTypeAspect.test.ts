// @vitest-environment node
import {afterEach, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from './testUtils/createTestDb'
import {runDrizzleMigrations} from './drizzleMigrations'

let fixture: TestDb | undefined
afterEach(() => { if (fixture) closeTestDb(fixture) })

it('adds the picture ratio without touching existing media types', () => {
  fixture = createTestDb('media-type-aspect-upgrade', '0061_media_merge_proposals')
  const {sqlite, dbPath} = fixture
  sqlite.exec(`INSERT INTO mediaTypes (id,type,name,extensions,custom,createdAt,updatedAt)
    VALUES (50,'file','Apps','dmg',1,'2026','2026')`)
  runDrizzleMigrations(dbPath)
  runDrizzleMigrations(dbPath)
  expect(sqlite.prepare('SELECT name, extensions, custom, imageAspectRatio FROM mediaTypes WHERE id = 50').get())
    .toEqual({name: 'Apps', extensions: 'dmg', custom: 1, imageAspectRatio: null})
})
