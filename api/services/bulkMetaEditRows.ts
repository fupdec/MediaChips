import type {BulkItemId, BulkItemType} from '../types/bulkMetaEdit'

export const PRESET_FIELDS = new Set(['rating', 'favorite', 'views'])

export function buildTagRows(
  itemType: BulkItemType,
  itemIds: number[],
  metaId: number,
  tagIds: BulkItemId[],
) {
  const rows = []

  for (const itemId of itemIds) {
    for (const tagId of tagIds) {
      if (itemType === 'media') {
        rows.push({mediaId: itemId, metaId, tagId: Number(tagId)})
      } else {
        rows.push({parentTagId: itemId, metaId, tagId: Number(tagId)})
      }
    }
  }

  return rows
}

export function buildMediaValueRows(itemIds: number[], metaId: number, value: unknown) {
  return itemIds.map((itemId) => ({
    mediaId: itemId,
    metaId,
    value: String(value ?? ''),
  }))
}

export function buildTagValueRows(itemIds: number[], metaId: number, value: unknown) {
  return itemIds.map((itemId) => ({
    tagId: itemId,
    metaId,
    value: String(value ?? ''),
  }))
}

export function isValidReplaceRating(value: unknown): boolean {
  if (typeof value !== 'number' && typeof value !== 'string') return false
  const rating = Number(value)
  return Number.isFinite(rating) && rating > 0 && Number.isInteger(rating * 2)
}

export function assertValidBulkRatingReplace(metaType: string, editType: number, value: unknown) {
  if (metaType !== 'rating' || editType !== 2) return
  if (!isValidReplaceRating(value)) {
    const error = new Error('Replace rating requires a non-zero rating') as Error & {status: number}
    error.status = 400
    throw error
  }
}

export function normalizePresetValue(field: string, editType: number, value: unknown) {
  if (editType === 1) {
    if (field === 'favorite') return false
    return 0
  }

  if (field === 'rating' && editType === 2) {
    if (!isValidReplaceRating(value) || Number(value) > 5) {
      const error = new Error('Replace rating requires a non-zero rating') as Error & {status: number}
      error.status = 400
      throw error
    }
    return Number(value)
  }

  if (field === 'favorite') {
    return value === true || value === 1 || value === '1'
  }

  const numeric = Number(value)
  return Number.isFinite(numeric) ? numeric : 0
}
