import {computed, onBeforeUnmount, ref, watch, type Ref} from 'vue'
import type {usePlayerStore} from '@/stores/player'
import {
  createPlayerOpeningPosterGate,
  drawHeldFrame,
  playerPictureKey,
  readPlayerOpeningSrc,
} from '@/utils/playerOpeningPoster'

const CHECK_INTERVAL_MS = 250
/** mpv reports loadeddata a hair before the picture is actually on screen. */
const MPV_REVEAL_DELAY_MS = 200

/**
 * What covers the player while a source has no frame of its own yet:
 * another video opening -> its thumb; the same video reloading (live transcode, seek outside the
 * stream, quality change, retry) -> the frame that was on screen, copied to a canvas because the
 * media element drops it together with the old source.
 */
export function usePlayerOpeningPicture(
  playerStore: ReturnType<typeof usePlayerStore>,
  heldFrameEl: Ref<HTMLCanvasElement | null>,
) {
  const gate = createPlayerOpeningPosterGate()
  const covering = ref(false)
  /** Video whose frame is on the canvas. */
  const heldKey = ref('')
  /** Video whose own frame was last seen in the media element. */
  let shownKey = ''
  let timer = 0
  let detachListeners: (() => void) | null = null

  const currentKey = computed(() => playerPictureKey(
    playerStore.playlist[playerStore.nowPlaying] ?? playerStore.media,
  ))
  const heldFrameVisible = computed(() => covering.value
    && heldKey.value !== '' && heldKey.value === currentKey.value)
  const posterVisible = computed(() => covering.value && !heldFrameVisible.value)

  const uncover = () => {
    window.clearTimeout(timer)
    covering.value = false
    heldKey.value = ''
    // A full-size frame buffer is not worth keeping during playback.
    if (heldFrameEl.value) heldFrameEl.value.width = heldFrameEl.value.height = 0
  }
  const hide = () => {
    uncover()
    playerStore.mediaOpening = false
  }
  const scheduleCheck = () => {
    window.clearTimeout(timer)
    timer = window.setTimeout(tryReveal, CHECK_INTERVAL_MS)
  }
  const tryReveal = () => {
    const el = playerStore.player
    const src = readPlayerOpeningSrc(el)
    gate.noteSrc(src)
    if (!covering.value && !playerStore.mediaOpening) return
    if (!gate.canReveal({
      src,
      readyState: el?.readyState ?? 0,
      seeking: Boolean(el?.seeking),
      webVideoLoading: playerStore.webVideoLoading,
      playbackError: playerStore.playbackError,
    })) {
      scheduleCheck()
      return
    }
    window.clearTimeout(timer)
    if (!playerStore.playbackError) shownKey = currentKey.value
    if (playerStore.nativeEngine) timer = window.setTimeout(hide, MPV_REVEAL_DELAY_MS)
    else hide()
  }

  const cover = () => {
    window.clearTimeout(timer)
    const key = currentKey.value
    if (key && key === shownKey) {
      // The old source belongs to this very video, so there is nothing to wait out.
      gate.begin('')
      if (playerStore.nativeEngine) {
        // mpv keeps its last picture until the replacement decodes; nothing to draw above it.
        covering.value = false
      } else {
        // A newer reload may start before the previous one got a frame: keep the held one then.
        if (drawHeldFrame(heldFrameEl.value, playerStore.player)) heldKey.value = key
        covering.value = true
      }
    } else {
      shownKey = ''
      heldKey.value = ''
      gate.begin(readPlayerOpeningSrc(playerStore.player))
      covering.value = true
    }
    scheduleCheck()
  }

  // Sync: the frame has to be copied before the caller replaces the source.
  watch(() => playerStore.mediaOpening, (opening) => {
    if (opening) cover()
    else if (!playerStore.webVideoLoading) uncover()
  }, {flush: 'sync', immediate: true})
  watch(() => playerStore.sourceReplaceCount, () => {
    cover()
    // The caller assigns the new source right away, even if its URL is the same.
    gate.begin('')
  }, {flush: 'sync'})
  // Another item was picked while the previous one was still opening.
  watch(currentKey, (key) => {
    if (playerStore.mediaOpening && key !== shownKey) cover()
  }, {flush: 'sync'})
  watch(() => playerStore.active, (active) => {
    if (active) return
    shownKey = ''
    uncover()
  })
  watch(() => [playerStore.webVideoLoading, playerStore.playbackError] as const, () => tryReveal())
  watch(() => playerStore.player, (el) => {
    detachListeners?.()
    detachListeners = null
    if (!el) return
    const onReady = () => tryReveal()
    // HTML5 errors may still be retried or fall back to transcoding; a final one sets playbackError.
    const onError = () => { if (playerStore.nativeEngine) hide() }
    const readyEvents = ['playing', 'loadeddata', 'canplay', 'seeked']
    for (const name of readyEvents) el.addEventListener(name, onReady)
    el.addEventListener('error', onError)
    detachListeners = () => {
      for (const name of readyEvents) el.removeEventListener(name, onReady)
      el.removeEventListener('error', onError)
    }
    tryReveal()
  }, {immediate: true})
  onBeforeUnmount(() => {
    window.clearTimeout(timer)
    detachListeners?.()
  })

  return {heldFrameVisible, posterVisible}
}
