import {describe, expect, it} from 'vitest'
import {MOOD_IDS, MOOD_PRESETS, buildMoodFilters} from './moods'

const NOW = new Date(2026, 10, 30, 12)

describe('mood presets', () => {
  it('defines every id exactly once', () => {
    expect(MOOD_PRESETS.map((preset) => preset.id)).toEqual([...MOOD_IDS])
  })

  it('turns a mood into filter rows tagged with its id', () => {
    const short = MOOD_PRESETS.find((preset) => preset.id === 'short')!
    const rows = buildMoodFilters(short, NOW)
    expect(rows.map((row) => [row.param, row.cond, row.val])).toEqual([
      ['rating', '>=', 4],
      ['duration', '<=', 1200],
    ])
    expect(rows.every((row) => row.note === 'home-mood-short')).toBe(true)
  })

  it('builds the "fresh" window from the given date', () => {
    const fresh = MOOD_PRESETS.find((preset) => preset.id === 'fresh')!
    const rows = buildMoodFilters(fresh, NOW)
    expect(rows.find((row) => row.param === 'createdAt')?.val).toBe('2026-10-31')
    expect(rows.find((row) => row.param === 'views')?.cond).toBe('<=')
  })

  it('gives every mood at least one condition', () => {
    for (const preset of MOOD_PRESETS) {
      expect(buildMoodFilters(preset, NOW).length).toBeGreaterThan(0)
    }
  })
})
