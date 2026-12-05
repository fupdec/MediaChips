/** Fit the longest prefix, reserving More only when some tags actually overflow. */
export function fitTagSuggestions(width: number, chips: number[], moreWidth: (hidden: number) => number, gap = 6): number {
  if (width <= 0) return 0
  const total = chips.reduce((sum, chip) => sum + chip, 0) + Math.max(0, chips.length - 1) * gap
  if (total <= width) return chips.length
  let used = 0
  let visible = 0
  for (let i = 0; i < chips.length; i++) {
    used += chips[i] + (i ? gap : 0)
    if (used + gap + moreWidth(chips.length - i - 1) > width) break
    visible = i + 1
  }
  return visible
}
