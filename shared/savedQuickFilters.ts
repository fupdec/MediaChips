/** Serialized quick-filter state stored on a saved view. Relative dates stay as day counts. */
export type SavedQuickScope = 'path' | 'name'
export type SavedQuickListType = 'media' | 'tag'

export interface SavedQuickFilterState {
  text: string
  scope: SavedQuickScope
  durationMin: number | null
  durationMax: number | null
  ratingMin: number | null
  favorite: boolean
  unwatched: boolean
  addedDays: number | null
}

const ALLOWED_KEYS = new Set([
  'text', 'scope', 'durationMin', 'durationMax', 'ratingMin', 'favorite', 'unwatched', 'addedDays',
])

export function emptySavedQuickFilter(): SavedQuickFilterState {
  return {
    text: '',
    scope: 'path',
    durationMin: null,
    durationMax: null,
    ratingMin: null,
    favorite: false,
    unwatched: false,
    addedDays: null,
  }
}

function optionalNonNegative(value: unknown): number | null {
  if (value == null || value === '') return null
  if (typeof value !== 'number') return null
  const n = value
  return Number.isFinite(n) && n >= 0 ? n : null
}

function optionalPositive(value: unknown): number | null {
  const n = optionalNonNegative(value)
  return n != null && n > 0 ? n : null
}

function optionalRating(value: unknown): number | null {
  if (value == null || value === '') return null
  if (typeof value !== 'number') return null
  const n = value
  if (!Number.isFinite(n) || n <= 0 || n > 5) return null
  return Number.isInteger(n * 2) ? n : null
}

function optionalDays(value: unknown): number | null {
  if (value == null || value === '') return null
  if (typeof value !== 'number') return null
  const n = value
  if (!Number.isInteger(n) || n <= 0 || n > 3650) return null
  return n
}

/** Drop unknown keys and values that do not belong to this list type. */
export function normalizeSavedQuickFilter(
  raw: Partial<SavedQuickFilterState> | null | undefined,
  type: SavedQuickListType = 'media',
): SavedQuickFilterState {
  const next = emptySavedQuickFilter()
  if (!raw || typeof raw !== 'object') return next
  next.text = typeof raw.text === 'string' ? raw.text : ''
  next.scope = raw.scope === 'name' ? 'name' : 'path'
  next.ratingMin = optionalRating(raw.ratingMin)
  next.favorite = raw.favorite === true
  next.addedDays = optionalDays(raw.addedDays)
  if (type === 'media') {
    next.unwatched = raw.unwatched === true
    next.durationMin = optionalPositive(raw.durationMin)
    next.durationMax = optionalNonNegative(raw.durationMax)
  }
  if (type === 'tag') next.scope = 'name'
  return next
}

export function isSavedQuickFilterActive(
  state: SavedQuickFilterState,
  type: SavedQuickListType = 'media',
): boolean {
  if (state.text.trim()) return true
  if (state.ratingMin != null) return true
  if (state.favorite) return true
  if (state.addedDays != null) return true
  if (type === 'media' && (state.unwatched || state.durationMin != null || state.durationMax != null)) return true
  return false
}

export function serializeSavedQuickFilter(
  raw: Partial<SavedQuickFilterState> | null | undefined,
  type: SavedQuickListType = 'media',
): string | null {
  const state = normalizeSavedQuickFilter(raw, type)
  return isSavedQuickFilterActive(state, type) ? JSON.stringify(state) : null
}

/** Damaged or empty stored values become an empty quick filter. */
export function parseSavedQuickFilter(
  raw: unknown,
  type: SavedQuickListType = 'media',
): SavedQuickFilterState {
  if (raw == null || raw === '') return emptySavedQuickFilter()
  let value: unknown = raw
  if (typeof raw === 'string') {
    try {
      value = JSON.parse(raw)
    } catch {
      return emptySavedQuickFilter()
    }
  }
  if (!value || typeof value !== 'object' || Array.isArray(value)) return emptySavedQuickFilter()
  const picked: Partial<SavedQuickFilterState> = {}
  for (const [key, entry] of Object.entries(value as Record<string, unknown>)) {
    if (ALLOWED_KEYS.has(key)) (picked as Record<string, unknown>)[key] = entry
  }
  return normalizeSavedQuickFilter(picked, type)
}

/** Reject writes that are not a JSON object of allowed fields. `null` clears the column. */
export function assertSavedQuickFilterWrite(raw: unknown, type: SavedQuickListType = 'media'): string | null {
  if (raw == null || raw === '') return null
  if (typeof raw !== 'string') {
    const error = new Error('Saved view quick filters must be a JSON string') as Error & {status: number}
    error.status = 400
    throw error
  }
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    const error = new Error('Saved view quick filters are not valid JSON') as Error & {status: number}
    error.status = 400
    throw error
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    const error = new Error('Saved view quick filters must be an object') as Error & {status: number}
    error.status = 400
    throw error
  }
  for (const key of Object.keys(parsed as Record<string, unknown>)) {
    if (!ALLOWED_KEYS.has(key)) {
      const error = new Error(`Unknown saved view quick filter: ${key}`) as Error & {status: number}
      error.status = 400
      throw error
    }
  }
  const state = normalizeSavedQuickFilter(parsed, type)
  for (const [key, value] of Object.entries(parsed)) {
    if (state[key as keyof SavedQuickFilterState] !== value && !(key === 'durationMin' && value === 0)) {
      throw Object.assign(new Error('Invalid saved view quick filter: ' + key), {status: 400})
    }
  }
  if (state.durationMin != null && state.durationMax != null && state.durationMin > state.durationMax) {
    throw Object.assign(new Error('Invalid duration range'), {status: 400})
  }
  return serializeSavedQuickFilter(state, type)
}
