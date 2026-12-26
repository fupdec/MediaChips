export type SelectionBarMode = 'full' | 'no-hotkeys' | 'icons' | 'minimal'

/** Fit selection commands to the header width left after side panels. */
export function resolveSelectionBarMode(width: number): SelectionBarMode {
  if (!Number.isFinite(width) || width <= 0) return 'full'
  if (width >= 780) return 'full'
  if (width >= 620) return 'no-hotkeys'
  if (width >= 460) return 'icons'
  return 'minimal'
}

export function selectionBarShowsHotkeys(mode: SelectionBarMode): boolean {
  return mode === 'full'
}

export function selectionBarIconOnly(mode: SelectionBarMode): boolean {
  return mode === 'icons' || mode === 'minimal'
}

export function selectionBarMinimal(mode: SelectionBarMode): boolean {
  return mode === 'minimal'
}
