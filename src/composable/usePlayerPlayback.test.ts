import {createPinia, setActivePinia} from 'pinia'
import {createApp, ref} from 'vue'
import {createI18n} from 'vue-i18n'
import {describe, it, expect, vi} from 'vitest'
import {usePlayerStore} from '@/stores/player'
import {
  usePlayerPlayback,
  resolvePlayableVideo,
  isLoadSrcSessionStale,
  getLiveChunkRelativeTime,
} from '@/composable/usePlayerPlayback'

/** Re-export surface stays stable for older imports. */
describe('usePlayerPlayback re-exports', () => {
  it('exposes pure playback helpers', () => {
    expect(typeof resolvePlayableVideo).toBe('function')
    expect(typeof isLoadSrcSessionStale).toBe('function')
    expect(getLiveChunkRelativeTime(670, 660)).toBe(10)
  })
})

describe('switching between players', () => {
  it('drops the listeners of the element that is no longer used', () => {
    setActivePinia(createPinia())
    const player = usePlayerStore()
    const sync = vi.spyOn(player, 'syncPlaybackState').mockImplementation(() => {})
    const app = createApp({
      setup() {
        const playback = usePlayerPlayback({isReady: ref(false), videoPlayer: ref(null), controls: ref(null), marks: ref(null),
          isPlayerWindow: ref(true), updateItemVideo: vi.fn(), updatePlayerWindowTitle: vi.fn()} as never)
        const first = document.createElement('video')
        const second = document.createElement('video')
        for (const element of [first, second, first]) playback.bindVideoElement(element)
        second.dispatchEvent(new Event('progress'))
        expect(sync).not.toHaveBeenCalled()
        first.dispatchEvent(new Event('progress'))
        expect(sync).toHaveBeenCalledOnce()
        return () => null
      },
    })
    app.use(createI18n({legacy: false, locale: 'en', messages: {en: {}}}))
    app.config.errorHandler = error => { throw error }
    app.mount(document.createElement('div'))
    expect(player.vrModeHandler).toBeTypeOf('function')
    app.unmount()
    expect(player.vrModeHandler).toBeNull()
  })
})
