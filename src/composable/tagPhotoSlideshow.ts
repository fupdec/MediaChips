import {onBeforeUnmount, ref} from 'vue'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {getCardSlideshowPref} from '@/utils/tagCardPrefs'
import {resolveTagPhotoUrl} from '@/utils/thumbSource'
import {pickCardSlideshowPhotos, type TagPhoto} from '@shared/tagPhotos'

const SLIDE_MS = 1300
const CACHE_TTL_MS = 60_000

const cache = new Map<number, {at: number; photos: Promise<TagPhoto[]>}>()

/** Forget the cached photo list of a tag (call after its photos changed). */
export function invalidateTagPhotosCache(tagId?: number) {
  if (tagId == null) cache.clear()
  else cache.delete(tagId)
}

/** The photos of a tag, cached for a minute (shared by the hover slideshow and the card's photo viewer). */
export function loadTagPhotos(tagId: number): Promise<TagPhoto[]> {
  const hit = cache.get(tagId)
  if (hit && Date.now() - hit.at < CACHE_TTL_MS) return hit.photos
  const photos = typedApi.listTagPhotos(tagId)
    .then((res) => res.data.photos ?? [])
    .catch(() => {
      cache.delete(tagId)
      return [] as TagPhoto[]
    })
  cache.set(tagId, {at: Date.now(), photos})
  return photos
}

/**
 * Hover slideshow of a tag's photos for its card. `start` on mouse enter, `stop` on leave; the
 * photo list is fetched on the first hover only, so a page of cards costs no extra requests.
 */
export function useTagPhotoSlideshow(getTagId: () => number, getRatio: () => number | null | undefined) {
  const appStore = useAppStore()
  const slideSrc = ref<string | null>(null)
  let timer: ReturnType<typeof setInterval> | null = null
  let token = 0

  function clearTimer() {
    if (timer) clearInterval(timer)
    timer = null
  }

  async function start() {
    if (!getCardSlideshowPref()) return
    const mine = ++token
    const tagId = getTagId()
    if (!tagId) return
    const picked = pickCardSlideshowPhotos(await loadTagPhotos(tagId), getRatio())
    if (mine !== token || !picked.length) return
    const urls = picked.map((photo) => resolveTagPhotoUrl(appStore.dbPath, photo.id))
    let index = 0
    slideSrc.value = urls[0]
    if (urls.length < 2) return
    clearTimer()
    timer = setInterval(() => {
      index = (index + 1) % urls.length
      slideSrc.value = urls[index]
      new Image().src = urls[(index + 1) % urls.length]
    }, SLIDE_MS)
  }

  function stop() {
    token += 1
    clearTimer()
    slideSrc.value = null
  }

  onBeforeUnmount(stop)

  return {slideSrc, start, stop}
}
