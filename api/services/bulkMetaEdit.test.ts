// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {installChangeHistory} from '../db/changeHistory'
import {applyBulkMetaEdit} from './bulkMetaEdit'
import type {ApiDb} from '../types/db'

describe('applyBulkMetaEdit remove selected tags', () => {
  let db: TestDb
  beforeEach(() => {
    db = createTestDb('bulk-meta-remove')
    installChangeHistory(db.sqlite)
    db.sqlite.exec(`
      INSERT INTO meta (id, name, type, createdAt, updatedAt) VALUES
        (1, 'Tags', 'array', '2026-01-01', '2026-01-01');
      INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES
        (1, 'First', 1, '2026-01-01', '2026-01-01'),
        (2, 'Second', 1, '2026-01-01', '2026-01-01'),
        (3, 'Third', 1, '2026-01-01', '2026-01-01');
      INSERT INTO media (id, path, name, createdAt, updatedAt) VALUES
        (1, '/one.mp4', 'One', '2026-01-01', '2026-01-01'),
        (2, '/two.mp4', 'Two', '2026-01-01', '2026-01-01');
      INSERT INTO tagsInMedia (mediaId, metaId, tagId) VALUES
        (1, 1, 1), (1, 1, 2), (1, 1, 3),
        (2, 1, 1), (2, 1, 2);
    `)
  })
  afterEach(() => closeTestDb(db))

  it('removes only the selected tags from media cards', async () => {
    const result = await applyBulkMetaEdit(db as unknown as ApiDb, {
      itemType: 'media',
      itemIds: [1, 2],
      changes: [{metaId: 1, metaType: 'array', editType: 4, value: [2, 99]}],
    })

    expect(result).toEqual({updated: 2, changes: 1})
    expect(
      db.sqlite.prepare('SELECT mediaId, tagId FROM tagsInMedia ORDER BY mediaId, tagId').all(),
    ).toEqual([
      {mediaId: 1, tagId: 1},
      {mediaId: 1, tagId: 3},
      {mediaId: 2, tagId: 1},
    ])
  })

  it('removes selected tags from parent tags', async () => {
    db.sqlite.exec(`
      INSERT INTO tagsInTags (parentTagId, metaId, tagId) VALUES
        (1, 1, 2), (1, 1, 3), (2, 1, 3);
    `)

    await applyBulkMetaEdit(db as unknown as ApiDb, {
      itemType: 'tag',
      itemIds: [1, 2],
      changes: [{metaId: 1, metaType: 'array', editType: 4, value: [3]}],
    })

    expect(
      db.sqlite.prepare('SELECT parentTagId, tagId FROM tagsInTags ORDER BY parentTagId, tagId').all(),
    ).toEqual([{parentTagId: 1, tagId: 2}])
  })
})

describe('applyBulkMetaEdit rating replace', () => {
  let db: TestDb
  beforeEach(() => {
    db = createTestDb('bulk-meta-rating')
    installChangeHistory(db.sqlite)
    db.sqlite.exec(`
      INSERT INTO media (id, path, name, rating, createdAt, updatedAt) VALUES
        (1, '/one.mp4', 'One', 5, '2026-01-01', '2026-01-01'),
        (2, '/two.mp4', 'Two', 4, '2026-01-01', '2026-01-01'),
        (3, '/three.mp4', 'Three', 3, '2026-01-01', '2026-01-01');
      INSERT INTO meta (id, name, type, createdAt, updatedAt) VALUES
        (1, 'Tags', 'array', '2026-01-01', '2026-01-01');
      INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES
        (1, 'Keep', 1, '2026-01-01', '2026-01-01');
      INSERT INTO tagsInMedia (mediaId, metaId, tagId) VALUES
        (1, 1, 1), (2, 1, 1);
    `)
  })
  afterEach(() => closeTestDb(db))

  const ratings = () =>
    db.sqlite.prepare('SELECT id, rating FROM media ORDER BY id').all()

  it('rejects an empty rating replace and leaves the rest of the batch untouched', async () => {
    await expect(applyBulkMetaEdit(db as unknown as ApiDb, {
      itemType: 'media',
      itemIds: [1, 2],
      changes: [{metaId: 1, metaType: 'array', editType: 2, value: []}],
      presetChanges: [{field: 'rating', editType: 2, value: 0}],
    })).rejects.toMatchObject({status: 400})

    expect(ratings()).toEqual([
      {id: 1, rating: 5},
      {id: 2, rating: 4},
      {id: 3, rating: 3},
    ])
    expect(
      db.sqlite.prepare('SELECT mediaId, tagId FROM tagsInMedia ORDER BY mediaId').all(),
    ).toEqual([{mediaId: 1, tagId: 1}, {mediaId: 2, tagId: 1}])
  })

  it('writes a half-star replace and still allows an explicit clear to zero', async () => {
    await applyBulkMetaEdit(db as unknown as ApiDb, {
      itemType: 'media',
      itemIds: [1, 2],
      presetChanges: [{field: 'rating', editType: 2, value: 4.5}],
    })
    expect(ratings()).toEqual([
      {id: 1, rating: 4.5},
      {id: 2, rating: 4.5},
      {id: 3, rating: 3},
    ])

    await applyBulkMetaEdit(db as unknown as ApiDb, {
      itemType: 'media',
      itemIds: [1],
      presetChanges: [{field: 'rating', editType: 1, value: 0}],
    })
    expect(ratings()).toEqual([
      {id: 1, rating: 0},
      {id: 2, rating: 4.5},
      {id: 3, rating: 3},
    ])
  })
})
