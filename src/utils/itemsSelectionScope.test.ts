import {describe, expect, it} from 'vitest'
import {selectionAnchorKey} from './itemsSelectionScope'

const base = {page: 1, limit: 101, sortBy: 'name', sortDir: 'asc', groupBy: 'none', groupByMetaId: null}

describe('selectionAnchorKey', () => {
  it('ignores page changes in infinite scroll so scrolling keeps the anchor', () => {
    expect(selectionAnchorKey({...base, page: 4})).toBe(selectionAnchorKey({...base, page: 18}))
  })

  it('still resets on page change with a fixed page size', () => {
    const paged = {...base, limit: 48}
    expect(selectionAnchorKey({...paged, page: 1})).not.toBe(selectionAnchorKey({...paged, page: 2}))
  })

  it('resets when the order or grouping changes', () => {
    expect(selectionAnchorKey(base)).not.toBe(selectionAnchorKey({...base, sortDir: 'desc'}))
    expect(selectionAnchorKey(base)).not.toBe(selectionAnchorKey({...base, groupBy: 'meta'}))
  })
})
