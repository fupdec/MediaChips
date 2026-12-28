import {typedApi} from '@/services/typedApi'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {invalidateMediaHoverCache} from '@/services/mediaHoverCache'
import {useItemsListSync} from '@/composable/itemsListSync'
import {applyPlayerMediaChange} from '@/composable/playerMediaSync'
import {usePlayerStore} from '@/stores/player'
import {useItemsStore} from '@/stores/items'
import {useAppStore} from '@/stores/app'
import {useReviewModeStore} from '@/stores/reviewMode'
import {i18n} from '@/i18n/loadLocale'
import {ratingStars} from '@/utils/ratingHotkeys'
import {getNowPlayingMediaId} from '@/utils/nowPlayingMedia'

// Preserve the order of quick successive ratings across the player and the library.
let queue: Promise<unknown> = Promise.resolve()
let revision = 0

export function keyboardRatingRevision(): number {
  return revision
}

export function keyboardRatingText(rating: number): string {
  if (rating === 0) return String(i18n.global.t('review_mode.status_rating_cleared'))
  return `${i18n.global.t('review_mode.status_rating', {rating})}  ${ratingStars(rating)}`
}

export function useKeyboardRating() {
  const app = useAppStore()
  const player = usePlayerStore()
  const items = useItemsStore()
  const review = useReviewModeStore()
  const listSync = useItemsListSync()

  function save(ids: number[], rating: number): Promise<boolean> {
    const dbPath = app.dbPath
    const run = async () => {
      if (app.dbPath !== dbPath) return false
      try {
        if (ids.length === 1) {
          await typedApi.updateEntity('media', ids[0], {rating})
        } else {
          await typedApi.applyBulkMeta({
            itemType: 'media',
            itemIds: ids,
            changes: [],
            presetChanges: [rating === 0
              ? {field: 'rating', editType: 1}
              : {field: 'rating', editType: 2, value: rating}],
          })
        }
      } catch (error) {
        console.error('Error updating rating:', error)
        void notifyRequestError(error)
        return false
      }
      if (app.dbPath !== dbPath) return false

      revision++
      invalidateMediaHoverCache()

      const selected = new Set(ids)
      const playerIds = new Set<number>()
      for (const item of player.playlist) {
        if (selected.has(Number(item.id))) playerIds.add(Number(item.id))
      }
      if (player.media && selected.has(Number(player.media.id))) playerIds.add(Number(player.media.id))
      for (const id of playerIds) {
        applyPlayerMediaChange(player, {kind: 'patch', id, patch: {rating}})
      }

      for (const id of ids) {
        const reviewed = review.mediaById[id]
        if (reviewed) review.mediaById[id] = {...reviewed, rating}
      }

      const separatePlayer = Boolean(new URLSearchParams(window.location.search).get('player'))
      const loaded: number[] = []
      if (items.type === 'media') {
        for (const id of ids) {
          const isLoaded = items.pageItemsById.has(id)
            || items.entityItemsById.has(id)
            || items.navigationItemsById.has(id)
          if (isLoaded) {
            loaded.push(id)
            items.updateItemField({id, field: 'rating', value: rating})
          }
        }
      }

      // The separate player's current media may not be loaded in the main window's list.
      if (!separatePlayer) {
        const playing = getNowPlayingMediaId()
        if (playing != null && selected.has(playing) && !loaded.includes(playing)) {
          window.electronAPI?.send('playerMediaChange', {kind: 'patch', id: playing, patch: {rating}})
        }
      }

      if (separatePlayer || items.type !== 'media') {
        listSync.getItemsFromDb({ids, type: 'media', patch: {rating}})
      }
      return true
    }

    const result = queue.then(run, run)
    queue = result.catch(() => false)
    return result
  }

  return {save}
}
