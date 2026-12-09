/** Keep category order while preventing one category from consuming the card budget. */
export function limitCardMetaEntries<T>(
  entries: readonly T[],
  totalLimit: number,
  categoryLimit: number,
  categoryKey: (entry: T) => string,
): T[] {
  const counts = new Map<string, number>()
  const result: T[] = []
  for (const entry of entries) {
    if (result.length >= totalLimit) break
    const key = categoryKey(entry)
    const count = counts.get(key) ?? 0
    if (count >= categoryLimit) continue
    counts.set(key, count + 1)
    result.push(entry)
  }
  return result
}
