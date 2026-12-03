/**
 * @vitest-environment node
 */
import {describe, expect, it} from 'vitest'
import {closeTestDb, createTestDb} from '../testUtils/createTestDb'
import {createTagPhotosRepository, listFaceReferencePhotoIds} from './tagPhotos'

function setup() {
  const handle = createTestDb('tag-photos')
  handle.sqlite.exec(`
    INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES
      (1, 'Alice', 7, '2024', '2024'),
      (2, 'Bob', 7, '2024', '2024');
  `)
  return {...handle, repo: createTagPhotosRepository(handle.drizzle)}
}

const photo = (tagId: number) => ({tagId, source: 'upload' as const, width: 100, height: 200})

describe('tag photos repository', () => {
  it('appends photos in order per tag', () => {
    const {repo, sqlite, dbPath} = setup()
    const a = repo.insert(photo(1))
    const b = repo.insert(photo(1))
    const other = repo.insert(photo(2))

    expect([a.sortOrder, b.sortOrder, other.sortOrder]).toEqual([0, 1, 0])
    expect(repo.listByTagId(1).map((row) => row.id)).toEqual([a.id, b.id])
    expect(repo.countByTagId(1)).toBe(2)
    closeTestDb({sqlite, dbPath})
  })

  it('reorders, ignoring foreign and duplicate ids and keeping unlisted photos last', () => {
    const {repo, sqlite, dbPath} = setup()
    const [a, b, c] = [repo.insert(photo(1)), repo.insert(photo(1)), repo.insert(photo(1))]
    const foreign = repo.insert(photo(2))

    repo.reorder(1, [c.id, foreign.id, c.id, a.id])

    expect(repo.listByTagId(1).map((row) => row.id)).toEqual([c.id, a.id, b.id])
    expect(repo.listByTagId(2).map((row) => row.id)).toEqual([foreign.id])
    closeTestDb({sqlite, dbPath})
  })

  it('deletes only inside the given tag', () => {
    const {repo, sqlite, dbPath} = setup()
    const a = repo.insert(photo(1))

    expect(repo.delete(2, a.id)).toBe(false)
    expect(repo.delete(1, a.id)).toBe(true)
    expect(repo.listByTagId(1)).toEqual([])
    closeTestDb({sqlite, dbPath})
  })

  it('moves photos to another tag after its own', () => {
    const {repo, sqlite, dbPath} = setup()
    const own = repo.insert(photo(2))
    const a = repo.insert(photo(1))
    const b = repo.insert(photo(1))

    repo.moveAll(1, 2)

    expect(repo.listByTagId(2).map((row) => row.id)).toEqual([own.id, a.id, b.id])
    expect(repo.listByTagId(1)).toEqual([])
    closeTestDb({sqlite, dbPath})
  })

  it('removes photo rows when the tag is hard-deleted', () => {
    const {repo, sqlite, dbPath} = setup()
    repo.insert(photo(1))

    sqlite.exec('DELETE FROM tags WHERE id = 1')

    expect(repo.countByTagId(1)).toBe(0)
    closeTestDb({sqlite, dbPath})
  })

  it('offers favorites first, then the tag order, and at most the reference limit', () => {
    const {repo, drizzle, sqlite, dbPath} = setup()
    const ids = Array.from({length: 15}, () => repo.insert(photo(1)).id)
    repo.update(1, ids[9], {favorite: true})
    repo.update(1, ids[12], {favorite: true})

    const picked = listFaceReferencePhotoIds(drizzle, 1)

    expect(picked).toHaveLength(12)
    expect(picked.slice(0, 4)).toEqual([ids[9], ids[12], ids[0], ids[1]])
    expect(listFaceReferencePhotoIds(drizzle, 2)).toEqual([])
    closeTestDb({sqlite, dbPath})
  })
})

it('keeps attribution when photo details or tag ownership change', () => {
  const {repo, sqlite, dbPath} = setup()
  try {
    const attribution = {
      provider: 'openverse' as const, identifier: 'image-id', creator: 'Alice', creatorUrl: null,
      sourceUrl: 'https://example.org/photo', license: 'CC0',
      licenseUrl: 'https://creativecommons.org/publicdomain/zero/1.0/', attribution: 'Alice',
    }
    const row = repo.insert({...photo(1), attribution})
    repo.update(1, row.id, {caption: 'My caption'})
    repo.moveAll(1, 2)
    expect(repo.findById(2, row.id)?.attribution).toEqual(attribution)
  } finally { closeTestDb({sqlite, dbPath}) }
})
