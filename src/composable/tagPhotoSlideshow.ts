import {onBeforeUnmount, ref} from 'vue'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {getCardSlideshowPref} from '@/utils/tagCardPrefs'
import {resolveTagPhotoUrl} from '@/utils/thumbSource'
import {pickCardSlideshowPhotos, type TagPhoto} from '@shared/tagPhotos'

const SLIDE_MS = 1300
const FADE_MS = 600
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

/** Resolves once the picture is loaded and decoded (or failed), so a fade never starts on a blank layer. */
function preload(url: string): Promise<boolean> {
  return new Promise((resolve) => {
    const image = new Image()
    image.onload = () => resolve(true)
    image.onerror = () => resolve(false)
    image.src = url
  })
}

/**
 * Hover slideshow of a tag's photos for its card. `start` on mouse enter, `stop` on leave; the
 * photo list is fetched on the first hover only, so a page of cards costs no extra requests.
 *
 * The photos cross-fade: two layers take turns, the next picture is loaded into the hidden one
 * and then faded in over the visible one (`activeLayer` says which is shown; CSS animates opacity).
 */
export function useTagPhotoSlideshow(getTagId: () => number, getRatio: () => number | null | undefined) {
  const appStore = useAppStore()
  const layerSrc = ref<[string | null, string | null]>([null, null])
  const activeLayer = ref<0 | 1 | null>(null)
  // Both layers exist from the start (hidden) so a layer that is shown for the first time still fades in
  // instead of appearing already visible.
  const armed = ref(false)
  let timer: ReturnType<typeof setInterval> | null = null
  let token = 0

  function clearTimer() {
    if (timer) clearInterval(timer)
    timer = null
  }

  function show(url: string) {
    const next = activeLayer.value === 0 ? 1 : 0
    layerSrc.value[next] = url
    activeLayer.value = next
  }

  async function advance(url: string, mine: number) {
    if (!(await preload(url)) || mine !== token) return
    show(url)
  }

  async function start() {
    if (!getCardSlideshowPref()) return
    const mine = ++token
    const tagId = getTagId()
    if (!tagId) return
    const picked = pickCardSlideshowPhotos(await loadTagPhotos(tagId), getRatio())
    if (mine !== token || !picked.length) return
    const urls = picked.map((photo) => resolveTagPhotoUrl(appStore.dbPath, photo.id))
    armed.value = true
    let index = 0
    void advance(urls[0], mine)
    if (urls.length < 2) return
    clearTimer()
    timer = setInterval(() => {
      index = (index + 1) % urls.length
      void advance(urls[index], mine)
    }, SLIDE_MS)
  }

  function stop() {
    token += 1
    clearTimer()
    activeLayer.value = null
    const mine = token
    // Let the fade-out finish before the pictures are dropped.
    setTimeout(() => {
      if (mine !== token) return
      layerSrc.value = [null, null]
      armed.value = false
    }, FADE_MS)
  }

  onBeforeUnmount(stop)

  return {layerSrc, activeLayer, armed, start, stop}
}
