import {BULK_ADD, BULK_CLEAR, BULK_REMOVE, BULK_REPLACE, BULK_SHIFT, type BulkPreviewField} from '@/utils/bulkEditPreview'
import type {BulkDraft, FileDraft, TagSourceDraft} from '@/utils/bulkEditSteps'

export interface BulkEditPreset {
  name: string
  fields: Array<{key: string | number; type: string; editType: number; value: unknown}>
  tagSources: TagSourceDraft[]
  /** A set holds either field edits or one file action. */
  file: FileDraft | null
}

export type BulkEditPresetContent = Omit<BulkEditPreset, 'name'>

export function capturePreset(fields: BulkPreviewField[], draft: BulkDraft, file: FileDraft | null): BulkEditPresetContent {
  const content: BulkEditPresetContent = file ? {fields: [], tagSources: [], file} : {
    fields: fields.filter((field) => draft.edits[field.key])
      .map((field) => ({key: field.key, type: field.type, editType: draft.edits[field.key]!, value: draft.values[field.key]})),
    tagSources: draft.tagSources,
    file: null,
  }
  return JSON.parse(JSON.stringify(content))
}

const allowedModes = (type: string) => type === 'array' ? [BULK_CLEAR, BULK_REPLACE, BULK_ADD, BULK_REMOVE]
  : type === 'preset-rating' ? [BULK_CLEAR, BULK_REPLACE, BULK_SHIFT] : [BULK_CLEAR, BULK_REPLACE]

/** The part of a set that fits the fields on screen: they differ between media types and may be gone. */
export function fitPreset(preset: BulkEditPreset, fields: BulkPreviewField[]): {content: BulkEditPresetContent; partial: boolean} {
  const {fields: saved, tagSources, file}: BulkEditPreset = JSON.parse(JSON.stringify(preset))
  const known = saved.filter((entry) => fields.some((field) =>
    field.key === entry.key && field.type === entry.type && allowedModes(field.type).includes(entry.editType)))
  const sources = tagSources.filter((source) => !source.metaId
    || fields.some((field) => field.key === source.metaId && field.type === 'array'))
  return {
    content: {fields: known, tagSources: sources, file},
    partial: known.length < saved.length || sources.length < tagSources.length,
  }
}

export function parsePresets(value: unknown): BulkEditPreset[] {
  try {
    const list = JSON.parse(String(value || '[]'))
    return Array.isArray(list)
      ? list.filter((item) => item && typeof item.name === 'string' && Array.isArray(item.fields) && Array.isArray(item.tagSources))
        .map((item) => ({...item, file: item.file ?? null}))
      : []
  } catch {
    return []
  }
}
