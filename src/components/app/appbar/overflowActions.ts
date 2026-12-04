/** One entry of a header action's dropdown: a section title or a command. */
export type AppBarOverflowMenuEntry =
  | {header: string}
  | {
    id: string
    /** mdi icon name without the `mdi-` prefix. */
    icon: string
    text: string
    disabled?: boolean
    /** Why the entry is disabled, shown as its subtitle. */
    hint?: string
    run: () => void | Promise<void>
  }

/** One header action that shows as a button while it fits and moves into the "more" menu otherwise. */
export interface AppBarOverflowAction {
  id: string
  /** mdi icon name without the `mdi-` prefix. */
  icon: string
  text: string
  disabled?: boolean
  /** Without a menu the button runs this; with one it opens the menu. */
  run?: () => void | Promise<void>
  /** A dropdown of commands; moved into the "more" menu it lists them under the action's name. */
  menu?: AppBarOverflowMenuEntry[]
}

export function isMenuHeader(entry: AppBarOverflowMenuEntry): entry is {header: string} {
  return 'header' in entry
}

/**
 * The "more" menu lists a plain action as itself and a dropdown action as its own commands,
 * titled with the action's name (a section header inside the dropdown keeps its place).
 */
export function flattenForMoreMenu(actions: AppBarOverflowAction[]): AppBarOverflowMenuEntry[] {
  return actions.flatMap((action): AppBarOverflowMenuEntry[] => {
    if (!action.menu) {
      return [{
        id: action.id,
        icon: action.icon,
        text: action.text,
        disabled: action.disabled,
        run: action.run ?? (() => {}),
      }]
    }
    const startsWithHeader = action.menu.length > 0 && isMenuHeader(action.menu[0])
    const entries = startsWithHeader ? action.menu : [{header: action.text}, ...action.menu]
    return action.disabled
      ? entries.map(entry => (isMenuHeader(entry) ? entry : {...entry, disabled: true}))
      : entries
  })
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

/**
 * Width the row needs for its visible items only (from its left edge to the last visible right
 * edge), or null when nothing is hidden and the row may keep its natural width.
 */
export function visibleRowWidth(row: OverflowBox, items: OverflowItemBox[], hidden: Set<string>): number | null {
  if (hidden.size === 0) return null
  const rights = items.filter(item => !hidden.has(item.id)).map(item => item.right)
  return rights.length > 0 ? Math.max(0, Math.max(...rights) - row.left) : 0
}
