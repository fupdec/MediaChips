import type { ApiDb } from '../types/db'
import type {
  BulkItemType,
  BulkMetaEditOptions,
  BulkMetaEditResult,
  PresetEditChange,
} from '../types/bulkMetaEdit'

import { createMediaRepository } from '../db/repositories/media'
import { createTagsRepository } from '../db/repositories/tags'
import { createTagsInMediaRepository } from '../db/repositories/tagsInMedia'
import { createTagsInTagRepository } from '../db/repositories/tagsInTag'
import { createValuesInMediaRepository } from '../db/repositories/valuesInMedia'
import { createValuesInTagRepository } from '../db/repositories/valuesInTag'
import { chunkArray } from '../db/utils/chunk'
import {withChangeOperation} from '../db/changeHistory'
import {
  PRESET_FIELDS,
  assertValidBulkRatingReplace,
  buildMediaValueRows,
  buildTagRows,
  buildTagValueRows,
  normalizePresetValue,
} from './bulkMetaEditRows'

type MediaTagLinkRow = { mediaId: number; metaId: number; tagId: number }
type TagTagLinkRow = { parentTagId: number; metaId: number; tagId: number }

function applyPresetBulkEdit(
  db: ApiDb,
  itemType: BulkItemType,
  itemIds: number[],
  presetChanges: PresetEditChange[] = [],
) {
  const mediaRepo = createMediaRepository(db.drizzle)
  const tagsRepo = createTagsRepository(db.drizzle, db.sqlite)
  let appliedChanges = 0

  for (const change of presetChanges) {
    const editType = Number(change.editType)
    if (!editType || editType === 3) continue

    const field = String(change.field || '')
    if (!PRESET_FIELDS.has(field)) continue

    const value = normalizePresetValue(field, editType, change.value)
    const updatePayload = {[field]: value}

    for (const batch of chunkArray(itemIds)) {
      if (itemType === 'media') {
        mediaRepo.updateByIds(batch, updatePayload)
      } else {
        tagsRepo.updateByIds(batch, updatePayload)
      }
    }

    appliedChanges += 1
  }

  return appliedChanges
}

function applyBulkMetaEditSync(db: ApiDb, options: BulkMetaEditOptions): BulkMetaEditResult {
  const {itemType, itemIds = [], changes = [], presetChanges = []} = options

  const uniqueItemIds = [...new Set(itemIds.filter(Boolean).map((id) => Number(id)))]
  if (!uniqueItemIds.length) {
    return {updated: 0, changes: 0}
  }

  // Reject the whole batch before any write: an empty rating replace must not
  // sneak in as 0, and a sibling tag change must not apply on its own.
  for (const change of changes) {
    assertValidBulkRatingReplace(String(change.metaType || ''), Number(change.editType), change.value)
  }
  for (const change of presetChanges) {
    if (change.field === 'rating' && Number(change.editType) === 2) {
      normalizePresetValue('rating', 2, change.value)
    }
  }

  const tagsInMediaRepo = createTagsInMediaRepository(db.drizzle)
  const tagsInTagRepo = createTagsInTagRepository(db.drizzle)
  const valuesInMediaRepo = createValuesInMediaRepository(db.drizzle)
  const valuesInTagRepo = createValuesInTagRepository(db.drizzle)

  let appliedChanges = 0

  for (const change of changes) {
    const editType = Number(change.editType)
    if (!editType) continue

    const metaId = Number(change.metaId)
    const metaType = change.metaType
    const value = change.value

    for (const batch of chunkArray(uniqueItemIds)) {
      if (editType === 1 || editType === 2) {
        if (metaType === 'array') {
          if (itemType === 'media') {
            tagsInMediaRepo.deleteByMediaIdsAndMeta(batch, metaId)
          } else {
            tagsInTagRepo.deleteByParentTagIdsAndMeta(batch, metaId)
          }
        } else if (itemType === 'media') {
          valuesInMediaRepo.deleteByMediaIdsAndMeta(batch, metaId)
        } else {
          valuesInTagRepo.deleteByTagIdsAndMeta(batch, metaId)
        }
      }
    }

    if (editType === 2) {
      if (metaType === 'array') {
        const tagIds = Array.isArray(value) ? value : []
        const rows = buildTagRows(itemType, uniqueItemIds, metaId, tagIds)

        for (const batch of chunkArray(rows, 500)) {
          if (batch.length) {
            if (itemType === 'media') {
              tagsInMediaRepo.bulkCreate(batch as unknown as MediaTagLinkRow[])
            } else {
              tagsInTagRepo.bulkCreate(batch as unknown as TagTagLinkRow[])
            }
          }
        }
      } else if (itemType === 'media') {
        const rows = buildMediaValueRows(uniqueItemIds, metaId, value)

        for (const batch of chunkArray(rows, 500)) {
          if (batch.length) {
            valuesInMediaRepo.bulkCreate(batch)
          }
        }
      } else {
        const rows = buildTagValueRows(uniqueItemIds, metaId, value)

        for (const batch of chunkArray(rows, 500)) {
          if (batch.length) {
            valuesInTagRepo.bulkCreate(batch)
          }
        }
      }
    } else if (editType === 3 && metaType === 'array') {
      const tagIds = Array.isArray(value) ? value : []
      const rows = buildTagRows(itemType, uniqueItemIds, metaId, tagIds)

      for (const batch of chunkArray(rows, 500)) {
        if (batch.length) {
          if (itemType === 'media') {
            tagsInMediaRepo.bulkCreate(batch as unknown as MediaTagLinkRow[])
          } else {
            tagsInTagRepo.bulkCreate(batch as unknown as TagTagLinkRow[])
          }
        }
      }
    } else if (editType === 4 && metaType === 'array') {
      const tagIds = Array.isArray(value)
        ? value.map((id) => Number(id)).filter((id) => Number.isFinite(id) && id > 0)
        : []

      if (tagIds.length) {
        for (const batch of chunkArray(uniqueItemIds)) {
          if (itemType === 'media') {
            tagsInMediaRepo.deleteByMediaIdsMetaAndTagIds(batch, metaId, tagIds)
          } else {
            tagsInTagRepo.deleteByParentTagIdsMetaAndTagIds(batch, metaId, tagIds)
          }
        }
      }
    }

    appliedChanges += 1
  }

  const presetApplied = applyPresetBulkEdit(
    db,
    itemType,
    uniqueItemIds,
    presetChanges,
  )

  return {
    updated: uniqueItemIds.length,
    changes: appliedChanges + presetApplied,
  }
}

async function applyBulkMetaEdit(db: ApiDb, options: BulkMetaEditOptions): Promise<BulkMetaEditResult> {
  return withChangeOperation('bulk-edit', () => db.sqlite.transaction(() => applyBulkMetaEditSync(db, options))())
}

/** Several edits as one transaction and one entry of the change history. */
function applyBulkMetaEdits(db: ApiDb, edits: BulkMetaEditOptions[]): void {
  withChangeOperation('bulk-edit', () => db.sqlite.transaction(() => {
    for (const edit of edits) applyBulkMetaEditSync(db, edit)
  })())
}

export {
  applyBulkMetaEdit,
  applyBulkMetaEdits,
}
