import {typedApi} from '@/services/typedApi'
import {useItemsStore} from '@/stores/items'
import {indexItemsById} from '@/utils/indexItemsById'
import {normalizeEntityIds, normalizeRemoveEntitiesEvent} from '@/utils/eventPayloads'
import type {GetItemsFromDbEvent, RemoveEntitiesEvent} from '@shared/api/responses'
import type {MediaItem} from '@shared/entities/media'

/**
 * Store-level card refresh that does not depend on a mounted LayoutItems page.
 * Used for player / IPC updates when the wall is on another route or items_type.
 */
export function applyItemsListPatch(event: GetItemsFromDbEvent): number[] {
  const ids = normalizeEntityIds(event.ids) || []
  const patch = event.patch
  if (!patch || !ids.length) return ids

  const itemsStore = useItemsStore()
  for (const id of ids) {
    itemsStore.updateItem({id, item: patch as Partial<MediaItem>})
  }
  return ids
}

export async function refreshListedCards(event: GetItemsFromDbEvent): Promise<void> {
  const ids = applyItemsListPatch(event)
  if (!ids.length) return

  const type = String(event.type || 'media')
  try {
    const items = type === 'tag'
      ? await fetchTagCards(ids)
      : await fetchMediaCards(ids)

    const itemsStore = useItemsStore()
    const byId = indexItemsById(items)
    for (const id of ids) {
      const item = byId.get(id)
      if (item) itemsStore.updateItem({id, item})
    }
  } catch (error) {
    console.error('Failed refreshing listed cards:', error)
  }
}

export function removeListedCards(event: RemoveEntitiesEvent): void {
  const payload = normalizeRemoveEntitiesEvent(event)
  if (!payload?.ids?.length) return
  const itemsStore = useItemsStore()
  for (const id of payload.ids) {
    itemsStore.removeItem(Number(id))
  }
}

async function fetchMediaCards(ids: number[]): Promise<MediaItem[]> {
  const res = await typedApi.getMediaItems({
    ids,
    filters: [],
    filtersJoin: 'and',
    find_duplicates: false,
    page: 1,
    skipTotals: true,
    sortBy: 'id',
    direction: 'desc',
  })
  return (res.data.items || []) as MediaItem[]
}

async function fetchTagCards(ids: number[]): Promise<MediaItem[]> {
  const res = await typedApi.postTagItems({
    ids,
    filters: [],
    page: 1,
    skipTotals: true,
    sortBy: 'id',
    direction: 'desc',
  })
  return (res.data.items || []) as MediaItem[]
}
