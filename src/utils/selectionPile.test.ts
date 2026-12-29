import {describe, expect, it} from 'vitest'
import {
  selectionPileBehindPoses,
  selectionPileRandom,
  selectionPileSeed,
  selectionPileTransform,
} from './selectionPile'

describe('selectionPileSeed', () => {
  it('is stable for the same cards and changes when the selection changes', () => {
    expect(selectionPileSeed([1, 2, 3])).toBe(selectionPileSeed([1, 2, 3]))
    expect(selectionPileSeed([1, 2, 3])).not.toBe(selectionPileSeed([1, 2, 4]))
  })
})

describe('selectionPileRandom', () => {
  it('repeats the same sequence for the same seed', () => {
    const a = selectionPileRandom(11)
    const b = selectionPileRandom(11)
    expect([a(), a(), a()]).toEqual([b(), b(), b()])
    expect(selectionPileRandom(11)()).not.toBe(selectionPileRandom(12)())
  })
})

describe('selectionPileBehindPoses', () => {
  it('returns farthest-first poses around the context-menu fan', () => {
    const poses = selectionPileBehindPoses(3, 42)
    expect(poses).toHaveLength(3)
    expect(poses[0].brightness).toBe(0.7)
    expect(poses[2].brightness).toBe(0.9)
    expect(poses[0].rotate).toBeLessThan(0)
    expect(selectionPileTransform(poses[0])).toContain('rotate(')
  })

  it('keeps the same seed identical and varies another seed', () => {
    expect(selectionPileBehindPoses(2, 7)).toEqual(selectionPileBehindPoses(2, 7))
    expect(selectionPileBehindPoses(2, 7)).not.toEqual(selectionPileBehindPoses(2, 8))
  })
})
