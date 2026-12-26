import {describe, expect, it} from 'vitest'
import type {OriginalCopy} from '@shared/originalOperations'
import {copyChoices, copyDisplayPath, splitDisplayPath, validChoices} from './originalCopyChoice'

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

describe('showing the path of a copy', () => {
  it('hides the connection id, revision and URL escapes of remote copies', () => {
    const id = '855a1cb8-feb0-46bc-8e20-2b2958b73703'
    expect(copyDisplayPath(`nas://${id}/films/%23best/a%2C%20b.mp4?v=${'0'.repeat(64)}`)).toBe('/films/#best/a, b.mp4')
    expect(copyDisplayPath(`dropbox://${id}/%2Ffilms%2Fa.mp4`)).toBe('/films/a.mp4')
  })
  it('keeps local paths, including network shares and percent signs', () => {
    expect(copyDisplayPath('/Volumes/films/100%25.mp4')).toBe('/Volumes/films/100%25.mp4')
    expect(copyDisplayPath('\\\\nas\\films\\a.mp4')).toBe('\\\\nas\\films\\a.mp4')
  })
  it('splits a path into its folder and file name for the compact view', () => {
    expect(splitDisplayPath('/Users/vit/Movies/a.mp4')).toEqual({folder: '/Users/vit/Movies/', name: 'a.mp4'})
    expect(splitDisplayPath('C:\\films\\a b.mkv')).toEqual({folder: 'C:\\films\\', name: 'a b.mkv'})
    expect(splitDisplayPath('a.mp4')).toEqual({folder: '', name: 'a.mp4'})
    expect(splitDisplayPath('/films/')).toEqual({folder: '', name: '/films/'})
  })
})
