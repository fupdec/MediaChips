import {describe, expect, it} from 'vitest'
import {planTagMoves, buildOrganizeMoveItems, hasOrganizeByTagPrefs} from './organizeMediaByTag'

describe('organizeMediaByTag', () => {
  it('builds nested folders from meta tag structure', () => {
    const mediaById = new Map([
      [1, {
        id: 1,
        path: '/lib/a.mp4',
        tags: [
          {metaId: 10, tagId: 100},
          {metaId: 20, tagId: 200},
        ],
      }],
    ])
    const tagsById = new Map([
      [100, {id: 100, name: 'Studio'}],
      [200, {id: 200, name: 'Alice'}],
    ])

    const items = buildOrganizeMoveItems({
      ids: [1],
      root: '/Videos',
      metaIds: [10, 20],
      mediaById,
      tagsById,
    })

    expect(items).toMatchObject([{id: 1, folder: '/Videos/Studio/Alice'}])
  })

  it('skips missing meta levels and reports prefs validity', () => {
    const mediaById = new Map([
      [1, {id: 1, path: '/lib/b.mp4', tags: [{metaId: 20, tagId: 200}]}],
    ])
    const tagsById = new Map([[200, {id: 200, name: 'Alice'}]])
    const items = buildOrganizeMoveItems({
      ids: [1],
      root: '/Videos',
      metaIds: [10, 20],
      mediaById,
      tagsById,
    })
    expect(items).toMatchObject([{id: 1, folder: '/Videos/Alice'}])
    expect(hasOrganizeByTagPrefs({root: '/Videos', metaIds: [10]})).toBe(true)
    expect(hasOrganizeByTagPrefs({root: '', metaIds: [10]})).toBe(false)
  })

  it('excludes unsafe, ambiguous, untagged, unchanged and colliding paths', () => {
    const rows = planTagMoves({
      ids: [1, 2, 3, 4, 5, 6, 7],
      root: '/out',
      metaIds: [10],
      tagsById: new Map([[1, {name: 'Paris'}], [2, {name: '../escape'}]]),
      mediaById: new Map([[], [2], [1, 2], [1], [1], [1], [1]].map((tags, index) => [
        index + 1, {path: ['/a', '/b', '/c', '/out/Paris/d', '/e/a', '/f/A', '/g/z'][index],
          tags: tags.map(tagId => ({tagId, metaId: 10}))},
      ])),
    })
    expect(rows.map(row => row.reason)).toEqual(['missing', 'unsafe', 'ambiguous', 'unchanged', 'collision', 'collision', null])
    expect(rows.filter(row => row.move).map(row => row.target)).toEqual(['/out/Paris/z'])
  })
})
