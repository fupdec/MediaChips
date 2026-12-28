import {toRaw} from 'vue'
import {indexItemsById} from '@/utils/indexItemsById'

/** Keep the current object of every item the server returned unchanged, so its card does not re-render. */
export function reuseUnchangedItems<T extends {id: number}>(current: readonly T[], incoming: readonly T[]): T[] {
  const currentById = indexItemsById(toRaw(current))
  return incoming.map((item) => {
    const existing = toRaw(currentById.get(Number(item.id)))
    return existing && JSON.stringify(existing) === JSON.stringify(item) ? existing : item
  })
}
