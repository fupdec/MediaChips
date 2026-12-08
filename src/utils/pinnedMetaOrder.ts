interface PinnedAssignmentItem {
  order?: number
  metaId?: number
  pinnedMetaId?: number
  meta?: { name?: string }
}

interface NamedItem {
  name?: string
  meta?: { name?: string }
}

export function sortPinnedAssignmentItems<T extends PinnedAssignmentItem>(items: T[] = []): T[] {
  return [...items].sort((a, b) => {
    const orderA = Number.isFinite(a?.order) ? a.order! : 0
    const orderB = Number.isFinite(b?.order) ? b.order! : 0
    if (orderA !== orderB) return orderA - orderB
    return (a.meta?.name || '').localeCompare(b.meta?.name || '', undefined, { sensitivity: 'base' })
  })
}

export function getPinnedAssignmentOrder(
  assigned: PinnedAssignmentItem[] | null | undefined,
  metaId: unknown,
  { usePinnedMetaId = false } = {},
): number {
  const key = usePinnedMetaId ? 'pinnedMetaId' : 'metaId'
  const row = (assigned || []).find((i) => Number(i[key]) === Number(metaId))
  if (!row) return Number.MAX_SAFE_INTEGER
  return Number.isFinite(row?.order) ? row.order! : Number.MAX_SAFE_INTEGER
}

/** Preserve the first matching assignment, including rows with an invalid order. */
function indexPinnedAssignmentOrders(
  assigned: PinnedAssignmentItem[] | null | undefined,
  usePinnedMetaId: boolean,
): Map<number, number> {
  const orders = new Map<number, number>()
  const key = usePinnedMetaId ? 'pinnedMetaId' : 'metaId'
  for (const row of assigned || []) {
    const id = Number(row[key])
    // Numeric equality in getPinnedAssignmentOrder never matches NaN.
    if (Number.isNaN(id) || orders.has(id)) continue
    orders.set(id, Number.isFinite(row.order) ? row.order! : Number.MAX_SAFE_INTEGER)
  }
  return orders
}

export function sortByPinnedAssignmentOrder<T extends NamedItem>(
  items: T[],
  assigned: PinnedAssignmentItem[] | null | undefined,
  getMetaId: (item: T) => unknown,
  { usePinnedMetaId = false } = {},
): T[] {
  const orders = indexPinnedAssignmentOrders(assigned, usePinnedMetaId)
  return [...items].sort((a, b) => {
    const orderA = orders.get(Number(getMetaId(a))) ?? Number.MAX_SAFE_INTEGER
    const orderB = orders.get(Number(getMetaId(b))) ?? Number.MAX_SAFE_INTEGER
    if (orderA !== orderB) return orderA - orderB

    const nameA = a.name || a.meta?.name || ''
    const nameB = b.name || b.meta?.name || ''
    return nameA.localeCompare(nameB, undefined, { sensitivity: 'base' })
  })
}

export function groupByPinnedAssignmentOrder<T extends NamedItem>(
  grouped: Record<string, T[]>,
  assigned: PinnedAssignmentItem[] | null | undefined,
  { usePinnedMetaId = false, getGroupMetaId = (key: string) => key } = {},
): T[][] {
  const orders = indexPinnedAssignmentOrders(assigned, usePinnedMetaId)
  return Object.keys(grouped)
    .sort((keyA, keyB) => {
      const orderA = orders.get(Number(getGroupMetaId(keyA))) ?? Number.MAX_SAFE_INTEGER
      const orderB = orders.get(Number(getGroupMetaId(keyB))) ?? Number.MAX_SAFE_INTEGER
      if (orderA !== orderB) return orderA - orderB
      return String(keyA).localeCompare(String(keyB))
    })
    .map((key) => {
      const group = grouped[key]
      return [...group].sort((a, b) =>
        (a.name || '').localeCompare(b.name || '', undefined, { sensitivity: 'base' }),
      )
    })
}
