import type {ItemTagRef, ItemValueRef, MediaItem} from '@shared/entities/media'

/**
 * Build the next tags list with a tag appended if missing.
 * Pure helper for optimistic card updates before list refetch.
 */
export function appendTagRef(
  tags: ItemTagRef[] | undefined,
  tagId: number,
  metaId: number,
): ItemTagRef[] {
  const next = Array.isArray(tags) ? [...tags] : []
  if (next.some((entry) => Number(entry.tagId) === Number(tagId))) return next
  next.push({tagId: Number(tagId), metaId: Number(metaId)})
  return next
}

/** Preset field patch for bulk edit (editType 1=clear, 2=replace). */
export function buildBulkPresetPatch(
  presetChanges: Array<{field: string; editType: number; value: unknown}>,
): Partial<MediaItem> {
  const patch: Partial<MediaItem> = {}
  for (const change of presetChanges) {
    const editType = Number(change.editType)
    if (editType !== 1 && editType !== 2) continue
    const field = String(change.field)
    if (field === 'favorite') {
      patch.favorite = editType === 1
        ? false
        : change.value === true || change.value === 1 || change.value === '1'
      continue
    }
    if (field === 'rating' || field === 'views') {
      const numeric = editType === 1 ? 0 : Number(change.value)
      ;(patch as Record<string, unknown>)[field] = Number.isFinite(numeric) ? numeric : 0
    }
  }
  return patch
}

/** Apply non-array meta value replace/clear onto a card's values list. */
export function applyBulkValueChanges(
  values: ItemValueRef[] | undefined,
  changes: Array<{metaId: number; editType: number; metaType: string; value: unknown}>,
): ItemValueRef[] {
  let next = Array.isArray(values) ? values.map((entry) => ({...entry})) : []
  for (const change of changes) {
    const metaType = String(change.metaType || '')
    if (metaType === 'array') continue
    const editType = Number(change.editType)
    const metaId = Number(change.metaId)
    if (!Number.isFinite(metaId)) continue
    if (editType === 1) {
      next = next.filter((entry) => Number(entry.metaId) !== metaId)
      continue
    }
    if (editType === 2) {
      const idx = next.findIndex((entry) => Number(entry.metaId) === metaId)
      const row = {metaId, value: change.value}
      if (idx >= 0) next[idx] = row
      else next.push(row)
    }
  }
  return next
}

/** Apply tag-array bulk changes onto a card's tags list. */
export function applyBulkTagChanges(
  tags: ItemTagRef[] | undefined,
  changes: Array<{metaId: number; editType: number; metaType: string; value: unknown}>,
): ItemTagRef[] {
  let next = Array.isArray(tags) ? tags.map((entry) => ({...entry})) : []
  for (const change of changes) {
    if (String(change.metaType || '') !== 'array') continue
    const editType = Number(change.editType)
    const metaId = Number(change.metaId)
    if (!Number.isFinite(metaId)) continue
    const tagIds = Array.isArray(change.value)
      ? change.value.map((id) => Number(id)).filter((id) => Number.isFinite(id) && id > 0)
      : []

    if (editType === 1) {
      next = next.filter((entry) => Number(entry.metaId) !== metaId)
      continue
    }
    if (editType === 2) {
      next = next.filter((entry) => Number(entry.metaId) !== metaId)
      for (const tagId of tagIds) next.push({tagId, metaId})
      continue
    }
    if (editType === 3) {
      const seen = new Set(
        next.filter((entry) => Number(entry.metaId) === metaId).map((entry) => Number(entry.tagId)),
      )
      for (const tagId of tagIds) {
        if (seen.has(tagId)) continue
        seen.add(tagId)
        next.push({tagId, metaId})
      }
      continue
    }
    if (editType === 4) {
      const remove = new Set(tagIds)
      next = next.filter((entry) =>
        !(Number(entry.metaId) === metaId && remove.has(Number(entry.tagId)))
      )
    }
  }
  return next
}
