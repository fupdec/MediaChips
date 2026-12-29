import {beforeEach, describe, expect, it, vi} from 'vitest'
import {effectScope, nextTick, reactive, type EffectScope} from 'vue'
import {useBulkMetaEdit} from './useBulkMetaEdit'

const mocks = vi.hoisted(() => ({
  applyBulkMeta: vi.fn(),
  preview: vi.fn(),
  apply: vi.fn(),
  getItemsFromDb: vi.fn(),
  setNotification: vi.fn(),
  items: null as unknown as Record<string, unknown>,
}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi', () => ({typedApi: {applyBulkMeta: mocks.applyBulkMeta}}))
vi.mock('@/services/typedApi/libraryActions', () => ({libraryActionsApi: {preview: mocks.preview, apply: mocks.apply}}))
vi.mock('@/stores/items', () => ({useItemsStore: () => mocks.items}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({count_number_of_views: '0'})}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: mocks.getItemsFromDb})}))
vi.mock('@/composable/appCatalogs', () => ({reloadTagsCatalog: vi.fn()}))
vi.mock('@/utils/resolveSelection', () => ({shouldReloadListAfterBulkAction: () => false}))
vi.mock('@/services/notificationService', () => ({setNotification: mocks.setNotification}))

const tagsMeta = {id: 5, name: 'Genre', type: 'array'}
const noteMeta = {id: 6, name: 'Note', type: 'string'}
let updateItem: ReturnType<typeof vi.fn>
let scope: EffectScope

function setup(options?: Parameters<typeof useBulkMetaEdit>[0]) {
  scope = effectScope()
  return scope.run(() => useBulkMetaEdit(options))!
}

beforeEach(() => {
  vi.clearAllMocks()
  scope?.stop()
  mocks.applyBulkMeta.mockResolvedValue({})
  updateItem = vi.fn()
  mocks.items = reactive({
    type: 'media',
    meta: null,
    selection: [1, 2],
    selected_last: 2,
    isSelect: true,
    safeAssigned: [{metaId: 5, order: 0, meta: tagsMeta}],
    getItemById: (id: number) => ({id, name: `Item ${id}`, tags: [], values: []}),
    updateItem,
  })
})

describe('useBulkMetaEdit', () => {
  it('applies only changed fields, resets the draft and keeps the selection when asked', async () => {
    const onApplied = vi.fn()
    const edit = setup({keepSelection: true, onApplied})
    edit.setEditMode(edit.pinnedFields.value[0], 3)
    edit.setVal([9], 5)
    await edit.save()

    expect(mocks.applyBulkMeta).toHaveBeenCalledWith({
      itemType: 'media',
      itemIds: [1, 2],
      changes: [{metaId: 5, editType: 3, metaType: 'array', value: [9]}],
      presetChanges: [],
    })
    expect(updateItem).toHaveBeenCalledWith({id: 1, item: {tags: [{tagId: 9, metaId: 5}]}})
    expect(edit.activeChangesCount.value).toBe(0)
    expect(edit.values.value[5]).toEqual([])
    expect(onApplied).toHaveBeenCalledOnce()
    expect(mocks.items.selection).toEqual([1, 2])
    expect(mocks.items.isSelect).toBe(true)
  })

  it('lets the server work out a rating shift and tags from names, together with other fields', async () => {
    mocks.preview.mockResolvedValue({id: 'p1', matched: 2, total: 1, skipped: {unchanged: 1}, items: []})
    const edit = setup({keepSelection: true})
    edit.setEditMode(edit.presetFields.value[0], 5)
    edit.setVal(-1, 'rating')
    edit.setEditMode(edit.pinnedFields.value[0], 3)
    edit.setVal([9], 5)
    edit.tagSources.value = [{kind: 'tags_from', source: 'folder', metaId: null}]
    expect(edit.activeChangesCount.value).toBe(3)
    await edit.save()

    expect(mocks.applyBulkMeta).not.toHaveBeenCalled()
    expect(mocks.preview).toHaveBeenCalledWith({scope: {ids: [1, 2]}, steps: [
      {kind: 'rating_shift', delta: -1},
      {kind: 'meta', metaId: 5, editType: 3, value: [9]},
      {kind: 'tags_from', source: 'folder'},
    ]})
    expect(mocks.apply).toHaveBeenCalledWith('p1')
    expect(updateItem).not.toHaveBeenCalled()
    expect(mocks.getItemsFromDb).toHaveBeenCalled()
    expect(edit.activeChangesCount.value).toBe(0)
  })

  it('does not turn a shift into a rating when the mode changes', () => {
    const edit = setup()
    const [rating] = edit.presetFields.value
    edit.setEditMode(rating, 5)
    expect(edit.values.value.rating).toBe(0.5)
    edit.setEditMode(rating, 2)
    expect(edit.canSave.value).toBe(false)
  })

  it('offers the shift for media only', () => {
    mocks.items.type = 'tag'
    expect(setup().editModes.value.some((mode) => mode.type === 5)).toBe(false)
  })

  it('clears the selection by default', async () => {
    const edit = setup()
    edit.setEditMode(edit.presetFields.value[0], 1)
    await edit.save()
    expect(mocks.items.selection).toEqual([])
    expect(mocks.items.isSelect).toBe(false)
  })

  it('keeps the draft and selection when saving fails', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    mocks.applyBulkMeta.mockRejectedValue(new Error('nope'))
    const edit = setup()
    edit.setEditMode(edit.presetFields.value[0], 2)
    edit.setVal(4, 'rating')
    await edit.save()
    expect(edit.activeChangesCount.value).toBe(1)
    expect(edit.values.value.rating).toBe(4)
    expect(edit.saving.value).toBe(false)
    expect(mocks.items.selection).toEqual([1, 2])
  })

  it('does not patch another list opened while saving', async () => {
    const edit = setup({keepSelection: true})
    edit.setEditMode(edit.presetFields.value[0], 1)
    mocks.applyBulkMeta.mockImplementation(async () => {
      mocks.items.type = 'tag'
    })
    await edit.save()
    expect(updateItem).not.toHaveBeenCalled()
    expect(mocks.getItemsFromDb).not.toHaveBeenCalled()
  })

  it('does not save an empty rating replace, including mixed fields', async () => {
    const edit = setup({keepSelection: true})
    edit.setEditMode(edit.presetFields.value[0], 2)
    edit.setEditMode(edit.pinnedFields.value[0], 3)
    edit.setVal([9], 5)
    expect(edit.canSave.value).toBe(false)
    await edit.save()
    expect(mocks.applyBulkMeta).not.toHaveBeenCalled()
    expect(edit.values.value[5]).toEqual([9])
    expect(edit.getEditType(5)).toBe(3)

    edit.setVal(0.5, 'rating')
    expect(edit.canSave.value).toBe(true)
    await edit.save()
    expect(mocks.applyBulkMeta).toHaveBeenCalledWith({
      itemType: 'media',
      itemIds: [1, 2],
      changes: [{metaId: 5, editType: 3, metaType: 'array', value: [9]}],
      presetChanges: [{field: 'rating', editType: 2, value: 0.5}],
    })
  })

  it('still allows an explicit rating clear', async () => {
    const edit = setup({keepSelection: true})
    edit.setEditMode(edit.presetFields.value[0], 1)
    expect(edit.canSave.value).toBe(true)
    await edit.save()
    expect(mocks.applyBulkMeta).toHaveBeenCalledWith({
      itemType: 'media',
      itemIds: [1, 2],
      changes: [],
      presetChanges: [{field: 'rating', editType: 1, value: 0}],
    })
  })

  it('keeps the draft when pinned fields are reloaded', async () => {
    const edit = setup()
    edit.setEditMode(edit.pinnedFields.value[0], 3)
    edit.setVal([9], 5)
    mocks.items.safeAssigned = [
      {metaId: 5, order: 0, meta: tagsMeta},
      {metaId: 6, order: 1, meta: noteMeta},
    ]
    await nextTick()
    expect(edit.values.value[5]).toEqual([9])
    expect(edit.getEditType(5)).toBe(3)
    expect(edit.values.value[6]).toBeNull()
  })
})
