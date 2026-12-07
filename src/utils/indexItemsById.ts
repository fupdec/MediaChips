/** Match numeric IDs like list updates do, preserving the first duplicate. */
export function indexItemsById<T extends {id?: number | string | null}>(items: readonly T[]): Map<number, T> {
  const index = new Map<number, T>()
  for (const item of items) {
    const id = Number(item.id)
    if (!Number.isNaN(id) && !index.has(id)) index.set(id, item)
  }
  return index
}
