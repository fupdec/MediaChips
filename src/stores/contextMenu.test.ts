import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useContextMenu} from './contextMenu'

describe('context menu store', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('sets the shown flag on the given entry only', () => {
    const store = useContextMenu()
    const a = {type: 'menu', show: false}
    const b = {type: 'menu', show: true}
    store.setEntryShown(a, true)
    store.setEntryShown(b, false)
    expect(a.show).toBe(true)
    expect(b.show).toBe(false)
  })
})

afterEach(() => vi.useRealTimers())

it('shows a selection count only for menus that explicitly act on a selection', async () => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  const store = useContextMenu()
  store.showContextMenu({content: [], selectionCount: 12})
  await vi.advanceTimersByTimeAsync(10)
  expect(store.selectionCount).toBe(12)
  store.showContextMenu({content: [], targetItemId: 3})
  await vi.advanceTimersByTimeAsync(10)
  expect(store.selectionCount).toBe(0)
})
