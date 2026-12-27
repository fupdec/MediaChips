// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {scoreRootOverlap} from './sourceRootSuggestMath'

const files = (count: number, size = 10) => Array.from({length: count}, (_, index) => ({
  relativePath: `clip-${index}.mp4`, size,
}))

describe('scoreRootOverlap', () => {
  it('suggests mapping when many relative paths share the same size', () => {
    expect(scoreRootOverlap(files(10), files(10))).toMatchObject({matchCount: 10, overlap: 1, suggest: true})
  })

  it('does not suggest a handful of coincidental matches', () => {
    expect(scoreRootOverlap(files(3), files(3)).suggest).toBe(false)
  })

  it('does not treat same names with different sizes as the same storage', () => {
    expect(scoreRootOverlap(files(10, 10), files(10, 11))).toMatchObject({matchCount: 0, suggest: false})
  })
})
