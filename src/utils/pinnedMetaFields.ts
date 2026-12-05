import {serializeCountries} from '@/utils/country'

/** Pure rules of the pinned meta editing form (EditPinnedMetaValues). */

export type MetaFieldValue = string | number | boolean | string[] | number[] | null | undefined
export type PinnedFieldFilter = 'all' | 'filled' | 'empty'

/** Zero counts as empty for numbers and ratings; a boolean always counts as set. */
export function isPinnedValueFilled(val: MetaFieldValue, type?: string): boolean {
  if (val === undefined || val === null || val === '') return false
  if (type === 'boolean' || typeof val === 'boolean') return true
  if (type === 'number' || type === 'rating' || typeof val === 'number') {
    const n = Number(val)
    return Number.isFinite(n) && n > 0
  }
  if (typeof val === 'string' || Array.isArray(val)) return val.length > 0
  return false
}

/**
 * Whether a field stays visible under the field toolbar's search and filled/empty filter. Without the toolbar
 * every field shows; an edited field ignores the filter so it cannot vanish while being typed into.
 */
export function isPinnedFieldVisible(options: {
  label: string
  filled: boolean
  dirty: boolean
  toolbar: boolean
  search: string | null | undefined
  filter: PinnedFieldFilter
}): boolean {
  if (!options.toolbar) return true
  const query = (options.search ?? '').trim().toLowerCase()
  if (query && !options.label.toLowerCase().includes(query)) return false
  if (options.dirty || options.filter === 'all') return true
  return options.filter === 'filled' ? options.filled : !options.filled
}

/** Short controls that may share a row with another one in the two-column layout. */
export function isCompactPinnedField(type: string | undefined, ratingMax?: number): boolean {
  if (type === 'rating') return (ratingMax ?? 5) <= 6
  return ['number', 'boolean', 'date'].includes(type || '')
}

/**
 * Keys that get half a row: compact fields pair up within each run between full-width fields (null). The last
 * field of an odd run keeps the full row, so the grid never leaves holes and the order is preserved.
 */
export function pairHalves(keys: Array<string | null>): Set<string> {
  const half = new Set<string>()
  let run: string[] = []
  const flush = () => {
    run.slice(0, run.length - (run.length % 2)).forEach((key) => half.add(key))
    run = []
  }
  for (const key of keys) {
    if (key === null) flush()
    else run.push(key)
  }
  flush()
  return half
}

export const TAG_ENTITY_FIELD_KEYS = ['name', 'color', 'synonyms', 'rating', 'favorite', 'views', 'bookmark'] as const
export const MEDIA_ENTITY_FIELD_KEYS = ['name', 'rating', 'favorite', 'views', 'bookmark'] as const

/** The column value the API expects for a built-in field of a tag or media card. */
export function normalizeEntityFieldValue(key: string, value: MetaFieldValue): MetaFieldValue {
  switch (key) {
    case 'rating':
    case 'views':
      return value == null || value === '' ? 0 : Number(value) || 0
    case 'favorite':
      return value === true || value === 1 ? 1 : 0
    case 'synonyms':
    case 'bookmark':
    case 'color':
      return value == null || value === '' ? null : value
    case 'name':
      return typeof value === 'string' ? value.trim() : value
    default:
      return value
  }
}

/** Built-in fields of the form, normalized for the update request; fields the form does not have are left out. */
export function buildEntityFieldUpdate(
  kind: 'tag' | 'media',
  values: Record<string, MetaFieldValue> & {country?: string[] | null},
): Record<string, MetaFieldValue> {
  const update: Record<string, MetaFieldValue> = {}
  for (const key of kind === 'tag' ? TAG_ENTITY_FIELD_KEYS : MEDIA_ENTITY_FIELD_KEYS) {
    if (key in values) update[key] = normalizeEntityFieldValue(key, values[key])
  }
  if (kind === 'tag') update.country = values.country?.length ? serializeCountries(values.country) : null
  return update
}
