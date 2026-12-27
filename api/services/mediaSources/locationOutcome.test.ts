// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {classifyFoundLocation} from './locationOutcome'

describe('classifyFoundLocation', () => {
  it('returns known when the path already belongs to a card', () => {
    expect(classifyFoundLocation({
      pathOwnerId: 7, matchingCardIds: [7], liveReferenceIds: [7],
    })).toBe('known')
  })

  it('returns copy when one live card matches an unowned path', () => {
    expect(classifyFoundLocation({
      pathOwnerId: null, matchingCardIds: [3], liveReferenceIds: [3],
    })).toBe('copy')
  })

  it('returns moved when the only matching card has no live reference', () => {
    expect(classifyFoundLocation({
      pathOwnerId: null, matchingCardIds: [3], liveReferenceIds: [],
    })).toBe('moved')
  })

  it('returns duplicate-cards when two existing cards share the same bytes', () => {
    expect(classifyFoundLocation({
      pathOwnerId: null, matchingCardIds: [1, 2], liveReferenceIds: [1, 2],
    })).toBe('duplicate-cards')
  })

  it('returns new when nothing matches', () => {
    expect(classifyFoundLocation({
      pathOwnerId: null, matchingCardIds: [], liveReferenceIds: [],
    })).toBe('new')
  })

  it('returns ambiguous when a possible reference could not be checked', () => {
    expect(classifyFoundLocation({
      pathOwnerId: null, matchingCardIds: [4], liveReferenceIds: [4], unavailableCandidateIds: [9],
    })).toBe('ambiguous')
    expect(classifyFoundLocation({
      pathOwnerId: null, matchingCardIds: [], liveReferenceIds: [], unavailableCandidateIds: [9],
    })).toBe('ambiguous')
  })
})
