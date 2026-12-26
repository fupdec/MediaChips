export const BOTTOM_BAR_SCROLL_THRESHOLD = 12
export const BOTTOM_BAR_TOP_REVEAL = 8

export interface BottomBarScrollState {
  hidden: boolean
  lastTop: number
  downTravel: number
  upTravel: number
}

export function emptyBottomBarScrollState(scrollTop = 0): BottomBarScrollState {
  return {hidden: false, lastTop: scrollTop, downTravel: 0, upTravel: 0}
}

/** Decide whether the floating phone bar should hide after a user scroll. */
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
  const top = input.scrollTop
  const next = {...state, lastTop: top}

  if (input.menuOpen || input.keyboardFocus || !input.fromUser) {
    return {...next, hidden: false, downTravel: 0, upTravel: 0}
  }
  if (top <= BOTTOM_BAR_TOP_REVEAL || top < 0) {
    return {...next, hidden: false, downTravel: 0, upTravel: 0}
  }
  // Rubber-band past the end must not flip the bar.
  if (top > maxTop + 1) return state.hidden ? next : {...next, hidden: false}

  const delta = top - state.lastTop
  if (Math.abs(delta) < 1) return next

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
