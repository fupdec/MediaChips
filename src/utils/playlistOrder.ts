export function movePlaylistItem<T>(items: T[], index: number, destination: 'first' | 'last'): T[] {
  if (index < 0 || index >= items.length) return items
  const result = [...items]
  const [item] = result.splice(index, 1)
  if (destination === 'first') result.unshift(item)
  else result.push(item)
  return result
}
