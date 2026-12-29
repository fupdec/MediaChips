import {describe, expect, it} from 'vitest'
import {
  inspectorStickerAspect,
  inspectorStickerPileAdvance,
  inspectorStickerPileLayout,
  inspectorStickerRotatedBounds,
  inspectorStickerSize,
  inspectorStickerThumbFit,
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

  it('uses the ratio of a custom section, except in the mosaic and squares', () => {
    const custom = (type: string) => ({id: 9, type, custom: true, imageAspectRatio: 2 / 3})
    for (const type of ['video', 'image', 'audio', 'text', 'comic', 'file']) {
      expect(inspectorStickerAspect({itemType: 'media', view: 1, mediaType: custom(type)})).toBe(2 / 3)
    }
    expect(inspectorStickerAspect({itemType: 'media', view: 6, mediaType: custom('image')})).toBe(1)
    expect(inspectorStickerThumbFit({itemType: 'media', view: 1, mediaType: custom('comic')})).toBe('contain')
    const portrait = {width: 1000, height: 1500}
    expect(inspectorStickerThumbFit({itemType: 'media', view: 1, mediaType: custom('video'), media: portrait})).toBe('cover')
  })

  it('follows the image card view: wide cards, squares, or the photo itself', () => {
    const photo = {width: 800, height: 1200}
    expect(inspectorStickerAspect({itemType: 'media', view: 1, mediaType: image, media: photo})).toBe(16 / 9)
    expect(inspectorStickerAspect({itemType: 'media', view: 6, mediaType: image, media: photo})).toBe(1)
    expect(inspectorStickerAspect({itemType: 'media', view: 3, mediaType: image, media: photo})).toBeCloseTo(800 / 1200)
  })
})

describe('inspectorStickerThumbFit', () => {
  it('matches the card preview crop for each type and view', () => {
    expect(inspectorStickerThumbFit({itemType: 'tag', view: 1})).toBe('cover')
    expect(inspectorStickerThumbFit({itemType: 'media', view: 1, mediaType: comic})).toBe('fill')
    expect(inspectorStickerThumbFit({itemType: 'media', view: 1, mediaType: audio})).toBe('cover')
    expect(inspectorStickerThumbFit({
      itemType: 'media',
      view: 1,
      mediaType: video,
      media: {width: 1920, height: 1080},
    })).toBe('cover')
    expect(inspectorStickerThumbFit({
      itemType: 'media',
      view: 1,
      mediaType: video,
      media: {width: 1080, height: 1920},
    })).toBe('contain')
    expect(inspectorStickerThumbFit({itemType: 'media', view: 1, mediaType: image})).toBe('contain')
    expect(inspectorStickerThumbFit({itemType: 'media', view: 3, mediaType: image})).toBe('cover')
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
    for (const aspects of [[5 / 8, 1, 16 / 9, 5 / 7], [1, 1], [16 / 9, 1, 1], Array(60).fill(16 / 9), Array(10).fill(6)]) {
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

  it('scatters the pile across the column width and height', () => {
    for (const aspects of [[16 / 9, 16 / 9], [16 / 9, 16 / 9, 16 / 9, 16 / 9], [5 / 8, 5 / 8, 5 / 8], [1, 16 / 9, 5 / 8, 1]]) {
      for (const seed of [3, 11, 21, 42]) {
        const width = 344
        const layout = inspectorStickerPileLayout(width, aspects, seed)
        let minL = Infinity
        let maxR = -Infinity
        let minT = Infinity
        let maxB = -Infinity
        for (const card of layout.stickers) {
          const bounds = inspectorStickerRotatedBounds(card.width, card.height, card.rotate)
          const x = card.left + card.width / 2
          const y = card.top + card.height / 2
          minL = Math.min(minL, x - bounds.width / 2)
          maxR = Math.max(maxR, x + bounds.width / 2)
          minT = Math.min(minT, y - bounds.height / 2)
          maxB = Math.max(maxB, y + bounds.height / 2)
        }
        expect(maxR - minL).toBeGreaterThan(width - 32)
        expect(maxB - minT).toBeGreaterThan(layout.height - 32)
      }
    }
  })

  it('sets the pair apart so the second card stays visible', () => {
    for (const seed of [3, 11, 21, 42]) {
      const {stickers, height} = inspectorStickerPileLayout(344, [16 / 9, 16 / 9], seed)
      const rear = stickers[0]
      const front = stickers[1]
      const rearCx = rear.left + rear.width / 2
      const rearCy = rear.top + rear.height / 2
      const frontCx = front.left + front.width / 2
      const frontCy = front.top + front.height / 2
      expect(Math.hypot(rearCx - frontCx, rearCy - frontCy)).toBeGreaterThan(90)
      const overlapW = Math.max(0, Math.min(rear.left + rear.width, front.left + front.width) - Math.max(rear.left, front.left))
      const overlapH = Math.max(0, Math.min(rear.top + rear.height, front.top + front.height) - Math.max(rear.top, front.top))
      const visible = 1 - (overlapW * overlapH) / (rear.width * rear.height)
      expect(visible).toBeGreaterThan(0.45)
      expect(Math.abs(frontCx - 172) > 18 || Math.abs(frontCy - height / 2) > 28).toBe(true)
    }
  })

  it('changes sticker placement when the selection seed changes', () => {
    const a = inspectorStickerPileLayout(344, [16 / 9, 1], 3)
    const b = inspectorStickerPileLayout(344, [16 / 9, 1], 4)
    expect(a.stickers[0].rotate).not.toBe(b.stickers[0].rotate)
    expect(a.stickers[0].left).not.toBe(b.stickers[0].left)
    expect(a.stickers[1].rotate).toBe(0)
    expect(b.stickers[1].rotate).toBe(0)
  })

  it('returns an empty pile before the column is measured', () => {
    expect(inspectorStickerPileLayout(0, [1, 1])).toEqual({stickers: [], height: 132})
  })
})

describe('inspectorStickerPileAdvance', () => {
  const cards = (ids: number[], aspect = 16 / 9) => ids.map(id => ({id, aspect}))

  it('shrinks a wide pile again after removing the portrait preview', () => {
    const wide = cards([1, 2])
    const first = inspectorStickerPileAdvance(344, wide)
    const mixed = inspectorStickerPileAdvance(344, [...wide, ...cards([3], 2 / 3)], first)
    expect(first.height).toBeLessThan(inspectorStickerPileLayout(344, [4 / 3, 4 / 3]).height)
    expect(mixed.height).toBe(344)
    expect(inspectorStickerPileAdvance(344, wide, mixed).height).toBe(first.height)
  })

  it('keeps earlier sticker poses when the next card lands on the pile', () => {
    const first = inspectorStickerPileAdvance(344, cards([1, 2, 3]))
    const next = inspectorStickerPileAdvance(344, cards([1, 2, 3, 4]), first)
    expect(next.stickers.map(sticker => sticker.id)).toEqual([1, 2, 3, 4])
    for (const id of [1, 2, 3]) {
      const before = first.stickers.find(sticker => sticker.id === id)!
      const after = next.stickers.find(sticker => sticker.id === id)!
      expect(after.left).toBeCloseTo(before.left)
      expect(after.top).toBeCloseTo(before.top)
      expect(after.rotate).toBe(before.rotate)
    }
    expect(next.stickers[3].rotate).toBe(0)
    const added = next.stickers[3]
    const bounds = inspectorStickerRotatedBounds(added.width, added.height, added.rotate)
    expect(added.left + added.width / 2 - bounds.width / 2).toBeGreaterThanOrEqual(11.99)
    expect(added.top + added.height / 2 + bounds.height / 2).toBeLessThanOrEqual(next.height - 11.99)
  })

  it('keeps the new sticker pose when the same card is laid out again', () => {
    const first = inspectorStickerPileAdvance(344, cards([1, 2]))
    const added = inspectorStickerPileAdvance(344, cards([1, 2, 3]), first)
    const again = inspectorStickerPileAdvance(344, cards([1, 2, 3]), added)
    expect(again.stickers[2]).toMatchObject({
      id: 3,
      left: added.stickers[2].left,
      top: added.stickers[2].top,
      rotate: added.stickers[2].rotate,
    })
  })

  it('leaves the remaining stickers in place when one card is removed', () => {
    const first = inspectorStickerPileAdvance(344, cards([1, 2, 3, 4]))
    const next = inspectorStickerPileAdvance(344, cards([1, 2, 4]), first)
    for (const id of [1, 2, 4]) {
      const before = first.stickers.find(sticker => sticker.id === id)!
      const after = next.stickers.find(sticker => sticker.id === id)!
      expect(after.left).toBeCloseTo(before.left)
      expect(after.top).toBeCloseTo(before.top)
      expect(after.rotate).toBe(before.rotate)
    }
  })

  it('starts a new pile when none of the previous cards remain', () => {
    const first = inspectorStickerPileAdvance(344, cards([1, 2]))
    const next = inspectorStickerPileAdvance(344, cards([8, 9]), first)
    expect(next.stickers.map(sticker => sticker.id)).toEqual([8, 9])
    expect(next.stickers[0].left).not.toBe(first.stickers[0].left)
  })

  it('lands the second card away from the first', () => {
    const first = inspectorStickerPileAdvance(344, cards([1]))
    const next = inspectorStickerPileAdvance(344, cards([1, 2]), first)
    const a = next.stickers[0]
    const b = next.stickers[1]
    const dx = (a.left + a.width / 2) - (b.left + b.width / 2)
    const dy = (a.top + a.height / 2) - (b.top + b.height / 2)
    expect(Math.hypot(dx, dy)).toBeGreaterThan(90)
    expect(b.rotate).toBe(0)
  })

  it('gives later cards their own random place', () => {
    const pair = inspectorStickerPileAdvance(344, cards([1, 2]))
    const next = inspectorStickerPileAdvance(344, cards([1, 2, 3]), pair)
    const other = inspectorStickerPileAdvance(344, cards([1, 2, 4]), pair)
    expect(next.stickers[0].left).toBeCloseTo(pair.stickers[0].left)
    expect(next.stickers[1].top).toBeCloseTo(pair.stickers[1].top)
    expect(next.stickers[2].rotate).toBe(0)
    expect(
      next.stickers[2].left !== other.stickers[2].left
      || next.stickers[2].top !== other.stickers[2].top,
    ).toBe(true)
  })
})
