import {describe, expect, it} from 'vitest'
import {planRefetchAfterRemoval} from './itemsAfterRemoval'

const base = {removedCount: 24, onPage: 0, page: 1, limit: 24, totalFiltered: 19_036, infinite: false}

describe('planRefetchAfterRemoval', () => {
  // Regression: select all visible -> move to Trash left an empty grid with 19 036 videos left.
  it('reloads an emptied page when more items match', () => {
    expect(planRefetchAfterRemoval(base)).toEqual({kind: 'reload', page: 1})
  })

  it('moves to the new last page when the emptied page no longer exists', () => {
    expect(planRefetchAfterRemoval({...base, page: 5, totalFiltered: 50})).toEqual({kind: 'reload', page: 3})
  })

  it('refills a page thinned out by a bulk delete', () => {
    expect(planRefetchAfterRemoval({...base, removedCount: 10, onPage: 14})).toEqual({kind: 'reload', page: 1})
  })

  it('keeps the page after a single delete so the grid does not jump', () => {
    expect(planRefetchAfterRemoval({...base, removedCount: 1, onPage: 23})).toEqual({kind: 'none'})
  })

  it('does nothing when nothing is left or the page already shows the rest', () => {
    expect(planRefetchAfterRemoval({...base, totalFiltered: 0})).toEqual({kind: 'none'})
    expect(planRefetchAfterRemoval({...base, removedCount: 5, onPage: 3, totalFiltered: 3})).toEqual({kind: 'none'})
  })

  it('reloads or loads more in infinite scroll', () => {
    expect(planRefetchAfterRemoval({...base, infinite: true, page: 4})).toEqual({kind: 'reload', page: 1})
    expect(planRefetchAfterRemoval({...base, infinite: true, onPage: 30})).toEqual({kind: 'load-more'})
  })
})
