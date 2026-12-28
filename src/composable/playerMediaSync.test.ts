import {afterEach, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {applyPlayerMediaChange, relayLibraryEdits} from './playerMediaSync'

afterEach(() => { delete (window as {electronAPI?: unknown}).electronAPI })

function setup() {
  setActivePinia(createPinia())
  const player = usePlayerStore()
  player.setPlaylistItems([{id: 1}, {id: 2, segmentStart: 5}, {id: 2, segmentStart: 10}])
  player.nowPlaying = 2
  player.media = {id: 2}
  player.active = true
  player.playlistShuffle = [2, 0, 1]
  const send = vi.fn((_channel, data) => applyPlayerMediaChange(player, data))
  const invoke = vi.fn()
  window.electronAPI = {send, invoke} as unknown as typeof window.electronAPI
  return {player, send, invoke}
}

it('updates the playing file and every clip without replacing their identities', () => {
  const {player, send} = setup()
  const items = useItemsStore()
  const stop = relayLibraryEdits(items)
  items.type = 'tag'
  items.updateItemField({id: 2, field: 'rating', value: 1})
  expect(send).not.toHaveBeenCalled()
  items.type = 'media'
  items.updateItem({id: 2, item: {time: 5, views: 1}})
  expect(send).not.toHaveBeenCalled()
  items.updateItemField({id: 2, field: 'rating', value: 5})
  items.updateItem({id: 2, item: {name: 'New', segmentStart: 0}})
  expect(player.media).toMatchObject({rating: 5, name: 'New'})
  expect(player.playlist.slice(1).map(i => [i.rating, i.segmentStart])).toEqual([[5, 5], [5, 10]])
  stop()
})

it('preserves the playing index and shuffle order, then closes for a deleted current file', () => {
  const {player, invoke} = setup()
  applyPlayerMediaChange(player, {kind: 'remove', ids: [1]})
  expect(player.nowPlaying).toBe(1)
  expect(player.playlistShuffle).toEqual([1, 0])
  expect(invoke).not.toHaveBeenCalled()
  applyPlayerMediaChange(player, {kind: 'remove', ids: [2]})
  expect(player.media).toBeNull()
  expect(invoke).toHaveBeenCalledWith('closePlayer')
})
