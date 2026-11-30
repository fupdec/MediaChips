import {describe, expect, it} from 'vitest'
import {calculateAge} from './age'

const now = new Date(2026, 10, 30) // 30 Nov 2026

describe('calculateAge', () => {
  it('counts full years and respects the birthday this year', () => {
    expect(calculateAge('1993-11-17', now)).toBe(33)
    expect(calculateAge('1993-11-30', now)).toBe(33)
    expect(calculateAge('1993-12-01', now)).toBe(32)
  })

  it('accepts partial dates', () => {
    expect(calculateAge('1991', now)).toBe(35)
    expect(calculateAge('1991-12', now)).toBe(34)
  })

  it('rejects invalid, future and absurd values', () => {
    expect(calculateAge('', now)).toBeNull()
    expect(calculateAge(undefined, now)).toBeNull()
    expect(calculateAge('not a date', now)).toBeNull()
    expect(calculateAge('1993-13-01', now)).toBeNull()
    expect(calculateAge('2027-01-01', now)).toBeNull()
    expect(calculateAge('1700-01-01', now)).toBeNull()
  })
})
