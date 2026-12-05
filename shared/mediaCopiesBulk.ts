/**
 * `mediaIds` limits the plan to these cards (e.g. the current selection); omitted = the whole library.
 * `allExceptPrimary` ignores `prefix` and detaches every copy except the card's primary one (the preferred copy, else the
 * copy at the card's own path); it always needs `mediaIds`.
 */
export type DetachCopiesQuery = {prefix?: string; onlyUnavailable?: boolean; mediaIds?: number[]; allExceptPrimary?: boolean}
export type DetachCopyPlanItem = {
  mediaId: number
  title: string
  detach: Array<{copyId: string; path: string; availability: string}>
  keep: Array<{path: string; availability: string}>
}
export type DetachCopiesPreview = {
  /** Cards that would lose at least one copy. Capped at `limit`; the totals below are complete. */
  cards: DetachCopyPlanItem[]
  limit: number
  totalCards: number
  totalCopies: number
  /** Cards where every copy matches the prefix. They are left untouched: the last copy is never detached. */
  skippedAllMatch: number
}
export type DetachCopiesResult = {cards: number; copies: number; failed: Array<{mediaId: number; code: string}>}

/**
 * The detach prefix that covers every copy of the same remote source as `path`: one NAS/OneDrive/Dropbox connection,
 * or Google Drive as a whole. Local paths have no single source prefix and return null.
 */
export function remoteCopySourcePrefix(path: string): string | null {
  if (path.startsWith('gdrive://')) return 'gdrive://'
  const match = /^(nas|onedrive|dropbox):\/\/([^/]+)\//.exec(path)
  return match ? `${match[1]}://${match[2]}` : null
}
