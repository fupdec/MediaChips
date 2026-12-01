import {describe, expect, it} from 'vitest'
import {decideSceneAutoApply, shouldApplyAutoPoster} from './sceneAutoApplyDecision'

const a = {id: 'a', title: 'A'}
const b = {id: 'b', title: 'B'}
const base = {requireExactOshash: true, autoApplyTextMatches: false}

describe('decideSceneAutoApply', () => {
  it('has no match for an empty response', () => {
    expect(decideSceneAutoApply({...base, response: {data: []}})).toEqual({kind: 'no_match'})
  })

  it('applies a single fingerprint hit', () => {
    expect(decideSceneAutoApply({...base, response: {matchMethod: 'oshash', data: [a]}}))
      .toEqual({kind: 'apply', scene: a})
  })

  it('sends several fingerprint hits to review', () => {
    const r = decideSceneAutoApply({...base, response: {matchMethod: 'oshash', data: [a, b]}})
    expect(r.kind).toBe('review')
    if (r.kind === 'review') expect(r.candidates.map((c) => c.scene.id)).toEqual(['a', 'b'])
  })

  const text = {
    matchMethod: 'search' as const,
    data: [a, b],
    matches: [
      {sceneId: 'a', score: 0.95, confidence: 'high' as const},
      {sceneId: 'b', score: 0.3, confidence: 'low' as const},
    ],
    autoApplySceneId: 'a',
  }

  it('does not apply a confident text match unless opted in', () => {
    const r = decideSceneAutoApply({...base, response: text})
    expect(r.kind).toBe('review')
    if (r.kind === 'review') expect(r.candidates.map((c) => c.scene.id)).toEqual(['a'])
  })

  it('applies a confident text match when opted in', () => {
    expect(decideSceneAutoApply({...base, autoApplyTextMatches: true, response: text}))
      .toEqual({kind: 'apply', scene: a})
  })

  it('keeps the review route when opted in but nothing is safe to apply', () => {
    const r = decideSceneAutoApply({
      ...base,
      autoApplyTextMatches: true,
      response: {...text, autoApplySceneId: null},
    })
    expect(r.kind).toBe('review')
  })

  it('reports no match when every text candidate is low confidence', () => {
    const r = decideSceneAutoApply({
      ...base,
      response: {matchMethod: 'search', data: [b], matches: [{sceneId: 'b', score: 0.2, confidence: 'low'}]},
    })
    expect(r).toEqual({kind: 'no_match'})
  })

  it('treats candidates without scores as low confidence', () => {
    expect(decideSceneAutoApply({...base, response: {matchMethod: 'search', data: [a]}}))
      .toEqual({kind: 'no_match'})
  })

  it('applies the first result when exact matching is not required', () => {
    expect(decideSceneAutoApply({
      response: {matchMethod: 'search', data: [a, b]},
      requireExactOshash: false,
      autoApplyTextMatches: false,
    })).toEqual({kind: 'apply', scene: a})
  })
})

describe('shouldApplyAutoPoster', () => {
  it('applies the poster unless the setting is off or the caller opts out', () => {
    expect(shouldApplyAutoPoster('1')).toBe(true)
    expect(shouldApplyAutoPoster(undefined)).toBe(true)
    expect(shouldApplyAutoPoster('0')).toBe(false)
    expect(shouldApplyAutoPoster('1', false)).toBe(false)
  })
})
