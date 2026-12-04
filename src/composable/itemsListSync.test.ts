import {afterEach, describe, expect, it, vi} from 'vitest'
import type {ElectronBridgeAPI} from '@shared/electron/ipc'
import {registerItemsListSync, useItemsListSync} from '@/composable/itemsListSync'

describe('useItemsListSync', () => {
  afterEach(() => {
    delete (window as {electronAPI?: unknown}).electronAPI
    window.history.replaceState(null, '', '/')
  })

  it('refreshes the registered card list in the main window', () => {
    const list = {getItemsFromDb: vi.fn(), removeEntitiesFromState: vi.fn()}
    const unregister = registerItemsListSync(list)
    const send = vi.fn()
    window.electronAPI = {send} as unknown as ElectronBridgeAPI

    useItemsListSync().getItemsFromDb({ids: [3], type: 'media'})

    expect(list.getItemsFromDb).toHaveBeenCalledWith({ids: [3], type: 'media'})
    expect(send).not.toHaveBeenCalled()
    unregister()
  })

  it('relays refreshes from the separate player window to the main window', () => {
    const list = {getItemsFromDb: vi.fn(), removeEntitiesFromState: vi.fn()}
    const unregister = registerItemsListSync(list)
    const send = vi.fn()
    window.electronAPI = {send} as unknown as ElectronBridgeAPI
    window.history.replaceState(null, '', '/?player=true')

    const sync = useItemsListSync()
    sync.getItemsFromDb({ids: [3], type: 'media'})
    sync.removeEntitiesFromState({ids: [4], type: 'media'})

    expect(send).toHaveBeenCalledWith('getItemsFromDb', {ids: [3], type: 'media'})
    expect(send).toHaveBeenCalledWith('removeEntitiesFromState', {ids: [4], type: 'media'})
    expect(list.getItemsFromDb).not.toHaveBeenCalled()
    unregister()
  })
})
