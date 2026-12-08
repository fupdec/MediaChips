export type BreadcrumbLike = {
  path: string
  name: string
}

export type CollapsedBreadcrumbCrumb<T extends BreadcrumbLike> = {
  kind: 'crumb'
  crumb: T
  index: number
}

export type CollapsedBreadcrumbEllipsis<T extends BreadcrumbLike> = {
  kind: 'ellipsis'
  hidden: T[]
}

export type CollapsedBreadcrumbSegment<T extends BreadcrumbLike> =
  | CollapsedBreadcrumbCrumb<T>
  | CollapsedBreadcrumbEllipsis<T>

export type CollapseBreadcrumbsOptions = {
  /** Show all crumbs when length is at most this. Default 4. */
  maxVisible?: number
  /** Always keep this many crumbs from the start (root). Default 1. */
  keepStart?: number
  /** Always keep this many crumbs at the end (current leaf). Default 2. */
  keepEnd?: number
}

/**
 * Collapse the middle of a long breadcrumb trail (typical for deep NAS paths)
 * into a single ellipsis segment that still carries the hidden crumbs for a menu.
 */
export function collapseBreadcrumbs<T extends BreadcrumbLike>(
  crumbs: T[],
  options: CollapseBreadcrumbsOptions = {},
): CollapsedBreadcrumbSegment<T>[] {
  const maxVisible = Math.max(2, options.maxVisible ?? 4)
  const keepStart = Math.max(1, options.keepStart ?? 1)
  const keepEnd = Math.max(1, options.keepEnd ?? 2)

  if (crumbs.length <= maxVisible) {
    return crumbs.map((crumb, index) => ({kind: 'crumb' as const, crumb, index}))
  }

  // Keep enough room for start + end; shrink ends if the budget is tight.
  let startCount = Math.min(keepStart, crumbs.length - 1)
  let endCount = Math.min(keepEnd, crumbs.length - startCount)
  while (startCount + endCount >= crumbs.length && endCount > 1) endCount -= 1
  while (startCount + endCount >= crumbs.length && startCount > 1) startCount -= 1
  if (startCount + endCount >= crumbs.length) {
    return crumbs.map((crumb, index) => ({kind: 'crumb' as const, crumb, index}))
  }

  const hidden = crumbs.slice(startCount, crumbs.length - endCount)
  if (!hidden.length) {
    return crumbs.map((crumb, index) => ({kind: 'crumb' as const, crumb, index}))
  }

  const segments: CollapsedBreadcrumbSegment<T>[] = []
  for (let index = 0; index < startCount; index += 1) {
    segments.push({kind: 'crumb', crumb: crumbs[index], index})
  }
  segments.push({kind: 'ellipsis', hidden})
  for (let offset = 0; offset < endCount; offset += 1) {
    const index = crumbs.length - endCount + offset
    segments.push({kind: 'crumb', crumb: crumbs[index], index})
  }
  return segments
}
