/** Longest vertical way of a button: after a jump the deck may be thousands of pixels away. */
export const FLOW_MAX_RISE = 120

export interface FlowRect {
  left: number
  top: number
  width: number
  height: number
}

export interface FlowItem<T> {
  el: T
  rect: FlowRect
}

export interface FlowPair<T> {
  item: FlowItem<T>
  /** Where the button was; null for one that has no counterpart on the other side. */
  from: FlowRect | null
}

/**
 * Finds where each button was before the move. The same element is matched with itself; between
 * such neighbours the rest are matched from the right, where the deck and the app bar line up
 * (a control shown only in the deck, like the size slider, stands on the left).
 */
export function pairFlowItems<T>(before: FlowItem<T>[], after: FlowItem<T>[]): FlowPair<T>[] {
  const pairs: FlowPair<T>[] = []
  let oldIndex = before.length - 1
  for (let index = after.length - 1; index >= 0; index--) {
    const item = after[index]
    const same = before.findIndex(old => old.el === item.el)
    if (same >= 0) {
      pairs.unshift({item, from: before[same].rect})
      oldIndex = same - 1
      continue
    }
    const old = before[oldIndex]
    const free = old && !after.some(other => other.el === old.el)
    pairs.unshift({item, from: free ? old.rect : null})
    if (free) oldIndex--
  }
  return pairs
}

/**
 * Keyframes of one button in the app bar: it rises from the height it had in the deck, fading in
 * at its new horizontal position.
 */
export function flowKeyframes(from: FlowRect | null, to: FlowRect): Keyframe[] {
  if (!from) {
    return [
      {opacity: 0, transform: 'scale(0.8)'},
      {opacity: 1, transform: 'none'},
    ]
  }

  const rise = from.top + from.height / 2 - (to.top + to.height / 2)
  // The bar is above the deck: a button never comes from beyond the edge of the window.
  const dy = Math.min(FLOW_MAX_RISE, Math.max(0, rise))
  return [
    {opacity: 0, transform: `translateY(${dy}px) scale(${from.height / to.height})`},
    {opacity: 1, offset: 0.4},
    {transform: 'none'},
  ]
}
