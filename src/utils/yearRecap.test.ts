import {describe, expect, it} from 'vitest'
import {recapBarRatios, recapDayLabel, recapMonthName, splitRecapDuration} from './yearRecap'

describe('year recap helpers', () => {
  it('splits durations', () => {
    expect(splitRecapDuration(3725)).toEqual({hours: 1, minutes: 2})
    expect(splitRecapDuration(59)).toEqual({hours: 0, minutes: 0})
    expect(splitRecapDuration(-1)).toEqual({hours: 0, minutes: 0})
  })

  it('scales bars to the maximum', () => {
    expect(recapBarRatios([0, 2, 4])).toEqual([0, 0.5, 1])
    expect(recapBarRatios([0, 0])).toEqual([0, 0])
  })

  it('formats months and days with Intl', () => {
    expect(recapMonthName(3, 'en')).toBe('March')
    expect(recapDayLabel('2026-03-14', 'en')).toBe('March 14')
    expect(recapDayLabel('bad', 'en')).toBe('bad')
  })
})
