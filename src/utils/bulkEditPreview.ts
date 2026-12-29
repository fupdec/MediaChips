import type {ItemTagRef, ItemValueRef} from '@shared/entities/media'

/** Bulk edit modes as stored in the draft and sent to the API. */
export const BULK_KEEP = 0
export const BULK_CLEAR = 1
export const BULK_REPLACE = 2
export const BULK_ADD = 3
export const BULK_REMOVE = 4
/** Raises or lowers the rating each item already has; the value is the difference. */
export const BULK_SHIFT = 5

export const RATING_SHIFTS = [-1, -0.5, 0.5, 1]

export interface BulkPreviewField {
  key: string | number
  kind?: string
  type: string
}

export interface BulkPreviewItem {
  tags?: ItemTagRef[]
  values?: ItemValueRef[]
  [key: string]: unknown
}

export interface BulkPreviewEntry {
  /** Tag id or normalized value; an empty string stands for "not set". */
  value: string
  /** Number of items holding the value now / after applying. */
  before: number
  after: number
}

export interface BulkFieldPreview {
  entries: BulkPreviewEntry[]
  /** Items whose field would actually change. */
  affected: number
}

const EMPTY = ''

/** Text form used to compare values; empty string means "not set". */
function normalizeValue(field: BulkPreviewField, value: unknown): string {
  if (field.type === 'preset-favorite') {
    return value === true || Number(value) === 1 ? '1' : EMPTY
  }
  if (value == null || value === '') return EMPTY
  if (field.type === 'boolean') {
    return value === true || value === 'true' || Number(value) === 1 ? '1' : '0'
  }
  if (isBulkRatingField(field)) {
    const rating = Number(value)
    return Number.isFinite(rating) && rating > 0 ? String(rating) : EMPTY
  }
  if (field.type === 'number') {
    const number = Number(value)
    return Number.isFinite(number) ? String(number) : String(value)
  }
  return String(value)
}

function currentValues(field: BulkPreviewField, item: BulkPreviewItem): Set<string> {
  const metaId = Number(field.key)
  if (field.type === 'array') {
    // Tags inherited from a folder are not stored on the item, so bulk edit cannot change them.
    return new Set((item.tags || [])
      .filter((tag) => Number(tag.metaId) === metaId && !tag.fromFolder)
      .map((tag) => String(tag.tagId)))
  }
  const raw = field.kind === 'preset'
    ? item[field.key] ?? 0
    : item.values?.find((entry) => Number(entry.metaId) === metaId)?.value
  return new Set([normalizeValue(field, raw)])
}

export function isBulkRatingField(field: BulkPreviewField): boolean {
  return field.type === 'rating' || field.type === 'preset-rating'
}

/** Half-star steps only: 0.5, 1, 1.5, … Empty replace must not count as a rating. */
export function isValidBulkReplaceRating(value: unknown): boolean {
  if (typeof value !== 'number' && typeof value !== 'string') return false
  const rating = Number(value)
  return Number.isFinite(rating) && rating > 0 && Number.isInteger(rating * 2)
}

export function isInvalidBulkRatingReplace(
  field: BulkPreviewField,
  editType: number,
  value: unknown,
): boolean {
  return isBulkRatingField(field) && editType === BULK_REPLACE && (
    !isValidBulkReplaceRating(value) || (field.type === 'preset-rating' && Number(value) > 5)
  )
}

/** What selected items hold in a field now and what they will hold after the edit. */
export function buildBulkFieldPreview(
  field: BulkPreviewField,
  items: BulkPreviewItem[],
  editType: number,
  value: unknown,
): BulkFieldPreview {
  const isArray = field.type === 'array'
  const picked = isArray
    ? (Array.isArray(value) ? value.map(String) : [])
    : [normalizeValue(field, value)]
  const cleared = isArray ? [] : [normalizeValue(field, field.kind === 'preset' ? 0 : null)]
  // An empty rating replace is invalid, so the preview must not show the ratings being wiped.
  const previewEditType = isInvalidBulkRatingReplace(field, editType, value) ? BULK_KEEP : editType

  const nextValues = (current: Set<string>): Set<string> => {
    if (previewEditType === BULK_CLEAR) return new Set(cleared)
    if (previewEditType === BULK_REPLACE) return new Set(picked)
    if (isArray && previewEditType === BULK_ADD) return new Set([...current, ...picked])
    if (isArray && previewEditType === BULK_REMOVE) {
      return new Set([...current].filter((entry) => !picked.includes(entry)))
    }
    if (previewEditType === BULK_SHIFT) {
      const rating = Number([...current][0]) || 0
      return new Set([normalizeValue(field, Math.min(5, Math.max(0, rating + (Number(value) || 0))))])
    }
    return current
  }

  const counts = new Map<string, BulkPreviewEntry>()
  const count = (values: Set<string>, side: 'before' | 'after') => {
    for (const entry of values.size ? values : [EMPTY]) {
      const row = counts.get(entry) || {value: entry, before: 0, after: 0}
      row[side]++
      counts.set(entry, row)
    }
  }

  let affected = 0
  for (const item of items) {
    const before = currentValues(field, item)
    const after = nextValues(before)
    count(before, 'before')
    count(after, 'after')
    if (before.size !== after.size || [...before].some((entry) => !after.has(entry))) affected++
  }

  // Most common first, "not set" last. Ordering ignores the draft, so chips don't jump while editing.
  const entries = [...counts.values()].sort((a, b) =>
    Number(a.value === EMPTY) - Number(b.value === EMPTY) || b.before - a.before)
  return {entries, affected}
}

/** Limits long lists, giving priority to values the edit introduces or changes. */
export function pickVisibleEntries(entries: BulkPreviewEntry[], limit: number): BulkPreviewEntry[] {
  if (entries.length <= limit) return entries
  const priority = (entry: BulkPreviewEntry) =>
    entry.before === entry.after ? 2 : entry.after > entry.before ? 0 : 1
  const visible = new Set([...entries].sort((a, b) => priority(a) - priority(b)).slice(0, limit))
  return entries.filter((entry) => visible.has(entry))
}

export type BulkEditWarning = 'pick_tags' | 'pick_rating' | 'will_clear' | null

/** An active mode without a value either does nothing or wipes the field; both need to be said. */
export function getBulkEditWarning(
  field: BulkPreviewField,
  editType: number,
  value: unknown,
): BulkEditWarning {
  if (isInvalidBulkRatingReplace(field, editType, value)) return 'pick_rating'
  const isEmpty = field.type === 'array'
    ? !Array.isArray(value) || !value.length
    : normalizeValue(field, value) === EMPTY
  if (!isEmpty) return null
  if (editType === BULK_REPLACE) return 'will_clear'
  return editType === BULK_ADD || editType === BULK_REMOVE ? 'pick_tags' : null
}
