import {mediaIpcPayload} from '@/utils/mediaIpcPayload'
import {isPlaybackOnlyPatch} from './itemsListCardRefresh'
import type {PlayerMediaChange} from '@shared/electron/ipc'
import type {useItemsStore} from '@/stores/items'
import type {usePlayerStore} from '@/stores/player'
import type {MediaItem} from '@/types/stores'

// Listen to card writes as well as refetches. Quick rating and favorite edits never reload the list.
export function relayLibraryEdits(items: ReturnType<typeof useItemsStore>) {
  return items.$onAction(({name, args, after}) => {
    if (items.type !== 'media') return
    const send = (id: number, patch: Record<string, unknown>) => {
      window.electronAPI?.send('playerMediaChange', {kind: 'patch', id, patch: mediaIpcPayload(patch)})
    }
    if (name === 'updateItemField') {
      const {id, field, value} = args[0]
      send(id, {[field]: value})
    } else if (name === 'updateItem') {
      const {id, item} = args[0]
      // Resume checkpoints come from the player every few seconds.
      if (item && !isPlaybackOnlyPatch(item)) send(id, item)
    } else if (name === 'removeTagFromItem') {
      const {itemId} = args[0]
      after(() => {
        const item = items.getItemById(itemId)
        if (item) send(itemId, {tags: item.tags})
      })
    }
  })
}

type Player = Pick<ReturnType<typeof usePlayerStore>, 'playlist' | 'media' | 'nowPlaying' | 'playlistShuffle' | 'active'>

export function applyPlayerMediaChange(player: Player, change: PlayerMediaChange) {
  if (change.kind === 'patch') {
    // A file may appear several times at different markers. Keep each entry's playback identity.
    const patch = {...change.patch}
    for (const key of ['id', 'key', 'markId', 'segmentStart', 'segmentEnd']) delete patch[key]
    const update = (item: MediaItem) => {
      if (Number(item.id) === Number(change.id)) Object.assign(item, patch)
    }
    player.playlist.forEach(update)
    if (player.media) update(player.media)
    return
  }
  if (change.kind !== 'remove' || !Array.isArray(change.ids)) return
  const removed = new Set(change.ids.map(Number))
  const indexes = new Map<number, number>()
  const kept = player.playlist.filter((item, index) => {
    if (removed.has(Number(item.id))) return false
    indexes.set(index, indexes.size)
    return true
  })
  if (kept.length === player.playlist.length) return
  const current = indexes.get(player.nowPlaying)
  player.playlistShuffle = player.playlistShuffle.flatMap(index => indexes.get(index) ?? [])
  player.playlist = kept
  player.nowPlaying = current ?? 0
  if (current == null) {
    player.media = null
    // Avoid saving the deleted file's position onto the next item during close.
    player.playlist = []
    player.playlistShuffle = []
    if (player.active) void window.electronAPI?.invoke('closePlayer')
  }
}
