import {describe, expect, it} from 'vitest'
import {createStableMasonryPacker} from './stableMasonryColumns'

type Card = {id: number; h: number}
const cards = (...ids: number[]): Card[] => ids.map(id => ({id, h: 100}))
const height = (card: Card) => card.h
const ids = (columns: Array<{items: Array<{item: Card}>}>) => columns.map(column => column.items.map(({item}) => item.id))

describe('stable masonry columns', () => {
  it('keeps every remaining card in its column after a removal and refills the gap', () => {
    const pack = createStableMasonryPacker<Card>()
    expect(ids(pack(cards(1, 2, 3, 4, 5, 6), 3, height, 200))).toEqual([[1, 4], [2, 5], [3, 6]])
    expect(ids(pack(cards(1, 3, 4, 5, 6), 3, height, 200))).toEqual([[1, 4], [5], [3, 6]])
    expect(ids(pack(cards(1, 3, 4, 5, 6, 7), 3, height, 200))).toEqual([[1, 4], [5, 7], [3, 6]])
  })

  it('evens out columns after a bulk removal', () => {
    const pack = createStableMasonryPacker<Card>()
    pack(cards(1, 2, 3, 4, 5, 6, 7, 8), 2, height, 200)
    expect(ids(pack(cards(1, 3, 5, 7), 2, height, 200))).toEqual([[1, 3], [7, 5]])
  })

  it('repacks from scratch for another order or column count', () => {
    const pack = createStableMasonryPacker<Card>()
    pack(cards(1, 2, 3, 4), 2, height, 200)
    expect(ids(pack(cards(4, 3, 2, 1), 2, height, 200))).toEqual([[4, 2], [3, 1]])
    expect(ids(pack(cards(4, 3, 2, 1), 1, height, 200))).toEqual([[4, 3, 2, 1]])
  })
})
