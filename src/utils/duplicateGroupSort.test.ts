import {describe, expect, it} from 'vitest'
import type {SimilarityEvidence} from '@shared/duplicateSimilarity'
import {defaultDuplicateGroupSortDir, duplicateGroupAccuracy, sortDuplicateGroups, type SortableDuplicateGroup} from './duplicateGroupSort'

const evidence = (score: number, eligible = true): SimilarityEvidence => ({
  ids: [1, 2], level: score === 100 ? 'exact' : eligible ? 'version' : 'none', score, eligible, matchingFrames: 9,
  signals: {path: 0, name: 0, size: 0, oshash: 0, visual: score},
})
const group = (key: string, extra: Partial<SortableDuplicateGroup> = {}): SortableDuplicateGroup => ({
  key, items: [{id: 1, name: key}, {id: 2, name: key}], ...extra,
})
const keys = (groups: SortableDuplicateGroup[]) => groups.map(g => g.key)

describe('duplicateGroupAccuracy', () => {
  it('rates a similarity group by its weakest pair, the mean breaking ties', () => {
    expect(duplicateGroupAccuracy(group('a', {similarity: [evidence(100), evidence(92)]}))).toEqual({min: 92, mean: 96})
  })

  it('counts pairs that cannot merge as zero', () => {
    expect(duplicateGroupAccuracy(group('a', {similarity: [evidence(100), evidence(80, false)]}))?.min).toBe(0)
  })

  it('ranks confident visual matches above possible ones and more matching frames higher', () => {
    const confident = duplicateGroupAccuracy(group('a', {matches: [{confidence: 'confident', matchingTiles: 6}]}))!
    const full = duplicateGroupAccuracy(group('b', {matches: [{confidence: 'confident'}]}))!
    const possible = duplicateGroupAccuracy(group('c', {matches: [{confidence: 'possible', matchingTiles: 9}]}))!
    expect(full.min).toBe(100)
    expect(confident.min).toBeLessThan(full.min)
    expect(possible.min).toBeLessThan(confident.min)
  })

  it('has no accuracy for field-based groups', () => {
    expect(duplicateGroupAccuracy(group('a'))).toBeNull()
  })
})

describe('sortDuplicateGroups', () => {
  const a = group('a', {similarity: [evidence(91)]})
  const b = group('b', {similarity: [evidence(100)]})
  const c = group('c', {similarity: [evidence(100), evidence(95)]})
  const d = group('d')

  it('puts the most accurate groups first by default direction and unknown accuracy last', () => {
    expect(keys(sortDuplicateGroups([a, d, b, c], 'accuracy', defaultDuplicateGroupSortDir('accuracy')))).toEqual(['b', 'c', 'a', 'd'])
    expect(keys(sortDuplicateGroups([a, d, b, c], 'accuracy', 'asc'))).toEqual(['a', 'c', 'b', 'd'])
  })

  it('keeps the search order for equal groups and for the default sort', () => {
    const x = group('x', {similarity: [evidence(100)]})
    expect(keys(sortDuplicateGroups([b, x], 'accuracy', 'desc'))).toEqual(['b', 'x'])
    expect(keys(sortDuplicateGroups([a, b, c], 'default', 'asc'))).toEqual(['a', 'b', 'c'])
    expect(keys(sortDuplicateGroups([a, b, c], 'default', 'desc'))).toEqual(['c', 'b', 'a'])
  })

  it('sorts by group size, total file size, resolution and name', () => {
    const small = {key: 's', items: [{id: 1, name: 'beta 10', filesize: 5, width: 640, height: 360}, {id: 2, filesize: 5}]}
    const big = {key: 'b', items: [{id: 3, name: 'Beta 9', filesize: 100}, {id: 4, filesize: 1}, {id: 5, filesize: 1, width: 1920, height: 1080}]}
    const bare = {key: 'n', items: [{id: 6}, {id: 7}]}
    expect(keys(sortDuplicateGroups([small, big], 'count', 'desc'))).toEqual(['b', 's'])
    expect(keys(sortDuplicateGroups([small, big], 'size', 'asc'))).toEqual(['s', 'b'])
    expect(keys(sortDuplicateGroups([bare, small, big], 'resolution', 'desc'))).toEqual(['b', 's', 'n'])
    expect(keys(sortDuplicateGroups([bare, small, big], 'name', 'asc', 'en'))).toEqual(['b', 's', 'n'])
  })

  it('does not change the input array', () => {
    const input = [a, b]
    sortDuplicateGroups(input, 'accuracy', 'desc')
    expect(keys(input)).toEqual(['a', 'b'])
  })
})
