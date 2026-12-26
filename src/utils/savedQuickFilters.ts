import {
  emptySavedQuickFilter,
  parseSavedQuickFilter,
  serializeSavedQuickFilter,
  type SavedQuickFilterState,
  type SavedQuickListType,
} from '@shared/savedQuickFilters'
import type {QuickFilterState, QuickListType} from '@/utils/quickFilters'

let pendingRestore: QuickFilterState | null = null

function asListType(type: unknown): SavedQuickListType {
  return type === 'tag' ? 'tag' : 'media'
}

export function serializeQuickFilterForSave(
  quick: QuickFilterState | null | undefined,
  type: unknown,
): string | null {
  return serializeSavedQuickFilter(quick, asListType(type))
}

export function restoreSavedQuickFilter(
  raw: unknown,
  type: unknown,
): QuickFilterState {
  const next = parseSavedQuickFilter(raw, asListType(type))
  pendingRestore = next
  return next
}

/** LayoutItems resets quick filters on mount; a just-applied view must survive that reset. */
export function consumePendingSavedQuickRestore(): QuickFilterState | null {
  const next = pendingRestore
  pendingRestore = null
  return next
}

export function finishSavedQuickRestore() {
  pendingRestore = null
}

export function describeSavedQuickFilter(
  raw: unknown,
  type: unknown,
  labels: {
    search: (text: string) => string
    rating: (value: number) => string
    favorite: string
    unwatched: string
    added: (days: number) => string
    durationMin: (seconds: number) => string
    durationMax: (seconds: number) => string
    blocked?: string
  },
  blocked = false,
): string[] {
  const listType = asListType(type)
  const state = parseSavedQuickFilter(raw, listType)
  const parts: string[] = []
  if (state.text.trim()) parts.push(labels.search(state.text.trim()))
  if (state.ratingMin != null) parts.push(labels.rating(state.ratingMin))
  if (state.favorite) parts.push(labels.favorite)
  if (listType === 'media' && state.unwatched) parts.push(labels.unwatched)
  if (state.addedDays != null) parts.push(labels.added(state.addedDays))
  if (listType === 'media' && state.durationMin != null) parts.push(labels.durationMin(state.durationMin))
  if (listType === 'media' && state.durationMax != null) parts.push(labels.durationMax(state.durationMax))
  if (parts.length && blocked && labels.blocked) parts.push(labels.blocked)
  return parts
}

export type {SavedQuickFilterState, QuickListType}
export {emptySavedQuickFilter}
