import {describe, expect, it} from 'vitest'
import {parseSceneFilename} from '../utils/sceneFilenameParse'
import {buildSceneSearchTerms, parseMediaFilename, rankTextMatches} from './sceneMatchCascade'

const parsed = parseSceneFilename('Some Studio - 2023-05-14 - A Great Title.mp4')

const good = {id: 'a', title: 'A Great Title', date: '2023-05-14', duration: 1800, studio: {name: 'Some Studio'}}
const bad = {id: 'b', title: 'Unrelated', date: '2020-02-02', duration: 600, studio: {name: 'Zed'}}

describe('parseMediaFilename', () => {
  it('prefers basename, then the path tail, then name', () => {
    expect(parseMediaFilename({basename: 'Studio - 2023-05-14 - T.mp4'}).date).toBe('2023-05-14')
    expect(parseMediaFilename({path: '/x\\y\\Studio - 2023-05-14 - T.mp4'}).studio).toBe('Studio')
    expect(parseMediaFilename({name: 'plain title'}).title).toBe('plain title')
  })
})

describe('buildSceneSearchTerms', () => {
  it('orders richer terms first and drops duplicates and blanks', () => {
    expect(buildSceneSearchTerms(parsed, 'Some Studio A Great Title')).toEqual([
      'Some Studio A Great Title',
      'A Great Title',
    ])
    expect(buildSceneSearchTerms(parseSceneFilename(''), ' fallback ')).toEqual(['fallback'])
  })
})

describe('rankTextMatches', () => {
  it('ranks, limits and flags a safe auto-apply candidate', () => {
    const r = rankTextMatches({scenes: [bad, good], parsed, durationSec: 1800, limit: 5})
    expect(r.data.map((s) => s.id)).toEqual(['a', 'b'])
    expect(r.matches[0]).toMatchObject({sceneId: 'a', confidence: 'high'})
    expect(r.autoApplySceneId).toBe('a')
  })

  it('does not auto-apply when two candidates are indistinguishable', () => {
    const r = rankTextMatches({scenes: [good, {...good, id: 'c'}], parsed, durationSec: 1800, limit: 5})
    expect(r.autoApplySceneId).toBeNull()
  })

  it('does not auto-apply without a duration match', () => {
    const r = rankTextMatches({scenes: [good], parsed, durationSec: 300, limit: 5})
    expect(r.autoApplySceneId).toBeNull()
  })

  it('respects the limit', () => {
    const r = rankTextMatches({scenes: [good, bad], parsed, durationSec: 1800, limit: 1})
    expect(r.data).toHaveLength(1)
    expect(r.matches).toHaveLength(1)
  })
})
