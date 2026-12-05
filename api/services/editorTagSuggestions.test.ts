/** @vitest-environment node */
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb} from '../db/testUtils/createTestDb'
import type {ApiDb} from '../types/db'
import {findSimilarByClip} from './mediaClipEmbeddings'
import {suggestEditorTagsFromSimilar} from './editorTagSuggestions'

vi.mock('./mediaClipEmbeddings', () => ({findSimilarByClip: vi.fn()}))

let fixture: ReturnType<typeof createTestDb>
let db: ApiDb
beforeEach(() => {
  fixture = createTestDb('editor-tag-suggestions')
  db = {sqlite: fixture.sqlite, drizzle: fixture.drizzle, path: fixture.dbPath} as ApiDb
  fixture.sqlite.exec(`
    INSERT INTO mediaTypes (id, type, createdAt, updatedAt) VALUES (1, 'video', '2026-01-01', '2026-01-01');
    INSERT INTO media (id, path, name, mediaTypeId, createdAt, updatedAt) VALUES
      (1, '/seed.mp4', 'Seed', 1, '2026-01-01', '2026-01-01'), (2, '/forest.mp4', 'Forest', 1, '2026-01-01', '2026-01-01'),
      (3, '/garden.mp4', 'Garden', 1, '2026-01-01', '2026-01-01'), (4, '/weak.mp4', 'Weak', 1, '2026-01-01', '2026-01-01');
    INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (10, 'Outdoor', 5, '2026-01-01', '2026-01-01'), (11, 'Owned', 5, '2026-01-01', '2026-01-01'), (12, 'Single', 5, '2026-01-01', '2026-01-01');
    INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
      (2, 10, 5), (3, 10, 5), (4, 10, 5),
      (1, 11, 5), (2, 11, 5), (3, 11, 5), (2, 12, 5);
  `)
  vi.mocked(findSimilarByClip).mockResolvedValue({
    seedId: 1, hasEmbedding: true, seedTileCount: 9, ids: [1, 2, 3, 4],
    hits: [{id: 2, score: 0.9, tileIndex: null}, {id: 3, score: 0.85, tileIndex: null}, {id: 4, score: 0.4, tileIndex: null}],
  })
})
afterEach(() => {
  closeTestDb({sqlite: fixture.sqlite, dbPath: fixture.dbPath})
  vi.clearAllMocks()
})

describe('editor tag suggestions', () => {
  it('requires agreement and reports only the actual contributing videos without saving tags', async () => {
    const result = await suggestEditorTagsFromSimilar(db, 1)
    expect(result.suggestions).toMatchObject([{tagId: 10, count: 2, neighborIds: [2, 3]}])
    expect(result.neighbors.map(row => row.id)).toEqual([2, 3])
    expect(findSimilarByClip).toHaveBeenCalledWith(db, 1, {limit: 49, encodeSeedIfMissing: false})
    expect(fixture.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId = 1').all()).toEqual([{tagId: 11}])
  })
  it('ignores deleted neighbors and does not count weak matches as support', async () => {
    fixture.sqlite.exec("UPDATE media SET deletedAt = '2026-12-05' WHERE id = 3")
    expect((await suggestEditorTagsFromSimilar(db, 1)).suggestions).toEqual([])
  })
  it('ignores deleted tags', async () => {
    fixture.sqlite.exec("UPDATE tags SET deletedAt = '2026-12-05' WHERE id = 10")
    expect((await suggestEditorTagsFromSimilar(db, 1)).suggestions).toEqual([])
  })
  it('does not treat filename parts as independent agreement', async () => {
    fixture.sqlite.exec("UPDATE media SET path = '/forest_002.mp4', name = 'Forest 002' WHERE id = 3; UPDATE media SET path = '/forest_001.mp4', name = 'Forest 001' WHERE id = 2")
    expect((await suggestEditorTagsFromSimilar(db, 1)).suggestions).toEqual([])
  })
  it('returns no hints when the seed is unindexed or removed', async () => {
    vi.mocked(findSimilarByClip).mockResolvedValue({seedId: 1, hasEmbedding: false, seedTileCount: 0, ids: [], hits: []})
    expect((await suggestEditorTagsFromSimilar(db, 1)).suggestions).toEqual([])
    vi.clearAllMocks()
    fixture.sqlite.exec("UPDATE media SET deletedAt = '2026-12-05' WHERE id = 1")
    expect((await suggestEditorTagsFromSimilar(db, 1)).suggestions).toEqual([])
    expect(findSimilarByClip).not.toHaveBeenCalled()
  })
})
