import { describe, it, expect } from 'vitest'
import {
  MEDIA_TYPE_VIDEO,
  MEDIA_TYPE_AUDIO,
  normalizeMediaTypeKey,
  getMediaTypeKey,
  isManagedMediaType,
  listMediaTypeIdsByKind,
  bucketFilesByMediaType,
  resolveImportExtensions,
  isVideoMediaType,
  isAudioMediaType,
  isAudioFilePath,
  findMediaTypeById,
  getDefaultMediaTypeId,
  getMediaDeleteAssetFolder,
  mediaTypeMatches,
  matchesMediaTypeFilter,
  getMenuOrderedMediaTypes,
  sortByMenuMediaTypeOrder,
  parseMediaTypeExtensions,
  normalizeExtensionInput,
  buildExtensionPathRegex,
  inferMediaTypeFromPaths,
} from '@/utils/mediaType'
import type { MediaType } from '@/types/media'

const sampleMediaTypes: MediaType[] = [
  { id: 1, type: 'image', name: 'Images', order: 2 },
  { id: 2, type: 'video', name: 'Videos', order: 0 },
  { id: 3, type: 'audio', name: 'Audio', order: 1, hidden: true },
]

describe('mediaType', () => {
  it('normalizes media type keys', () => {
    expect(normalizeMediaTypeKey(' Video ')).toBe('video')
    expect(getMediaTypeKey({ id: 0, type: 'Audio' })).toBe('audio')
    expect(getMediaTypeKey({ id: 0, name: 'Video' })).toBe('')
  })

  it('detects media type categories', () => {
    expect(isVideoMediaType({ id: 0, type: 'video' })).toBe(true)
    expect(isAudioMediaType({ id: 0, type: 'audio' })).toBe(true)
    expect(isVideoMediaType({ id: 0, type: 'audio' })).toBe(false)
  })

  it('detects audio file extensions', () => {
    expect(isAudioFilePath('/music/track.flac')).toBe(true)
    expect(isAudioFilePath('/clips/movie.mp4')).toBe(false)
    expect(isAudioFilePath(null)).toBe(false)
  })

  it('finds media type by id', () => {
    expect(findMediaTypeById(sampleMediaTypes, '2')).toEqual(sampleMediaTypes[1])
    expect(findMediaTypeById(sampleMediaTypes, 99)).toBeNull()
    expect(findMediaTypeById(null, 1)).toBeNull()
  })

  it('returns default video media type id', () => {
    expect(getDefaultMediaTypeId(sampleMediaTypes)).toBe(2)
    expect(getDefaultMediaTypeId([{ id: 5, type: 'image' }])).toBe(5)
    expect(getDefaultMediaTypeId([])).toBeNull()
  })

  it('maps delete asset folders', () => {
    expect(getMediaDeleteAssetFolder({ id: 0, type: MEDIA_TYPE_VIDEO })).toBe('videos')
    expect(getMediaDeleteAssetFolder({ id: 0, type: MEDIA_TYPE_AUDIO })).toBe('audios')
    expect(getMediaDeleteAssetFolder({ id: 0, type: 'unknown' })).toBeNull()
  })

  it('matches allowed media types', () => {
    const video = { id: 0, type: 'video' }
    expect(mediaTypeMatches(video, ['video', 'audio'])).toBe(true)
    expect(mediaTypeMatches(video, ['audio'])).toBe(false)
    expect(mediaTypeMatches(video, [])).toBe(true)
  })

  it('matches media type filters', () => {
    const video = { id: 2, type: 'video' }

    expect(matchesMediaTypeFilter({ media_types: ['video'] }, video)).toBe(true)
    expect(matchesMediaTypeFilter({ media_types: ['audio'] }, video)).toBe(false)
    expect(matchesMediaTypeFilter({ media_type_id: [2] }, video)).toBe(true)
    expect(matchesMediaTypeFilter({ media_type_id: [1] }, video)).toBe(false)
    expect(matchesMediaTypeFilter({}, video)).toBe(true)
  })

  it('orders visible media types for menus', () => {
    expect(getMenuOrderedMediaTypes(sampleMediaTypes).map(item => item.id)).toEqual([2, 1])
  })

  it('sorts items by menu media type order', () => {
    const items = [
      { id: 'a', mediaTypeId: 1 },
      { id: 'b', mediaTypeId: 2 },
    ]

    expect(sortByMenuMediaTypeOrder(items, sampleMediaTypes).map(item => item.id)).toEqual(['b', 'a'])
  })

  it('parses media type extensions and builds path regex', () => {
    expect(parseMediaTypeExtensions(' jpg, jpeg ,png ')).toEqual(['jpg', 'jpeg', 'png'])
    expect(buildExtensionPathRegex('jpg, jpeg,png')).toBe('.jpg$|.jpeg$|.png$')
  })

  it('cleans up typed extensions', () => {
    expect(normalizeExtensionInput(['.PDF', 'jpg, png', '*.jpg', ' '])).toEqual(['pdf', 'jpg', 'png'])
    expect(normalizeExtensionInput(['tar.gz'])).toEqual(['tar.gz'])
  })

  it('infers media type from file paths', () => {
    const mediaTypes: MediaType[] = [
      { id: 1, type: 'image', name: 'Images', extensions: 'jpg,png' },
      { id: 2, type: 'video', name: 'Videos', extensions: 'mp4,mkv' },
    ]

    expect(inferMediaTypeFromPaths(['/photos/a.jpg', '/photos/b.png'], mediaTypes)?.id).toBe(1)
    expect(inferMediaTypeFromPaths(['/clips/movie.mp4'], mediaTypes)?.id).toBe(2)
    expect(inferMediaTypeFromPaths(['/docs/readme.txt'], mediaTypes)).toBeNull()
  })
})


describe('indexed media type inference', () => {
  it('preserves first-match ties, shared extensions and hidden types', () => {
    const types: MediaType[] = [
      {id: 1, extensions: ' JPG, jpg, shared '},
      {id: 2, extensions: 'png,shared'},
      {id: 3, extensions: 'jpg,png,shared', hidden: true},
    ]
    expect(inferMediaTypeFromPaths(['a.PNG', 'b.jpg'], types)).toBe(types[1])
    expect(inferMediaTypeFromPaths(['a.jpg', 'b.png'], types)).toBe(types[0])
    expect(inferMediaTypeFromPaths(['a.shared'], types)).toBe(types[0])
    expect(inferMediaTypeFromPaths(['a.jpg', 'b.png', 'c.png'], types)).toBe(types[1])
    expect(inferMediaTypeFromPaths(['a.unknown', 'b.'], types)).toBeNull()
    expect(inferMediaTypeFromPaths([], types)).toBeNull()
    expect(inferMediaTypeFromPaths(['a.jpg'], null)).toBeNull()
  })

  it('reads extension configuration once per visible type for a large batch', () => {
    let reads = 0
    const types: MediaType[] = [
      {id: 1, get extensions() { reads++; return 'jpg,png' }},
      {id: 2, get extensions() { reads++; return 'mp4,mkv' }},
      {id: 3, hidden: true, get extensions() { throw new Error('Hidden type read') }},
    ]
    const paths = Array.from({length: 1000}, (_, index) => `/photos/${index}.JPG`)
    expect(inferMediaTypeFromPaths(paths, types)).toBe(types[0])
    expect(reads).toBe(2)
  })
})

it('keeps custom sections distinct and prioritizes the first selected extension owner', () => {
  const movies = {id: 7, custom: true, type: 'video', extensions: 'mov,mp4', order: 1}
  const videos = {id: 2, custom: false, type: 'video', extensions: 'mp4', order: 2}
  expect(isManagedMediaType(movies)).toBe(true)
  expect(listMediaTypeIdsByKind([movies, videos], 'video')).toEqual([7, 2])
  expect(getDefaultMediaTypeId([movies, videos])).toBe(2)
  expect(bucketFilesByMediaType(['a.mov', 'b.mp4'], [videos, movies]).get(7)).toEqual(['a.mov', 'b.mp4'])
})

it('keeps ZIP files intact when an earlier Files section claims them', () => {
  const files = {id: 7, custom: true, type: 'file', extensions: 'zip,psd', order: 1}
  const images = {id: 1, type: 'image', extensions: 'psd,jpg', order: 2}
  const plan = resolveImportExtensions([images, files])
  expect(plan.expandZips).toBe(false)
  expect(plan.extensionsById.get(1)).toBe('jpg')
  expect(plan.extensionsById.get(7)).toBe('zip,psd')
  expect(resolveImportExtensions([images]).expandZips).toBe(true)
})

it('matches sidebar order for legacy sections without a position', () => {
  const legacy = {id: 6, custom: true, extensions: 'jpg'}
  const images = {id: 2, type: 'image', order: 2, extensions: 'jpg'}
  expect(getMenuOrderedMediaTypes([legacy, images])).toEqual([images, legacy])
  expect(bucketFilesByMediaType(['a.jpg'], [legacy, images]).get(2)).toEqual(['a.jpg'])
})
