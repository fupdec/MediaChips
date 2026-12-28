import {computed, ref, watch, type Ref} from 'vue'
import {typedApi} from '@/services/typedApi'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {invalidateMediaHoverCache} from '@/services/mediaHoverCache'
import {useItemsListSync} from '@/composable/itemsListSync'
import {applyPlayerMediaChange} from '@/composable/playerMediaSync'
import {usePlayerStore} from '@/stores/player'
import {useItemsStore} from '@/stores/items'
import {keyboardRatingRevision} from '@/composable/useKeyboardRating'

export function usePlayerMenuRating(menuOpen: Ref<boolean>) {
  const player = usePlayerStore()
  const items = useItemsStore()
  const listSync = useItemsListSync()
  const pending = ref(false)
  const loading = ref(false)
  let loadVersion = 0

  const current = computed(() => player.playlist[player.nowPlaying])
  const currentId = computed(() => Number(current.value?.id) || 0)

  function field(name: 'rating' | 'favorite'): unknown {
    const item = current.value
    if (!item) return undefined
    if (item[name] !== undefined) return item[name]
    if (player.media && Number(player.media.id) === Number(item.id)) return player.media[name]
    return undefined
  }

  const rating = computed(() => Number(field('rating')) || 0)
  const favorite = computed(() => Boolean(field('favorite')))
  const disabled = computed(() =>
    currentId.value <= 0
    || pending.value
    || (loading.value && (field('rating') === undefined || field('favorite') === undefined)),
  )

  function apply(id: number, patch: Record<string, unknown>) {
    applyPlayerMediaChange(player, {kind: 'patch', id, patch})
  }

  async function refresh() {
    const id = currentId.value
    const version = ++loadVersion
    if (id <= 0 || pending.value) {
      loading.value = false
      return
    }
    loading.value = true
    const ratingRevision = keyboardRatingRevision()
    try {
      const res = await typedApi.getMediaItems({
        ids: [id],
        filters: [],
        find_duplicates: false,
        limit: 1,
        skipTotals: true,
      })
      if (version !== loadVersion) return
      const fresh = res.data.items?.find((item) => Number(item.id) === id)
      if (fresh) {
        const patch: Record<string, unknown> = {favorite: Boolean(fresh.favorite)}
        if (ratingRevision === keyboardRatingRevision()) patch.rating = Number(fresh.rating) || 0
        apply(id, patch)
      }
    } catch (error) {
      console.error('Error loading player rating:', error)
    } finally {
      if (version === loadVersion) loading.value = false
    }
  }

  // Playlists can contain partial or stale media objects; read the saved values when the menu opens.
  watch(
    () => [menuOpen.value, currentId.value] as const,
    ([open]) => {
      if (open) void refresh()
      else {
        loadVersion++
        loading.value = false
      }
    },
    {immediate: true},
  )

  async function save(name: 'rating' | 'favorite', value: number) {
    const item = current.value
    const id = currentId.value
    if (!item || id <= 0 || disabled.value) return
    const mediaTypeId = item.mediaTypeId
    loadVersion++
    loading.value = false
    pending.value = true
    try {
      await typedApi.updateEntity('media', id, {[name]: value})
      const patch = {[name]: name === 'favorite' ? Boolean(value) : value}
      apply(id, patch)
      if (mediaTypeId != null) invalidateMediaHoverCache(mediaTypeId, id)
      else invalidateMediaHoverCache()
      if (items.type === 'media') items.updateItemField({id, field: name, value})
      if (items.type !== 'media' || new URLSearchParams(window.location.search).get('player')) {
        listSync.getItemsFromDb({ids: [id], type: 'media'})
      }
    } catch (error) {
      console.error('Error updating player rating:', error)
      void notifyRequestError(error)
    } finally {
      pending.value = false
      if (menuOpen.value && currentId.value !== id) void refresh()
    }
  }

  function setRating(value: number) {
    return save('rating', Math.min(5, Math.max(0, value)))
  }

  function toggleFavorite() {
    return save('favorite', favorite.value ? 0 : 1)
  }

  return {rating, favorite, disabled, setRating, toggleFavorite}
}
