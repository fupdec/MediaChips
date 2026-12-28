import {mediaIpcPayload} from '@/utils/mediaIpcPayload'
import type {GetItemsFromDbEvent, RemoveEntitiesEvent} from '../../shared/api/responses'
import {normalizeEntityIds, normalizeRemoveEntitiesEvent} from '@/utils/eventPayloads'
import {refreshListedCards, removeListedCards} from '@/composable/itemsListCardRefresh'

export type ItemsListSync = {
  getItemsFromDb: (event: GetItemsFromDbEvent) => void
  removeEntitiesFromState: (event: RemoveEntitiesEvent) => void
}

let active: ItemsListSync | null = null

export function registerItemsListSync(api: ItemsListSync) {
  active = api
  return () => {
    if (active === api) active = null
  }
}

/** The separate player window shows no cards: its refreshes belong to the main window. */
function relayFromPlayerWindow(channel: 'getItemsFromDb' | 'removeEntitiesFromState', event: object): boolean {
  if (typeof window === 'undefined' || !window.electronAPI?.send) return false
  if (!new URLSearchParams(window.location.search).get('player')) return false
  window.electronAPI.send(channel, mediaIpcPayload(event))
  return true
}

/**
 * Targeted id refreshes always merge into the store (player/IPC safe).
 * Full-list reloads still go through the mounted LayoutItems page when present.
 */
export function useItemsListSync({fromPlayer = false} = {}): ItemsListSync {
  return {
    getItemsFromDb: (event) => {
      if (relayFromPlayerWindow('getItemsFromDb', event)) return
      const ids = normalizeEntityIds(event.ids)
      if (ids?.length) {
        void refreshListedCards(event)
        return
      }
      active?.getItemsFromDb(event)
    },
    removeEntitiesFromState: (event) => {
      if (relayFromPlayerWindow('removeEntitiesFromState', event)) return
      const payload = normalizeRemoveEntitiesEvent(event)
      if (!fromPlayer && payload?.type === 'media' && payload.ids.length) {
        window.electronAPI?.send('playerMediaChange', {kind: 'remove', ids: mediaIpcPayload(payload.ids)})
      }
      if (active) {
        active.removeEntitiesFromState(event)
        return
      }
      removeListedCards(event)
    },
  }
}
