export type NativeBlurRegion = {x: number; y: number; w: number; h: number; r: number}

/** Mirror frosted web surfaces into the native video framebuffer, leaving text and icons sharp. */
export function collectNativeBlurRegions(root: HTMLElement): NativeBlurRegion[] {
  const regions: NativeBlurRegion[] = []
  const frosted = new Set<Element>()
  for (const el of root.querySelectorAll<HTMLElement>('*')) {
    if (!el.getClientRects().length) continue
    const style = getComputedStyle(el)
    if (!/blur\((?!0(?:px)?\))/.test(style.backdropFilter)
      || style.visibility === 'hidden' || Number(style.opacity) === 0) continue
    if (el.checkVisibility && !el.checkVisibility({checkOpacity: true, checkVisibilityCSS: true})) continue
    // A group already blurs the video under its children. Do not repeat that area.
    let parent = el.parentElement
    let covered = false
    while (parent && parent !== root) {
      if (frosted.has(parent)) { covered = true; break }
      parent = parent.parentElement
    }
    if (covered) continue
    const rect = el.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) continue
    frosted.add(el)
    regions.push({
      x: rect.left, y: rect.top, w: rect.width, h: rect.height,
      r: Math.min(parseFloat(style.borderTopLeftRadius) || 0, rect.width / 2, rect.height / 2),
    })
    if (regions.length === 256) break
  }
  return regions
}
