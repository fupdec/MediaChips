/** One header action that shows as a button while it fits and moves into the "more" menu otherwise. */
export interface AppBarOverflowAction {
  id: string
  /** mdi icon name without the `mdi-` prefix. */
  icon: string
  text: string
  disabled?: boolean
  run: () => void | Promise<void>
}

export interface OverflowBox {
  top: number
  left: number
  right: number
}

export interface OverflowItemBox extends OverflowBox {
  id: string
}

/**
 * The action row wraps and clips everything past its first line: an item is overflowed when it
 * landed on a later line or sticks out of the row horizontally (a single item wider than the row).
 */
export function findOverflowedIds(row: OverflowBox, items: OverflowItemBox[]): string[] {
  if (items.length === 0) return []
  const firstLineTop = items[0].top
  return items
    .filter(item => (
      item.top > firstLineTop + 1
      || item.right > row.right + 1
      || item.left < row.left - 1
    ))
    .map(item => item.id)
}
