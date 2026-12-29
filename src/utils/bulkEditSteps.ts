import type {LibraryActionStep} from '@shared/libraryActions'
import {BULK_ADD, BULK_CLEAR, BULK_KEEP, BULK_REMOVE, BULK_REPLACE, BULK_SHIFT, type BulkPreviewField} from '@/utils/bulkEditPreview'

/** Steps while they are being edited: they may still lack a value. */
export type TagSourceDraft = {kind: 'tags_from'; source: 'name' | 'folder'; metaId: number | null}
export type FileDraft =
  | {kind: 'rename'; mode: 'template' | 'replace' | 'clean' | 'lower' | 'upper' | 'title'; template: string; find: string; replace: string}
  | {kind: 'move'; folder: string; subfolders: string}
export type StepDraft = TagSourceDraft | FileDraft

export interface BulkDraft {
  edits: Record<string | number, number>
  values: Record<string | number, unknown>
  tagSources: TagSourceDraft[]
}

const isBlank = (value: unknown) => value == null || value === '' || (Array.isArray(value) && !value.length)

/** The file step for the server, or null while a value is missing. */
export function fileDraftToStep(draft: FileDraft): LibraryActionStep | null {
  if (draft.kind === 'move') {
    return draft.folder?.trim() ? {kind: 'move', folder: draft.folder, ...(draft.subfolders?.trim() && {subfolders: draft.subfolders})} : null
  }
  if (draft.mode === 'template') return draft.template?.trim() ? {kind: 'rename', mode: 'template', template: draft.template} : null
  if (draft.mode === 'replace') return draft.find ? {kind: 'rename', mode: 'replace', find: draft.find, replace: draft.replace || ''} : null
  return {kind: 'rename', mode: draft.mode}
}

/** The bulk edit draft as steps for the server. Tags from names go last, after categories were cleared or replaced. */
export function buildBulkEditSteps(fields: BulkPreviewField[], {edits, values, tagSources}: BulkDraft): LibraryActionStep[] {
  const steps: LibraryActionStep[] = []
  for (const field of fields) {
    const editType = edits[field.key] || BULK_KEEP
    const value = values[field.key]
    if (editType === BULK_KEEP) continue
    if (editType === BULK_SHIFT) {
      if (Number(value)) steps.push({kind: 'rating_shift', delta: Number(value)})
      continue
    }
    const blank = isBlank(value)
    // Adding or removing no tags changes nothing; replacing with nothing clears, as the editor warns.
    if (blank && (editType === BULK_ADD || editType === BULK_REMOVE)) continue
    const clear = editType === BULK_CLEAR || blank
    if (field.kind === 'preset') {
      const name = String(field.key) as 'rating' | 'favorite' | 'views'
      steps.push(clear
        ? {kind: 'field', field: name, editType: BULK_CLEAR}
        : {kind: 'field', field: name, editType: BULK_REPLACE, value: name === 'favorite' ? Boolean(Number(value)) : Number(value)})
    } else {
      steps.push({kind: 'meta', metaId: Number(field.key), editType: clear ? BULK_CLEAR : editType, ...(!clear && {value})})
    }
  }
  for (const {source, metaId} of tagSources) steps.push({kind: 'tags_from', source, ...(metaId && {metaId})})
  return steps
}
