type ListId = number | string

/**
 * True when `next` is the previous list after removals and/or appends: surviving entries keep
 * their order and anything new comes after them. Such a list can keep its mounted cards;
 * a re-sorted, filtered-in or replaced list cannot.
 */
export function isRemovalOrAppend(previousIds: readonly ListId[], nextIds: readonly ListId[]): boolean {
  const previousIndex = new Map(previousIds.map((id, index) => [id, index]))
  let last = -1
  let appended = false
  for (const id of nextIds) {
    const index = previousIndex.get(id)
    if (index === undefined) {
      appended = true
      continue
    }
    if (appended || index <= last) return false
    last = index
  }
  return last >= 0
}
