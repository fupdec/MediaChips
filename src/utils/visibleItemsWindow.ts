import { computed, shallowReactive } from 'vue'

const visibleSet = shallowReactive(new Set<number>())

/** IDs in or near the viewport. Materialize once when consumers read a visibility batch. */
export const visibleItemIds = computed<number[]>(() => [...visibleSet])

export function markItemVisible(id: number | string): void {
  const normalized = Number(id)
  if (!Number.isFinite(normalized)) return
  visibleSet.add(normalized)
}

export function markItemHidden(id: number | string): void {
  visibleSet.delete(Number(id))
}

export function setVisibleItemIds(ids: Array<number | string>): void {
  const next = new Set<number>()
  for (const id of ids) {
    const normalized = Number(id)
    if (Number.isFinite(normalized)) next.add(normalized)
  }
  // Preserve order (prefetch priority) but skip notifications for the same window.
  if (next.size === visibleSet.size) {
    const previous = visibleSet.values()
    if ([...next].every(id => id === previous.next().value)) return
  }
  visibleSet.clear()
  for (const id of next) visibleSet.add(id)
}

export function clearVisibleItemIds(): void {
  visibleSet.clear()
}
