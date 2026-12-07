import {afterEach, describe, expect, it, vi} from 'vitest'
import {watch} from 'vue'
import {
  clearVisibleItemIds,
  markItemHidden,
  markItemVisible,
  setVisibleItemIds,
  visibleItemIds,
} from './visibleItemsWindow'

describe('visibleItemsWindow', () => {
  afterEach(() => {
    clearVisibleItemIds()
  })

  it('keeps the same snapshot for an unchanged normalized window', () => {
    setVisibleItemIds([1, 2])
    const snapshot = visibleItemIds.value
    const changed = vi.fn()
    const stop = watch(visibleItemIds, changed, {flush: 'sync'})
    try {
      setVisibleItemIds(['1', 2, 2, 'invalid', Infinity])
      markItemVisible('1')
      markItemHidden(99)
      expect(visibleItemIds.value).toBe(snapshot)
      expect(changed).not.toHaveBeenCalled()
    } finally {
      stop()
    }
  })

  it('retains prefetch order when the same IDs are reordered', () => {
    setVisibleItemIds([1, 2])
    const snapshot = visibleItemIds.value
    setVisibleItemIds([2, 1])
    expect(visibleItemIds.value).toEqual([2, 1])
    expect(snapshot).toEqual([1, 2])
  })

  it('publishes the final batch without changing previously read snapshots', () => {
    setVisibleItemIds([1, 2])
    const before = visibleItemIds.value
    for (let id = 3; id <= 1000; id += 1) markItemVisible(id)
    for (let id = 1; id <= 900; id += 1) markItemHidden(id)
    expect(visibleItemIds.value).toEqual(Array.from({length: 100}, (_, i) => i + 901))
    expect(before).toEqual([1, 2])
    const after = visibleItemIds.value
    expect(visibleItemIds.value).toBe(after)
    clearVisibleItemIds()
    const empty = visibleItemIds.value
    clearVisibleItemIds()
    expect(visibleItemIds.value).toBe(empty)
  })

  it('tracks visible ids uniquely', () => {
    markItemVisible(1)
    markItemVisible('1')
    markItemVisible(2)
    expect(visibleItemIds.value).toEqual([1, 2])

    markItemHidden(1)
    expect(visibleItemIds.value).toEqual([2])
  })

  it('replaces the set via setVisibleItemIds', () => {
    setVisibleItemIds([3, 'x', 4])
    expect(visibleItemIds.value).toEqual([3, 4])
    clearVisibleItemIds()
    expect(visibleItemIds.value).toEqual([])
  })
})
