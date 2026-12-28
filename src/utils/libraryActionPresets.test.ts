import {describe, expect, it} from 'vitest'
import type {BulkEditField} from '@/composable/useBulkMetaEdit'
import type {Meta} from '@/types/stores'
import {
  actionFields, actionPresets, conditionPresets, draftToStep, findRecipes, isExclusiveDraft, newDraft, parseSavedActions, readyFilters,
} from './libraryActionPresets'

const t = (key: string, params?: Record<string, unknown>) => params ? `${key}:${params.count}` : key
const metas = [{id: 7, name: 'Studio', type: 'array'}, {id: 8, name: 'Note', type: 'string'}] as Meta[]
const conditions = conditionPresets(actionFields('video', metas, t), t, {size: (bytes) => `${bytes}B`, duration: (seconds) => `${seconds}s`}, new Date(2026, 2, 5))
const editFields: BulkEditField[] = [
  {key: 'rating', kind: 'preset', type: 'preset-rating', name: 'Rating'},
  {key: 'favorite', kind: 'preset', type: 'preset-favorite', name: 'Favorite'},
  ...metas.map((meta) => ({key: meta.id, kind: 'meta', type: meta.type!, name: meta.name!})),
] as BulkEditField[]
const actions = actionPresets(editFields, t)

describe('presets', () => {
  it('are generated from every field, also from categories of the user', () => {
    expect(conditions.length).toBeGreaterThan(40)
    expect(new Set(conditions.map((item) => item.key)).size).toBe(conditions.length)
    expect(new Set(actions.map((item) => item.key)).size).toBe(actions.length)
    expect(conditions.find((item) => item.key === '7|is null|null')?.filter).toEqual({param: 7, type: 'array', cond: 'is null', val: null})
    expect(conditions.find((item) => item.key.startsWith('createdAt|>=|'))?.filter.val).toBe('2026-03-04')
    expect(actions.filter((item) => item.key.startsWith('7-'))).toHaveLength(4)
    expect(actions.filter((item) => item.key.startsWith('8-'))).toHaveLength(2)
  })
  it('are found by words of the condition and of the action together', () => {
    const [recipe] = findRecipes('studio empty rating: 5', conditions, actions)
    expect([recipe.condition.filter.param, recipe.action.key]).toEqual([7, 'rating-5'])
    expect(findRecipes('', conditions, actions)).toEqual([])
    expect(findRecipes('rating', conditions, actions, 5)).toHaveLength(5)
  })
})

describe('draftToStep', () => {
  it('waits for the missing value', () => {
    const [rating, favorite, studio] = editFields
    expect(draftToStep(newDraft.edit(studio, 3, []))).toBeNull()
    expect(draftToStep(newDraft.edit(studio, 3, [4]))).toEqual({kind: 'meta', metaId: 7, editType: 3, value: [4]})
    expect(draftToStep(newDraft.edit(studio, 1, null))).toEqual({kind: 'meta', metaId: 7, editType: 1})
    expect(draftToStep(newDraft.edit(rating, 2, 0))).toBeNull()
    expect(draftToStep(newDraft.edit(favorite, 2, 1))).toEqual({kind: 'field', field: 'favorite', editType: 2, value: true})
    expect(draftToStep({kind: 'move', folder: ' ', subfolders: ''})).toBeNull()
    expect(draftToStep(newDraft.rename('replace'))).toBeNull()
    expect(draftToStep({kind: 'playlist', playlistId: null, name: 'New'})).toEqual({kind: 'playlist'})
  })
  it('keeps file steps apart from metadata steps', () => {
    expect(isExclusiveDraft({kind: 'trash'})).toBe(true)
    expect(isExclusiveDraft({kind: 'rating_shift', delta: 1})).toBe(false)
  })
})

it('leaves unfinished conditions out', () => {
  expect(readyFilters([
    {param: 'rating', type: 'number', cond: '=', val: 0},
    {param: 'name', type: 'string', cond: 'like', val: ''},
    {param: 7, type: 'array', cond: 'is null', val: null},
    {param: 'favorite', type: 'boolean', cond: '!=', val: null},
    {param: 'views', type: 'number', cond: '>', val: 2, active: false},
  ]).map((filter) => filter.param)).toEqual(['rating', 7, 'favorite'])
})

it('survives damaged saved actions', () => {
  expect(parseSavedActions('oops')).toEqual([])
  expect(parseSavedActions('[{"name":"a"},{"name":"b","filters":[],"steps":[]}]').map((item) => item.name)).toEqual(['b'])
})
