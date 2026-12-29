import {describe, expect, it} from 'vitest'
import {
  applyFaceDetectMediaResult,
  buildFaceDetectCompleteEvent,
  buildFaceDetectErrorEvent,
  buildFaceDetectProgressEvent,
  createFaceDetectIterateCounters,
  resolveFaceDetectIterateItems,
  resolveMatchSettingsAfterDetect,
} from './faceDetectIterate'

describe('applyFaceDetectMediaResult', () => {
  it('classifies missing / failed / skipped / created and tallies faces', () => {
    let counters = createFaceDetectIterateCounters()
    counters = applyFaceDetectMediaResult(counters, {missing: true, facesLength: 0})
    counters = applyFaceDetectMediaResult(counters, {failed: true, facesLength: 0})
    counters = applyFaceDetectMediaResult(counters, {skipped: true, facesLength: 2})
    counters = applyFaceDetectMediaResult(counters, {facesLength: 3})
    expect(counters).toEqual({
      processed: 4,
      created: 1,
      skipped: 1,
      missing: 1,
      failed: 1,
      faces: 5,
      blindTags: 0,
    })
  })

  it('tallies blind Person tags from match/detect finish', () => {
    const counters = applyFaceDetectMediaResult(createFaceDetectIterateCounters(), {
      facesLength: 4,
      blindTagsCreated: 2,
    })
    expect(counters.blindTags).toBe(2)
    expect(counters.faces).toBe(4)
  })

  it('prefers missing over failed/skipped when multiple flags are set', () => {
    const counters = applyFaceDetectMediaResult(createFaceDetectIterateCounters(), {
      missing: true,
      failed: true,
      skipped: true,
      facesLength: 0,
    })
    expect(counters).toMatchObject({missing: 1, failed: 0, skipped: 0, created: 0})
  })
})

describe('detect progress events', () => {
  it('builds progress and complete payloads', () => {
    const counters = {
      processed: 2,
      created: 1,
      skipped: 1,
      missing: 0,
      failed: 0,
      faces: 4,
      blindTags: 1,
    }
    expect(buildFaceDetectProgressEvent(counters, 5, {current: '/a.mp4', mediaId: 9})).toMatchObject({
      type: 'progress',
      remaining: 3,
      faces: 4,
      blindTags: 1,
      current: '/a.mp4',
      mediaId: 9,
    })
    expect(buildFaceDetectCompleteEvent(counters, 5, true)).toMatchObject({
      type: 'complete',
      stopped: true,
      created: 1,
      faces: 4,
      blindTags: 1,
    })
  })

  it('builds model error events', () => {
    expect(buildFaceDetectErrorEvent(new Error('down'), 'fallback')).toEqual({
      type: 'error',
      message: 'down',
    })
    expect(buildFaceDetectErrorEvent('x', 'Face detection model is unavailable.')).toEqual({
      type: 'error',
      message: 'Face detection model is unavailable.',
    })
  })
})

describe('resolveMatchSettingsAfterDetect', () => {
  const base = {
    matchAfterDetect: true,
    performerMetaId: 1 as number | null,
    mode: 'auto',
    minConfidence: 0.55,
  }

  it('skips when matching is disabled or meta missing', () => {
    expect(resolveMatchSettingsAfterDetect({
      matchSettings: {...base, matchAfterDetect: false},
    })).toBeNull()
    expect(resolveMatchSettingsAfterDetect({
      matchSettings: {...base, performerMetaId: null},
    })).toBeNull()
  })

  it('forces suggest mode when applyTags is false', () => {
    expect(resolveMatchSettingsAfterDetect({
      matchSettings: base,
      applyTags: false,
    })).toMatchObject({mode: 'suggest', performerMetaId: 1})
    expect(resolveMatchSettingsAfterDetect({
      matchSettings: base,
    })).toBe(base)
  })
})

describe('resolveFaceDetectIterateItems', () => {
  it('resolves by ids, paths, or video media type', () => {
    const findById = (id: number) => (id === 1 ? {id: 1, path: '/a'} : null)
    const findByPaths = (paths: string[]) => paths.map((path, i) => ({id: i + 10, path}))
    const findByMediaType = (typeId: number) => [{id: typeId, path: '/all'}]

    expect(resolveFaceDetectIterateItems({
      mediaIds: [1, 99],
      videoTypeIds: [5],
      findById,
      findByPaths,
      findByMediaType,
    })).toEqual([{id: 1, path: '/a'}])

    expect(resolveFaceDetectIterateItems({
      paths: ['/x', '/y'],
      videoTypeIds: [5],
      findById,
      findByPaths,
      findByMediaType,
    })).toEqual([
      {id: 10, path: '/x'},
      {id: 11, path: '/y'},
    ])

    expect(resolveFaceDetectIterateItems({
      videoTypeIds: [5, 9],
      findById,
      findByPaths,
      findByMediaType,
    })).toEqual([{id: 5, path: '/all'}, {id: 9, path: '/all'}])

    expect(resolveFaceDetectIterateItems({
      videoTypeIds: [],
      findById,
      findByPaths,
      findByMediaType,
    })).toEqual([])
  })
})
