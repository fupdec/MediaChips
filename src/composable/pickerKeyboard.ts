/**
 * Keyboard navigation for the grouped option grids (`.filters-picker__item` buttons) used by the sort,
 * group-by and add-filter panels. Focus stays in the search field; the "current" option is marked with
 * `data-kbd` (an attribute, so Vue's class patching never wipes it) and activated with Enter.
 */
export const PICKER_ITEM_SELECTOR = '.filters-picker__item'
const KBD_ATTR = 'data-kbd'

export type PickerKeyboardStart = 'first' | 'selected' | 'none'

type Direction = 'up' | 'down'

export function usePickerKeyboard(root: () => HTMLElement | null | undefined) {
  let active = -1

  const list = () => Array.from(root()?.querySelectorAll<HTMLElement>(PICKER_ITEM_SELECTOR) ?? [])

  function paint(scroll = false) {
    const items = list()
    if (active >= items.length) active = items.length - 1
    items.forEach((el, index) => {
      if (index === active) el.setAttribute(KBD_ATTR, '')
      else el.removeAttribute(KBD_ATTR)
    })
    if (scroll) items[active]?.scrollIntoView({block: 'nearest'})
  }

  /** Re-applies the marker after the options changed (search, filtered list). */
  function refresh() {
    paint()
  }

  /** Picks the starting option: the first one, the currently selected one, or none. */
  function reset(start: PickerKeyboardStart = 'first') {
    const items = list()
    if (!items.length || start === 'none') active = -1
    else if (start === 'selected') {
      const selected = items.findIndex((el) => el.classList.contains('filters-picker__item--active'))
      active = selected >= 0 ? selected : 0
    } else active = 0
    paint(true)
  }

  // Row-aware neighbour: nearest row first, then the closest column, so sections with a different column offset still work.
  function vertical(items: HTMLElement[], from: number, direction: Direction): number {
    if (from < 0) return direction === 'down' ? 0 : items.length - 1
    const origin = items[from].getBoundingClientRect()
    let best = -1
    let bestScore = Infinity
    items.forEach((el, index) => {
      if (index === from) return
      const rect = el.getBoundingClientRect()
      const dy = rect.top - origin.top
      if (direction === 'down' ? dy <= 4 : dy >= -4) return
      const score = Math.abs(dy) * 1000 + Math.abs(rect.left - origin.left)
      if (score < bestScore) {
        bestScore = score
        best = index
      }
    })
    if (best >= 0) return best
    return direction === 'down' ? 0 : items.length - 1
  }

  /**
   * Handles a keydown from the search field. Returns true when the key was consumed.
   * Left/Right only move the selection when `horizontal` is set (the field is empty), so the caret keeps working while typing.
   */
  function handle(event: KeyboardEvent, options: {horizontal?: boolean} = {}): boolean {
    const items = list()
    if (!items.length) return false

    let next = active
    switch (event.key) {
      case 'ArrowDown':
        next = vertical(items, active, 'down')
        break
      case 'ArrowUp':
        next = vertical(items, active, 'up')
        break
      case 'ArrowRight':
        if (!options.horizontal) return false
        next = active < 0 ? 0 : (active + 1) % items.length
        break
      case 'ArrowLeft':
        if (!options.horizontal) return false
        next = active < 0 ? items.length - 1 : (active - 1 + items.length) % items.length
        break
      case 'Enter':
        if (active < 0 || !items[active]) return false
        items[active].click()
        return true
      default:
        return false
    }

    active = next
    paint(true)
    return true
  }

  /** Mouse hover moves the marker too, so the pointer and the keyboard never highlight two options. */
  function onHover(event: Event) {
    const target = (event.target as HTMLElement | null)?.closest<HTMLElement>(PICKER_ITEM_SELECTOR)
    if (!target) return
    const index = list().indexOf(target)
    if (index >= 0 && index !== active) {
      active = index
      paint()
    }
  }

  return {handle, reset, refresh, onHover}
}
