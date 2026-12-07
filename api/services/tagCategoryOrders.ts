/**
 * Tag order of several categories in one pass: for each meta the sort saved on its
 * category page (lookup only, never creating default rows), then the sorted tag ids.
 * The sidebar used to ask for this with two requests per category on every start.
 */

export type CategorySort = {sortBy: string; sortDir: 'asc' | 'desc'}

export type TagCategoryOrders = Record<number, number[] | null>

export interface TagCategoryOrdersDeps {
  findSort(metaId: number): CategorySort | null
  sortedIds(metaId: number, sort: CategorySort): Promise<number[]>
}

/** `null` = no usable saved sort (none, or shuffle, which is random per load) or a failure. */
export async function loadTagCategoryOrders(
  metaIds: number[],
  deps: TagCategoryOrdersDeps,
): Promise<TagCategoryOrders> {
  const unique = [...new Set(metaIds)]
  const entries = await Promise.all(unique.map(async (metaId): Promise<[number, number[] | null]> => {
    try {
      const sort = deps.findSort(metaId)
      if (!sort || !sort.sortBy || sort.sortBy === 'shuffle') return [metaId, null]
      return [metaId, await deps.sortedIds(metaId, sort)]
    } catch {
      return [metaId, null]
    }
  }))
  return Object.fromEntries(entries)
}

export function toCategorySort(row: {sortBy?: unknown; sortDir?: unknown} | null | undefined): CategorySort | null {
  const sortBy = String(row?.sortBy || '')
  if (!sortBy) return null
  return {sortBy, sortDir: row?.sortDir === 'desc' ? 'desc' : 'asc'}
}
