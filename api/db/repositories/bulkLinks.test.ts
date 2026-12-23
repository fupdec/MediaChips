/** @vitest-environment node */
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../testUtils/createTestDb'
import {createMediaRepository} from './media'
import {createMediaInPlaylistsRepository} from './mediaInPlaylists'
import {createTagsInMediaRepository} from './tagsInMedia'

let fixture: TestDb, ids: number[]
beforeEach(() => {
  fixture = createTestDb('bulk-links')
  const media = createMediaRepository(fixture.drizzle)
  ids = Array.from({length: 5}, (_, i) => media.create({path: `/${i}.mp4`, basename: `${i}.mp4`, name: `${i}`}).id)
  fixture.sqlite.exec("INSERT INTO playlists (id, name, createdAt, updatedAt) VALUES (900, 'List', '2026', '2026')")
})
afterEach(() => closeTestDb(fixture))

describe('adding many files to a playlist', () => {
  it('appends in the given order and tells new, existing and missing files apart', () => {
    const repo = createMediaInPlaylistsRepository(fixture.drizzle)
    expect(repo.addMany(900, [ids[2], ids[0]])).toEqual({added: 2, existing: 0, missingIds: []})
    expect(repo.addMany(900, [ids[4], ids[0], 99999, ids[1], ids[4]])).toEqual({added: 2, existing: 1, missingIds: [99999]})
    expect(fixture.sqlite.prepare('SELECT mediaId FROM mediaInPlaylists WHERE playlistId = 900 ORDER BY "order"').all())
      .toEqual([ids[2], ids[0], ids[4], ids[1]].map(mediaId => ({mediaId})))
  })
})

describe('bulk tag links', () => {
  it('returns only the links that did not exist before', () => {
    const repo = createTagsInMediaRepository(fixture.drizzle)
    const links = ids.map(mediaId => ({mediaId, tagId: 1, metaId: 1}))
    expect(repo.bulkCreate(links.slice(0, 2))).toHaveLength(2)
    expect(repo.bulkCreate(links).map(row => row.mediaId)).toEqual(ids.slice(2))
  })

  it('saves nothing when a later part of the batch is rejected', () => {
    const repo = createTagsInMediaRepository(fixture.drizzle)
    // Enough rows for several statements; the last one violates a trigger.
    fixture.sqlite.exec("CREATE TRIGGER reject_tag BEFORE INSERT ON tagsInMedia WHEN NEW.tagId = 5000 BEGIN SELECT RAISE(ABORT, 'rejected'); END")
    const links = Array.from({length: 5000}, (_, i) => ({mediaId: ids[0], tagId: i + 1, metaId: 1}))
    expect(() => repo.bulkCreate(links)).toThrow()
    expect(fixture.sqlite.prepare('SELECT COUNT(*) AS n FROM tagsInMedia').get()).toEqual({n: 0})
  })
})
