// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb} from './testUtils/createTestDb'
import {runDrizzleMigrations} from './drizzleMigrations'

describe('media merge proposal migration', () => {
  it('adds the proposal table without rewriting existing cards', () => {
    const handle = createTestDb('merge-proposal-upgrade', '0060_storage_source_suggestions')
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
})
