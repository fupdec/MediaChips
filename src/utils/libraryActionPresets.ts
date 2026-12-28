import cols from '../../app/configs/filter-cols'
import {EXCLUSIVE_STEPS, type LibraryActionScope, type LibraryActionStep} from '@shared/libraryActions'
import type {BulkEditField} from '@/composable/useBulkMetaEdit'
import type {FilterListParam, FilterObject} from '@/types/common'
import type {Meta} from '@/types/stores'

/**
 * Ready conditions and actions are generated from the fields of the library, including the user's own
 * categories, instead of being listed by hand. Every condition can be paired with every action.
 */

type Translate = (key: string, params?: Record<string, unknown>) => string
type PresetFilter = Pick<FilterObject, 'param' | 'type' | 'cond' | 'val'>

export type ConditionPreset = {key: string; label: string; icon: string; filter: PresetFilter}
export type ActionPreset = {key: string; label: string; icon: string; draft: StepDraft | null}
export type Recipe = {key: string; condition: ConditionPreset; action: ActionPreset}

/** A step while it is being edited: it may still lack a value. */
export type StepDraft =
  | {kind: 'edit'; fieldKey: string | number; type: string; editType: number; value: unknown}
  | {kind: 'rating_shift'; delta: number}
  | {kind: 'tags_from'; source: 'name' | 'folder'; metaId: number | null}
  | {kind: 'rename'; mode: 'template' | 'replace' | 'clean' | 'lower' | 'upper' | 'title'; template: string; find: string; replace: string}
  | {kind: 'move'; folder: string; subfolders: string}
  | {kind: 'playlist'; playlistId: number | null; name: string}
  | {kind: 'trash'}

export type SavedLibraryAction = {
  name: string
  mediaKind: string
  text: string
  filtersJoin: 'and' | 'or'
  filters: PresetFilter[]
  steps: StepDraft[]
}

const GB = 1024 ** 3
const NUMBERS: Record<string, Array<[string, number]>> = {
  rating: [['=', 0], ['=', 5], ['>=', 4], ['>=', 3], ['<=', 2]],
  views: [['=', 0], ['>=', 1], ['>=', 5], ['>=', 20]],
  filesize: [['<', 10 * 1024 ** 2], ['<', 100 * 1024 ** 2], ['>', GB], ['>', 4 * GB], ['>', 10 * GB]],
  duration: [['<', 60], ['<', 300], ['>', 1200], ['>', 3600], ['>', 7200]],
  height: [['<', 720], ['>=', 1080], ['>=', 2160]],
  fps: [['<', 24], ['>=', 50]],
  pageCount: [['<', 30], ['>', 100]],
}
const DATES: Record<string, Array<['within' | 'older', number]>> = {
  createdAt: [['within', 1], ['within', 7], ['within', 30], ['older', 365]],
  updatedAt: [['within', 7], ['older', 365]],
  viewedAt: [['within', 7], ['within', 30], ['older', 180], ['older', 365]],
  mediaCreatedAt: [['within', 30], ['within', 365], ['older', 1825]],
}
const CODECS = ['h264', 'hevc', 'av1', 'vp9']

export function actionFields(mediaKind: string, metas: Meta[], t: Translate): FilterListParam[] {
  const own = ({video: cols.video, image: cols.image, audio: cols.audio, comic: cols.comic} as Record<string, FilterListParam[]>)[mediaKind] || []
  const translated = (items: FilterListParam[], group: string) => items.map((item) => ({...item, group, text: item.textKey ? t(item.textKey) : item.text}))
  return [
    ...translated(cols.standart, 'Preset meta'),
    ...translated(cols.media, 'File'),
    ...translated(own, mediaKind.charAt(0).toUpperCase() + mediaKind.slice(1)),
    ...metas.map((meta) => ({param: meta.id, type: meta.type || 'array', icon: meta.icon || 'tag', text: meta.name || '', group: 'Pinned meta'})),
  ]
}

function isoDaysAgo(days: number, now: Date): string {
  const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - days)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export function conditionPresets(fields: FilterListParam[], t: Translate, format: {
  size: (bytes: number) => string
  duration: (seconds: number) => string
}, now = new Date()): ConditionPreset[] {
  const presets: ConditionPreset[] = []
  for (const field of fields) {
    const param = String(field.param)
    const name = field.text || param
    const type = field.type || 'string'
    const add = (label: string, cond: string, val: unknown) => presets.push({
      key: `${param}|${cond}|${String(val)}`, label, icon: `mdi-${field.icon || 'shape'}`,
      filter: {param: field.param, type, cond, val},
    })
    const condition = (key: string) => t(`filters.conditions.${key}`)
    for (const [cond, value] of NUMBERS[param] || []) {
      const shown = param === 'filesize' ? format.size(value) : param === 'duration' ? format.duration(value) : value
      add(`${name} ${cond.replace('>=', '≥').replace('<=', '≤')} ${shown}`, cond, value)
    }
    for (const [direction, days] of DATES[param] || []) {
      add(`${name}: ${t(`library_actions.${direction}`, {count: days})}`, direction === 'within' ? '>=' : '<', isoDaysAgo(days, now))
    }
    if (param === 'codec') for (const codec of CODECS) add(`${name}: ${codec}`, 'like', codec)
    if (type === 'boolean') {
      add(`${name}: ${condition('yes')}`, '=', true)
      add(`${name}: ${condition('no')}`, '!=', true)
    }
    if (typeof field.param === 'number' ? ['array', 'string'].includes(type) : param === 'bookmark') {
      add(`${name}: ${condition('empty')}`, 'is null', null)
      add(`${name}: ${condition('not_empty')}`, 'not null', null)
    }
  }
  return presets
}

export const newDraft = {
  edit: (field: Pick<BulkEditField, 'key' | 'type'>, editType: number, value: unknown): StepDraft =>
    ({kind: 'edit', fieldKey: field.key, type: field.type, editType, value}),
  rename: (mode: Extract<StepDraft, {kind: 'rename'}>['mode']): StepDraft => ({kind: 'rename', mode, template: '{name}', find: '', replace: ''}),
}

export function actionPresets(editFields: BulkEditField[], t: Translate): ActionPreset[] {
  const presets: ActionPreset[] = [{key: 'show', label: t('library_actions.show'), icon: 'mdi-library', draft: null}]
  const add = (key: string, label: string, icon: string, draft: StepDraft) => presets.push({key, label, icon, draft})
  for (const field of editFields) {
    const icon = `mdi-${field.icon || 'tag'}`
    if (field.key === 'rating') {
      for (const rating of [5, 4, 3, 2, 1]) add(`rating-${rating}`, `${field.name}: ${rating}`, icon, newDraft.edit(field, 2, rating))
      add('rating-clear', `${field.name}: ${t('common.clear')}`, icon, newDraft.edit(field, 1, null))
      for (const delta of [0.5, 1, -0.5, -1]) {
        add(`rating-shift${delta}`, `${field.name}: ${delta > 0 ? '+' : '−'}${Math.abs(delta)}`, icon, {kind: 'rating_shift', delta})
      }
    } else if (field.key === 'favorite') {
      add('favorite-on', `${field.name}: ${t('filters.conditions.yes')}`, icon, newDraft.edit(field, 2, 1))
      add('favorite-off', `${field.name}: ${t('filters.conditions.no')}`, icon, newDraft.edit(field, 1, null))
    } else {
      if (field.type === 'array') {
        add(`${field.key}-add`, `${field.name}: ${t('bulk_editing.mode_add_short')}`, icon, newDraft.edit(field, 3, []))
        add(`${field.key}-remove`, `${field.name}: ${t('bulk_editing.mode_remove_short')}`, icon, newDraft.edit(field, 4, []))
      }
      add(`${field.key}-set`, `${field.name}: ${t('bulk_editing.mode_replace')}`, icon, newDraft.edit(field, 2, field.type === 'array' ? [] : null))
      add(`${field.key}-clear`, `${field.name}: ${t('common.clear')}`, icon, newDraft.edit(field, 1, null))
    }
  }
  add('tags-name', t('library_actions.tags_from_name'), 'mdi-tag-text-outline', {kind: 'tags_from', source: 'name', metaId: null})
  add('tags-folder', t('library_actions.tags_from_folder'), 'mdi-folder-pound-outline', {kind: 'tags_from', source: 'folder', metaId: null})
  add('rename-clean', t('library_actions.rename_clean'), 'mdi-broom', newDraft.rename('clean'))
  add('rename-template', t('library_actions.rename_template'), 'mdi-form-textbox', newDraft.rename('template'))
  add('rename-replace', t('library_actions.rename_replace'), 'mdi-find-replace', newDraft.rename('replace'))
  add('move', t('library_actions.move'), 'mdi-folder-move-outline', {kind: 'move', folder: '', subfolders: ''})
  add('playlist', t('library_actions.playlist'), 'mdi-playlist-plus', {kind: 'playlist', playlistId: null, name: ''})
  add('trash', t('library_actions.trash'), 'mdi-delete-outline', {kind: 'trash'})
  return presets
}

/** Pairs that contain every typed word. */
export function findRecipes(query: string, conditions: ConditionPreset[], actions: ActionPreset[], limit = 24): Recipe[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return []
  const found: Recipe[] = []
  for (const condition of conditions) {
    const left = condition.label.toLowerCase()
    const rest = words.filter((word) => !left.includes(word))
    for (const action of actions) {
      const right = action.label.toLowerCase()
      if (rest.some((word) => !right.includes(word))) continue
      found.push({key: `${condition.key}→${action.key}`, condition, action})
      if (found.length >= limit) return found
    }
  }
  return found
}

export const isExclusiveDraft = (draft: StepDraft) => draft.kind !== 'edit' && EXCLUSIVE_STEPS.has(draft.kind)

const isBlank = (value: unknown) => value == null || value === '' || (Array.isArray(value) && !value.length)

/** The step for the server, or null while a value is missing. */
export function draftToStep(draft: StepDraft): LibraryActionStep | null {
  switch (draft.kind) {
    case 'edit': {
      const editType = draft.editType
      const needsValue = editType !== 1 && draft.type !== 'preset-favorite' && draft.type !== 'boolean'
      if (!editType || (needsValue && isBlank(draft.value))) return null
      if (typeof draft.fieldKey === 'number') {
        if (editType === 2 && draft.type === 'rating' && !Number(draft.value)) return null
        return {kind: 'meta', metaId: draft.fieldKey, editType, ...(editType !== 1 && {value: draft.value ?? 0})}
      }
      if (editType !== 1 && editType !== 2) return null
      if (editType === 2 && draft.fieldKey === 'rating' && !Number(draft.value)) return null
      const field = draft.fieldKey as 'rating' | 'favorite' | 'views'
      return {kind: 'field', field, editType, ...(editType === 2 && {value: field === 'favorite' ? Boolean(draft.value) : Number(draft.value)})}
    }
    case 'tags_from': return {kind: 'tags_from', source: draft.source, ...(draft.metaId && {metaId: draft.metaId})}
    case 'rename':
      if (draft.mode === 'template') return draft.template.trim() ? {kind: 'rename', mode: 'template', template: draft.template} : null
      if (draft.mode === 'replace') return draft.find ? {kind: 'rename', mode: 'replace', find: draft.find, replace: draft.replace || ''} : null
      return {kind: 'rename', mode: draft.mode}
    case 'move': return draft.folder.trim() ? {kind: 'move', folder: draft.folder, ...(draft.subfolders.trim() && {subfolders: draft.subfolders})} : null
    case 'playlist': return draft.playlistId || draft.name.trim() ? {kind: 'playlist'} : null
    default: return draft
  }
}

/** Conditions that are filled in; an unfinished row must not widen or empty the result. */
export function readyFilters(filters: Array<PresetFilter & Partial<FilterObject>>): LibraryActionScope['filters'] {
  return filters.flatMap(({param, type, cond, val, active, removed}) => {
    if (param == null || !type || !cond || active === false || removed) return []
    if (type !== 'boolean' && !['is null', 'not null'].includes(cond) && isBlank(val)) return []
    // Boolean rows of the filter panel carry the answer in the condition, not in the value.
    return [{param, type, cond, val: type === 'boolean' ? val ?? true : val}]
  })
}

export function parseSavedActions(value: unknown): SavedLibraryAction[] {
  try {
    const list = JSON.parse(String(value || '[]'))
    return Array.isArray(list)
      ? list.filter((item) => item && typeof item.name === 'string' && Array.isArray(item.filters) && Array.isArray(item.steps))
      : []
  } catch {
    return []
  }
}
