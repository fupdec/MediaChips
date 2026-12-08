import { describe, expect, it } from 'vitest'
import { collectMediaDragPaths } from './mediaDragOut'
import type { MediaItem } from '@shared/entities/media'

function media(id: number, path?: string): MediaItem {
  return { id, path } as MediaItem
}

describe('collectMediaDragPaths', () => {
  it('returns the card path when nothing is selected', () => {
    expect(collectMediaDragPaths(media(1, '/a.mp4'), [], {})).toEqual(['/a.mp4'])
  })

  it('returns empty when the card has no path', () => {
    expect(collectMediaDragPaths(media(1), [1], {})).toEqual([])
  })

  it('returns only the card when it is not in the selection', () => {
    expect(collectMediaDragPaths(
      media(1, '/a.mp4'),
      [2, 3],
      { entities: [media(2, '/b.mp4'), media(3, '/c.mp4')] },
    )).toEqual(['/a.mp4'])
  })

  it('returns all selected media paths when the card is selected', () => {
    expect(collectMediaDragPaths(
      media(2, '/b.mp4'),
      [1, 2, 3],
      {
        getItemById: (id) => ({
          1: media(1, '/a.mp4'),
          2: media(2, '/b.mp4'),
          3: media(3, '/c.mp4'),
        }[id]),
      },
    )).toEqual(['/a.mp4', '/b.mp4', '/c.mp4'])
  })

  it('skips selected items without paths and dedupes', () => {
    expect(collectMediaDragPaths(
      media(1, '/a.mp4'),
      [1, 2, 3],
      {
        entities: [
          media(1, '/a.mp4'),
          media(2),
          media(3, '/a.mp4'),
        ],
      },
    )).toEqual(['/a.mp4'])
  })
})


describe('indexed drag fallback lookups', () => {
  it('preserves source priority, first duplicates, selection order and unknown-ID skips', () => {
    expect(collectMediaDragPaths(media(1, '/own'), [3, 2, 99, 1, 4, 5], {
      getItemById: id => id === 3 ? media(3, '/main') : undefined,
      itemsOnPage: [media(2, '/page'), media(2, '/duplicate'), media(3, '/ignored'), media(4)],
      entities: [media(1, '/entity'), media(2, '/ignored'), media(4, '/no-fallback'), media(5, '/page')],
    })).toEqual(['/main', '/page', '/entity'])
  })

  it('indexes each fallback list once even when many selected IDs are missing', () => {
    let reads = 0
    const entities = Array.from({length: 100}, (_, index) => ({
      get id() { reads++; return index + 1 },
      path: `/file-${index}`,
    })) as MediaItem[]
    const selection = Array.from({length: 1000}, (_, index) => index + 1)
    expect(collectMediaDragPaths(media(1, '/own'), selection, {entities})).toHaveLength(100)
    expect(reads).toBe(100)
    reads = 0
    expect(collectMediaDragPaths(media(1, '/own'), [1], {
      entities,
      getItemById: () => media(1, '/main'),
    })).toEqual(['/main'])
    expect(reads).toBe(0)
  })

  it('retains the dragged path when no selected item can be resolved', () => {
    expect(collectMediaDragPaths(media(1, '/own'), [1, 2, NaN], {
      entities: [media(NaN, '/invalid')],
    })).toEqual(['/own'])
  })
})
