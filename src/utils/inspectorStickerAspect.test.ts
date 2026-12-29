import {describe, expect, it} from 'vitest'
import {
  inspectorStickerAspect,
  inspectorStickerPileLayout,
  inspectorStickerRotatedBounds,
  inspectorStickerSize,
  inspectorTagAspectRatio,
} from './inspectorStickerAspect'

const video = {id: 1, type: 'video'}
const image = {id: 2, type: 'image'}
const audio = {id: 3, type: 'audio'}
const text = {id: 4, type: 'text'}
const comic = {id: 5, type: 'comic'}

describe('inspectorStickerAspect', () => {
  it('uses the tag category aspect from settings', () => {
    expect(inspectorStickerAspect({itemType: 'tag', view: 1, tagAspectRatio: 5 / 8})).toBe(5 / 8)
    expect(inspectorStickerAspect({itemType: 'tag', view: 1, tagAspectRatio: 0})).toBe(1)
    expect(inspectorTagAspectRatio({imageAspectRatio: 2 / 3})).toBe(2 / 3)
    expect(inspectorTagAspectRatio(null)).toBe(1)
  })

  it('matches media card previews by type', () => {
    expect(inspectorStickerAspect({itemType: 'media', view: 1, mediaType: video})).toBe(16 / 9)
    expect(inspectorStickerAspect({itemType: 'media', view: 1, mediaType: audio})).toBe(1)
    expect(inspectorStickerAspect({itemType: 'media', view: 1, mediaType: text})).toBe(1)
    expect(inspectorStickerAspect({itemType: 'media', view: 1, mediaType: comic})).toBe(5 / 7)
  })

  it('follows the image card view: wide cards, squares, or the photo itself', () => {
    const photo = {width: 800, height: 1200}
    expect(inspectorStickerAspect({itemType: 'media', view: 1, mediaType: image, media: photo})).toBe(16 / 9)
    expect(inspectorStickerAspect({itemType: 'media', view: 6, mediaType: image, media: photo})).toBe(1)
    expect(inspectorStickerAspect({itemType: 'media', view: 3, mediaType: image, media: photo})).toBeCloseTo(800 / 1200)
  })
})

describe('inspectorStickerSize', () => {
  it('keeps the card aspect inside the sticker box', () => {
    expect(inspectorStickerSize(16 / 9, 240)).toEqual({width: 240, height: 240 / (16 / 9)})
    const portrait = inspectorStickerSize(5 / 8, 240, 260)
    expect(portrait.height).toBe(260)
    expect(portrait.width).toBeCloseTo(260 * 5 / 8)
  })
})

describe('inspectorStickerPileLayout', () => {
  it('keeps the front card straight', () => {
    const layout = inspectorStickerPileLayout(344, [16 / 9, 16 / 9, 16 / 9], 11)
    expect(layout.stickers).toHaveLength(3)
    const front = layout.stickers[2]
    expect(front.rotate).toBe(0)
    expect(front.brightness).toBe(1)
    expect(layout.stickers[0].brightness).toBe(0.8)
    for (const sticker of layout.stickers) {
      expect(sticker.width).toBeLessThan(344)
      expect(sticker.width / sticker.height).toBeCloseTo(16 / 9)
    }
  })

  it.each([180, 344, 520])('leaves room for shadows around rotated cards at %ipx', width => {
    for (const aspects of [[5 / 8, 1, 16 / 9, 5 / 7], [1, 1], [16 / 9, 1, 1]]) {
      const layout = inspectorStickerPileLayout(width, aspects, 21)
      for (const card of layout.stickers) {
        const bounds = inspectorStickerRotatedBounds(card.width, card.height, card.rotate)
        const x = card.left + card.width / 2
        const y = card.top + card.height / 2
        expect(x - bounds.width / 2).toBeGreaterThanOrEqual(11.99)
        expect(x + bounds.width / 2).toBeLessThanOrEqual(width - 11.99)
        expect(y - bounds.height / 2).toBeGreaterThanOrEqual(11.99)
        expect(y + bounds.height / 2).toBeLessThanOrEqual(layout.height - 11.99)
      }
    }
  })

  it('exposes a different edge of each rear video across the available width', () => {
    const {stickers} = inspectorStickerPileLayout(344, Array(4).fill(16 / 9))
    const [back, right, left, front] = stickers
    expect(left.left).toBeLessThan(22)
    expect(right.left + right.width).toBeGreaterThan(322)
    expect(back.top).toBeLessThan(Math.min(left.top, right.top, front.top) - 12)
  })

  it('changes the fan when the selection seed changes', () => {
    const a = inspectorStickerPileLayout(344, [16 / 9, 1], 3)
    const b = inspectorStickerPileLayout(344, [16 / 9, 1], 4)
    expect(a.stickers[0].rotate).not.toBe(b.stickers[0].rotate)
  })

  it('returns an empty pile before the column is measured', () => {
    expect(inspectorStickerPileLayout(0, [1, 1])).toEqual({stickers: [], height: 132})
  })
})
