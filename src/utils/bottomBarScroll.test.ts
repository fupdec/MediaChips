import {describe, expect, it} from 'vitest'
import {
  emptyBottomBarScrollState,
  nextBottomBarScrollState,
} from './bottomBarScroll'

const viewport = {scrollHeight: 2000, clientHeight: 800}

describe('bottomBarScroll', () => {
  it('hides after a sustained downward scroll and returns on the way up', () => {
    let state = emptyBottomBarScrollState(0)
    state = nextBottomBarScrollState(state, {...viewport, scrollTop: 20, fromUser: true})
    expect(state.hidden).toBe(true)
    state = nextBottomBarScrollState(state, {...viewport, scrollTop: 4, fromUser: true})
    expect(state.hidden).toBe(false)
  })

  it('ignores jitter, rubber-band and programmatic jumps', () => {
    let state = emptyBottomBarScrollState(40)
    state = {...state, hidden: true}
    state = nextBottomBarScrollState(state, {...viewport, scrollTop: 44, fromUser: true})
    expect(state.hidden).toBe(true)
    state = nextBottomBarScrollState(state, {...viewport, scrollTop: 1300, fromUser: true})
    expect(state.hidden).toBe(true)
    state = nextBottomBarScrollState(state, {...viewport, scrollTop: 1200, fromUser: true})
    expect(state.hidden).toBe(true)
    state = nextBottomBarScrollState(state, {...viewport, scrollTop: 200, fromUser: false})
    expect(state.hidden).toBe(false)
  })

  it('keeps the bar visible at the top, with an open menu or keyboard focus', () => {
    const hidden = {...emptyBottomBarScrollState(80), hidden: true}
    expect(nextBottomBarScrollState(hidden, {...viewport, scrollTop: 0, fromUser: true}).hidden).toBe(false)
    expect(nextBottomBarScrollState(hidden, {...viewport, scrollTop: 120, fromUser: true, menuOpen: true}).hidden).toBe(false)
    expect(nextBottomBarScrollState(hidden, {...viewport, scrollTop: 120, fromUser: true, keyboardFocus: true}).hidden).toBe(false)
  })

  it('does not come back at the end of the page when the hidden header makes it shorter', () => {
    const hidden = {...emptyBottomBarScrollState(1200), hidden: true}
    const taller = {scrollHeight: 2000, clientHeight: 848}
    const atEnd = nextBottomBarScrollState(hidden, {...taller, scrollTop: 1152, fromUser: true})
    expect(atEnd.hidden).toBe(true)
    expect(nextBottomBarScrollState(atEnd, {...taller, scrollTop: 1130, fromUser: true}).hidden).toBe(false)
  })

  it('stays on pages that barely scroll', () => {
    const short = {scrollHeight: 900, clientHeight: 800}
    expect(nextBottomBarScrollState(emptyBottomBarScrollState(0), {...short, scrollTop: 60, fromUser: true}).hidden).toBe(false)
  })
})
