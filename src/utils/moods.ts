import {buildQuickFilterRows, emptyQuickFilter, type QuickFilterState} from '@/utils/quickFilters'
import type {FilterObject} from '@/types/common'

export const MOOD_IDS = ['short', 'long', 'fresh', 'favUnseen', 'best', 'snack', 'marathon', 'gems'] as const
export type MoodId = typeof MOOD_IDS[number]

export interface MoodPreset {
  id: MoodId
  icon: string
  /** Conditions of the mood, expressed with the same quick filters the filters panel has. */
  quick: Partial<QuickFilterState>
  sortBy: string
  sortDir: 'asc' | 'desc'
}

/** Durations are in seconds. */
export const MOOD_PRESETS: MoodPreset[] = [
  {id: 'short', icon: 'mdi-lightning-bolt-outline', quick: {durationMax: 20 * 60, ratingMin: 4}, sortBy: 'rating', sortDir: 'desc'},
  {id: 'long', icon: 'mdi-weather-night', quick: {durationMin: 60 * 60, ratingMin: 3}, sortBy: 'rating', sortDir: 'desc'},
  {id: 'fresh', icon: 'mdi-new-box', quick: {unwatched: true, addedDays: 30}, sortBy: 'createdAt', sortDir: 'desc'},
  {id: 'favUnseen', icon: 'mdi-heart-outline', quick: {favorite: true, unwatched: true}, sortBy: 'createdAt', sortDir: 'desc'},
  {id: 'best', icon: 'mdi-star-circle-outline', quick: {ratingMin: 5}, sortBy: 'views', sortDir: 'asc'},
  {id: 'snack', icon: 'mdi-timer-sand', quick: {durationMax: 5 * 60}, sortBy: 'rating', sortDir: 'desc'},
  {id: 'marathon', icon: 'mdi-movie-open-outline', quick: {durationMin: 2 * 60 * 60}, sortBy: 'rating', sortDir: 'desc'},
  {id: 'gems', icon: 'mdi-diamond-stone', quick: {ratingMin: 4, unwatched: true}, sortBy: 'rating', sortDir: 'desc'},
]

/** Filter rows that select the media of a mood. */
export function buildMoodFilters(preset: MoodPreset, now: Date = new Date()): FilterObject[] {
  const rows = buildQuickFilterRows({...emptyQuickFilter(), ...preset.quick}, 'media', now)
  return rows.map((row) => ({...row, note: `home-mood-${preset.id}`}))
}
