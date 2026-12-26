// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {closeTestDb, createTestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import {remapMovedMediaPath, syncMediaPathsForMove, syncMediaPathsForMoves} from './browseMediaPathSync'

describe('remapMovedMediaPath', () => {
  it('rewrites a file path', () => {
    expect(remapMovedMediaPath('/media/a.mp4', '/media/a.mp4', '/other/a.mp4')).toBe('/other/a.mp4')
  })

  it('rewrites children of a moved folder and keeps the separator', () => {
    expect(remapMovedMediaPath(
      '/media/Movies/Action/a.mp4',
      '/media/Movies',
      '/disk/Movies',
    )).toBe('/disk/Movies/Action/a.mp4')

    expect(remapMovedMediaPath(
      'C:\\Videos\\Action\\a.mp4',
      'C:\\Videos',
      'D:\\Videos',
    )).toBe('D:\\Videos\\Action\\a.mp4')
  })

  it('does not treat a similarly named sibling as a child', () => {
    expect(remapMovedMediaPath('/media/Movies2/a.mp4', '/media/Movies', '/disk/Movies')).toBeNull()
  })
})

describe('remapMovedMediaPath letter case', () => {
  it('keeps folders apart that differ only in case where the disk does', () => {
    expect(remapMovedMediaPath('/media/movies/a.mp4', '/media/Movies', '/disk/Movies', false)).toBeNull()
    expect(remapMovedMediaPath('/media/Movies/a.mp4', '/media/Movies', '/disk/Movies', false)).toBe('/disk/Movies/a.mp4')
    expect(remapMovedMediaPath('/media/movies/a.mp4', '/media/Movies', '/disk/Movies', true)).toBe('/disk/Movies/a.mp4')
  })
})

describe('syncMediaPathsForMove', () => {
  it('updates matching media rows through the repository', () => {
    const updates: Array<{id: number; path: string}> = []
    const updated = syncMediaPathsForMove(
      {
        findByPaths: (paths) => paths.includes('/media/Movies')
          ? []
          : [],
        findIdAndPathByLikePatterns: () => [
          {id: 1, path: '/media/Movies/a.mp4'},
          {id: 2, path: '/media/Other/b.mp4'},
        ],
        updateById: (id, data) => {
          updates.push({id, path: String((data as {path?: string}).path || '')})
        },
      },
      '/media/Movies',
      '/disk/Movies',
    )

    expect(updated).toBe(1)
    expect(updates).toEqual([{id: 1, path: '/disk/Movies/a.mp4'}])
  })
})

describe('syncMediaPathsForMoves in a library', () => {
  it('moves the other cards when one new path is already taken', () => {
    const fixture = createTestDb('browse-path-sync')
    try {
      const repo = createMediaRepository(fixture.drizzle)
      const add = (file: string) => repo.create({path: file, basename: file.split('/').pop(), name: 'card'}).id
      const first = add('/media/Movies/a.mp4'), blocked = add('/media/Movies/b.mp4'), last = add('/media/Movies/c.mp4')
      add('/disk/Movies/b.mp4')
      const updated = fixture.sqlite.transaction(() => syncMediaPathsForMoves(repo as never, [{from: '/media/Movies', to: '/disk/Movies'}]))()
      expect(updated).toBe(2)
      expect([first, blocked, last].map((id) => repo.findById(id)?.path))
        .toEqual(['/disk/Movies/a.mp4', '/media/Movies/b.mp4', '/disk/Movies/c.mp4'])
    } finally {
      closeTestDb(fixture)
    }
  })
})
