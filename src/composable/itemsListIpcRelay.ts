import type {GetItemsFromDbEvent, RemoveEntitiesEvent} from '../../shared/api/responses'
import {subscribeElectronIpc} from '@/utils/electronIpc'

export type ItemsListIpcRelayHandlers = {
  getItemsFromDb: (event: GetItemsFromDbEvent) => void
  updateVideoFrames: (id: number) => void
  removeEntitiesFromState: (event: RemoveEntitiesEvent) => void
}

/**
 * Card refreshes relayed by the main process from other windows (the separate player window).
 * The preload calls generic listeners with the payload alone, without the IPC event:
 * reading the second argument dropped every refresh, so cards edited in the player kept old data.
 */
export function subscribeItemsListIpcRelay(handlers: ItemsListIpcRelayHandlers): () => void {
  const unsubscribers = [
    subscribeElectronIpc('getItemsFromDb', (data: unknown) => {
      if (data && typeof data === 'object') handlers.getItemsFromDb(data as GetItemsFromDbEvent)
    }),
    subscribeElectronIpc('updateVideoFrames', (id: unknown) => {
      const mediaId = Number(id)
      if (Number.isFinite(mediaId)) handlers.updateVideoFrames(mediaId)
    }),
    subscribeElectronIpc('removeEntitiesFromState', (data: unknown) => {
      if (data && typeof data === 'object') handlers.removeEntitiesFromState(data as RemoveEntitiesEvent)
    }),
  ]
  return () => unsubscribers.forEach((unsubscribe) => unsubscribe())
}
