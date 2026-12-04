import type { GetItemsFromDbEvent, RemoveEntitiesEvent } from '../../shared/api/responses'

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
  window.electronAPI.send(channel, event)
  return true
}

export function useItemsListSync(): ItemsListSync {
  return {
    getItemsFromDb: (event) => {
      if (relayFromPlayerWindow('getItemsFromDb', event)) return
      active?.getItemsFromDb(event)
    },
    removeEntitiesFromState: (event) => {
      if (relayFromPlayerWindow('removeEntitiesFromState', event)) return
      active?.removeEntitiesFromState(event)
    },
  }
}
