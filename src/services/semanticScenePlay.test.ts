import {describe, expect, it} from 'vitest'
import {
  buildSemanticPlaylist,
  countSeekableHits,
  parseSemanticHits,
  hasSemanticSceneTarget,
  hasUsableSceneSeek,
  pickFirstSeekableInTopN,
} from './semanticScenePlay'

describe('hasUsableSceneSeek', () => {
  it('accepts positive finite times', () => {
    expect(hasUsableSceneSeek(12.5)).toBe(true)
    expect(hasUsableSceneSeek(0)).toBe(false)
    expect(hasUsableSceneSeek(null)).toBe(false)
    expect(hasUsableSceneSeek(Number.NaN)).toBe(false)
  })
})

describe('hasSemanticSceneTarget', () => {
  it('accepts seek time or CLIP tile index', () => {
    expect(hasSemanticSceneTarget({segmentStart: 12})).toBe(true)
    expect(hasSemanticSceneTarget({semanticTileIndex: 8})).toBe(true)
    expect(hasSemanticSceneTarget({segmentStart: 0})).toBe(false)
    expect(hasSemanticSceneTarget({})).toBe(false)
  })
})

describe('pickFirstSeekableInTopN', () => {
  it('returns first seekable within top N and keeps later order for caller', () => {
    const playlist = [
      {id: 1, segmentStart: undefined},
      {id: 2, segmentStart: null},
      {id: 3, segmentStart: 42},
      {id: 4, segmentStart: 99},
    ]
    const picked = pickFirstSeekableInTopN(playlist, 5)
    expect(picked.startIndex).toBe(2)
    expect(picked.item?.id).toBe(3)
  })

  it('prefers tile-backed hits when segmentStart is missing', () => {
    const playlist = [
      {id: 1},
      {id: 2, semanticTileIndex: 8},
    ]
    const picked = pickFirstSeekableInTopN(playlist, 5)
    expect(picked.startIndex).toBe(1)
    expect(picked.item?.id).toBe(2)
  })

  it('falls back to first item when none seekable in top N', () => {
    const playlist = [
      {id: 1},
      {id: 2},
      {id: 3, segmentStart: 10},
    ]
    const picked = pickFirstSeekableInTopN(playlist, 2)
    expect(picked.startIndex).toBe(0)
    expect(picked.item?.id).toBe(1)
  })

  it('handles empty playlist', () => {
    expect(pickFirstSeekableInTopN([], 5)).toEqual({startIndex: 0, item: null})
  })
})

describe('countSeekableHits', () => {
  it('counts usable scene times', () => {
    expect(countSeekableHits([
      {time: null},
      {time: 0},
      {time: 3},
      {time: 8},
    ])).toBe(2)
  })
})

describe('parseSemanticHits', () => {
  it('keeps valid ids in rank order and scene positions per id', () => {
    const hits = parseSemanticHits({
      ids: [5, '3', 0, -1, 'x', 7],
      hits: [{id: 5, time: 12.5, tileIndex: 2}, {id: 3, time: -1, tileIndex: 'a'}, {id: 'bad', time: 4}, {id: 7, time: 0}],
    })
    expect(hits.ids).toEqual([5, 3, 7])
    expect([...hits.times]).toEqual([[5, 12.5], [7, 0]])
    expect([...hits.tiles]).toEqual([[5, 2]])
    // A scene at 0 s is not worth a jump.
    expect(hits.seekableCount).toBe(1)
  })

  it('prefers the server count of seekable hits and survives an empty response', () => {
    expect(parseSemanticHits({ids: [1], hits: [{id: 1, time: 9}], seekableCount: 4}).seekableCount).toBe(4)
    expect(parseSemanticHits(null)).toMatchObject({ids: [], seekableCount: 0})
  })
})

describe('buildSemanticPlaylist', () => {
  it('plays matching videos in rank order from their scene', () => {
    const hits = parseSemanticHits({ids: [2, 1, 3, 4], hits: [{id: 1, time: 30, tileIndex: 4}, {id: 3, tileIndex: 1}]})
    const items = new Map([
      [1, {id: 1, path: '/a.mp4', kind: 'video'}],
      [2, {id: 2, path: '/b.mp4', kind: 'video'}],
      [3, {id: 3, path: '/c.jpg', kind: 'image'}],
      [4, {id: 4, path: '', kind: 'video'}],
    ])
    const playlist = buildSemanticPlaylist(hits, items, (item) => item.kind === 'video')
    expect(playlist).toEqual([
      {id: 2, path: '/b.mp4', kind: 'video'},
      {id: 1, path: '/a.mp4', kind: 'video', segmentStart: 30, semanticTileIndex: 4},
    ])
  })
})
