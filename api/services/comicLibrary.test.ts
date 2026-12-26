/** @vitest-environment node */
import {afterEach, beforeEach, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {getContinueWatching} from './homeMedia'
import {buildMediaFilterQuery, getSortExpression} from './mediaFilterSql'
import {mergeMediaItemsTx} from './mediaMerge'

let fixture: TestDb
let db: ApiDb
beforeEach(() => {
  fixture = createTestDb('comic-library')
  db = {sqlite: fixture.sqlite, drizzle: fixture.drizzle} as ApiDb
  fixture.sqlite.exec(`
    INSERT INTO media(id,path,name,mediaTypeId,viewedAt,createdAt,updatedAt) VALUES
      (1,'/1.cbz','c',5,'2026-01-01','2026','2026'), (2,'/2.cbz','b',5,'2026-01-03','2026','2026'),
      (3,'/3.cbz','a',5,'2026-01-04','2026','2026'), (4,'/4.cbz','z',5,NULL,'2026','2026'),
      (9,'/9.mp4','v',1,'2026-01-02','2026','2026');
    INSERT INTO videoMetadata(mediaId,time,duration) VALUES (9,10,100);
    INSERT INTO comicMetadata(mediaId,pageCount,series,number,currentPage,finished,readAt) VALUES
      (1,20,'Saga','10',5,0,'2026-01-01'), (2,30,'Saga','2',3,0,'2026-01-03'), (3,40,NULL,NULL,39,1,'2026-01-04');`)
})
afterEach(() => closeTestDb(fixture))

const ids = (filter: object) => {
  const query = buildMediaFilterQuery([{active: true, ...filter}], {mediaTypeId: 5})
  if (!query.ok) throw new Error(query.reason)
  return fixture.sqlite.prepare(`SELECT media.id FROM media ${query.joinSql} WHERE ${query.whereSql} ORDER BY media.id`)
    .pluck().all(query.replacements)
}

it('mixes started comics with started videos on the home page', async () => {
  expect((await getContinueWatching(db)).map((item) => item.id)).toEqual([2, 9, 1])
  expect((await getContinueWatching(db, 1)).map((item) => item.id)).toEqual([2])
})

it('filters by comic fields, counting never opened comics as unread', () => {
  expect(ids({param: 'pageCount', type: 'number', cond: '>', val: 25})).toEqual([2, 3])
  expect(ids({param: 'series', type: 'string', cond: 'like', val: 'sag'})).toEqual([1, 2])
  expect(ids({param: 'comicFinished', type: 'boolean', cond: '='})).toEqual([3])
  expect(ids({param: 'comicFinished', type: 'boolean', cond: '!='})).toEqual([1, 2, 4])
})

it('sorts issues of a series by number', () => {
  const sorted = fixture.sqlite.prepare(
    `SELECT media.id FROM media WHERE mediaTypeId = 5 AND id < 4 ORDER BY ${getSortExpression('series')}`,
  ).pluck().all()
  expect(sorted).toEqual([2, 1, 3])
})

it('keeps the furthest place when copies of a comic are merged', () => {
  fixture.sqlite.exec('UPDATE comicMetadata SET pageCount = 30 WHERE mediaId = 1')
  fixture.drizzle.transaction((tx) => mergeMediaItemsTx(tx, {survivorId: 2, sourceIds: [1]}))
  expect(fixture.sqlite.prepare('SELECT mediaId, currentPage, finished, readAt FROM comicMetadata ORDER BY mediaId').all()).toEqual([
    {mediaId: 2, currentPage: 5, finished: 0, readAt: '2026-01-03'},
    {mediaId: 3, currentPage: 39, finished: 1, readAt: '2026-01-04'},
  ])
})
