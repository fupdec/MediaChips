export type RemovalRefetchInput = {
  /** Items removed by this event. */
  removedCount: number
  /** Items still shown on the current page after the removal. */
  onPage: number
  page: number
  limit: number
  /** Items matching the current filters after the removal. */
  totalFiltered: number
  infinite: boolean
}

export type RemovalRefetch = {kind: 'none'} | {kind: 'reload'; page: number} | {kind: 'load-more'}

/**
 * Removing cards only drops them from the page in memory. After a bulk delete (select all
 * visible -> Trash) that left an empty or half-empty page although more items match, the page
 * has to be fetched again. The fetch is quiet and keeps unchanged cards mounted, so a single
 * delete is refilled the same way.
 */
export function planRefetchAfterRemoval(input: RemovalRefetchInput): RemovalRefetch {
  const {removedCount, onPage, page, limit, totalFiltered, infinite} = input
  if (removedCount <= 0 || totalFiltered <= 0) return {kind: 'none'}

  if (infinite) {
    if (onPage === 0) return {kind: 'reload', page: 1}
    return onPage < totalFiltered ? {kind: 'load-more'} : {kind: 'none'}
  }

  const size = Math.max(1, Math.floor(limit) || 1)
  const lastPage = Math.max(1, Math.ceil(totalFiltered / size))
  const targetPage = Math.min(Math.max(1, Math.floor(page) || 1), lastPage)
  if (onPage === 0) return {kind: 'reload', page: targetPage}

  const shownThrough = (targetPage - 1) * size + onPage
  if (onPage < size && totalFiltered > shownThrough) return {kind: 'reload', page: targetPage}
  return {kind: 'none'}
}
