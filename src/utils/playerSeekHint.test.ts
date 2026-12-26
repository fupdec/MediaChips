import {describe, expect, it} from 'vitest'
import {
  accumulateSkipSeconds,
  formatSkipHint,
  volumeHintPercent,
} from '@/utils/playerSeekHint'

describe('accumulateSkipSeconds', () => {
  it('starts a burst from the first step', () => {
    expect(accumulateSkipSeconds(null, 10)).toBe(10)
    expect(accumulateSkipSeconds(null, -10)).toBe(-10)
  })

  it('adds further steps in the same direction', () => {
    expect(accumulateSkipSeconds(10, 10)).toBe(20)
    expect(accumulateSkipSeconds(-20, -10)).toBe(-30)
  })

  it('resets when the direction changes', () => {
    expect(accumulateSkipSeconds(30, -10)).toBe(-10)
    expect(accumulateSkipSeconds(-10, 10)).toBe(10)
  })

  it('ignores a zero step', () => {
    expect(accumulateSkipSeconds(20, 0)).toBe(20)
    expect(accumulateSkipSeconds(null, 0)).toBe(0)
  })
})

describe('formatSkipHint', () => {
  it('signs the rounded second count', () => {
    expect(formatSkipHint(10)).toBe('+10')
    expect(formatSkipHint(-20.4)).toBe('−20')
    expect(formatSkipHint(0)).toBe('0')
  })
})

describe('volumeHintPercent', () => {
  it('shows mute as zero and clamps the rest', () => {
    expect(volumeHintPercent(0.75, false)).toBe(75)
    expect(volumeHintPercent(0.75, true)).toBe(0)
    expect(volumeHintPercent(1.4, false)).toBe(100)
    expect(volumeHintPercent(-0.2, false)).toBe(0)
  })
})
