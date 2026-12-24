import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {effectScope, nextTick, ref, type EffectScope} from 'vue'
import {useFoldersBrowserFocus} from '@/composable/useFoldersBrowserFocus'
import {useItemsStore} from '@/stores/items'
import type {MediaItem} from '@/types/stores'
import {confirmLeave} from '@/utils/leaveCheck'
import {useInspectorItemGuard} from './useInspectorItemGuard'

let scope: EffectScope
beforeEach(() => {
  setActivePinia(createPinia())
  useFoldersBrowserFocus().clearFocus()
  scope = effectScope()
})
afterEach(() => scope.stop())

function setup() {
  const items = useItemsStore()
  items.type = 'media'
  items.entities = [{id: 1}, {id: 2}, {id: 3}] as MediaItem[]
  items.focusForInspector({id: 1})
  const dirty = ref(false)
  const saving = ref(false)
  const discardEdits = vi.fn(() => { dirty.value = false })
  const guard = scope.run(() => useInspectorItemGuard({
    hasUnsavedEdits: () => dirty.value,
    discardEdits,
    saving: () => saving.value,
  }))!
  return {items, dirty, saving, discardEdits, guard}
}

it('follows the selection while there is nothing to lose', async () => {
  const {items, guard} = setup()
  items.focusForInspector({id: 2})
  await nextTick()
  expect(guard.shown.value.id).toBe(2)
  expect(guard.askOpen.value).toBe(false)
})

it('stays on the edited item and puts the selection back when the user keeps editing', async () => {
  const {items, dirty, guard, discardEdits} = setup()
  const {focused, setFocus} = useFoldersBrowserFocus()
  setFocus({kind: 'media', id: 1})
  await nextTick()
  dirty.value = true
  setFocus({kind: 'media', id: 2})
  items.focusForInspector({id: 2})
  await nextTick()
  expect(guard.shown.value.id).toBe(1)
  expect(guard.askOpen.value).toBe(true)

  guard.keepEditing()
  await nextTick()
  expect(items.selection).toEqual([1])
  expect(items.selected_last).toBe(1)
  expect(focused.value).toEqual({kind: 'media', id: 1})
  expect(guard.shown.value.id).toBe(1)
  expect(guard.askOpen.value).toBe(false)
  expect(discardEdits).not.toHaveBeenCalled()
})

it('moves to the new item after discarding, and the closing dialog does not undo that', async () => {
  const {items, dirty, guard, discardEdits} = setup()
  dirty.value = true
  items.focusForInspector({id: 2})
  await nextTick()
  guard.discard()
  guard.keepEditing()
  await nextTick()
  expect(discardEdits).toHaveBeenCalledOnce()
  expect(guard.shown.value.id).toBe(2)
  expect(items.selection).toEqual([2])
})

it('asks when the focus is cleared or several cards get selected', async () => {
  const {items, dirty, guard} = setup()
  dirty.value = true
  items.clearInspectorFocus()
  await nextTick()
  expect(guard.askOpen.value).toBe(true)
  guard.keepEditing()

  items.toggleSelect(null, {id: 2})
  items.toggleSelect(null, {id: 3})
  await nextTick()
  expect(guard.askOpen.value).toBe(true)
  guard.keepEditing()
  expect(items.isSelect).toBe(false)
  expect(items.selection).toEqual([1])
})

it('waits for a running save and moves on without a question once it succeeds', async () => {
  const {items, dirty, saving, guard} = setup()
  dirty.value = true
  saving.value = true
  items.focusForInspector({id: 2})
  await nextTick()
  expect(guard.shown.value.id).toBe(1)
  expect(guard.askOpen.value).toBe(false)
  dirty.value = false
  await nextTick()
  saving.value = false
  expect(guard.shown.value.id).toBe(2)
  expect(guard.askOpen.value).toBe(false)
})

it('asks after a running save fails', async () => {
  const {items, dirty, saving, guard} = setup()
  dirty.value = true
  saving.value = true
  items.focusForInspector({id: 2})
  await nextTick()
  saving.value = false
  expect(guard.askOpen.value).toBe(true)
})

it('does not hold an item that was removed or belongs to another list', async () => {
  const {items, dirty, guard} = setup()
  dirty.value = true
  items.focusForInspector({id: 2})
  await nextTick()
  items.removeItem(1)
  await nextTick()
  expect(guard.askOpen.value).toBe(false)
  expect(guard.shown.value.id).toBe(2)

  items.clearSelection()
  items.type = 'tag'
  await nextTick()
  expect(guard.askOpen.value).toBe(false)
  expect(guard.shown.value.id).toBe(null)
})

it('keeps the edited item when a new filter leaves it out of the list', async () => {
  const {items, dirty, guard} = setup()
  dirty.value = true
  items.namePrefix = 'b'
  items.clearSelection()
  items.entities = [{id: 2}] as MediaItem[]
  await nextTick()
  expect(guard.askOpen.value).toBe(true)
  guard.keepEditing()
  await nextTick()
  expect(items.selection).toEqual([1])
  // The question comes back on the next switch too, although the item is still not in the list.
  items.focusForInspector({id: 2})
  await nextTick()
  expect(guard.askOpen.value).toBe(true)
})

it('protects a bulk draft and brings back only cards that still exist', async () => {
  const {items, dirty, guard} = setup()
  items.toggleSelect(null, {id: 2})
  items.toggleSelect(null, {id: 3})
  await nextTick()
  expect(guard.shown.value.multi).toBe(true)
  dirty.value = true
  items.clearSelection()
  await nextTick()
  expect(guard.askOpen.value).toBe(true)
  expect(guard.shown.value.multi).toBe(true)
  items.removeItem(2)
  guard.keepEditing()
  expect(items.isSelect).toBe(true)
  expect(items.selection).toEqual([1, 3])
})

it('lets the bulk selection change while the draft stays open', async () => {
  const {items, dirty, guard} = setup()
  items.toggleSelect(null, {id: 2})
  await nextTick()
  dirty.value = true
  items.toggleSelect(null, {id: 3})
  await nextTick()
  expect(guard.askOpen.value).toBe(false)
  expect(items.selection).toEqual([1, 2, 3])
})

it('answers leaving the page with the same question', async () => {
  const {dirty, guard, discardEdits} = setup()
  expect(await confirmLeave()).toBe(true)
  dirty.value = true
  const stay = confirmLeave()
  await nextTick()
  expect(guard.askOpen.value).toBe(true)
  guard.keepEditing()
  expect(await stay).toBe(false)
  expect(discardEdits).not.toHaveBeenCalled()

  const leave = confirmLeave()
  await nextTick()
  guard.discard()
  guard.keepEditing()
  expect(await leave).toBe(true)
  expect(discardEdits).toHaveBeenCalledOnce()
})

it('leaves without a question once a running save succeeds, or when the inspector goes away', async () => {
  const {dirty, saving, guard} = setup()
  dirty.value = true
  saving.value = true
  const saved = confirmLeave()
  await nextTick()
  expect(guard.askOpen.value).toBe(false)
  dirty.value = false
  expect(await saved).toBe(true)

  saving.value = false
  dirty.value = true
  const closed = confirmLeave()
  scope.stop()
  expect(await closed).toBe(true)
})
