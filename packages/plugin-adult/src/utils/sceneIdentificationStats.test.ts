import {describe, expect, it} from 'vitest'
import type {SceneIdentificationStats} from '../../../../shared/sceneIdentification'
import {buildConfidenceBars, buildCoverageSegments, hasAnyLookups} from './sceneIdentificationStats'

const stats = (over: Partial<SceneIdentificationStats> = {}): SceneIdentificationStats => ({
  totalMedia: 100,
  matched: 60,
  notFound: 10,
  byMethod: {oshash: 50, search: 8, review: 2, manual: 0},
  confidence: {search: [0, 1, 2, 3, 2], review: [0, 2, 0, 0, 0]},
  lastCheckedAt: '2026-05-05',
  ...over,
})

describe('buildCoverageSegments', () => {
  it('splits all videos into matched, not found and unchecked', () => {
    expect(buildCoverageSegments(stats()).map((s) => [s.key, s.count, s.percent])).toEqual([
      ['matched', 60, 60],
      ['notFound', 10, 10],
      ['unchecked', 30, 30],
    ])
  })

  it('never reports negative unchecked or divides by zero', () => {
    expect(buildCoverageSegments(stats({totalMedia: 5})).find((s) => s.key === 'unchecked')?.count).toBe(0)
    expect(buildCoverageSegments(stats({totalMedia: 0, matched: 0, notFound: 0})).every((s) => s.percent === 0)).toBe(true)
  })
})

describe('buildConfidenceBars', () => {
  it('adds file-name and review matches and scales to the tallest bar', () => {
    const bars = buildConfidenceBars(stats())
    expect(bars.map((b) => b.total)).toEqual([0, 3, 2, 3, 2])
    expect(bars[1].height).toBe(100)
    expect(bars[2].height).toBeCloseTo(66.67, 1)
    expect(bars[0].height).toBe(0)
  })

  it('handles an empty histogram', () => {
    const bars = buildConfidenceBars(stats({confidence: {search: [], review: []}}))
    expect(bars.every((b) => b.total === 0 && b.height === 0)).toBe(true)
  })
})

describe('hasAnyLookups', () => {
  it('is false until something was recorded', () => {
    expect(hasAnyLookups(stats({matched: 0, notFound: 0}))).toBe(false)
    expect(hasAnyLookups(stats())).toBe(true)
  })
})
