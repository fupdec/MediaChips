import {describe, expect, it} from 'vitest'
import {chunkIds, findTrashBatchIds, groupTrashBatches, loadAllTrashPages, matchesTrashSearch, rangeBetween, trashDisplayPath, trashPathParts} from './trashBatches'

describe('findTrashBatchIds', () => {
  const items = [
    {id: 1, deletedAt: '2026-11-29T11:30:11.575Z'},
    // A bulk delete in 500-row chunks: a few milliseconds apart.
    {id: 10, deletedAt: '2026-12-01T07:26:39.946Z'},
    {id: 11, deletedAt: '2026-12-01T07:26:39.962Z'},
    {id: 12, deletedAt: '2026-12-01T07:26:40.043Z'},
    {id: 20, deletedAt: '2026-12-01T09:00:00.000Z'},
    {id: 30, deletedAt: 'not a date'},
  ]

  it('selects the whole chain of chunks around the clicked item', () => {
    expect(findTrashBatchIds(items, 11).sort((a, b) => a - b)).toEqual([10, 11, 12])
  })

  it('keeps earlier and later deletions out', () => {
    expect(findTrashBatchIds(items, 1)).toEqual([1])
    expect(findTrashBatchIds(items, 20)).toEqual([20])
  })

  it('returns nothing for unknown or undated items', () => {
    expect(findTrashBatchIds(items, 999)).toEqual([])
    expect(findTrashBatchIds(items, 30)).toEqual([])
  })
})

describe('chunkIds', () => {
  it('splits into fixed-size chunks', () => {
    expect(chunkIds([1, 2, 3, 4, 5], 2)).toEqual([[1, 2], [3, 4], [5]])
    expect(chunkIds([], 2)).toEqual([])
  })
})

describe('loadAllTrashPages', () => {
  it('pages past the server cap until the reported count', async () => {
    const all = Array.from({length: 1203}, (_, index) => index)
    const offsets: number[] = []
    const result = await loadAllTrashPages(async (offset, limit) => {
      offsets.push(offset)
      return {items: all.slice(offset, offset + limit), count: all.length}
    })
    expect(result.items).toEqual(all)
    expect(result.count).toBe(1203)
    expect(offsets).toEqual([0, 500, 1000])
  })

  it('stops on an empty page even if the count is stale', async () => {
    let calls = 0
    const result = await loadAllTrashPages(async () => {
      calls++
      return {items: calls === 1 ? [1, 2] : [], count: 10}
    })
    expect(result.items).toEqual([1, 2])
    expect(calls).toBe(2)
  })
})

describe('groupTrashBatches', () => {
  it('groups chunked deletions into one batch, newest batch first', () => {
    const batches = groupTrashBatches([
      {id: 1, deletedAt: '2026-11-29T11:30:11.575Z'},
      {id: 10, deletedAt: '2026-12-01T07:26:39.946Z'},
      {id: 11, deletedAt: '2026-12-01T07:26:40.043Z'},
      {id: 2, deletedAt: '2026-11-29T11:30:11.575Z'},
      {id: 99, deletedAt: 'bad'},
    ])
    expect(batches.map(batch => [batch.key, batch.ids])).toEqual([
      ['2026-12-01T07:26:39.946Z', [10, 11]],
      ['2026-11-29T11:30:11.575Z', [1, 2]],
    ])
  })
})

describe('rangeBetween', () => {
  it('returns the inclusive range in either direction', () => {
    expect(rangeBetween(['a', 'b', 'c', 'd'], 'b', 'd')).toEqual(['b', 'c', 'd'])
    expect(rangeBetween(['a', 'b', 'c', 'd'], 'c', 'a')).toEqual(['a', 'b', 'c'])
  })

  it('falls back to the target when the anchor is gone', () => {
    expect(rangeBetween(['a', 'b'], 'z', 'b')).toEqual(['b'])
    expect(rangeBetween(['a', 'b'], 'a', 'z')).toEqual([])
  })
})

describe('matchesTrashSearch', () => {
  const item = {name: 'Marina Juicy Blonde', originalPath: '/Volumes/pron/#torrents/21.10.24/x.mp4'}
  it('matches every word across name and path, ignoring case', () => {
    expect(matchesTrashSearch(item, '')).toBe(true)
    expect(matchesTrashSearch(item, 'marina #TORRENTS')).toBe(true)
    expect(matchesTrashSearch(item, 'marina #best')).toBe(false)
  })
})

describe('trashPathParts', () => {
  it('drops the connection id, query and escapes of remote paths', () => {
    expect(trashPathParts('nas://bf3bd043-6e5f/pron/%23best/Hitch-hiking%20Wet%2C%20Eden.mp4?v=3ac9ad')).toEqual({
      source: 'nas', path: '/pron/#best/Hitch-hiking Wet, Eden.mp4',
    })
    expect(trashPathParts('gdrive://1zeefMvpS')).toEqual({source: 'gdrive', path: '1zeefMvpS'})
    expect(trashPathParts('https://example.com/a%20b.mp4')).toEqual({source: 'web', path: 'example.com/a b.mp4'})
  })

  it('keeps local paths and broken escapes as they are', () => {
    expect(trashPathParts('/Volumes/pron/100%25 real.mp4')).toEqual({source: 'local', path: '/Volumes/pron/100%25 real.mp4'})
    expect(trashPathParts('nas://x/bad%E0%A4%A')).toEqual({source: 'nas', path: '/bad%E0%A4%A'})
    expect(trashDisplayPath(null)).toBe('')
  })
})
