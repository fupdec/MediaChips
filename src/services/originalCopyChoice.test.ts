import {describe, expect, it} from 'vitest'
import type {OriginalCopy} from '@shared/originalOperations'
import {copyChoices, validChoices} from './originalCopyChoice'

const copy = (id: string, primary = false): OriginalCopy => ({id, path: `/videos/${id}.mp4`, provider: 'local',
  availability: 'available', verifiedAt: null, verified: true, primary})
const lookups = [
  {mediaId: 1, copies: [copy('nas'), copy('main', true)]},
  {mediaId: 2, copies: [copy('only', true)]},
]

describe('choosing a file of a card', () => {
  it('offers a choice only for cards with several files and starts with the main one', () => {
    expect(copyChoices(lookups, {})).toEqual([{mediaId: 1, copies: lookups[0].copies, selected: 'main'}])
    expect(copyChoices(lookups, {1: 'nas'})[0].selected).toBe('nas')
    expect(copyChoices(lookups, {1: 'gone'})[0].selected).toBe('main')
    expect(copyChoices([{mediaId: 3}], {})).toEqual([])
  })
  it('forgets files that are no longer linked and keeps cards that were not looked up', () => {
    expect(validChoices(lookups, {1: 'gone', 2: 'only', 9: 'unknown'})).toEqual({2: 'only', 9: 'unknown'})
  })
})
