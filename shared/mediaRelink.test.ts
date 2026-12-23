import {describe, expect, it} from 'vitest'
import {remapMediaRoot, selectableRelinkIds, prioritizeUnresolvedMatches, type MediaRelinkCandidate} from './mediaRelink'

describe('remapMediaRoot', () => {
  it('matches entire directories and preserves relative paths', () => {
    expect(remapMediaRoot('/old/nested/clip.mp4', '/old/', '/new/')).toBe('/new/nested/clip.mp4')
    expect(remapMediaRoot('/older/clip.mp4', '/old', '/new')).toBeNull()
    expect(remapMediaRoot('/x/old/clip.mp4', '/old', '/new')).toBeNull()
  })
  it('handles Windows, UNC and drive roots on any host', () => {
    expect(remapMediaRoot('D:\\Videos\\sub\\clip.mp4', 'D:\\Videos', 'E:\\Media')).toBe('E:\\Media\\sub\\clip.mp4')
    expect(remapMediaRoot('D:\\clip.mp4', 'D:\\', 'E:\\')).toBe('E:\\clip.mp4')
    expect(remapMediaRoot('\\\\nas\\old\\clip.mp4', '\\\\nas\\old', '\\\\nas\\new')).toBe('\\\\nas\\new\\clip.mp4')
    expect(remapMediaRoot('/old/clip.mp4', '/old', '/')).toBe('/clip.mp4')
  })
})

describe('relink review', () => {
  it('selects only verified or explicitly confirmed originals', () => {
    const rows = ['same', 'unknown', 'different', 'missing', 'conflict'].map((status, index) => ({
      id: index + 1, oldPath: '/old', newPath: '/new', status,
    })) as MediaRelinkCandidate[]
    expect(selectableRelinkIds(rows, {})).toEqual([1])
    expect(selectableRelinkIds(rows, {2: true, 3: true, 4: true, 5: true})).toEqual([1, 2])
  })
  it('puts unresolved choices first, preserving order and the original array', () => {
    const rows = [
      {id: 1, newPath: '/unique'},
      {id: 2, ambiguous: true, newPath: ''},
      {id: 3, ambiguous: true, newPath: '/chosen'},
      {id: 4, ambiguous: true, newPath: ''},
    ]
    expect(prioritizeUnresolvedMatches(rows).map(row => row.id)).toEqual([2, 4, 1, 3])
    expect(rows.map(row => row.id)).toEqual([1, 2, 3, 4])
  })
})
