import {nextTick} from 'vue'
import type {ShowInLibraryPayload} from '@shared/electron/ipc'
import {findItemElementById} from '@/composable/useBrowserLayoutHotkeys'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {subscribeElectronIpc} from '@/utils/electronIpc'
import {getDefaultMediaTypeId} from '@/utils/mediaType'
import {useOpenMediaList} from '@/utils/openMediaList'

/** Opens the library list on one card and selects it. Must run in the main window. */
export function useShowInLibrary() {
  const appStore = useAppStore()
  const itemsStore = useItemsStore()
  const {openMediaList} = useOpenMediaList()

  const showInLibrary = async ({id, mediaTypeId, name}: ShowInLibraryPayload) => {
    await openMediaList({
      mediaTypeId: mediaTypeId ?? getDefaultMediaTypeId(appStore.mediaTypes) ?? undefined,
      ids: [id],
      scope: {kind: 'fromPlayer', label: name || undefined},
    })

    itemsStore.selection = [id]
    itemsStore.selected_last = id
    await nextTick()
    requestAnimationFrame(() => {
      findItemElementById(id)?.scrollIntoView({block: 'center', behavior: 'smooth'})
    })
  }

  return {showInLibrary}
}

/** Requests from the separate player window, relayed by the main process. */
export function subscribeShowInLibraryRelay(onRequest: (payload: ShowInLibraryPayload) => void): () => void {
  return subscribeElectronIpc('showInLibrary', (data: unknown) => {
    if (!data || typeof data !== 'object') return
    const payload = data as ShowInLibraryPayload
    if (Number.isFinite(payload.id) && payload.id > 0) onRequest(payload)
  })
}
