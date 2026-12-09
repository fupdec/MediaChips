import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'

const getLibraryProfileSuggest = vi.fn()
const isAdultUiAvailable = vi.fn(() => true)

vi.mock('@/services/typedApi', () => ({
  typedApi: {
    getLibraryProfileSuggest: (...args: unknown[]) => getLibraryProfileSuggest(...args),
  },
}))

vi.mock('@/services/adultFeatures', () => ({
  isAdultUiAvailable: () => isAdultUiAvailable(),
}))

import {useDialogsStore} from '@/stores/dialogs'
import {useSettingsStore} from '@/stores/settings'
import {
  maybeOfferLibraryProfileSuggest,
  openLibraryProfileChooser,
  resetLibraryProfileSuggestOfferState,
  shouldShowLibraryProfileHomeBanner,
} from './libraryProfileSuggest'

const recipes = {
  adult: {id: 'adult-basic', path: 'recipes/adult-basic.chiprecipe.json'},
  movies: {id: 'movies-basic', path: 'recipes/movies-basic.chiprecipe.json'},
  photos: {id: 'photos-basic', path: 'recipes/photos-basic.chiprecipe.json'},
}

describe('maybeOfferLibraryProfileSuggest', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    resetLibraryProfileSuggestOfferState()
    getLibraryProfileSuggest.mockReset()
    isAdultUiAvailable.mockReturnValue(true)
    useSettingsStore().libraryProfileSuggestion = ''
  })

  it('skips when the per-DB flag is already set', async () => {
    useSettingsStore().libraryProfileSuggestion = 'dismissed'
    await expect(maybeOfferLibraryProfileSuggest()).resolves.toBe(false)
    expect(getLibraryProfileSuggest).not.toHaveBeenCalled()
  })

  it('opens the dialog when the API says eligible', async () => {
    getLibraryProfileSuggest.mockResolvedValue({
      data: {
        eligible: true,
        suggested: 'photos',
        scores: {adult: 0.1, movies: 0.2, photos: 0.8},
        reasons: ['image_heavy'],
        sampleSize: 3,
        mediaTotal: 3,
        recipes,
      },
    })

    await expect(maybeOfferLibraryProfileSuggest({sourceHint: 'folder'})).resolves.toBe(true)
    expect(getLibraryProfileSuggest).toHaveBeenCalled()
    const dialogs = useDialogsStore()
    expect(dialogs.libraryProfileSuggest.show).toBe(true)
    expect(dialogs.libraryProfileSuggest.payload?.suggested).toBe('photos')
  })

  it('does not open when API reports ineligible', async () => {
    getLibraryProfileSuggest.mockResolvedValue({
      data: {
        eligible: false,
        suggested: null,
        scores: {adult: 0, movies: 0, photos: 0},
        reasons: [],
        sampleSize: 0,
        mediaTotal: 0,
        recipes,
      },
    })
    await expect(maybeOfferLibraryProfileSuggest()).resolves.toBe(false)
    expect(useDialogsStore().libraryProfileSuggest.show).toBe(false)
  })
})

describe('openLibraryProfileChooser', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    resetLibraryProfileSuggestOfferState()
    getLibraryProfileSuggest.mockReset()
    isAdultUiAvailable.mockReturnValue(true)
    useSettingsStore().libraryProfileSuggestion = 'dismissed'
  })

  it('opens even when the auto-offer flag is dismissed', async () => {
    getLibraryProfileSuggest.mockResolvedValue({
      data: {
        eligible: false,
        suggested: 'movies',
        scores: {adult: 0.1, movies: 0.7, photos: 0.2},
        reasons: ['video_heavy'],
        sampleSize: 10,
        mediaTotal: 10,
        recipes,
      },
    })

    await expect(openLibraryProfileChooser()).resolves.toBe(true)
    expect(useDialogsStore().libraryProfileSuggest.show).toBe(true)
    expect(useDialogsStore().libraryProfileSuggest.payload?.suggested).toBe('movies')
  })
})

describe('shouldShowLibraryProfileHomeBanner', () => {
  it('only for exact dismissed state', () => {
    expect(shouldShowLibraryProfileHomeBanner('dismissed')).toBe(true)
    expect(shouldShowLibraryProfileHomeBanner('')).toBe(false)
    expect(shouldShowLibraryProfileHomeBanner('applied:adult')).toBe(false)
    expect(shouldShowLibraryProfileHomeBanner('dismissed:hidden')).toBe(false)
  })
})
