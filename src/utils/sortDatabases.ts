import type {DatabaseEntry} from '@/types/settings'

export function sortDatabases(
  databases: DatabaseEntry[], field: string, direction: 'asc' | 'desc',
  sizes: Record<string, number>, locale: string,
): DatabaseEntry[] {
  const sign = direction === 'asc' ? 1 : -1
  return [...databases].sort((a, b) => {
    if (a.active !== b.active) return Number(b.active) - Number(a.active)
    if (field === 'size') {
      // Keep libraries whose sizes are still loading at the end in either direction.
      if ((sizes[a.id] === undefined) !== (sizes[b.id] === undefined)) return sizes[a.id] === undefined ? 1 : -1
    }
    const difference = field === 'date' ? a.createdAt - b.createdAt
      : field === 'size' ? (sizes[a.id] ?? 0) - (sizes[b.id] ?? 0)
        : a.name.localeCompare(b.name, locale, {numeric: true, sensitivity: 'base'})
    return sign * difference || a.id.localeCompare(b.id)
  })
}
