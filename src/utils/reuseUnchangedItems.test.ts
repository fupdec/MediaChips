import {describe, expect, it} from 'vitest'
import {reactive, toRaw} from 'vue'
import {reuseUnchangedItems} from './reuseUnchangedItems'

describe('reuseUnchangedItems', () => {
  it('keeps unchanged objects and takes changed and new ones', () => {
    const current = reactive([{id: 1, tags: [1]}, {id: 2, tags: []}])
    const changed = {id: 2, tags: [5]}
    const added = {id: 3, tags: []}
    const result = reuseUnchangedItems(current, [{id: 1, tags: [1]}, changed, added])
    expect(result[0]).toBe(toRaw(current)[0])
    expect(result[1]).toBe(changed)
    expect(result[2]).toBe(added)
  })
})
