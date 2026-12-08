import {afterEach, describe, expect, it, vi} from 'vitest'
import type {ElectronBridgeAPI} from '@shared/electron/ipc'

const mocks = vi.hoisted(() => ({
  refreshListedCards: vi.fn(),
  removeListedCards: vi.fn(),
}))

vi.mock('@/composable/itemsListCardRefresh', () => ({
  refreshListedCards: mocks.refreshListedCards,
  removeListedCards: mocks.removeListedCards,
}))

import {registerItemsListSync, useItemsListSync} from '@/composable/itemsListSync'

describe('useItemsListSync', () => {
  afterEach(() => {
    delete (window as {electronAPI?: unknown}).electronAPI
    window.history.replaceState(null, '', '/')
    mocks.refreshListedCards.mockReset()
    mocks.removeListedCards.mockReset()
  })

  it('refreshes cards by id in the store without requiring a mounted list page', () => {
    const list = {getItemsFromDb: vi.fn(), removeEntitiesFromState: vi.fn()}
    const unregister = registerItemsListSync(list)
    const send = vi.fn()
    window.electronAPI = {send} as unknown as ElectronBridgeAPI

    useItemsListSync().getItemsFromDb({ids: [3], type: 'media', patch: {time: 9}})

    expect(mocks.refreshListedCards).toHaveBeenCalledWith({ids: [3], type: 'media', patch: {time: 9}})
    expect(list.getItemsFromDb).not.toHaveBeenCalled()
    expect(send).not.toHaveBeenCalled()
    unregister()
  })

  it('forwards full-list reloads to the registered page handler', () => {
    const list = {getItemsFromDb: vi.fn(), removeEntitiesFromState: vi.fn()}
    const unregister = registerItemsListSync(list)

    useItemsListSync().getItemsFromDb({type: 'media'})

    expect(list.getItemsFromDb).toHaveBeenCalledWith({type: 'media'})
    expect(mocks.refreshListedCards).not.toHaveBeenCalled()
    unregister()
  })

  it('removes cards from the store when no list page is mounted', () => {
    useItemsListSync().removeEntitiesFromState({ids: [4], type: 'media'})
    expect(mocks.removeListedCards).toHaveBeenCalledWith({ids: [4], type: 'media'})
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
    expect(mocks.refreshListedCards).not.toHaveBeenCalled()
    unregister()
  })
})
