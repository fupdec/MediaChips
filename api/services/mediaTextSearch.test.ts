/** @vitest-environment node */
import {afterEach, beforeEach, expect, it} from 'vitest'
import {closeTestDb, createTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {findMediaByText} from './mediaTextSearch'

let db: TestDb
beforeEach(() => {
  db = createTestDb('media-text-search')
  const at = "'2024-01-01','2024-01-01'"
  db.sqlite.exec(`
    INSERT INTO media (id, path, name, deletedAt, createdAt, updatedAt) VALUES
      (1, '/films/one.mp4', 'one', NULL, ${at}), (2, '/films/Moskva.mp4', 'Moskva', NULL, ${at}),
      (3, '/other/100%.mp4', '100%', NULL, ${at}), (4, '/films/gone.mp4', 'gone', '2024-02-02', ${at});
    INSERT INTO meta (id, name, type, createdAt, updatedAt) VALUES (1, 'People', 'array', ${at});
    INSERT INTO tags (id, name, synonyms, metaId, createdAt, updatedAt) VALUES (1, 'Velicity Stone', 'Vel', 1, ${at});
    INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (1, 1, 1), (4, 1, 1);
  `)
})
afterEach(() => closeTestDb(db))

it('matches every word in names, paths, tags and synonyms', () => {
  expect(findMediaByText(db, 'films stone')).toEqual({ids: [1]})
  expect(findMediaByText(db, 'vel')).toEqual({ids: [1]})
  expect(findMediaByText(db, '0%')).toEqual({ids: [3]})
  expect(findMediaByText(db, ' ')).toEqual({ids: []})
  expect(findMediaByText(db, 'gone')).toEqual({ids: []})
})
it('understands names written by ear or in another alphabet', () => {
  expect(findMediaByText(db, 'велисити стоун')).toEqual({ids: [1], similar: 'Velicity Stone'})
  expect(findMediaByText(db, 'москва')).toMatchObject({ids: [2]})
})
