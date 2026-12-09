import {typedApi} from '@/services/typedApi'
import {useDialogsStore, type LibraryProfileSuggestDialogPayload} from '@/stores/dialogs'
import {useSettingsStore} from '@/stores/settings'
import {isAdultUiAvailable} from '@/services/adultFeatures'
import type {LibraryProfileSourceHint} from '@shared/libraryProfileScore'

export type LibraryProfileSuggestPayload = LibraryProfileSuggestDialogPayload

let offerInFlight: Promise<boolean> | null = null
let chooserInFlight: Promise<boolean> | null = null

export type MaybeOfferLibraryProfileSuggestOptions = {
  sourceHint?: LibraryProfileSourceHint
  /** Media rows created/updated in this import wave (for first-fill eligibility). */
  addedCount?: number
}

export type OpenLibraryProfileChooserOptions = {
  sourceHint?: LibraryProfileSourceHint
}

/** Test-only: clear the in-flight lock between cases. */
export function resetLibraryProfileSuggestOfferState() {
  offerInFlight = null
  chooserInFlight = null
}

function toDialogPayload(
  data: LibraryProfileSuggestDialogPayload & {eligible?: boolean},
  sourceHint?: LibraryProfileSourceHint,
): LibraryProfileSuggestDialogPayload {
  return {
    suggested: data.suggested ?? null,
    scores: data.scores,
    reasons: Array.isArray(data.reasons) ? data.reasons : [],
    sampleSize: Number(data.sampleSize) || 0,
    mediaTotal: Number(data.mediaTotal) || 0,
    recipes: data.recipes,
    sourceHint,
  }
}

/**
 * After a successful first-fill import: if the per-DB flag is unset and the API
 * says the library is still young, open the profile suggestion dialog.
 * Never auto-applies a recipe.
 */
export async function maybeOfferLibraryProfileSuggest(
  options: MaybeOfferLibraryProfileSuggestOptions = {},
): Promise<boolean> {
  if (offerInFlight) return offerInFlight

  const settings = useSettingsStore()
  if (String(settings.libraryProfileSuggestion || '') !== '') return false

  const run = (async () => {
    try {
      const adultUiAvailable = isAdultUiAvailable()
      const response = await typedApi.getLibraryProfileSuggest({
        sourceHint: options.sourceHint,
        adultUiAvailable,
        addedCount: options.addedCount,
      })
      const data = response.data as LibraryProfileSuggestDialogPayload & {eligible?: boolean}
      if (!data?.eligible) return false

      useDialogsStore().openLibraryProfileSuggest(
        toDialogPayload(data, options.sourceHint),
      )
      return true
    } catch (error) {
      console.error('Library profile suggest skipped:', error)
      return false
    } finally {
      offerInFlight = null
    }
  })()

  offerInFlight = run
  return run
}

/**
 * Manual reopen of Adult / Movies / Photos — ignores auto-offer eligibility
 * and the per-DB suggestion flag (Not now / already applied).
 */
export async function openLibraryProfileChooser(
  options: OpenLibraryProfileChooserOptions = {},
): Promise<boolean> {
  if (chooserInFlight) return chooserInFlight

  const run = (async () => {
    try {
      const adultUiAvailable = isAdultUiAvailable()
      const response = await typedApi.getLibraryProfileSuggest({
        sourceHint: options.sourceHint,
        adultUiAvailable,
      })
      const data = response.data as LibraryProfileSuggestDialogPayload & {eligible?: boolean}
      if (!data?.recipes) return false

      useDialogsStore().openLibraryProfileSuggest(
        toDialogPayload(data, options.sourceHint),
      )
      return true
    } catch (error) {
      console.error('Library profile chooser failed:', error)
      return false
    } finally {
      chooserInFlight = null
    }
  })()

  chooserInFlight = run
  return run
}

/** True when Not now was chosen and the Home reminder banner should show. */
export function shouldShowLibraryProfileHomeBanner(
  suggestionState: string | null | undefined,
): boolean {
  return String(suggestionState || '') === 'dismissed'
}
