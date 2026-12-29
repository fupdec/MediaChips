import {expect, it} from 'vitest'
import {createDrizzleClient} from '../client'
import {createMarksRepository} from './marks'
import {bulkMarksSchema} from '../../../shared/bulkMarks'

it('rejects empty edits, conflicting tag edits and timing changes', () => {
  for (const patch of [{}, {tagId: 5, icon: 'heart'}, {text: 'x', time: 2}]) {
    expect(bulkMarksSchema.safeParse({ids: [1], ...patch}).success).toBe(false)
  }
})

it('preserves timing and rolls back the group when a marker was trashed', () => {
  const {sqlite, drizzle} = createDrizzleClient(':memory:')
  try {
    sqlite.exec(`CREATE TABLE marks (id INTEGER PRIMARY KEY, type TEXT, text TEXT, icon TEXT,
      time INTEGER, end INTEGER, mediaId INTEGER, tagId INTEGER, deletedAt TEXT);
      INSERT INTO marks VALUES (1,'bookmark','a','flag',2,9,5,NULL,NULL),
        (2,'favorite','b','heart',3,NULL,6,NULL,NULL),(3,NULL,NULL,NULL,4,NULL,6,NULL,'deleted')`)
    sqlite.exec(`CREATE TABLE tags (id INTEGER PRIMARY KEY, metaId INTEGER, deletedAt TEXT);
      CREATE TABLE media (id INTEGER PRIMARY KEY, updatedAt TEXT);
      CREATE TABLE tagsInMedia (mediaId INTEGER, tagId INTEGER, metaId INTEGER);
      INSERT INTO tags VALUES (9, 4, NULL)`)
    const repo = createMarksRepository(drizzle)
    repo.updateSelected([1, 2], {text: 'new'})
    expect(repo.findById(1)).toMatchObject({text: 'new', icon: 'flag', time: 2, end: 9, mediaId: 5})
    expect(repo.findById(2)).toMatchObject({text: 'new', type: 'favorite', end: null})
    expect(() => repo.updateSelected([1, 3], {text: 'invalid'})).toThrow()
    expect(repo.findById(1)?.text).toBe('new')
    repo.updateSelected([1, 2], {type: 'meta', tagId: 9, text: null, icon: null})
    expect(sqlite.prepare('SELECT mediaId FROM tagsInMedia ORDER BY mediaId').all()).toEqual([{mediaId: 5}, {mediaId: 6}])
    expect(() => repo.updateSelected([1], {tagId: 404})).toThrow()
    expect(repo.findById(1)?.tagId).toBe(9)
  } finally {
    sqlite.close()
  }
})
