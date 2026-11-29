import type {FilterObject} from '@/types/common'

interface SelectionScope {
  type: string
  environment: unknown
  filters: FilterObject[]
  filtersJoin: string
  find_duplicates: boolean
  duplicates_by: string | null
  listScopeIds: number[] | null
  namePrefix: string | null
  colorFilter: string | null
  quick?: unknown
}

/** Only criteria that change membership; pagination, order and layout are excluded. */
export function itemsSelectionScopeKey(store: SelectionScope): string {
  return JSON.stringify([
    store.type,
    store.environment,
    store.filters.filter(filter => filter.active && !filter.removed).map(filter => [
      filter.param, filter.type, filter.cond, filter.val,
    ]),
    store.filtersJoin,
    store.find_duplicates,
    store.find_duplicates ? store.duplicates_by : null,
    store.listScopeIds,
    store.namePrefix,
    store.colorFilter,
    store.quick ?? null,
  ])
}

/** Page size value that means "infinite scroll" (see is_infinite_scroll in useItemsPage). */
const INFINITE_SCROLL_LIMIT = 101

/**
 * A selection anchor stays valid until the list order or window changes. Infinite scroll bumps
 * `page` on every scroll/seek without reordering, so `page` is ignored there; otherwise the next
 * Shift-click lost its anchor and replaced the whole selection with a single card.
 */
export function selectionAnchorKey(store: {
  page: number
  limit: number
  sortBy: string
  sortDir: string
  groupBy: string
  groupByMetaId: unknown
}): string {
  return JSON.stringify([
    store.limit === INFINITE_SCROLL_LIMIT ? null : store.page,
    store.limit, store.sortBy, store.sortDir, store.groupBy, store.groupByMetaId,
  ])
}
