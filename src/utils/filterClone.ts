import type { FilterObject } from '@/types/common'

function cloneFilterValue(val: unknown): unknown {
  if (Array.isArray(val)) return [...val]
  if (val && typeof val === 'object') return {...val as Record<string, unknown>}
  return val
}

export function cloneFilters(filters: FilterObject[] | null | undefined): FilterObject[] {
  if (!filters?.length) return []

  return filters.map((filter) => ({
    ...filter,
    val: cloneFilterValue(filter.val),
  }))
}

export function filtersEqual(
  left: FilterObject[] | null | undefined,
  right: FilterObject[] | null | undefined,
): boolean {
  return JSON.stringify(left ?? []) === JSON.stringify(right ?? [])
}

/** Finds the same filter row in another list, whatever order that list is in. */
export function findFilterIndex(filters: FilterObject[], target: FilterObject): number {
  if (target.id != null) {
    const byId = filters.findIndex((filter) => filter.id === target.id)
    if (byId !== -1) return byId
  }
  if (target.clientKey) {
    const byKey = filters.findIndex((filter) => filter.clientKey === target.clientKey)
    if (byKey !== -1) return byKey
  }
  // Rows that were never saved may have no key in one of the lists: compare what they filter by.
  const signature = (filter: FilterObject) => JSON.stringify([
    String(filter.param),
    filter.cond ?? null,
    filter.val ?? null,
    Boolean(filter.active),
    Boolean(filter.lock),
    Boolean(filter.removed),
  ])
  const wanted = signature(target)
  return filters.findIndex((filter) => signature(filter) === wanted)
}
