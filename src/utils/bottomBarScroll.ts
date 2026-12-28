export const BOTTOM_BAR_SCROLL_THRESHOLD = 12
export const BOTTOM_BAR_TOP_REVEAL = 8
/** Pages that scroll less than this keep their bars: hiding one could leave nothing to scroll back. */
export const BOTTOM_BAR_MIN_RANGE = 120

export interface BottomBarScrollState {
  hidden: boolean
  lastTop: number
  downTravel: number
  upTravel: number
}

export function emptyBottomBarScrollState(scrollTop = 0): BottomBarScrollState {
  return {hidden: false, lastTop: scrollTop, downTravel: 0, upTravel: 0}
}

/** Decide whether the phone bars (header and bottom bar) should hide after a user scroll. */
export function nextBottomBarScrollState(
  state: BottomBarScrollState,
  input: {
    scrollTop: number
    scrollHeight: number
    clientHeight: number
    fromUser: boolean
    menuOpen?: boolean
    keyboardFocus?: boolean
  },
): BottomBarScrollState {
  const maxTop = Math.max(0, input.scrollHeight - input.clientHeight)
  const top = Math.max(0, Math.min(input.scrollTop, maxTop))
  const next = {...state, lastTop: top}

  if (input.menuOpen || input.keyboardFocus || !input.fromUser) {
    return {...next, hidden: false, downTravel: 0, upTravel: 0}
  }
  if (top <= BOTTOM_BAR_TOP_REVEAL || (!state.hidden && maxTop < BOTTOM_BAR_MIN_RANGE)) {
    return {...next, hidden: false, downTravel: 0, upTravel: 0}
  }
  // Rubber-band past the end must not flip the bar.
  if (input.scrollTop > maxTop) return next

  const delta = top - state.lastTop
  if (Math.abs(delta) < 1) return next
  // Still at the very end: the page got shorter (a hidden header frees its space), nobody scrolled up.
  if (delta < 0 && top >= maxTop) return next

  if (delta > 0) {
    const downTravel = state.downTravel + delta
    if (downTravel < BOTTOM_BAR_SCROLL_THRESHOLD) {
      return {...next, downTravel, upTravel: 0}
    }
    return {...next, hidden: true, downTravel, upTravel: 0}
  }

  const upTravel = state.upTravel - delta
  if (upTravel < BOTTOM_BAR_SCROLL_THRESHOLD) {
    return {...next, upTravel, downTravel: 0}
  }
  return {...next, hidden: false, upTravel, downTravel: 0}
}
