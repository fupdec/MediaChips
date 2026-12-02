import {describe, expect, it} from 'vitest'
import {
  favoritesFirst,
  pickCardSlideshowPhotos,
  tagPhotoLabel,
  fitTagPhotoSize,
  normalizeTagPhotoCaption,
  normalizeTagPhotoYear,
  tagPhotoRelativePath,
  TAG_PHOTO_CAPTION_MAX,
  TAG_PHOTO_MAX_EDGE,
  withoutCoverPhoto,
} from './tagPhotos'

describe('fitTagPhotoSize', () => {
  it('keeps small images as they are', () => {
    expect(fitTagPhotoSize(800, 1200)).toEqual({width: 800, height: 1200})
  })

  it('scales the longest edge down and keeps the aspect ratio', () => {
    expect(fitTagPhotoSize(3200, 2400)).toEqual({width: TAG_PHOTO_MAX_EDGE, height: 1200})
    expect(fitTagPhotoSize(2000, 4000)).toEqual({width: 800, height: TAG_PHOTO_MAX_EDGE})
  })

  it('returns zeros for unusable sizes', () => {
    expect(fitTagPhotoSize(0, 100)).toEqual({width: 0, height: 0})
    expect(fitTagPhotoSize(NaN, 100)).toEqual({width: 0, height: 0})
  })
})

describe('tagPhotoRelativePath', () => {
  it('is keyed by photo id only', () => {
    expect(tagPhotoRelativePath(12)).toBe('media/tag-photos/12.jpg')
  })
})

describe('tag photo details', () => {
  it('trims captions, cuts long ones and turns empty into null', () => {
    expect(normalizeTagPhotoCaption('  Summer  ')).toBe('Summer')
    expect(normalizeTagPhotoCaption('   ')).toBeNull()
    expect(normalizeTagPhotoCaption(5)).toBeNull()
    expect(normalizeTagPhotoCaption('x'.repeat(TAG_PHOTO_CAPTION_MAX + 20))).toHaveLength(TAG_PHOTO_CAPTION_MAX)
  })

  it('accepts only plausible whole years', () => {
    const now = new Date('2026-06-01')
    expect(normalizeTagPhotoYear('2019', now)).toBe(2019)
    expect(normalizeTagPhotoYear(2027, now)).toBe(2027)
    expect(normalizeTagPhotoYear(2028, now)).toBeNull()
    expect(normalizeTagPhotoYear(1800, now)).toBeNull()
    expect(normalizeTagPhotoYear(2019.5, now)).toBeNull()
    expect(normalizeTagPhotoYear('', now)).toBeNull()
    expect(normalizeTagPhotoYear(null, now)).toBeNull()
  })

  it('moves favorites first and keeps the order inside each group', () => {
    const photos = [{id: 1, favorite: false}, {id: 2, favorite: true}, {id: 3, favorite: false}, {id: 4, favorite: true}]
    expect(favoritesFirst(photos).map((photo) => photo.id)).toEqual([2, 4, 1, 3])
  })

  it('drops the photo the cover was made from', () => {
    const photos = [{id: 1}, {id: 2}]
    expect(withoutCoverPhoto(photos, 1).map((photo) => photo.id)).toEqual([2])
    expect(withoutCoverPhoto([{id: 1}], 1)).toEqual([])
    expect(withoutCoverPhoto(photos, null).map((photo) => photo.id)).toEqual([1, 2])
    expect(withoutCoverPhoto(photos, 9).map((photo) => photo.id)).toEqual([1, 2])
  })
})

describe('pickCardSlideshowPhotos', () => {
  const photo = (id: number, width: number, height: number, favorite = false) => ({id, width, height, favorite})

  it('puts favorites first and drops photos that would be cropped too hard', () => {
    const photos = [photo(1, 600, 800), photo(2, 1600, 900), photo(3, 900, 1200, true), photo(4, 600, 700)]
    expect(pickCardSlideshowPhotos(photos, 0.75).map((item) => item.id)).toEqual([3, 1, 4])
  })

  it('uses every photo when none suits the card', () => {
    const photos = [photo(1, 1600, 900), photo(2, 1800, 900)]
    expect(pickCardSlideshowPhotos(photos, 0.5).map((item) => item.id)).toEqual([1, 2])
  })

  it('keeps everything when the card shape is unknown and caps the count', () => {
    const photos = Array.from({length: 12}, (_, index) => photo(index + 1, 100, 100))
    expect(pickCardSlideshowPhotos(photos, null)).toHaveLength(8)
    expect(pickCardSlideshowPhotos([], 1)).toEqual([])
  })
})

describe('tagPhotoLabel', () => {
  it('joins year and caption and is empty without them', () => {
    expect(tagPhotoLabel({year: 2019, caption: 'Cannes'})).toBe('2019 · Cannes')
    expect(tagPhotoLabel({year: null, caption: 'Cannes'})).toBe('Cannes')
    expect(tagPhotoLabel({year: 2019, caption: null})).toBe('2019')
    expect(tagPhotoLabel({year: null, caption: null})).toBe('')
  })
})
