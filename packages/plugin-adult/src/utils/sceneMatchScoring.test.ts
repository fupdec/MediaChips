import {describe, expect, it} from 'vitest'
import {parseSceneFilename} from './sceneFilenameParse'
import {
  durationSimilarity,
  pickAutoApplyCandidate,
  rankSceneCandidates,
  scoreSceneMatch,
  titleSimilarity,
} from './sceneMatchScoring'

const parsed = parseSceneFilename('Some Studio - 2023-05-14 - A Great Title.mp4')
const media = {durationSec: 1800, parsed}

const exact = {
  title: 'A Great Title',
  date: '2023-05-14',
  duration: 1795,
  studio: {name: 'Some Studio'},
}

describe('titleSimilarity', () => {
  it('ignores case, accents and punctuation', () => {
    expect(titleSimilarity('Café  Title!', 'cafe title')).toBe(1)
  })
  it('is 0 for empty or unrelated text', () => {
    expect(titleSimilarity('', 'x y')).toBe(0)
    expect(titleSimilarity('alpha beta', 'gamma delta')).toBe(0)
  })
})

describe('durationSimilarity', () => {
  it('decays with the relative difference', () => {
    expect(durationSimilarity(1000, 1010)).toBe(1)
    expect(durationSimilarity(1000, 1040)).toBe(0.6)
    expect(durationSimilarity(1000, 1090)).toBe(0.2)
    expect(durationSimilarity(1000, 1500)).toBe(0)
  })
})

describe('scoreSceneMatch', () => {
  it('rates a full match as high', () => {
    const r = scoreSceneMatch(media, exact)
    expect(r.confidence).toBe('high')
    expect(r.score).toBeGreaterThan(0.95)
    expect(r.signals).toEqual(['title', 'duration', 'studio', 'date'])
  })

  it('never goes high on a duration mismatch', () => {
    const r = scoreSceneMatch(media, {...exact, duration: 600})
    expect(r.durationMismatch).toBe(true)
    expect(r.confidence).not.toBe('high')
  })

  it('needs at least two signals for high', () => {
    const r = scoreSceneMatch({parsed: parseSceneFilename('a great title.mp4')}, {title: 'A Great Title'})
    expect(r.signals).toEqual(['title'])
    expect(r.confidence).toBe('medium')
  })

  it('is low when nothing can be compared', () => {
    expect(scoreSceneMatch({parsed: parseSceneFilename('')}, {})).toMatchObject({score: 0, confidence: 'low'})
  })

  it('penalises a wrong date and studio', () => {
    const r = scoreSceneMatch(media, {...exact, date: '2019-01-01', studio: {name: 'Other'}})
    expect(r.confidence).not.toBe('high')
  })
})

describe('ranking and auto-apply', () => {
  const other = {title: 'Something Else', date: '2020-01-01', duration: 900, studio: {name: 'Zed'}}

  it('ranks the best candidate first', () => {
    const ranked = rankSceneCandidates(media, [other, exact])
    expect(ranked[0].scene).toBe(exact)
  })

  it('auto-applies a high match with a clear lead', () => {
    expect(pickAutoApplyCandidate(rankSceneCandidates(media, [exact, other]))?.scene).toBe(exact)
  })

  it('sends near-identical candidates to review', () => {
    expect(pickAutoApplyCandidate(rankSceneCandidates(media, [exact, {...exact, duration: 1790}]))).toBeNull()
  })

  it('returns null for an empty list', () => {
    expect(pickAutoApplyCandidate([])).toBeNull()
  })
})
