/** null means all categories; an explicit empty list means none. */
export function parseMarkerCategories(value: string): number[] | null {
  try {
    const parsed: unknown = JSON.parse(value)
    if (!Array.isArray(parsed)) return null
    return [...new Set(parsed.filter((id): id is number =>
      typeof id === 'number' && Number.isInteger(id) && id > 0))]
  } catch {
    return null
  }
}

export function filterMarkerCategories(available: number[], value: string): number[] {
  const selected = parseMarkerCategories(value)
  return selected === null ? available : available.filter((id) => selected.includes(id))
}
