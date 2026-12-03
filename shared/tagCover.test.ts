import {describe, expect, it} from 'vitest'
import {
  isTagImageSlot,
  normalizeTagCrop,
  resolveCropRect,
  TAG_CROP_CENTER,
  slotAspectRatio,
  slotOutputSize,
  tagImageSlotFileName,
} from './tagCover'

describe('normalizeTagCrop', () => {
  it('keeps a valid crop', () => {
    expect(normalizeTagCrop({x: 0.1, y: 0.2, w: 0.5, h: 0.6})).toEqual({x: 0.1, y: 0.2, w: 0.5, h: 0.6})
  })

  it('rejects junk and tiny crops', () => {
    expect(normalizeTagCrop(null)).toBeNull()
    expect(normalizeTagCrop({x: 0, y: 0, w: 'a', h: 1})).toBeNull()
    expect(normalizeTagCrop({x: 0, y: 0, w: 0.01, h: 1})).toBeNull()
    expect(normalizeTagCrop({x: 0, y: 0, w: Number.NaN, h: 1})).toBeNull()
  })

  it('pulls a crop that sticks out back into the photo', () => {
    const crop = normalizeTagCrop({x: -0.2, y: 0.8, w: 0.9, h: 0.9})!
    expect(crop.x).toBe(0)
    expect(crop.y + crop.h).toBeLessThanOrEqual(1)
    expect(crop.x + crop.w).toBeLessThanOrEqual(1)
  })
})

describe('slots', () => {
  it('knows its slots', () => {
    expect(isTagImageSlot('main')).toBe(true)
    expect(isTagImageSlot('alt')).toBe(false)
  })

  it('shapes the slots', () => {
    expect(slotAspectRatio('avatar', 0.625)).toBe(1)
    expect(slotAspectRatio('main', 0.625)).toBe(0.625)
    expect(slotAspectRatio('main', null)).toBe(1)
    expect(slotOutputSize('main', 0.5)).toEqual({width: 600, height: 1200})
    expect(slotOutputSize('avatar', 1)).toEqual({width: 320, height: 320})
  })

  it('names the file', () => {
    expect(tagImageSlotFileName(7, 'header')).toBe('7_header.jpg')
  })
})

describe('resolveCropRect', () => {
  it('cuts a landscape photo to a portrait card around the centre', () => {
    const rect = resolveCropRect(1600, 1000, 0.5)
    expect(rect.h).toBe(1000)
    expect(rect.w).toBe(500)
    expect(rect.x).toBe(550)
  })

  it('keeps the upper part of a tall photo', () => {
    const rect = resolveCropRect(1000, 2000, 1)
    expect(rect).toEqual({x: 0, y: 300, w: 1000, h: 1000})
  })

  it('returns the whole photo when the shape already fits', () => {
    expect(resolveCropRect(800, 1280, 0.625)).toEqual({x: 0, y: 0, w: 800, h: 1280})
  })

  it('centres a tall photo both ways with the centre crop', () => {
    expect(resolveCropRect(1000, 2000, 1, TAG_CROP_CENTER)).toEqual({x: 0, y: 500, w: 1000, h: 1000})
    expect(resolveCropRect(2300, 1000, 1, TAG_CROP_CENTER)).toEqual({x: 650, y: 0, w: 1000, h: 1000})
  })

  it('fits a hand-made crop to the shape and stays inside the photo', () => {
    const rect = resolveCropRect(1000, 1000, 1, {x: 0.5, y: 0.5, w: 0.5, h: 0.25})
    expect(rect.w).toBe(rect.h)
    expect(rect.x + rect.w).toBeLessThanOrEqual(1000)
    expect(rect.y + rect.h).toBeLessThanOrEqual(1000)
    expect(rect.w).toBe(250)
  })
})
